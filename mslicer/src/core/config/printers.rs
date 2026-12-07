use std::borrow::Cow;

use asset_types::PrinterPreset;
use common::{slice::SliceConfig, units::Milimeters};
use nalgebra::{Vector2, Vector3};
use serde::{Deserialize, Serialize};

use crate::{core::config::Config, core::selected::SelectedPrinter};

#[derive(Clone, Serialize, Deserialize)]
pub struct Printer {
    pub name: Cow<'static, str>,
    pub resolution: Vector2<u32>,
    pub volume: Vector3<Milimeters>,
    pub validated: bool,
}

impl Printer {
    pub const fn new(name: &'static str, [rx, ry]: [u32; 2], [sx, sy, sz]: [f32; 3]) -> Self {
        Self {
            name: Cow::Borrowed(name),
            resolution: Vector2::new(rx, ry),
            volume: Vector3::new(
                Milimeters::new(sx),
                Milimeters::new(sy),
                Milimeters::new(sz),
            ),
            validated: false,
        }
    }
}

impl Default for Printer {
    fn default() -> Self {
        Self {
            name: Cow::Owned("New Printer".into()),
            resolution: Vector2::new(10_000, 5_000),
            volume: Vector3::repeat(100.0).map(Milimeters::new),
            validated: false,
        }
    }
}

pub fn selected_printer(config: &Config, slice_config: &SliceConfig) -> SelectedPrinter {
    for (i, printer) in config.printers.iter().enumerate() {
        if printer.resolution == slice_config.platform_resolution
            && printer.volume == slice_config.platform_size
        {
            return SelectedPrinter::Custom(i);
        }
    }

    for (i, brand) in DEFAULT_PRINTERS.iter().enumerate() {
        for (j, printer) in brand.1.iter().enumerate() {
            let printer = Printer::from(printer);
            if printer.resolution == slice_config.platform_resolution
                && printer.volume == slice_config.platform_size
            {
                return SelectedPrinter::Preset(i, j);
            }
        }
    }

    SelectedPrinter::Project
}

impl From<&PrinterPreset> for Printer {
    fn from(value: &PrinterPreset) -> Self {
        Self {
            name: Cow::Borrowed(value.name),
            resolution: value.resolution,
            volume: value.volume.map(Milimeters::new),
            validated: value.validated,
        }
    }
}

/// Many of these constants were taken from ChituBox v2.3.0 with
/// `scripts/scrape-chitu-profiles.ysh`. Validated printers are known to work
/// with mslicer.
#[asset_formats::source("../assets/printers.toml")]
pub const DEFAULT_PRINTERS: PrinterPresets;
