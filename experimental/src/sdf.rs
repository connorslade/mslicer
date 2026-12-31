use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use clone_macro::clone;
use nalgebra::Vector3;
use rayon::iter::{IntoParallelIterator, ParallelIterator};
use tracing::info;

use common::{
    container::Run,
    progress::Progress,
    slice::{Layer, SliceConfig},
    units::Milimeter,
};

#[derive(Default, Clone)]
pub struct SdfSlicer {}

impl SdfSlicer {
    pub fn slice_config(&self, _config: &mut SliceConfig) {}

    pub fn generate(&self, config: &SliceConfig, progress: &Progress) -> Vec<Layer> {
        let px = config.pixel_size().map(|x| x.get::<Milimeter>());
        let slice_height = config.slice_height.get::<Milimeter>();
        let size = config.platform_size.map(|x| x.get::<Milimeter>());
        let offset = Vector3::new(size.x / 2.0, size.y / 2.0, 0.0);

        // find [0, ?] Z bounds
        // let layers = (20_f32 / 0.05 / (8.9 / 20.0)).ceil() as u32;
        let layers = (config.platform_size.z / config.slice_height) as u32;
        let rows = config.platform_resolution.y;

        let evaluations = Arc::new(AtomicU64::new(0));
        progress.set_total(layers as u64);
        let layers = (0..layers)
            .into_par_iter()
            .map(clone!([evaluations], move |i| {
                let pz = i as f32 * slice_height;
                let mut runs = Vec::new();
                let mut working = (0, 0);
                let mut run = |length: u64, value: u8| {
                    if working.1 == value {
                        working.0 += length;
                    } else {
                        runs.push(Run::new(working.0, working.1));
                        working = (length, value);
                    }
                };

                for y in 0..rows {
                    let py = y as f32 * px.y;
                    let mut x = 0;
                    while x < config.platform_resolution.x {
                        let pos = Vector3::new(x as f32 * px.x, py, pz) - offset;
                        let dist = sdf(pos);
                        evaluations.fetch_add(1, Ordering::Relaxed);
                        let dist_px = dist / px.x;

                        if dist_px.abs() < 1.0 {
                            run(1, ((1.0 - dist_px) * 127.5) as u8);
                            x += 1;
                        } else {
                            let length =
                                (dist_px.abs() as u32).min(config.platform_resolution.x - x);
                            run(length as u64, [0, 255][(dist < 0.0) as usize]);
                            x += length;
                        }
                    }
                }

                if working.0 != 0 {
                    runs.push(Run::new(working.0, working.1));
                }

                Layer::new(
                    runs,
                    config.default_height(i),
                    config.exposure_config(i).into_owned(),
                )
            }))
            .inspect(|_| progress.add_complete(1))
            .collect::<Vec<_>>();

        let evaluations = evaluations.load(Ordering::Relaxed);
        let voxels = config.platform_resolution.x as u64
            * config.platform_resolution.y as u64
            * layers.len() as u64;
        info!(
            "{evaluations} evaluations ({:.1}%)",
            evaluations as f32 / voxels as f32 * 100.0
        );
        layers
    }
}

// From: https://jbaker.graphics/writings/DEC.html
fn sdf(p: Vector3<f32>) -> f32 {
    let p = p * (8.9 / 20.0);

    let gyroid = p.map(|x| x.sin()).dot(&p.map(|x| x.cos()).yzx()) * 0.6;
    let d = 8.9;
    let bounds = (p - Vector3::new(0.0, 0.0, d - 0.05)).abs().max() - d;

    gyroid.max(bounds)
}
