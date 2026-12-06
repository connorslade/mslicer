use std::{collections::HashMap, sync::Arc};

use anyhow::{Result, ensure};
use const_format::concatcp;
use nalgebra::Vector3;

use crate::core::project::{
    Collection, CollectionId, PostProcessing, Project, RenameState, SupportConfig,
    model::{MeshUnit, Model},
};
use common::{
    progress::Progress,
    serde::{Deserializer, SerdeExt, Serializer},
    slice::SliceConfig,
    units::Milimeters,
};
use slicer::{
    geometry::mesh::{Mesh, MeshInner},
    post_process::{
        elephant_foot_fixer::ElephantFootFixer, variable_layer_height::VariableLayerHeight,
    },
};
use tools::supports::{Support, SupportId, auto::PlacementConfig, mesh::SupportPreset};

/// Project format version. Value should be incremented whenever the save format
/// changes, even in development so anyone using the dev/prerelease versions
/// don't ruin their projects.
///
/// - v17 (v0.10.1) — Store support configuration and per-model manual and
///   automatic support paths after the collection section.
/// - v16 (v0.10.0) — Added project notes and an ignored section with info about
///   the format in ASCII.
/// - v15 (v0.10.0) — Store first layers and transition layers as either a layer
///   count or a united distance.
/// - v14 (v0.10.0) — Separate XY and Z supersample antialiasing parameters. You
///   might not always want 3DAA or the (honestly slight) performance impact.
/// - v13 (v0.10.0) — Merge exposure config lift and retract distances. Since
///   these values really should always be the same.
/// - v12 (v0.9.0) — Store mesh units.
/// - v11 (v0.9.0) — Customizable variable layer height similarity threshold.
/// - v10 (v0.9.0) — Added variable layer height post processor.
/// - v9 (v0.8.0) — Added collections.
/// - v8 (v0.8.0) — Added exposure remapping curve to slice config.
/// - v7 (v0.7.0) — Added exposure delay option to exposure config.
/// - v6 (v0.7.0) — Store SliceMode (raster / vector) instead of the specific
///   Format to save to. Since slicing and encoding are now separated.
/// - v5 (v0.7.0) — Replaced the (inaccurate and incredibly slow) blur based
///   anti aliasing with a super sampling approach.
/// - v4 (v0.6.0) — Added relative exposure value to models.
/// - v3 (v0.6.0) — Added the PWM value to SliceConfig -> ExposureConfig.
/// - v2 (v0.5.0) — A complete rewrite using a custom serilizer/deserilizer
///   because of the bincode drama...
const VERSION: u16 = 17;
const DESCRIPTION: &str = concatcp!(
    "Saved by mslicer v",
    crate::VERSION,
    " (https://mslicer.com)"
);

struct ModelInfo {
    mesh: u32,
    collection: Option<CollectionId>,

    name: String,
    unit: MeshUnit,
    color: Vector3<f32>,
    exposure: u8,
    hidden: bool,

    position: Vector3<f32>,
    scale: Vector3<f32>,
    rotation: Vector3<f32>,
}

impl ModelInfo {
    pub fn new(mesh: u32, model: &Model) -> Self {
        Self {
            mesh,
            collection: model.collection,
            name: model.name.to_owned(),
            unit: model.unit,
            color: model.color.into(),
            exposure: model.exposure,
            hidden: model.hidden,
            position: model.mesh.position(),
            scale: model.mesh.scale(),
            rotation: model.mesh.rotation(),
        }
    }

    pub fn into_model(self, inner: Arc<MeshInner>) -> Model {
        let mut mesh = Mesh::from_inner(inner);
        mesh.set_position_unchecked(self.position);
        mesh.set_scale_unchecked(self.scale);
        mesh.set_rotation_unchecked(self.rotation);
        mesh.update_transformation_matrix();

        Model::from_mesh(mesh)
            .with_name(self.name)
            .with_color(self.color.into())
            .with_exposure(self.exposure)
            .with_hidden(self.hidden)
            .with_collection(self.collection)
            .with_unit(self.unit)
    }

    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        // Mesh reference
        ser.write_u32_be(self.mesh);

        // Model properties
        if let Some(collection) = self.collection {
            ser.write_bool(true);
            ser.write_u32_be(collection.raw());
        } else {
            ser.write_bool(false);
        }

        ser.write_u32_be(self.name.len() as u32);
        ser.write_bytes(self.name.as_bytes());
        self.unit.serialize(ser);
        Vector3::from(self.color).serialize(ser);
        ser.write_u8(self.exposure);
        ser.write_bool(self.hidden);

        // Mesh properties
        self.position.serialize(ser);
        self.scale.serialize(ser);
        self.rotation.serialize(ser);
    }

    pub fn deserialize<T: Deserializer>(des: &mut T, version: u16) -> Self {
        Self {
            mesh: des.read_u32_be(),
            collection: if version < 9 {
                None
            } else {
                des.read_bool()
                    .then(|| CollectionId::from_raw(des.read_u32_be()))
            },
            name: {
                let name_len = des.read_u32_be();
                let data = des.read_bytes(name_len as usize);
                String::from_utf8_lossy(&data).into_owned()
            },
            unit: if version < 12 {
                MeshUnit::Millimeters
            } else {
                MeshUnit::deserialize(des)
            },
            color: Vector3::<f32>::deserialize(des),
            exposure: if version < 4 { 255 } else { des.read_u8() },
            hidden: des.read_bool(),
            position: Vector3::<f32>::deserialize(des),
            scale: Vector3::<f32>::deserialize(des),
            rotation: Vector3::<f32>::deserialize(des),
        }
    }
}

impl Project {
    pub fn serialize<T: Serializer>(&self, ser: &mut T, progress: Progress) {
        self.serialize_version(ser, progress, VERSION);
    }

    fn serialize_version<T: Serializer>(&self, ser: &mut T, progress: Progress, version: u16) {
        debug_assert!(version == 16 || version == 17);
        ser.write_u16_be(version);

        ser.write_u32_be(DESCRIPTION.len() as u32);
        ser.write_bytes(DESCRIPTION.as_bytes());

        ser.write_u32_be(self.notes.len() as u32);
        ser.write_bytes(self.notes.as_bytes());

        self.slice_config.serialize(ser);
        self.post_processing.serialize(ser);

        let mut total = 0;
        let mut map = HashMap::new();
        let mut meshes = Vec::new();

        ser.write_u32_be(self.models.len() as u32);
        for model in self.models.iter() {
            let id = model.mesh.mesh_id();
            let mesh = match map.get(&id) {
                Some(mesh) => *mesh,
                None => {
                    let mesh = map.len() as u32;
                    meshes.push(model.mesh.inner().clone());
                    total += model.mesh.vertex_count() + model.mesh.face_count();
                    map.insert(id, mesh);
                    mesh
                }
            };

            let info = ModelInfo::new(mesh, model);
            info.serialize(ser);
        }

        progress.set_total(total as u64);
        ser.write_u32_be(meshes.len() as u32);
        (meshes.iter()).for_each(|mesh| serialize_mesh_inner(ser, mesh, &progress));

        ser.write_u32_be(self.collections.len() as u32);
        self.collections.iter().for_each(|c| c.serialize(ser));

        if version >= 17 {
            self.support_config.serialize(ser);
            for model in &self.models {
                serialize_supports(ser, model.supports.automatic());
                serialize_supports(ser, model.supports.manual());
            }
        }
        progress.set_finished();
    }

    pub fn deserialize<T: Deserializer>(des: &mut T, progress: Progress) -> Result<Self> {
        let version = des.read_u16_be();
        ensure!(
            (2..=VERSION).contains(&version),
            "Save version not supported."
        );

        let notes = if version >= 16 {
            let description_len = des.read_u32_be() as usize;
            des.advance_by(description_len);

            let notes_len = des.read_u32_be() as usize;
            String::from_utf8_lossy(&des.read_bytes(notes_len)).into_owned()
        } else {
            String::new()
        };

        let slice_config = SliceConfig::deserialize(des, version)?;
        let post_processing = PostProcessing::deserialize(des, version);

        let models = des.read_u32_be();
        let models = (0..models)
            .map(|_| ModelInfo::deserialize(des, version))
            .collect::<Vec<_>>();

        let meshes = des.read_u32_be();
        progress.set_total((des.size() - des.pos()) as u64);
        let meshes = (0..meshes)
            .map(|_| Arc::new(deserialize_mesh_inner(des, &progress)))
            .collect::<Vec<_>>();

        let mut models: Vec<Model> = (models.into_iter())
            .map(|x| {
                let mesh = meshes[x.mesh as usize].clone();
                x.into_model(mesh)
            })
            .collect();

        let collections = (0..des.read_u32_be())
            .map(|_| Collection::deserialize(des))
            .collect::<Vec<_>>();

        // kinda jank but it's whatever
        if let Some(max_id) = collections.iter().map(|x| x.id.raw()).max() {
            CollectionId::bump_past(max_id);
        }

        let support_config = if version >= 17 {
            let config = SupportConfig::deserialize(des)?;
            let mut max_id = None;
            for model in &mut models {
                let auto = deserialize_supports(des)?;
                let manual = deserialize_supports(des)?;
                for support in auto.iter().chain(&manual) {
                    max_id =
                        Some(max_id.map_or(support.id.raw(), |max: u32| max.max(support.id.raw())));
                }
                model.supports.restore(auto, manual);
            }
            if let Some(id) = max_id {
                SupportId::bump_past(id);
            }
            config
        } else {
            SupportConfig::default()
        };

        progress.set_finished();
        let mut project = Self {
            session_id: Default::default(),
            path: None,
            notes,
            slice_config,
            support_config,
            post_processing,
            models,
            collections,
        };
        project.update();
        Ok(project)
    }
}

impl SupportConfig {
    fn serialize<T: Serializer>(&self, ser: &mut T) {
        let placement = &self.auto_placement;
        for value in [
            placement.min_spacing,
            placement.max_angle,
            placement.face_support_spacing,
            placement.edge_support_spacing,
            placement.edge_angle_delta,
            self.preset.radius.raw(),
            self.preset.margin.raw(),
            self.preset.tip_radius.raw(),
            self.preset.tip_length.raw(),
        ] {
            ser.write_f32_be(value);
        }
        ser.write_u32_be(self.mesh_resolution);
        for value in [
            self.default_lift.raw(),
            self.raft_height.raw(),
            self.raft_offset.raw(),
        ] {
            ser.write_f32_be(value);
        }
    }

    fn deserialize<T: Deserializer>(des: &mut T) -> Result<Self> {
        ensure!(
            des.size().saturating_sub(des.pos()) >= 52,
            "Incomplete support configuration"
        );
        let placement = PlacementConfig {
            min_spacing: des.read_f32_be(),
            max_angle: des.read_f32_be(),
            face_support_spacing: des.read_f32_be(),
            edge_support_spacing: des.read_f32_be(),
            edge_angle_delta: des.read_f32_be(),
        };
        let preset = SupportPreset {
            radius: Milimeters::new(des.read_f32_be()),
            margin: Milimeters::new(des.read_f32_be()),
            tip_radius: Milimeters::new(des.read_f32_be()),
            tip_length: Milimeters::new(des.read_f32_be()),
        };
        let mesh_resolution = des.read_u32_be();
        let default_lift = Milimeters::new(des.read_f32_be());
        let raft_height = Milimeters::new(des.read_f32_be());
        let raft_offset = Milimeters::new(des.read_f32_be());
        let values = [
            placement.min_spacing,
            placement.max_angle,
            placement.face_support_spacing,
            placement.edge_support_spacing,
            placement.edge_angle_delta,
            preset.radius.raw(),
            preset.margin.raw(),
            preset.tip_radius.raw(),
            preset.tip_length.raw(),
            default_lift.raw(),
            raft_height.raw(),
            raft_offset.raw(),
        ];
        ensure!(
            values
                .iter()
                .all(|value| value.is_finite() && *value >= 0.0),
            "Invalid support configuration"
        );
        ensure!(
            placement.face_support_spacing >= 0.1 && placement.edge_support_spacing >= 0.1,
            "Invalid support spacing"
        );
        ensure!(
            placement.max_angle <= 90.0 && placement.edge_angle_delta <= std::f32::consts::PI,
            "Invalid support angle"
        );
        ensure!(
            preset.radius.raw() > 0.0
                && preset.tip_radius.raw() > 0.0
                && preset.tip_length.raw() > 0.0,
            "Invalid support preset"
        );
        ensure!(
            (4..=128).contains(&mesh_resolution),
            "Invalid support mesh resolution"
        );
        Ok(Self {
            auto_placement: placement,
            preset,
            mesh_resolution,
            default_lift,
            raft_height,
            raft_offset,
        })
    }
}

fn serialize_supports<'a, T: Serializer>(ser: &mut T, supports: impl Iterator<Item = &'a Support>) {
    let supports = supports.collect::<Vec<_>>();
    ser.write_u32_be(supports.len() as u32);
    for support in supports {
        ser.write_u32_be(support.id.raw());
        ser.write_f32_be(support.radius);
        ser.write_f32_be(support.tip_radius);
        for point in support.points {
            point.serialize(ser);
        }
    }
}

fn deserialize_supports<T: Deserializer>(des: &mut T) -> Result<Vec<Support>> {
    const SUPPORT_SIZE: usize = 48;
    ensure!(
        des.size().saturating_sub(des.pos()) >= 4,
        "Incomplete support list"
    );
    let count = des.read_u32_be() as usize;
    ensure!(
        count <= des.size().saturating_sub(des.pos()) / SUPPORT_SIZE,
        "Incomplete support data"
    );
    let mut supports = Vec::with_capacity(count);
    for _ in 0..count {
        let id = SupportId::from_raw(des.read_u32_be());
        let radius = des.read_f32_be();
        let tip_radius = des.read_f32_be();
        let points = std::array::from_fn(|_| Vector3::<f32>::deserialize(des));
        ensure!(
            radius.is_finite() && radius > 0.0 && tip_radius.is_finite() && tip_radius > 0.0,
            "Invalid support radius"
        );
        ensure!(
            points
                .iter()
                .all(|point| point.iter().all(|v| v.is_finite())),
            "Invalid support point"
        );
        supports.push(Support {
            id,
            points,
            radius,
            tip_radius,
        });
    }
    Ok(supports)
}

#[cfg(test)]
mod tests {
    use common::{
        progress::Progress,
        serde::{DynamicSerializer, SliceDeserializer},
        units::Milimeters,
    };
    use nalgebra::Vector3;
    use slicer::geometry::mesh::Mesh;

    use crate::core::project::{Project, SupportConfig, model::Model};

    #[test]
    fn saved_support_config_rejects_unbounded_placement_and_mesh_work() {
        let mut tiny_spacing = SupportConfig::default();
        tiny_spacing.auto_placement.face_support_spacing = 0.001;
        let mut huge_resolution = SupportConfig::default();
        huge_resolution.mesh_resolution = u32::MAX;
        let mut upward_angle = SupportConfig::default();
        upward_angle.auto_placement.max_angle = 100.0;

        for config in [tiny_spacing, huge_resolution, upward_angle] {
            let mut ser = DynamicSerializer::new();
            config.serialize(&mut ser);
            let bytes = ser.into_inner();
            assert!(SupportConfig::deserialize(&mut SliceDeserializer::new(&bytes)).is_err());
        }

        let mut boundary = SupportConfig::default();
        boundary.auto_placement.face_support_spacing = 0.1;
        boundary.auto_placement.edge_support_spacing = 0.1;
        boundary.mesh_resolution = 128;
        let mut ser = DynamicSerializer::new();
        boundary.serialize(&mut ser);
        let bytes = ser.into_inner();
        assert!(SupportConfig::deserialize(&mut SliceDeserializer::new(&bytes)).is_ok());
    }

    fn model_at(x: f32) -> Model {
        let mut mesh = Mesh::new(
            vec![
                Vector3::new(0.0, 0.0, 0.0),
                Vector3::new(1.0, 0.0, 0.0),
                Vector3::new(0.0, 1.0, 0.0),
            ],
            vec![[0, 1, 2]],
        );
        mesh.set_position(Vector3::new(x, 0.0, 5.0));
        Model::from_mesh(mesh)
    }

    fn support_points(x: f32) -> [Vector3<f32>; 3] {
        [
            Vector3::new(x, 0.0, 5.0),
            Vector3::new(x, 0.0, 4.0),
            Vector3::new(x, 0.0, 3.0),
        ]
    }

    #[test]
    fn support_data_survives_save_snapshot_and_project_round_trip() {
        let mut project = Project::default();
        project.support_config.auto_placement.face_support_spacing = 12.0;
        project.support_config.raft_height = Milimeters::new(1.5);
        project.support_config.mesh_resolution = 24;
        project.models = vec![model_at(0.0), model_at(4.0)];
        let preset = &project.support_config.preset;
        project.models[0]
            .supports
            .replace_auto(preset, vec![support_points(0.0)]);
        project.models[0]
            .supports
            .add_manual(preset, support_points(1.0));
        project.models[1]
            .supports
            .add_manual(preset, support_points(4.0));
        project.models[0].set_position(
            &project.slice_config.platform_size,
            Vector3::new(2.0, 3.0, 5.0),
        );
        assert_eq!(
            project.models[0]
                .supports
                .automatic()
                .next()
                .unwrap()
                .points[0],
            Vector3::new(2.0, 3.0, 5.0)
        );

        let snapshot = project.snapshot_for_save();
        let expected = project
            .models
            .iter()
            .map(|model| model.supports.all().cloned().collect::<Vec<_>>())
            .collect::<Vec<_>>();
        assert_eq!(snapshot.models[0].supports.all().count(), 2);

        let mut ser = DynamicSerializer::new();
        snapshot.serialize(&mut ser, Progress::new());
        let bytes = ser.into_inner();
        let mut loaded =
            Project::deserialize(&mut SliceDeserializer::new(&bytes), Progress::new()).unwrap();

        assert_ne!(loaded.session_id, project.session_id);

        assert_eq!(
            loaded.support_config.auto_placement.face_support_spacing,
            12.0
        );
        assert_eq!(loaded.support_config.raft_height, Milimeters::new(1.5));
        assert_eq!(loaded.support_config.mesh_resolution, 24);
        for (model, original) in loaded.models.iter().zip(expected) {
            assert_eq!(model.supports.all().cloned().collect::<Vec<_>>(), original);
        }
        assert_eq!(loaded.models[0].supports.automatic().count(), 1);
        assert_eq!(loaded.models[0].supports.manual().count(), 1);
        assert_eq!(loaded.models[1].supports.manual().count(), 1);
        assert!(loaded.models[0].supports.mesh().is_some());
        loaded.models[0].set_position(
            &loaded.slice_config.platform_size,
            Vector3::new(3.0, 3.0, 5.0),
        );
        assert_eq!(
            loaded.models[0].supports.automatic().next().unwrap().points[0],
            Vector3::new(3.0, 3.0, 5.0)
        );
    }

    #[test]
    fn version_16_projects_load_with_default_supports() {
        let mut project = Project::default();
        project.models.push(model_at(0.0));
        project.models[0]
            .supports
            .add_manual(&project.support_config.preset, support_points(0.0));

        let mut ser = DynamicSerializer::new();
        project.serialize_version(&mut ser, Progress::new(), 16);
        let bytes = ser.into_inner();
        let loaded =
            Project::deserialize(&mut SliceDeserializer::new(&bytes), Progress::new()).unwrap();

        assert_eq!(loaded.models.len(), 1);
        assert_eq!(loaded.models[0].supports.all().count(), 0);
        assert_eq!(loaded.support_config.raft_height, Milimeters::new(1.0));
    }
}

impl Collection {
    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        ser.write_u32_be(self.id.raw());
        ser.write_u32_be(self.name.len() as u32);
        ser.write_bytes(self.name.as_bytes());
        ser.write_bool(self.collapsed);
    }

    pub fn deserialize<T: Deserializer>(des: &mut T) -> Self {
        Self {
            id: CollectionId::from_raw(des.read_u32_be()),
            name: {
                let len = des.read_u32_be();
                let data = des.read_bytes(len as usize);
                String::from_utf8_lossy(&data).into_owned()
            },
            collapsed: des.read_bool(),
            rename: RenameState::None,
        }
    }
}

impl PostProcessing {
    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        self.variable_layer_height.serialize(ser);
        self.elephant_foot_fixer.serialize(ser);
    }

    pub fn deserialize<T: Deserializer>(des: &mut T, version: u16) -> Self {
        (version < 5).then(|| des.advance_by(5));
        Self {
            variable_layer_height: if version < 10 {
                Default::default()
            } else {
                VariableLayerHeight::deserialize(des, version)
            },
            elephant_foot_fixer: ElephantFootFixer::deserialize(des),
        }
    }
}

fn serialize_mesh_inner<T: Serializer>(ser: &mut T, mesh: &Arc<MeshInner>, progress: &Progress) {
    ser.write_u32_be(mesh.vertices.len() as u32);
    for vert in mesh.vertices.iter() {
        vert.serialize(ser);
        progress.add_complete(1);
    }

    ser.write_u32_be(mesh.faces.len() as u32);
    for face in mesh.faces.iter() {
        ser.write_u32_be(face[0]);
        ser.write_u32_be(face[1]);
        ser.write_u32_be(face[2]);
        progress.add_complete(3);
    }
}

fn deserialize_mesh_inner<T: Deserializer>(des: &mut T, progress: &Progress) -> MeshInner {
    let verts = des.read_u32_be();
    let verts = (0..verts)
        .map(|_| Vector3::<f32>::deserialize(des))
        .inspect(|_| progress.add_complete(4 * 3))
        .collect::<Vec<_>>();

    let faces = des.read_u32_be();
    let faces = (0..faces)
        .map(|_| [des.read_u32_be(), des.read_u32_be(), des.read_u32_be()])
        .inspect(|_| progress.add_complete(4 * 3))
        .collect::<Vec<_>>();

    MeshInner {
        vertices: verts.into_boxed_slice(),
        faces: faces.into_boxed_slice(),
    }
}
