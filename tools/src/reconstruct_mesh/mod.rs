//! Marching cubes implementation is modified from my wave-sim-3d project.
//! https://github.com/connorslade/wave-sim-3d

use std::time::Instant;

use tracing::info;

use common::{
    progress::Progress,
    slice::{Layer, SliceConfig},
};
use geometry::mesh::Mesh;

mod marching_cubes;
mod voxel;

pub fn marching_cubes(
    progress: &Progress,
    config: &SliceConfig,
    result: &[Layer],
    subsample: u8,
) -> Mesh {
    let start = Instant::now();
    let result = marching_cubes::reconstruct_mesh(progress, 0.5, config, result, subsample);
    info!(
        "Reconstructed mesh (marching_cubes) in {:?}",
        start.elapsed()
    );

    result
}

pub fn greedy_rle(
    progress: &Progress,
    config: &SliceConfig,
    result: &[Layer],
    subsample: u8,
) -> Mesh {
    let start = Instant::now();
    let result = voxel::reconstruct_mesh(progress, config, result, subsample);
    info!("Reconstructed mesh (greedy_rle) in {:?}", start.elapsed());

    result
}
