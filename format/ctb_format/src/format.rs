use common::serde::{Deserializer, SliceDeserializer};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    V4,
    #[default]
    V5,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LazyFormat {
    V4,
    V5,
    Unknown,
}

impl Format {
    pub const ALL: [Self; 2] = [Self::V5, Self::V4];

    pub fn name(&self) -> &str {
        match self {
            Format::V4 => "V4 (Legacy)",
            Format::V5 => "V5",
        }
    }
}

impl LazyFormat {
    pub fn resolve_with_magic(self, des: &mut SliceDeserializer) -> Self {
        match self {
            Self::Unknown => {
                let magic = des.execute_at(0, |des| des.read_u32_le());
                match magic {
                    0x12FD0106 => Self::V4,
                    0x12FD0107 => Self::V5,
                    _ => Self::Unknown,
                }
            }
            x => x,
        }
    }
}
