use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::serde::{Deserializer, Serializer};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SliceMode {
    Raster,
    Vector,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VectorFormat {
    Svg,
}

impl SliceMode {
    pub const ALL: [Self; 2] = [Self::Raster, Self::Vector];

    pub fn name(&self) -> &str {
        match self {
            SliceMode::Raster => "Raster",
            SliceMode::Vector => "Vector",
        }
    }

    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        ser.write_u8(match self {
            SliceMode::Raster => 0,
            SliceMode::Vector => 1,
        });
    }

    pub fn deserialize<T: Deserializer>(des: &mut T) -> Result<Self> {
        Ok(match des.read_u8() {
            0 => SliceMode::Raster,
            1 => SliceMode::Vector,
            _ => bail!("Invalid slice format type"),
        })
    }
}

impl VectorFormat {
    pub const ALL: [Self; 1] = [Self::Svg];

    pub fn name(&self) -> &str {
        match self {
            VectorFormat::Svg => "Svg",
        }
    }

    pub fn extension(&self) -> &str {
        match self {
            VectorFormat::Svg => "svg",
        }
    }
}
