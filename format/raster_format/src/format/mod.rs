use common::serde::{Deserializer, SliceDeserializer};
use serde::{Deserialize, Serialize};

pub mod export;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    Goo,
    CtbEncrypted,
    CtbLegacy,
    NanoDlp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LazyFormat {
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

impl Format {
    pub const ALL: [Self; 4] = [
        Self::Goo,
        Self::CtbEncrypted,
        Self::CtbLegacy,
        Self::NanoDlp,
    ];

    pub fn name(&self) -> &str {
        match self {
            Format::Goo => "Elegoo",
            Format::CtbEncrypted => "Chitu Encrypted",
            Format::CtbLegacy => "Chitu Legacy",
            Format::NanoDlp => "NanoDLP",
        }
    }

    pub fn extension(&self) -> &str {
        match self {
            Format::Goo => "goo",
            Format::CtbEncrypted | Format::CtbLegacy => "ctb",
            Format::NanoDlp => "nanodlp",
        }
    }
}

impl LazyFormat {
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

impl From<Format> for LazyFormat {
    fn from(value: Format) -> Self {
        match value {
            Format::Goo => Self::Goo,
            Format::CtbEncrypted => Self::Ctb(LazyCtbFormat::Encrypted),
            Format::CtbLegacy => Self::Ctb(LazyCtbFormat::Legacy),
            Format::NanoDlp => Self::NanoDlp,
        }
    }
}
