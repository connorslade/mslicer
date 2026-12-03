use std::{f32::consts::TAU, path::PathBuf, sync::Arc};

use bitflags::bitflags;
use common::{
    color::{LinearRgb, START_COLOR},
    id_type,
    serde::{Deserializer, Serializer},
    units::{CubicMilimeters, Milimeters},
};
use nalgebra::Vector3;
use wgpu::Device;

use slicer::geometry::{
    bounds::Bounds3D,
    mesh::{HalfEdgeMesh, Mesh},
    partitioning::Bvh,
};

use crate::{
    core::project::{CollectionId, RenameState, supports::Supports},
    render::util::MeshBuffers,
};

pub struct Model {
    pub name: String,
    pub id: ModelId,
    pub collection: Option<CollectionId>,

    pub mesh: Mesh,
    pub bounds: Bounds3D,
    pub bvh: Option<Arc<Bvh>>,
    pub half_edge: Option<Arc<HalfEdgeMesh>>,
    pub supports: Supports,
    geometry_revision: u64,
    base_volume: Option<CubicMilimeters>,

    pub unit: MeshUnit,
    pub color: LinearRgb<f32>,
    pub exposure: u8,
    pub hidden: bool,
    pub ui: ModelUi,

    // Not serialized
    pub warnings: MeshWarnings,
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

#[derive(Clone, Copy, PartialEq)]
pub enum MeshUnit {
    Millimeters,
    Centimeters,
    Meters,
    Inches,
    Custom(f32),
}

impl Model {
    pub fn duplicate_with_supports(&self) -> Self {
        let mut copy = self.clone();
        copy.supports = self.supports.duplicate_with_new_ids();
        copy
    }

    pub fn from_mesh(mesh: Mesh) -> Self {
        let mut supports = Supports::default();
        supports.set_transform(&mesh);
        Self {
            name: String::new(),
            id: ModelId::new(),
            collection: None,

            base_volume: None,
            bvh: None,
            half_edge: None,
            supports,
            geometry_revision: 0,
            bounds: Bounds3D::from_mesh(&mesh),
            mesh,

            unit: MeshUnit::Millimeters,
            color: LinearRgb::splat(1.0),
            hidden: false,
            exposure: 255,
            ui: ModelUi::default(),

            warnings: MeshWarnings::empty(),
            buffers: None,
            file: None,
        }
    }

    pub fn volume(&self) -> Option<CubicMilimeters> {
        let scale = self.mesh.scale();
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

    pub fn with_unit(mut self, unit: MeshUnit) -> Self {
        self.unit = unit;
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

    pub fn get_buffers(&mut self, device: &Device) -> &MeshBuffers {
        (self.buffers.is_none())
            .then(|| self.buffers = Some(MeshBuffers::get_for(device, &self.mesh)));
        self.buffers.as_ref().unwrap()
    }

    pub fn replace_mesh(
        &mut self,
        mesh: Mesh,
        file: Option<PathBuf>,
        platform: &Vector3<Milimeters>,
    ) {
        let (position, scale, rotation) = (
            self.mesh.position(),
            self.mesh.scale(),
            self.mesh.rotation(),
        );
        self.mesh = mesh;
        self.mesh.set_position_unchecked(position);
        self.mesh.set_scale_unchecked(scale);
        self.mesh.set_rotation_unchecked(rotation);
        self.mesh.update_transformation_matrix();

        self.file = file;
        self.warnings = MeshWarnings::empty();
        self.bvh = None;
        self.half_edge = None;
        self.buffers = None;
        self.supports.clear();
        self.update_oob(platform);
    }

    pub fn geometry_revision(&self) -> u64 {
        self.geometry_revision
    }

    pub fn set_base_volume(&mut self, volume: CubicMilimeters) {
        self.base_volume.get_or_insert(volume);
    }

    pub fn mesh_memory_size(&self) -> usize {
        self.mesh.memory_size()
            + (self.bvh.as_ref().map(|x| x.memory_size())).unwrap_or_default()
            + (self.half_edge.as_ref().map(|x| x.memory_size())).unwrap_or_default()
    }
}

impl Model {
    pub fn align_to_bed(&mut self, platform: &Vector3<Milimeters>) {
        let Bounds3D { min, .. } = self.bounds;

        let pos = self.mesh.position() - Vector3::z() * min.z;
        self.set_position(platform, pos);
    }

    pub fn update_oob(&mut self, platform: &Vector3<Milimeters>) {
        self.geometry_revision = self.geometry_revision.wrapping_add(1);
        self.supports.set_transform(&self.mesh);

        let bounds @ Bounds3D { min, max } = Bounds3D::from_mesh(&self.mesh);
        let half = platform.map(|x| x.raw()) / 2.0;
        self.bounds = bounds;

        let oob = (min.x < -half.x || min.y < -half.y || min.z < 0.0)
            || (max.x > half.x || max.y > half.y || max.z > platform.z.raw());
        self.warnings.set(MeshWarnings::OutOfBounds, oob);
    }

    pub fn set_bounds_center(&mut self, platform: &Vector3<Milimeters>, center: Vector3<f32>) {
        let current = self.bounds.center();
        self.set_position(platform, self.mesh.position() + center - current);
    }

    pub fn set_position(&mut self, platform: &Vector3<Milimeters>, pos: Vector3<f32>) {
        self.mesh.set_position(pos);
        self.update_oob(platform);
    }

    pub fn set_scale(&mut self, platform: &Vector3<Milimeters>, scale: Vector3<f32>) {
        self.mesh.set_scale(scale);
        self.update_oob(platform);
    }

    pub fn set_rotation(&mut self, platform: &Vector3<Milimeters>, rotation: Vector3<f32>) {
        self.mesh.set_rotation(rotation);
        self.update_oob(platform);
    }
}

impl MeshUnit {
    pub const ALL: [Self; 5] = [
        Self::Millimeters,
        Self::Centimeters,
        Self::Meters,
        Self::Inches,
        Self::Custom(1.0),
    ];

    pub fn name(&self) -> &str {
        match self {
            Self::Millimeters => "Millimeters",
            Self::Centimeters => "Centimeters",
            Self::Meters => "Meters",
            Self::Inches => "Inches",
            Self::Custom(_) => "Custom",
        }
    }

    /// Conversion factor from self to millimeters
    pub fn conversion(&self) -> f32 {
        match self {
            Self::Millimeters => 1.0,
            Self::Centimeters => 10.0,
            Self::Meters => 1000.0,
            Self::Inches => 2.54,
            Self::Custom(x) => *x,
        }
    }

    pub fn ordinal(&self) -> u8 {
        match self {
            Self::Custom(_) => 0,
            Self::Millimeters => 1,
            Self::Centimeters => 2,
            Self::Meters => 3,
            Self::Inches => 4,
        }
    }

    pub fn from_ordinal(ordinal: u8) -> Option<Self> {
        Some(match ordinal {
            1 => Self::Millimeters,
            2 => Self::Centimeters,
            3 => Self::Meters,
            4 => Self::Inches,
            _ => return None,
        })
    }

    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        ser.write_u8(self.ordinal());
        if let MeshUnit::Custom(factor) = self {
            ser.write_f32_be(*factor);
        }
    }

    pub fn deserialize<T: Deserializer>(des: &mut T) -> Self {
        let ordinal = des.read_u8();
        if ordinal == 0 {
            Self::Custom(des.read_f32_be())
        } else {
            Self::from_ordinal(ordinal).unwrap_or(Self::Millimeters)
        }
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
            geometry_revision: self.geometry_revision,
            base_volume: self.base_volume,

            unit: self.unit,
            color: self.color,
            hidden: self.hidden,
            ui: self.ui.clone(),

            exposure: self.exposure,

            warnings: self.warnings,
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

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use common::units::Milimeters;
    use nalgebra::Vector3;
    use slicer::geometry::{bounds::Bounds3D, mesh::Mesh};

    use super::{MeshWarnings, Model};

    #[test]
    fn align_to_bed_refreshes_bounds_and_out_of_bounds_warning() {
        let platform = Vector3::repeat(Milimeters::new(20.0));
        let mesh = Mesh::new(
            vec![
                Vector3::new(-2.0, 0.0, 4.0),
                Vector3::new(2.0, 0.0, 4.0),
                Vector3::new(0.0, 1.0, 6.0),
            ],
            vec![[0, 1, 2]],
        );
        let mut model = Model::from_mesh(mesh);
        model.set_rotation(&platform, Vector3::new(0.0, FRAC_PI_2, 0.0));
        assert!(model.bounds.min.z < 0.0);
        assert!(model.warnings.contains(MeshWarnings::OutOfBounds));

        model.align_to_bed(&platform);
        let actual = Bounds3D::from_mesh(&model.mesh);
        assert!(model.bounds.min.z.abs() < 1e-5);
        assert!((model.bounds.min - actual.min).norm() < 1e-5);
        assert!((model.bounds.max - actual.max).norm() < 1e-5);
        assert!(!model.warnings.contains(MeshWarnings::OutOfBounds));
    }
}
