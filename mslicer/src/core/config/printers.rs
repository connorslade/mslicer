use std::borrow::Cow;

use asset_data::{DEFAULT_PRINTERS, PrinterPreset as PrinterPresetData};
use common::{
    serde::{Deserializer, Serializer},
    slice::{SliceConfig, SliceMode},
    units::{Milimeter, Milimeters},
};
use nalgebra::{Vector2, Vector3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct PrinterPreset {
    pub name: Cow<'static, str>,
    pub guid: PresetGuid,
    pub validated: bool,

    pub slice_mode: SliceMode,
    pub resolution: Vector2<u32>,
    pub volume: Vector3<Milimeters>,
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
    inner: u32,
}

impl PresetGuid {
    pub fn new_user() -> Self {
        let inner = rand::random::<u32>() | (1 << 31);
        Self { inner }
    }

    pub fn is_builtin(&self) -> bool {
        self.inner & (1 << 31) == 0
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

    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        match self {
            PrinterRef::Unset => ser.write_u8(0),
            PrinterRef::Custom => ser.write_u8(1),
            PrinterRef::Preset(guid) => {
                ser.write_u8(2);
                ser.write_u32_be(guid.inner);
            }
        }
    }

    pub fn deserialize<T: Deserializer>(des: &mut T) -> Self {
        match des.read_u8() {
            1 => PrinterRef::Custom,
            2 => PrinterRef::Preset(PresetGuid {
                inner: des.read_u32_be(),
            }),
            _ => PrinterRef::Unset,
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

pub fn find_global_preset(slice_config: &SliceConfig) -> Option<PresetGuid> {
    let (resolution, volume) = (slice_config.platform_resolution, slice_config.platform_size);

    let raw_resolution = [resolution.x, resolution.y];
    let raw_volume = [volume.x, volume.y, volume.z].map(|x| x.get::<Milimeter>());
    DEFAULT_PRINTERS
        .iter()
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

            slice_mode: SliceMode::Raster,
            resolution: value.resolution.into(),
            volume: Vector3::from(value.volume).map(Milimeters::new),
        }
    }
}
