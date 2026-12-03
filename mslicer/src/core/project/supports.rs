use common::{color::SRgb, units::Milimeter};
use nalgebra::{Matrix4, Vector3};
use slicer::geometry::mesh::Mesh;
use tools::supports::{
    Support, SupportId,
    mesh::{FaceMap, SupportPreset, build_supports},
};
use wgpu::Device;

use crate::{core::state::PreviewModel, render::util::MeshBuffers};

#[derive(Default)]
pub struct Supports {
    auto: Vec<Support>,
    manual: Vec<Support>,
    model_transform: Option<Matrix4<f32>>,

    resolution: u32,
    raft_height: f32,
    raft_offset: f32,
    mesh: Option<(Mesh, FaceMap)>,
    buffers: Option<MeshBuffers>,
    revision: u64,
}

impl Supports {
    pub fn duplicate_with_new_ids(&self) -> Self {
        let mut copy = self.snapshot_for_save();
        for support in copy.auto.iter_mut().chain(copy.manual.iter_mut()) {
            support.id = SupportId::new();
        }
        copy
    }

    pub fn snapshot_for_save(&self) -> Self {
        Self {
            auto: self.auto.clone(),
            manual: self.manual.clone(),
            model_transform: self.model_transform,
            resolution: self.resolution,
            raft_height: self.raft_height,
            raft_offset: self.raft_offset,
            mesh: None,
            buffers: None,
            revision: self.revision,
        }
    }

    pub fn restore(&mut self, auto: Vec<Support>, manual: Vec<Support>) {
        self.auto = auto;
        self.manual = manual;
        self.invalidate_cache();
    }

    pub fn snapshot_paths(&self) -> (Vec<Support>, Vec<Support>) {
        (self.auto.clone(), self.manual.clone())
    }

    pub fn set_resolution(&mut self, resolution: u32) {
        let resolution = resolution.max(4);
        if self.resolution != resolution {
            self.resolution = resolution;
            self.invalidate_cache();
        }
    }

    pub fn set_raft(&mut self, height: f32, offset: f32) {
        let (height, offset) = (height.max(0.0), offset.max(0.0));
        if self.raft_height != height || self.raft_offset != offset {
            self.raft_height = height;
            self.raft_offset = offset;
            self.invalidate_cache();
        }
    }

    pub fn invalidate_cache(&mut self) {
        self.mesh.take();
        self.buffers.take();
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn clear(&mut self) {
        self.auto.clear();
        self.manual.clear();
        self.invalidate_cache();
    }

    pub fn get(&self, id: SupportId) -> Option<&Support> {
        (self.auto.iter())
            .chain(self.manual.iter())
            .find(|s| s.id == id)
    }

    pub fn manual(&self) -> impl Iterator<Item = &Support> {
        self.manual.iter()
    }

    pub fn automatic(&self) -> impl Iterator<Item = &Support> {
        self.auto.iter()
    }

    pub fn all(&self) -> impl Iterator<Item = &Support> {
        self.auto.iter().chain(self.manual.iter())
    }

    pub fn replace_auto(&mut self, config: &SupportPreset, supports: Vec<[Vector3<f32>; 3]>) {
        self.invalidate_cache();
        self.auto = supports
            .into_iter()
            .map(|points| Support {
                id: SupportId::new(),
                points,
                tip_radius: config.tip_radius.get::<Milimeter>(),
                radius: config.radius.get::<Milimeter>(),
            })
            .collect();
    }

    pub fn add_manual(&mut self, config: &SupportPreset, support: [Vector3<f32>; 3]) {
        self.invalidate_cache();
        self.manual.push(Support {
            id: SupportId::new(),
            points: support,
            tip_radius: config.tip_radius.get::<Milimeter>(),
            radius: config.radius.get::<Milimeter>(),
        });
    }

    pub fn mesh(&mut self) -> &Option<(Mesh, FaceMap)> {
        if self.mesh.is_some() || (self.auto.is_empty() && self.manual.is_empty()) {
            return &self.mesh;
        }

        self.mesh = build_supports(
            self.auto.iter().chain(self.manual.iter()),
            self.resolution,
            self.raft_offset,
            self.raft_height,
        );

        &self.mesh
    }

    pub fn support_for_face(&mut self, face: u32) -> Option<SupportId> {
        let (_, map) = self.mesh().as_ref()?;
        (map.iter().find(|(_, r)| r.contains(&face))).map(|(id, _)| *id)
    }

    pub fn get_buffers(&mut self, device: &Device) -> &Option<MeshBuffers> {
        if self.buffers.is_none()
            && let Some((mesh, _)) = self.mesh()
        {
            self.buffers = Some(MeshBuffers::get_for(device, mesh));
        }

        &self.buffers
    }

    pub fn try_get_buffers(&self) -> Option<(&MeshBuffers, u32)> {
        self.buffers.as_ref().map(|x| {
            let face_count = self.mesh.as_ref().unwrap().0.face_count() as u32 * 3;
            (x, face_count)
        })
    }

    /// Control points are stored in world millimeters. Move them with the model,
    /// then rebuild the foot down to the fixed build plate.
    pub fn set_transform(&mut self, model: &Mesh) {
        let current = *model.transformation_matrix();
        if let Some(previous) = self.model_transform
            && previous != current
            && let Some(inverse) = previous.try_inverse()
        {
            let delta = current * inverse;
            for support in self.auto.iter_mut().chain(self.manual.iter_mut()) {
                for point in &mut support.points {
                    *point = (delta * point.push(1.0)).xyz();
                }
            }
            self.invalidate_cache();
        }
        self.model_transform = Some(current);
    }

    pub fn remove(&mut self, id: SupportId) {
        self.auto.retain(|x| x.id != id);
        self.manual.retain(|x| x.id != id);
        self.invalidate_cache();
    }

    pub fn preview(&mut self, device: &Device, color: SRgb<f32>) -> Option<PreviewModel> {
        if let Some((faces, transform)) = (self.mesh().as_ref())
            .map(|(mesh, _)| (mesh.face_count(), *mesh.transformation_matrix()))
            && let Some(buffers) = self.get_buffers(device)
        {
            return Some(PreviewModel {
                mesh: buffers.clone(),
                faces,
                transform,
                color,
            });
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use nalgebra::Vector3;
    use slicer::geometry::mesh::Mesh;
    use tools::supports::mesh::SupportPreset;

    use super::Supports;
    use crate::core::project::model::Model;

    #[test]
    fn face_map_tracks_supports_across_mesh_rebuilds() {
        let mut supports = Supports::default();
        supports.set_resolution(8);
        supports.set_raft(1.0, 0.5);
        for x in [0.0, 4.0] {
            supports.add_manual(
                &SupportPreset::LIGHT,
                [
                    Vector3::new(x, 0.0, 5.0),
                    Vector3::new(x, 0.0, 3.0),
                    Vector3::new(x, 0.0, 2.0),
                ],
            );
        }
        let ids = supports
            .manual()
            .map(|support| support.id)
            .collect::<Vec<_>>();
        let (face_count, first, second) = {
            let (mesh, map) = supports.mesh().as_ref().unwrap();
            (
                mesh.face_count() as u32,
                map.get(&ids[0]).unwrap().clone(),
                map.get(&ids[1]).unwrap().clone(),
            )
        };
        assert!(first.start < first.end);
        assert_eq!(first.end, second.start);
        assert!(
            second.end < face_count,
            "raft faces should remain unassigned"
        );
        for face in first {
            assert_eq!(supports.support_for_face(face), Some(ids[0]));
        }
        for face in second {
            assert_eq!(supports.support_for_face(face), Some(ids[1]));
        }
        assert_eq!(supports.support_for_face(face_count - 1), None);

        supports.remove(ids[0]);
        let raft_face = {
            let (mesh, map) = supports.mesh().as_ref().unwrap();
            assert!(!map.contains_key(&ids[0]));
            assert!(map.contains_key(&ids[1]));
            mesh.face_count() as u32 - 1
        };
        assert_eq!(supports.support_for_face(raft_face), None);
    }

    #[test]
    fn duplicating_model_copies_support_paths_with_new_ids() {
        let mut original = Model::from_mesh(Mesh::new(Vec::new(), Vec::new()));
        original.supports.set_resolution(12);
        original.supports.set_raft(1.5, 0.5);
        original.supports.add_manual(
            &SupportPreset::LIGHT,
            [
                Vector3::new(1.0, 2.0, 5.0),
                Vector3::new(1.0, 2.0, 3.0),
                Vector3::new(1.0, 2.0, 1.0),
            ],
        );

        let duplicate = original.duplicate_with_supports();
        let source = original.supports.manual().next().unwrap();
        let copied = duplicate.supports.manual().next().unwrap();
        assert_ne!(duplicate.id, original.id);
        assert_ne!(copied.id, source.id);
        assert_eq!(copied.points, source.points);
        assert_eq!(copied.radius, source.radius);
        assert_eq!(copied.tip_radius, source.tip_radius);

        original.supports.clear();
        assert_eq!(duplicate.supports.manual().count(), 1);
    }

    #[test]
    fn support_contact_follows_model_without_moving_the_raft_off_the_bed() {
        let mut model = Mesh::new(vec![Vector3::zeros()], vec![]);
        let mut supports = Supports::default();
        supports.set_transform(&model);
        supports.set_resolution(8);
        supports.set_raft(1.0, 1.0);
        supports.replace_auto(
            &SupportPreset::LIGHT,
            vec![[
                Vector3::new(1.0, 0.0, 6.0),
                Vector3::new(1.0, 0.0, 4.0),
                Vector3::new(1.0, 0.0, 2.0),
            ]],
        );

        model.set_position(Vector3::new(3.0, 2.0, 1.0));
        supports.set_transform(&model);

        let support = supports.auto.first().unwrap();
        assert_eq!(support.points[0], Vector3::new(4.0, 2.0, 7.0));
        assert_eq!(support.points[2], Vector3::new(4.0, 2.0, 3.0));

        let (mesh, _) = supports.mesh().as_ref().unwrap();
        assert_eq!(mesh.position(), Vector3::zeros());
        assert!(mesh.vertices().iter().any(|vertex| vertex.z == 0.0));
    }
}
