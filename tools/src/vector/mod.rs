use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use clone_macro::clone;
use common::{progress::Progress, slice::SliceConfig, units::Milimeter};
use parking_lot::Mutex;
use slicer::slicer::{Slicer, SlicerModel, vector::VectorLayer};

use crate::vector::export::grid;

mod export;

#[derive(Default)]
pub struct VectorSlicer {
    pub format: ExportFormat,

    state: Arc<Mutex<State>>,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    #[default]
    Grid,
    // Layer Zip
    // Layer Folder
}

#[derive(Default, Clone)]
pub enum State {
    #[default]
    Idle,
    Slicing(Progress),
    Finished(Arc<SliceResult>),
}

pub struct SliceResult {
    pub duration: Duration,
    pub config: SliceConfig,
    pub layers: Vec<VectorLayer>,
}

impl VectorSlicer {
    /// Models are expected to be centered around the origin ‹0,0›, not the
    /// platform midpoint.
    pub fn slice(&mut self, config: SliceConfig, models: Vec<SlicerModel>) {
        let mut operation = self.state.lock();
        if matches!(&*operation, State::Slicing(..)) {
            return;
        }

        let slicer = Slicer::new(config, models);
        *operation = State::Slicing(slicer.progress().clone());
        drop(operation);

        thread::spawn(clone!([{ self.state } as operation], move || {
            let start = Instant::now();
            let layers = slicer.slice_vector();
            let result = SliceResult {
                duration: start.elapsed(),
                config: slicer.slice_config,
                layers,
            };

            *operation.lock() = State::Finished(Arc::new(result));
        }));
    }

    pub fn state(&self) -> State {
        self.state.lock().clone()
    }
}

impl SliceResult {
    pub fn export(&self, format: ExportFormat) -> String {
        let platform = self.config.platform_size.xy().map(|x| x.get::<Milimeter>());
        match format {
            ExportFormat::Grid => grid(platform, &self.layers),
        }
    }
}

impl ExportFormat {
    pub const ALL: [Self; 1] = [Self::Grid];

    pub fn name(&self) -> &str {
        match self {
            ExportFormat::Grid => "Grid",
        }
    }
}
