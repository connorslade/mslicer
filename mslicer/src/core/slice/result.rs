use std::{sync::Arc, time::Duration};

use common::{
    misc::human_duration,
    slice::{Layer, SliceConfig, VectorLayer},
    units::{Milimeters, Miliseconds, Milliliters, Seconds},
};

use crate::core::slice::annotations::Annotations;

pub struct SliceResult {
    pub config: SliceConfig,
    pub elapsed: Duration,
    pub fresh: bool,
    pub sliced: bool,
    pub triangles: Option<u64>,

    pub variable_layer_thickness: Option<[Milimeters; 2]>, // min, max thickness
    pub inner: RasterSliceResult,
}

pub struct RasterSliceResult {
    pub layers: Vec<Layer>,
    pub annotations: Arc<Annotations>,
    pub detected_islands: bool,

    pub voxels: u64,
    pub volume: Milliliters,
    pub print_time: Seconds,
}

pub struct VectorSliceResult {
    pub layers: Arc<Vec<VectorLayer>>,
}

impl SliceResult {
    pub fn completion(&self) -> String {
        let time = self.elapsed.as_millis() as f32;
        human_duration(Miliseconds::new(time))
    }
}
