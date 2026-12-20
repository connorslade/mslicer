//! Simplified configuration for slicing a model.

mod config;
mod layer;

pub use self::{
    config::{ExposureConfig, ExposureRemap, Height, SliceConfig, Supersample},
    layer::{Layer, print_time},
};
