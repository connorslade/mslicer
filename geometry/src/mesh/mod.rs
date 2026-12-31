use std::{collections::HashMap, mem, sync::Arc};

use nalgebra::Vector3;
use serde::{Deserialize, Serialize};

pub use self::{
    builder::{MeshBuilder, orthogonal_basis},
    half_edge::{HalfEdge, HalfEdgeMesh},
};
use common::progress::Progress;

mod builder;
mod half_edge;
mod legacy;

pub use legacy::LegacyMesh;

#[derive(Debug, Serialize, Deserialize)]
pub struct Mesh {
    pub vertices: Box<[Vector3<f32>]>,
    pub faces: Box<[[u32; 3]]>,
}

// todo: mesh ids may not be unique through time (not sure if that could be a problem)
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct MeshId(usize);

impl Mesh {
    pub fn id(self: &Arc<Self>) -> MeshId {
        MeshId::for_mesh(self)
    }

    pub fn face(&self, face: usize) -> [Vector3<f32>; 3] {
        self.faces[face].map(|i| self.vertices[i as usize])
    }

    pub fn normal(&self, face: usize) -> Vector3<f32> {
        let [a, b, c] = self.face(face);
        (c - b).cross(&(a - b)).normalize()
    }

    pub fn memory_size(&self) -> usize {
        self.faces.len() * mem::size_of::<[u32; 3]>()
            + self.vertices.len() * mem::size_of::<Vector3<f32>>()
    }

    pub fn is_defective(&self, progress: Progress) -> bool {
        let mut edges = HashMap::<_, u32>::new();

        progress.set_total(self.faces.len() as u64);
        for [a, b, c] in self.faces.iter() {
            progress.add_complete(1);
            for (a, b) in [(a, b), (b, c), (c, a)] {
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }

        progress.set_finished();
        for count in edges.values() {
            // Allows edges to be connected to an even number of triangle faces.
            // In these cases the mesh is not manifold but will still slice.
            if *count % 2 != 0 {
                return true;
            }
        }

        false
    }
}

impl MeshId {
    pub fn for_mesh(mesh: &Arc<Mesh>) -> Self {
        Self(Arc::as_ptr(mesh) as usize)
    }
}

impl From<mesh_format::Mesh> for Mesh {
    fn from(value: mesh_format::Mesh) -> Self {
        Self {
            vertices: value.verts,
            faces: value.faces,
        }
    }
}
