#![doc = include_str!("../Readme.md")]

mod common;
pub mod ctb;
pub mod goo;
pub mod nanodlp;

mod file;
mod format;

pub mod external {
    pub use nalgebra;
}

pub use common::{container::Run, progress::Progress, serde, slice::Layer, units};

/// Tools for working with run length encoded (RLE) data.
pub mod rle {
    pub use crate::common::container::rle::{
        bits, decode_into, decode_vec, difference, downsample, intersperse_runs, png,
    };
}

/// Container types.
pub mod container {
    pub use crate::common::container::{
        ArrayCluster, BitVec, Clusters, Image, ImageRuns, OwnedBitVec, RingBuffer,
    };
}

/// Simplified configuration for slicing a model.
pub mod slice {
    pub use crate::common::slice::{
        ExposureConfig, ExposureRemap, Height, SliceConfig, Supersample, print_time,
    };
}

pub mod export {
    pub use crate::format::{CtbExportOptions, FileExport, GooExportOptions, NanoDlpExportOptions};
}

pub use self::{
    file::SlicedFile,
    format::{Format, LazyFormat},
};
