use std::{collections::HashMap, sync::Arc};

use anyhow::{Result, ensure};
use const_format::concatcp;
use nalgebra::Vector3;
use raster_format::ctb;

use crate::core::{
    config::printers::{PrinterRef, find_global_preset},
    project::{
        Collection, CollectionId, PostProcessing, Project, RenameState,
        export::{CtbExportConfig, ExportConfig, GooExportConfig, NanoDlpExportConfig},
        model::{MeshUnit, Model},
    },
};
use common::{
    progress::Progress,
    serde::{Deserializer, SerdeExt, Serializer},
    slice::SliceConfig,
};
use slicer::{
    geometry::mesh::{Mesh, MeshInner},
    post_process::{
        elephant_foot_fixer::ElephantFootFixer, variable_layer_height::VariableLayerHeight,
    },
};

/// Project format version. Value should be incremented whenever the save format
/// changes, even in development so anyone using the dev/prerelease versions
/// don't ruin their projects.
///
/// - v18 (???????) — Removed slice mode, re-ordered printer ref, and added
///   format specific export options
/// - v17 (???????) — Added selected printer.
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
/// - v5 (v0.7.0) — Replaced the (inaccurate and incredibly slow) blur based anti aliasing with a super sampling approach.
/// - v4 (v0.6.0) — Added relative exposure value to models.
/// - v3 (v0.6.0) — Added the PWM value to SliceConfig -> ExposureConfig.
/// - v2 (v0.5.0) — A complete rewrite using a custom serilizer/deserilizer
///   because of the bincode drama...
const VERSION: u16 = 18;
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
        ser.write_u16_be(VERSION);

        ser.write_u32_be(DESCRIPTION.len() as u32);
        ser.write_bytes(DESCRIPTION.as_bytes());

        ser.write_u32_be(self.notes.len() as u32);
        ser.write_bytes(self.notes.as_bytes());

        self.slice_config.serialize(ser);
        self.post_processing.serialize(ser);
        self.printer.serialize(ser);
        self.export.serialize(ser);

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

        // my bad... how important is it to support a format version that was
        // never even released? idk, but its like  ig...
        let printer = (version == 17).then(|| PrinterRef::deserialize(des));

        let slice_config = SliceConfig::deserialize(des, version)?;
        let post_processing = PostProcessing::deserialize(des, version);

        // If file doesn't contain printer ref, attempt to resolve from global
        // preset list
        let printer = ((version >= 18).then(|| PrinterRef::deserialize(des)))
            .or(printer)
            .or_else(|| find_global_preset(&slice_config).map(PrinterRef::Preset))
            .unwrap_or(PrinterRef::Custom);
        let export = ExportConfig::deserialize(des, version);

        let models = des.read_u32_be();
        let models = (0..models)
            .map(|_| ModelInfo::deserialize(des, version))
            .collect::<Vec<_>>();

        let meshes = des.read_u32_be();
        progress.set_total((des.size() - des.pos()) as u64);
        let meshes = (0..meshes)
            .map(|_| Arc::new(deserialize_mesh_inner(des, &progress)))
            .collect::<Vec<_>>();

        let models = (models.into_iter())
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

        progress.set_finished();
        Ok(Self {
            path: None,
            notes,

            // todo: auto update config from printer
            printer,
            slice_config,
            support_config: Default::default(),
            post_processing,
            export,

            models,
            collections,
        })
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

impl ExportConfig {
    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        self.ctb.serialize(ser);
        self.goo.serialize(ser);
        self.nanodlp.serialize(ser);
    }

    pub fn deserialize<T: Deserializer>(des: &mut T, version: u16) -> Self {
        if version < 18 {
            return Self::default();
        }

        Self {
            ctb: CtbExportConfig::deserialize(des, version),
            goo: GooExportConfig::deserialize(des, version),
            nanodlp: NanoDlpExportConfig::deserialize(des, version),
        }
    }
}

impl CtbExportConfig {
    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        ser.write_u8(self.format.id() | (self.per_layer_settings as u8) << 7);
    }

    pub fn deserialize<T: Deserializer>(des: &mut T, _version: u16) -> Self {
        let flag = des.read_u8();
        Self {
            format: ctb::Format::ALL[(flag & 0b1) as usize],
            per_layer_settings: (flag >> 7) != 0,
        }
    }
}

impl GooExportConfig {
    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        ser.write_bool(self.per_layer_settings);
    }

    pub fn deserialize<T: Deserializer>(des: &mut T, _version: u16) -> Self {
        Self {
            per_layer_settings: des.read_bool(),
        }
    }
}

impl NanoDlpExportConfig {
    pub fn serialize<T: Serializer>(&self, _ser: &mut T) {}

    pub fn deserialize<T: Deserializer>(_des: &mut T, _version: u16) -> Self {
        Self {}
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
