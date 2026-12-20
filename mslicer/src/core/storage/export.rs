use common::serde::{Deserializer, Serializer};
use raster_format::ctb;

use crate::core::project::export::{
    CtbExportConfig, ExportConfig, GooExportConfig, NanoDlpExportConfig,
};

impl ExportConfig {
    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        self.ctb.serialize(ser);
        self.goo.serialize(ser);
        self.nanodlp.serialize(ser);
    }

    pub fn deserialize<T: Deserializer>(des: &mut T, version: u16) -> Self {
        if version < 18 {
            return Self::default();
        }

        Self {
            ctb: CtbExportConfig::deserialize(des, version),
            goo: GooExportConfig::deserialize(des, version),
            nanodlp: NanoDlpExportConfig::deserialize(des, version),
        }
    }
}

impl CtbExportConfig {
    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        ser.write_u8(self.format.id() | (self.per_layer_settings as u8) << 7);
    }

    pub fn deserialize<T: Deserializer>(des: &mut T, _version: u16) -> Self {
        let flag = des.read_u8();
        Self {
            format: ctb::Format::ALL[(flag & 0b1) as usize],
            per_layer_settings: (flag >> 7) != 0,
        }
    }
}

impl GooExportConfig {
    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        ser.write_bool(self.per_layer_settings);
    }

    pub fn deserialize<T: Deserializer>(des: &mut T, _version: u16) -> Self {
        Self {
            per_layer_settings: des.read_bool(),
        }
    }
}

impl NanoDlpExportConfig {
    pub fn serialize<T: Serializer>(&self, _ser: &mut T) {}

    pub fn deserialize<T: Deserializer>(_des: &mut T, _version: u16) -> Self {
        Self {}
    }
}
