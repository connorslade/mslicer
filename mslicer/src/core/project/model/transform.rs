use std::{
    mem,
    ops::{Deref, DerefMut},
};

use nalgebra::{Matrix4, Vector3};
use slicer::geometry::{bounds::Bounds3D, mesh::LegacyMesh};
use tools::auto_layout;

#[derive(Clone)]
pub struct Transform {
    pub position: Vector3<f32>,
    pub scale: Vector3<f32>,
    pub rotation: Vector3<f32>,

    pub unit: ModelUnit,
    pub origin: ModelOrigin,
}

#[derive(Clone)]
pub struct ModelTransform {
    bounds: Bounds3D,
    transform: Transform,
    dirty: bool, // bounds need to be recalculated

    // won't necessarily match the expected transformation when contained within
    // a ModelTransformGuard for mutation
    matrix: Matrix4<f32>,
    inv_matrix: Matrix4<f32>,
    inv_t_matrix: Matrix4<f32>,
}

pub struct ModelTransformGuard<'a> {
    pub(super) inner: &'a mut ModelTransform,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ModelUnit {
    Millimeters,
    Centimeters,
    Meters,
    Inches,
    Custom(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelOrigin {
    Inherent,
    Center2D,
    Center3D,
}

impl Transform {
    pub fn identity() -> Self {
        Self {
            position: Vector3::zeros(),
            scale: Vector3::repeat(1.0),
            rotation: Vector3::zeros(),

            unit: ModelUnit::Millimeters,
            origin: ModelOrigin::Center2D,
        }
    }

    pub fn from_mesh(mesh: &LegacyMesh) -> Self {
        Self {
            position: mesh.position(),
            scale: mesh.scale(),
            rotation: mesh.rotation(),

            unit: ModelUnit::Millimeters,
            origin: ModelOrigin::Center2D,
        }
    }

    /// Not cached!
    pub fn matrix(&self, bounds: &Bounds3D) -> Matrix4<f32> {
        Matrix4::new_translation(&(self.position + self.origin.offset(bounds)))
            * Matrix4::new_nonuniform_scaling(&(self.scale * self.unit.conversion()))
            * Matrix4::from_euler_angles(self.rotation.x, self.rotation.y, self.rotation.z)
    }
}

impl ModelTransform {
    pub fn new(transform: Transform, bounds: Bounds3D) -> Self {
        let matrix = transform.matrix(&bounds);
        let inv_matrix = matrix.try_inverse().unwrap_or_default();
        let inv_t_matrix = inv_matrix.transpose();

        Self {
            transform,
            bounds,
            dirty: true,

            matrix,
            inv_matrix,
            inv_t_matrix,
        }
    }

    pub fn matrix(&self) -> &Matrix4<f32> {
        &self.matrix
    }

    pub fn transform(&self, point: &Vector3<f32>) -> Vector3<f32> {
        (self.matrix * point.push(1.0)).xyz()
    }

    pub fn transform_normal(&self, normal: &Vector3<f32>) -> Vector3<f32> {
        (self.inv_t_matrix * normal.to_homogeneous()).xyz()
    }

    pub fn inv_transform(&self, point: &Vector3<f32>) -> Vector3<f32> {
        (self.inv_matrix * point.push(1.0)).xyz()
    }

    pub fn inv_transform_normal(&self, normal: &Vector3<f32>) -> Vector3<f32> {
        (self.inv_matrix * normal.to_homogeneous()).xyz()
    }

    pub fn replace_bounds(&mut self, bounds: Bounds3D) {
        self.bounds = bounds;
        self.update();
    }

    pub(super) fn take_dirty(&mut self) -> bool {
        mem::take(&mut self.dirty)
    }

    fn update(&mut self) {
        self.dirty = true; // todo: only on change?
        self.matrix = self.transform.matrix(&self.bounds);
        self.inv_matrix = self.matrix.try_inverse().unwrap();
        self.inv_t_matrix = self.inv_matrix.transpose();
    }
}

impl ModelUnit {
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
}

impl ModelOrigin {
    pub const ALL: [Self; 3] = [Self::Inherent, Self::Center2D, Self::Center3D];

    pub fn name(&self) -> &str {
        match self {
            ModelOrigin::Inherent => "Inherent",
            ModelOrigin::Center2D => "Center 2D",
            ModelOrigin::Center3D => "Center 3D",
        }
    }

    pub fn offset(&self, bounds: &Bounds3D) -> Vector3<f32> {
        match self {
            ModelOrigin::Inherent => Vector3::zeros(),
            ModelOrigin::Center2D => -bounds.center().xy().push(bounds.min.z),
            ModelOrigin::Center3D => -bounds.center(),
        }
    }
}

impl From<&Transform> for auto_layout::StaticTransformation {
    fn from(value: &Transform) -> Self {
        Self::new(value.scale.xy(), value.rotation.xy())
    }
}

impl DerefMut for ModelTransformGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner.transform
    }
}

impl Deref for ModelTransformGuard<'_> {
    type Target = Transform;

    fn deref(&self) -> &Self::Target {
        &self.inner.transform
    }
}

impl Deref for ModelTransform {
    type Target = Transform;

    fn deref(&self) -> &Self::Target {
        &self.transform
    }
}

impl Drop for ModelTransformGuard<'_> {
    fn drop(&mut self) {
        self.inner.update();
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self::identity()
    }
}
