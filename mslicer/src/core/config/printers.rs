use std::borrow::Cow;

use asset_data::{DEFAULT_PRINTERS, PrinterPreset as PrinterPresetData};
use common::{
    serde::{Deserializer, Serializer},
    units::Milimeters,
};
use nalgebra::{Vector2, Vector3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct Printer {
    pub name: Cow<'static, str>,
    pub guid: PresetGuid,
    pub validated: bool,

    pub resolution: Vector2<u32>,
    pub volume: Vector3<Milimeters>,
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrinterPreset {
    #[default]
    Unset,
    Custom,
    Preset(PresetGuid),
}

#[derive(Clone)]
pub enum ResolvedPrinterPreset {
    Unset,
    Custom,
    Preset(Printer),
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetGuid {
    #[serde(flatten)]
    inner: u32,
}

impl PresetGuid {
    pub fn new_user() -> Self {
        let inner = rand::random::<u32>() | (1 << 31);
        Self { inner }
    }

    pub fn is_global(&self) -> bool {
        self.inner & (1 << 31) == 0
    }

    pub fn resolve(self, user: &[Printer]) -> Option<Printer> {
        if self.is_global() {
            DEFAULT_PRINTERS
                .iter()
                .flat_map(|x| x.1)
                .find(|x| x.guid == self.inner)
                .map(|x| Printer::from(x))
        } else {
            user.iter().find(|x| x.guid == self).cloned()
        }
    }
}

impl PrinterPreset {
    pub fn is_unset(&self) -> bool {
        matches!(self, Self::Unset)
    }

    pub fn is_custom(&self) -> bool {
        matches!(self, Self::Custom)
    }

    pub fn is_preset(&self, guid: &PresetGuid) -> bool {
        match self {
            PrinterPreset::Preset(preset_guid) => preset_guid == guid,
            _ => false,
        }
    }

    pub fn resolve(self, user: &[Printer]) -> ResolvedPrinterPreset {
        match self {
            PrinterPreset::Unset => ResolvedPrinterPreset::Unset,
            PrinterPreset::Custom => ResolvedPrinterPreset::Custom,

            // If preset is not found, fall back to expectantly specified values
            PrinterPreset::Preset(preset) => match preset.resolve(user) {
                Some(preset) => ResolvedPrinterPreset::Preset(preset),
                None => ResolvedPrinterPreset::Custom,
            },
        }
    }

    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        match self {
            PrinterPreset::Unset => ser.write_u8(0),
            PrinterPreset::Custom => ser.write_u8(1),
            PrinterPreset::Preset(guid) => {
                ser.write_u8(2);
                ser.write_u32_be(guid.inner);
            }
        }
    }

    pub fn deserialize<T: Deserializer>(des: &mut T) -> Self {
        match des.read_u8() {
            1 => PrinterPreset::Custom,
            2 => PrinterPreset::Preset(PresetGuid {
                inner: des.read_u32_be(),
            }),
            _ => PrinterPreset::Unset,
        }
    }
}

impl From<&PrinterPresetData> for Printer {
    fn from(value: &PrinterPresetData) -> Self {
        Self {
            name: Cow::Borrowed(value.name),
            guid: PresetGuid { inner: value.guid },
            validated: value.validated,

            resolution: value.resolution.into(),
            volume: Vector3::from(value.volume).map(Milimeters::new),
        }
    }
}
