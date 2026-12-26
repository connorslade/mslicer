use std::borrow::Cow;

use asset_data::{DEFAULT_PRINTERS, PrinterPreset as PrinterPresetData};
use common::{
    slice::SliceConfig,
    units::{Milimeter, Milimeters},
};
use nalgebra::{Vector2, Vector3};
use raster_format::ctb;
use serde::{Deserialize, Serialize};

use crate::core::project::export::ExportConfig;

// TODO: cleanup; res/vol should be immutable if using a preset, but should
// still be cached as they will be requested often
#[derive(Clone)]
pub struct Printer {
    pub resolution: Vector2<u32>,
    pub volume: Vector3<Milimeters>,

    pub preset: PrinterRef,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PrinterPreset {
    pub name: Cow<'static, str>,
    pub guid: PresetGuid,
    pub validated: bool,
    pub export: ExportOverrides,

    pub resolution: Vector2<u32>,
    pub volume: Vector3<Milimeters>,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct ExportOverrides {
    pub ctb_version: Option<ctb::Format>,
    pub ctb_per_layer: Option<bool>,
    pub goo_per_layer: Option<bool>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrinterRef {
    #[default]
    Unset,
    Custom,
    Preset(PresetGuid),
}

#[derive(Clone)]
pub enum ResolvedPrinterRef {
    Unset,
    Custom,
    Preset(Option<&'static str>, PrinterPreset),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetGuid {
    inner: u64,
}

impl PresetGuid {
    pub fn new_user() -> Self {
        let inner = rand::random::<u64>() | (1 << 63);
        Self { inner }
    }

    pub fn from_raw(inner: u64) -> Self {
        Self { inner }
    }

    pub fn into_inner(self) -> u64 {
        self.inner
    }

    pub fn is_builtin(&self) -> bool {
        self.inner & (1 << 63) == 0
    }

    pub fn resolve(self, user: &[PrinterPreset]) -> Option<(Option<&'static str>, PrinterPreset)> {
        if self.is_builtin() {
            DEFAULT_PRINTERS.iter().find_map(|(brand, presets)| {
                presets
                    .iter()
                    .find(|preset| preset.guid == self.inner)
                    .map(|preset| (Some(*brand), PrinterPreset::from(preset)))
            })
        } else {
            user.iter()
                .find(|x| x.guid == self)
                .map(|x| (None, x.clone()))
        }
    }
}

impl PrinterRef {
    pub fn is_unset(&self) -> bool {
        matches!(self, Self::Unset)
    }

    pub fn is_builtin(&self) -> bool {
        match self {
            PrinterRef::Unset => true,
            PrinterRef::Custom => false,
            PrinterRef::Preset(guid) => guid.is_builtin(),
        }
    }

    pub fn is_custom(&self) -> bool {
        matches!(self, Self::Custom)
    }

    pub fn is_preset(&self, guid: &PresetGuid) -> bool {
        match self {
            PrinterRef::Preset(preset_guid) => preset_guid == guid,
            _ => false,
        }
    }

    pub fn resolve(self, user: &[PrinterPreset]) -> ResolvedPrinterRef {
        match self {
            PrinterRef::Unset => ResolvedPrinterRef::Unset,
            PrinterRef::Custom => ResolvedPrinterRef::Custom,

            // If preset is not found, fall back to expectantly specified values
            PrinterRef::Preset(preset) => match preset.resolve(user) {
                Some((brand, preset)) => ResolvedPrinterRef::Preset(brand, preset),
                None => ResolvedPrinterRef::Custom,
            },
        }
    }
}

impl ResolvedPrinterRef {
    pub fn as_ref(&self) -> PrinterRef {
        match self {
            ResolvedPrinterRef::Unset => PrinterRef::Unset,
            ResolvedPrinterRef::Custom => PrinterRef::Custom,
            ResolvedPrinterRef::Preset(_, preset) => PrinterRef::Preset(preset.guid),
        }
    }
}

impl ExportOverrides {
    pub fn overwrite(&self, export: &mut ExportConfig) {
        if let Some(format) = self.ctb_version {
            export.ctb.format = format;
        }

        if let Some(per_layer) = self.ctb_per_layer {
            export.ctb.per_layer_settings = per_layer;
        }

        if let Some(per_layer) = self.goo_per_layer {
            export.goo.per_layer_settings = per_layer;
        }
    }
}

pub fn find_global_preset(
    (resolution, volume): &(Vector2<u32>, Vector3<Milimeters>),
) -> Option<PresetGuid> {
    let raw_resolution = [resolution.x, resolution.y];
    let raw_volume = [volume.x, volume.y, volume.z].map(|x| x.get::<Milimeter>());
    (DEFAULT_PRINTERS.iter())
        .flat_map(|(_, presets)| presets.iter())
        .find(|x| x.resolution == raw_resolution && x.volume == raw_volume)
        .map(|x| PresetGuid { inner: x.guid })
}

impl From<&PrinterPresetData> for PrinterPreset {
    fn from(value: &PrinterPresetData) -> Self {
        Self {
            name: Cow::Borrowed(value.name),
            guid: PresetGuid { inner: value.guid },
            validated: value.validated,
            export: ExportOverrides {
                ctb_version: match value.export.ctb_version {
                    Some(4) => Some(ctb::Format::V4),
                    Some(5) => Some(ctb::Format::V5),
                    _ => None,
                },
                ctb_per_layer: None,
                goo_per_layer: value.export.goo_per_layer,
            },

            resolution: value.resolution.into(),
            volume: Vector3::from(value.volume).map(Milimeters::new),
        }
    }
}

impl Default for Printer {
    fn default() -> Self {
        Self {
            resolution: Vector2::new(11_520, 5_120),
            volume: Vector3::new(218.88, 122.904, 260.0).map(Milimeters::new),

            preset: PrinterRef::Unset,
        }
    }
}
