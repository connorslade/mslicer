use common::serde::{Deserializer, Serializer};
use slicer::post_process::{
    elephant_foot_fixer::ElephantFootFixer, variable_layer_height::VariableLayerHeight,
};

use crate::core::project::PostProcessing;

impl PostProcessing {
    pub fn serialize<T: Serializer>(&self, ser: &mut T) {
        self.variable_layer_height.serialize(ser);
        self.elephant_foot_fixer.serialize(ser);
    }

    pub fn deserialize<T: Deserializer>(des: &mut T, version: u16) -> Self {
        (version < 5).then(|| des.advance_by(5));
        Self {
            variable_layer_height: if version < 10 {
                Default::default()
            } else {
                VariableLayerHeight::deserialize(des, version)
            },
            elephant_foot_fixer: ElephantFootFixer::deserialize(des),
        }
    }
}
