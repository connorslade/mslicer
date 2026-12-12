use common::serde::{Deserializer, SliceDeserializer};
use serde::{Deserialize, Serialize};

pub mod export;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RasterFormat {
    Goo,
    CtbEncrypted,
    CtbLegacy,
    NanoDlp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LazyRasterFormat {
    Goo,
    Ctb(LazyCtbFormat),
    NanoDlp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LazyCtbFormat {
    Encrypted,
    Legacy,
    Unknown,
}

impl RasterFormat {
    pub fn name(&self) -> &str {
        match self {
            RasterFormat::Goo => "Elegoo",
            RasterFormat::CtbEncrypted => "Chitu Encrypted",
            RasterFormat::CtbLegacy => "Chitu Legacy",
            RasterFormat::NanoDlp => "NanoDLP",
        }
    }

    pub fn extension(&self) -> &str {
        match self {
            RasterFormat::Goo => "goo",
            RasterFormat::CtbEncrypted | RasterFormat::CtbLegacy => "ctb",
            RasterFormat::NanoDlp => "nanodlp",
        }
    }
}

impl LazyRasterFormat {
    pub fn from_extension(extension: &str) -> Option<Self> {
        Some(match extension.to_lowercase().as_str() {
            "goo" => Self::Goo,
            "ctb" => Self::Ctb(LazyCtbFormat::Unknown),
            "nanodlp" => Self::NanoDlp,
            _ => return None,
        })
    }
}

impl LazyCtbFormat {
    pub fn resolve_with_magic(self, des: &mut SliceDeserializer) -> Self {
        match self {
            Self::Unknown => {
                let magic = des.execute_at(0, |des| des.read_u32_le());
                match magic {
                    0x12FD0106 => Self::Legacy,
                    0x12FD0107 => Self::Encrypted,
                    _ => Self::Unknown,
                }
            }
            x => x,
        }
    }
}

impl From<RasterFormat> for LazyRasterFormat {
    fn from(value: RasterFormat) -> Self {
        match value {
            RasterFormat::Goo => Self::Goo,
            RasterFormat::CtbEncrypted => Self::Ctb(LazyCtbFormat::Encrypted),
            RasterFormat::CtbLegacy => Self::Ctb(LazyCtbFormat::Legacy),
            RasterFormat::NanoDlp => Self::NanoDlp,
        }
    }
}
