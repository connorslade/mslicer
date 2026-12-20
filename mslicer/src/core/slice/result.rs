use std::{
    iter,
    sync::Arc,
    time::{Duration, Instant},
};

use common::{
    misc::human_duration,
    slice::{Layer, SliceConfig, print_time},
    units::{CubicMilimeters, Micrometers, Milimeters, Miliseconds, Milliliters, Seconds},
};
use itertools::{Itertools, MinMaxResult};
use nalgebra::Vector2;
use tracing::info;

use crate::{
    core::slice::{SliceOperation, annotations::Annotations},
    render::camera::Camera,
};

pub struct SliceResult {
    // result
    pub config: SliceConfig,
    pub layers: Vec<Layer>,

    // calculated
    pub variable_layer_thickness: Option<[Milimeters; 2]>, // min, max thickness
    pub voxels: u64,
    pub volume: Milliliters,
    pub print_time: Seconds,

    // slicing
    pub elapsed: Duration,
    pub triangles: Option<u64>,
    pub loaded: bool,
    pub fresh: bool,

    // interface
    pub annotations: Arc<Annotations>,
    pub detected_islands: bool,
    pub layer_preview: LayerPreviewState,
    pub preview_image: Option<PreviewImageState>,
}

pub struct LayerPreviewState {
    pub layer: usize,
    pub last_layer: usize,
    pub offset: Vector2<f32>,
    pub scale: f32,
}

#[derive(Default)]
pub struct PreviewImageState {
    pub camera: Camera,
    pub mode: PreviewMode, // todo: make bool
    pub last_preview_interact: Option<Instant>,
}

#[derive(Default, Copy, Clone, PartialEq, Eq)]
pub enum PreviewMode {
    Interactive,
    #[default]
    Static,
}

#[derive(Default)]
pub struct SliceResultBuilder {
    triangles: Option<u64>,
    loaded: bool,
}

impl SliceResultBuilder {
    pub fn new() -> Self {
        Default::default()
    }

    pub fn loaded(self) -> Self {
        Self {
            loaded: true,
            ..self
        }
    }

    pub fn triangles(self, count: u64) -> Self {
        Self {
            triangles: Some(count),
            ..self
        }
    }

    pub fn finish(self, config: SliceConfig, layers: Vec<Layer>, operation: &SliceOperation) {
        let heights = iter::once(Milimeters::new(0.0))
            .chain(layers.iter().map(|x| x.height))
            .tuple_windows()
            .map(|(a, b)| b - a);
        let volume = (layers.iter().zip(heights))
            .map(|(l, h)| l.area as f32 * config.pixel_area() * h)
            .fold(CubicMilimeters::new(0.0), |a, b| a + b)
            .convert();

        let voxels = (layers.iter())
            .flat_map(|x| x.data.iter().filter(|x| x.value != 0).map(|x| x.length))
            .sum::<u64>();

        let elapsed = operation.start_time.elapsed();
        info!("Raster slice operation completed in {:?}", elapsed);

        let layer_thickness = (layers.iter())
            .map(|x| x.height)
            .tuple_windows()
            .map(|(a, b)| b - a)
            .minmax();

        let epsilon = Micrometers::new(1.0).convert();
        let variable_layer_thickness = match layer_thickness {
            MinMaxResult::MinMax(min, max) if max - min > epsilon => Some([min, max]),
            _ => None,
        };

        // copy over the default camera
        let preview_image = operation.preview.as_ref().map(|preview| PreviewImageState {
            camera: preview.camera.clone(),
            ..Default::default()
        });

        operation.result().replace(SliceResult {
            // calculated
            variable_layer_thickness,
            voxels,
            volume,
            print_time: print_time(layers.iter()),

            // result
            config,
            layers,

            // slicing
            elapsed,
            triangles: self.triangles,
            loaded: self.loaded,
            fresh: true,

            // interface
            annotations: Arc::new(Annotations::default()),
            detected_islands: false,
            layer_preview: Default::default(),
            preview_image,
        });
    }
}

impl SliceResult {
    pub fn completion(&self) -> String {
        let time = self.elapsed.as_millis() as f32;
        human_duration(Miliseconds::new(time))
    }
}

impl PreviewMode {
    pub fn toggle(&self) -> Self {
        match self {
            PreviewMode::Interactive => PreviewMode::Static,
            PreviewMode::Static => PreviewMode::Interactive,
        }
    }
}

impl Default for LayerPreviewState {
    fn default() -> Self {
        Self {
            layer: 1,
            last_layer: 0,
            offset: Vector2::zeros(),
            scale: 1.0,
        }
    }
}
