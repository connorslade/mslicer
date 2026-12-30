use std::{f32::consts::TAU, path::PathBuf, sync::Arc};

use bitflags::bitflags;
use common::{
    color::{LinearRgb, START_COLOR},
    id_type,
    units::{CubicMilimeters, Milimeters},
};
use nalgebra::Vector3;
use wgpu::Device;

use slicer::geometry::{
    bounds::Bounds3D,
    mesh::{HalfEdgeMesh, Mesh, MeshId, MeshInner},
    partitioning::Bvh,
};

use crate::{
    core::project::{
        CollectionId, RenameState,
        model::transform::{ModelTransform, ModelTransformGuard, Transform},
        supports::Supports,
    },
    render::util::MeshBuffers,
};

pub mod transform;

pub struct Model {
    pub name: String,
    pub id: ModelId,
    pub collection: Option<CollectionId>,

    transform: ModelTransform,
    pub mesh: Arc<MeshInner>,
    pub bounds: Bounds3D,
    pub bvh: Option<Arc<Bvh>>,
    pub half_edge: Option<Arc<HalfEdgeMesh>>,
    pub supports: Supports,
    base_volume: Option<CubicMilimeters>,

    pub color: LinearRgb<f32>,
    pub exposure: u8,
    pub hidden: bool,
    pub ui: ModelUi,

    // Not serialized
    pub warnings: MeshWarnings,
    pub oob_dirty: bool,
    buffers: Option<MeshBuffers>,
    pub file: Option<PathBuf>,
}

#[derive(Clone)]
pub struct ModelUi {
    pub rename: RenameState,
    pub locked_scale: bool,
}

bitflags! {
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub struct MeshWarnings: u8 {
        const Defective = 1 << 0;
        const OutOfBounds = 1 << 1;
    }
}

impl Model {
    pub fn new(mesh: Arc<MeshInner>, transform: Transform) -> Self {
        let transform = ModelTransform::from(transform);
        Self {
            name: String::new(),
            id: ModelId::new(),
            collection: None,

            base_volume: None,
            bvh: None,
            half_edge: None,
            supports: Supports::default(),
            bounds: Bounds3D::from_verts_transformed(&mesh.vertices, transform.matrix()),
            mesh,
            transform,

            color: LinearRgb::splat(1.0),
            hidden: false,
            exposure: 255,
            ui: ModelUi::default(),

            warnings: MeshWarnings::empty(),
            oob_dirty: true,
            buffers: None,
            file: None,
        }
    }

    pub fn from_mesh(mesh: Mesh) -> Self {
        Self::new(mesh.inner().clone(), Transform::from_mesh(&mesh))
    }

    pub fn mesh_id(&self) -> MeshId {
        MeshId::for_mesh_inner(&self.mesh)
    }

    pub fn transform(&self) -> &ModelTransform {
        &self.transform
    }

    /// Transformed normal
    pub fn normal(&self, face: usize) -> Vector3<f32> {
        self.transform.transform_normal(&self.mesh.normal(face))
    }

    pub fn transform_mut(&mut self) -> ModelTransformGuard<'_> {
        self.oob_dirty = true; // todo: BAD!!!
        ModelTransformGuard {
            inner: &mut self.transform,
        }
    }

    pub fn volume(&self) -> Option<CubicMilimeters> {
        let scale = &self.transform().scale;
        self.base_volume.map(|v| v * scale.x * scale.y * scale.z)
    }

    pub fn with_name(mut self, name: String) -> Self {
        self.name = name;
        self
    }

    pub fn with_color(mut self, color: LinearRgb<f32>) -> Self {
        self.color = color;
        self
    }

    pub fn with_exposure(mut self, exposure: u8) -> Self {
        self.exposure = exposure;
        self
    }

    pub fn with_hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }

    pub fn with_collection(mut self, collection: Option<CollectionId>) -> Self {
        self.collection = collection;
        self
    }

    pub fn width_file(mut self, path: Option<PathBuf>) -> Self {
        self.file = path;
        self
    }

    pub fn with_random_color(mut self) -> Self {
        self.randomize_color();
        self
    }

    pub fn randomize_color(&mut self) -> &mut Self {
        let shift = rand::random::<f32>() * TAU;
        self.color = START_COLOR.hue_shift(shift).to_linear_srgb();
        self
    }

    pub fn has_acceleration_structures(&self) -> bool {
        self.bvh.is_some() && self.half_edge.is_some()
    }

    pub fn try_get_buffers(&self) -> Option<&MeshBuffers> {
        self.buffers.as_ref()
    }

    pub fn placed_mesh(&self) -> Mesh {
        let mut mesh = Mesh::from_inner(self.mesh.clone());
        mesh.set_position_unchecked(self.transform.position);
        mesh.set_scale_unchecked(self.transform.scale * self.transform.unit.conversion());
        mesh.set_rotation_unchecked(self.transform.rotation);
        mesh.update_transformation_matrix();

        mesh
    }

    pub fn get_buffers(&mut self, device: &Device) -> &MeshBuffers {
        (self.buffers.is_none())
            .then(|| self.buffers = Some(MeshBuffers::get_for(device, &self.mesh)));
        self.buffers.as_ref().unwrap()
    }

    pub fn replace_mesh(&mut self, mesh: Arc<MeshInner>, file: Option<PathBuf>) {
        self.mesh = mesh;

        self.file = file;
        self.warnings = MeshWarnings::empty();
        self.bvh = None;
        self.half_edge = None;
        self.buffers = None;
        self.oob_dirty = true;
    }

    pub fn set_base_volume(&mut self, volume: CubicMilimeters) {
        self.base_volume.get_or_insert(volume);
    }

    pub fn mesh_memory_size(&self) -> usize {
        // TODO!
        0
        // self.mesh.memory_size()
        //     + (self.bvh.as_ref().map(|x| x.memory_size())).unwrap_or_default()
        //     + (self.half_edge.as_ref().map(|x| x.memory_size())).unwrap_or_default()
    }
}

impl Model {
    pub fn align_to_bed(&mut self) {
        let Bounds3D { min, .. } = self.bounds;
        self.transform_mut().position -= Vector3::z() * min.z;
    }

    pub fn update_oob(&mut self, volume: &Vector3<Milimeters>) {
        self.supports.set_transform(
            self.transform.position,
            self.transform.scale,
            self.transform.rotation,
        );

        let bounds @ Bounds3D { min, max } =
            Bounds3D::from_verts_transformed(&self.mesh.vertices, &self.transform.matrix());
        let half = volume.map(|x| x.raw()) / 2.0;
        self.bounds = bounds;

        let oob = (min.x < -half.x || min.y < -half.y || min.z < 0.0)
            || (max.x > half.x || max.y > half.y || max.z > volume.z.raw());
        self.warnings.set(MeshWarnings::OutOfBounds, oob);
    }

    pub fn set_bounds_center(&mut self, center: Vector3<f32>) {
        let mut transform = self.transform_mut();
        transform.position = center - transform.position;
    }
}

impl Clone for Model {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            id: ModelId::new(),
            collection: self.collection,

            mesh: self.mesh.clone(),
            bounds: self.bounds.clone(),
            bvh: self.bvh.clone(),
            half_edge: self.half_edge.clone(),
            supports: Supports::default(),
            base_volume: self.base_volume,

            transform: self.transform.clone(),
            color: self.color,
            hidden: self.hidden,
            ui: self.ui.clone(),

            exposure: self.exposure,

            warnings: self.warnings,
            oob_dirty: self.oob_dirty,
            buffers: None,
            file: None,
        }
    }
}

impl Default for ModelUi {
    fn default() -> Self {
        Self {
            rename: RenameState::None,
            locked_scale: true,
        }
    }
}

impl PartialEq for Model {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

id_type!(ModelId, u32);
