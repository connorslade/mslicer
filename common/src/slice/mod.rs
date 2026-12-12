//! Simplified configuration for slicing a model.

use std::sync::Arc;

use nalgebra::{Vector2, Vector3};

mod config;
pub mod format;
pub use config::{ExposureConfig, ExposureRemap, Height, SliceConfig, Supersample};
pub use format::SliceMode;

use crate::{
    container::Run,
    units::{Milimeters, Seconds},
};

/// Format agnostic sliced file info.
pub struct SliceInfo {
    pub layers: u32,
    pub resolution: Vector2<u32>,
    pub size: Vector3<Milimeters>,
    pub bottom_layers: u32,
}

#[derive(Clone)]
pub struct Layer {
    pub data: Arc<Vec<Run>>,
    pub area: u64,
    pub height: Milimeters,
    pub defects: u64, // Number of scan lines affected by mesh errors

    /// If this exposure is not derived directly from the slice config.
    pub unique_exposure: bool,
    pub exposure: ExposureConfig,
}

impl Layer {
    pub fn new(data: Vec<Run>, height: Milimeters, exposure: ExposureConfig) -> Self {
        Self::new_arc(Arc::new(data), height, exposure)
    }

    pub fn new_arc(data: Arc<Vec<Run>>, height: Milimeters, exposure: ExposureConfig) -> Self {
        let area = data
            .iter()
            .filter(|x| x.value > 0)
            .fold(0, |acc, run| acc + run.length);

        Self {
            data,
            area,
            height,
            defects: 0,

            unique_exposure: false,
            exposure,
        }
    }

    pub fn with_defects(self, defects: u64) -> Self {
        Self { defects, ..self }
    }
}

pub fn print_time<'a, I: Iterator<Item = &'a Layer>>(layers: I) -> Seconds {
    layers
        .map(|x| x.exposure.print_time())
        .fold(Seconds::new(0.0), |a, b| a + b)
}

pub type Polygon = Vec<Vector2<f32>>;
pub type VectorLayer = Vec<Polygon>;
