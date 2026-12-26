use anyhow::{Ok, Result};
use common::{
    serde::{Deserializer, Serializer},
    units::{Second, Seconds},
};
use slicer::post_process::{
    elephant_foot_fixer::ElephantFootFixer, variable_layer_height::VariableLayerHeight,
};

use crate::core::{project::config::PostProcessing, storage::Serde};

impl Serde for PostProcessing {
    fn serialize<T: Serializer>(&self, ser: &mut T) {
        self.variable_layer_height.serialize(ser);
        self.elephant_foot_fixer.serialize(ser);
    }

    fn deserialize<T: Deserializer>(des: &mut T, version: u16) -> Result<Self> {
        (version < 5).then(|| des.advance_by(5)); // the old blur post processor (from before anti-aliasing)
        Ok(Self {
            variable_layer_height: VariableLayerHeight::deserialize(des, version)?,
            elephant_foot_fixer: ElephantFootFixer::deserialize(des, version)?,
        })
    }
}

impl Serde for VariableLayerHeight {
    fn serialize<T: Serializer>(&self, ser: &mut T) {
        ser.write_bool(self.enabled);
        ser.write_f32_be(self.threshold);
        ser.write_u8(self.max_layers);
        ser.write_f32_be(self.exposure.get::<Second>());
    }

    fn deserialize<T: Deserializer>(des: &mut T, version: u16) -> Result<Self> {
        if version < 10 {
            return Ok(Default::default());
        }

        Ok(Self {
            enabled: des.read_bool(),
            threshold: if version < 11 { 0.5 } else { des.read_f32_be() },
            max_layers: des.read_u8(),
            exposure: Seconds::new(des.read_f32_be()),
        })
    }
}

impl Serde for ElephantFootFixer {
    fn serialize<T: Serializer>(&self, ser: &mut T) {
        ser.write_bool(self.enabled);
        ser.write_f32_be(self.inset_distance);
        ser.write_f32_be(self.intensity_multiplier);
    }

    fn deserialize<T: Deserializer>(des: &mut T, _version: u16) -> Result<Self> {
        Ok(Self {
            enabled: des.read_bool(),
            inset_distance: des.read_f32_be(),
            intensity_multiplier: des.read_f32_be(),
        })
    }
}
