use std::borrow::Cow;

use asset_data::{DEFAULT_PRINTERS, PrinterPreset as PrinterPresetData};
use common::units::{Milimeter, Milimeters};
use nalgebra::{Vector2, Vector3};
use raster_format::ctb;
use serde::{Deserialize, Serialize};

use crate::core::project::export::ExportConfig;

#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
pub enum Printer {
    #[default]
    Unset,
    Custom(CustomPrinter),
    Preset(PresetPrinter),
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomPrinter {
    pub resolution: Vector2<u32>,
    pub volume: Vector3<Milimeters>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PresetPrinter {
    preset: PresetGuid,

    #[serde(skip)]
    cache: Option<PrinterPreset>,
    #[serde(skip)]
    fallback: Option<CustomPrinter>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetGuid {
    inner: u64,
}

impl Printer {
    pub fn is_unset(&self) -> bool {
        matches!(self, Self::Unset)
    }

    pub fn is_custom(&self) -> bool {
        matches!(self, Self::Custom(..))
    }

    pub fn is_preset(&self, guid: &PresetGuid) -> bool {
        match self {
            Printer::Preset(preset) => &preset.preset == guid,
            _ => false,
        }
    }

    pub fn resolution(&self) -> Vector2<u32> {
        match self {
            Printer::Unset => Vector2::new(11_520, 5_120),
            Printer::Custom(custom) => custom.resolution,
            Printer::Preset(preset) => preset.cache().resolution,
        }
    }

    pub fn volume(&self) -> Vector3<Milimeters> {
        match self {
            Printer::Unset => Vector3::new(218.88, 122.904, 260.0).map(Milimeters::new),
            Printer::Custom(custom) => custom.volume,
            Printer::Preset(preset) => preset.cache().volume,
        }
    }

    pub fn update_cache(&mut self, user: &[PrinterPreset]) {
        if let Self::Preset(preset) = self {
            *self = match PresetPrinter::lookup(preset.preset, user) {
                Some(preset) => Self::Preset(preset),
                None => match preset.fallback.take() {
                    Some(fallback) => fallback.into(),
                    None => Self::Unset,
                },
            }
        }
    }
}

impl CustomPrinter {
    pub fn from_printer(printer: &Printer) -> Self {
        Self {
            resolution: printer.resolution(),
            volume: printer.volume(),
        }
    }
}

impl PresetPrinter {
    pub fn lazy(guid: PresetGuid) -> Self {
        Self {
            preset: guid,
            cache: None,
            fallback: None,
        }
    }

    pub fn with_fallback(self, fallback: CustomPrinter) -> Self {
        Self {
            fallback: Some(fallback),
            ..self
        }
    }

    pub fn new(preset: PrinterPreset, brand: Option<&str>) -> Self {
        let name = match brand {
            Some(brand) => Cow::Owned(format!("{brand} {}", preset.name)),
            None => preset.name,
        };

        Self {
            preset: preset.guid,
            cache: Some(PrinterPreset { name, ..preset }),
            fallback: None,
        }
    }

    pub fn lookup(guid: PresetGuid, user: &[PrinterPreset]) -> Option<Self> {
        guid.resolve(user)
            .and_then(|(brand, preset)| Some(Self::new(preset, brand)))
    }

    pub fn name(&self) -> &str {
        &self.cache().name
    }

    pub fn guid(&self) -> PresetGuid {
        self.preset
    }

    pub fn cache(&self) -> &PrinterPreset {
        self.cache.as_ref().unwrap()
    }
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

pub fn find_global_preset(p: &CustomPrinter) -> Option<PresetGuid> {
    let raw_resolution = [p.resolution.x, p.resolution.y];
    let raw_volume = [p.volume.x, p.volume.y, p.volume.z].map(|x| x.get::<Milimeter>());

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

impl PartialEq for PresetPrinter {
    fn eq(&self, other: &Self) -> bool {
        self.preset == other.preset
    }
}

impl From<CustomPrinter> for Printer {
    fn from(value: CustomPrinter) -> Self {
        Self::Custom(value)
    }
}

impl From<PresetPrinter> for Printer {
    fn from(value: PresetPrinter) -> Self {
        Self::Preset(value)
    }
}
