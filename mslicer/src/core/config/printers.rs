use std::borrow::Cow;

use asset_data::{DEFAULT_PRINTERS, PrinterPreset as PrinterPresetData};
use common::units::Milimeters;
use nalgebra::{Vector2, Vector3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct Printer {
    pub name: Cow<'static, str>,
    pub guid: PrinterPreset,
    pub validated: bool,

    pub resolution: Vector2<u32>,
    pub volume: Vector3<Milimeters>,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PrinterPreset {
    #[serde(flatten)]
    inner: u32,
}

impl PrinterPreset {
    pub fn new_user() -> Self {
        Self {
            inner: rand::random::<u32>() | 1 << 31,
        }
    }

    pub fn is_global(&self) -> bool {
        self.inner & (1 << 31) == 0
    }

    pub fn locate(&self, user: &[Printer]) -> Option<Printer> {
        if self.is_global() {
            DEFAULT_PRINTERS
                .iter()
                .flat_map(|x| x.1)
                .find(|x| x.guid == self.inner)
                .map(|x| Printer::from(x))
        } else {
            user.iter().find(|x| &x.guid == self).cloned()
        }
    }
}

impl From<&PrinterPresetData> for Printer {
    fn from(value: &PrinterPresetData) -> Self {
        Self {
            name: Cow::Borrowed(value.name),
            guid: PrinterPreset { inner: value.guid },
            validated: value.validated,

            resolution: value.resolution.into(),
            volume: Vector3::from(value.volume).map(Milimeters::new),
        }
    }
}
