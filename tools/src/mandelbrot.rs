use std::iter;

use common::{
    container::{Image, Run, rle::downsample::chunks},
    progress::Progress,
    slice::{Layer, SliceConfig},
    units::{Milimeter, Milimeters},
};
use nalgebra::{Complex, ComplexField, Vector3};
use rayon::iter::{IntoParallelIterator, ParallelIterator};

#[derive(Clone)]
pub struct Mandelbrot {
    pub size: Vector3<Milimeters>,

    pub iterations: u32,
    pub center: Complex<f32>,
    pub scale: f32,
    pub power: f32,
}

impl Mandelbrot {
    pub fn slice_config(&self, _config: &mut SliceConfig) {}

    pub fn generate(&self, config: &SliceConfig, progress: &Progress) -> Vec<Layer> {
        let px = config
            .mm_to_px(self.size.xy().map(|x| x.get::<Milimeter>()))
            .map(|f| f.round() as u32);

        let platform = config.platform_resolution;
        let free = (platform - px).cast::<u64>();
        let pad_top = free.y / 2;
        let pad_bottom = free.y - pad_top;
        let pad_left = free.x / 2;
        let pad_right = free.x - pad_left;

        let mut raster = vec![1.0; px.x as usize * px.y as usize];

        for x in 0..px.x {
            for y in 0..px.y {
                let pos = Complex::new(x as f32 / px.x as f32, y as f32 / px.y as f32);
                let c = (pos * 2.0 - Complex::new(1.0, 1.0)) * self.scale + self.center;

                let mut z = Complex::<f32>::ZERO;
                for i in 0..self.iterations {
                    z = z.powf(self.power) + c;
                    if z.abs() > 4.0 {
                        raster[y as usize * px.x as usize + x as usize] =
                            (i as f32 / self.iterations as f32).sqrt();
                        break;
                    }
                }
            }
        }

        let layers = (self.size.z / config.slice_height).ceil() as u32;
        progress.set_total(layers as u64);
        (0..layers)
            .into_par_iter()
            .map(|i| {
                let threshold = i as f32 / layers as f32;
                let data = (raster.iter())
                    .map(|v| (*v > threshold) as u8 * 255)
                    .collect();
                let runs = Image::from_raw(px.cast(), data).runs().collect::<Vec<_>>();

                // modified from the image tool (what a mess!!!!)
                let remap = config.exposure_remap.table();
                let runs = iter::once(Run::new(platform.x as u64 * pad_top, 0))
                    .chain(chunks(&runs, px.x as u64).into_iter().flat_map(|row| {
                        let image =
                            (row.into_iter()).map(|x| Run::new(x.length, remap[x.value as usize]));
                        iter::once(Run::new(pad_left, 0))
                            .chain(image)
                            .chain(iter::once(Run::new(pad_right, 0)))
                    }))
                    .chain(iter::once(Run::new(platform.x as u64 * pad_bottom, 0)))
                    .filter(|x| x.length > 0)
                    .collect();

                Layer::new(
                    runs,
                    config.default_height(i),
                    config.exposure_config(i).into_owned(),
                )
            })
            .inspect(|_| progress.add_complete(1))
            .collect()
    }
}

impl Default for Mandelbrot {
    fn default() -> Self {
        Self {
            size: Vector3::new(10.0, 10.0, 10.0).map(Milimeters::new),

            iterations: 1000,
            center: Complex::ZERO,
            scale: 1.0,
            power: 2.0,
        }
    }
}
