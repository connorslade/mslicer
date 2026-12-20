//! ChituBox `.ctb` format, unencrypted v4 and encrypted v5.
//!
//! ## References
//!
//! This implementation would not be possible without the work done by the UV Tools contributors. Thank you!!!
//!
//! - [UV Tools](https://github.com/sn4k3/UVtools)

pub mod shared;
pub mod v4;
pub mod v5;

mod file;
mod format;
pub use self::{
    file::{ExportOptions, File},
    format::{Format, LazyFormat},
};
