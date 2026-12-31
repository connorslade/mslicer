use serde::{Deserialize, Serialize};

use common::{
    progress::CombinedProgress,
    slice::{ExposureConfig, ExposureRemap, Height, Layer, SliceConfig, Supersample},
    units::{Milimeters, Seconds},
};
use slicer::post_process::{
    elephant_foot_fixer::ElephantFootFixer, variable_layer_height::VariableLayerHeight,
};
use tools::supports::{auto::PlacementConfig, mesh::SupportPreset};

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct SliceParameters {
    pub layer_height: Milimeters,
    pub supersample: Supersample,
    pub anisotropic_supersample: bool, // todo?w
    pub exposure_remap: ExposureRemap,

    pub exposure: ExposureConfig,
    pub bottom_exposure: ExposureConfig,
    pub bottom_height: Height,
    pub transition_height: Height,

    // todo: flatten into this struct?
    pub post_processing: PostProcessing,
}

#[derive(Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct PostProcessing {
    pub variable_layer_height: VariableLayerHeight,
    pub elephant_foot_fixer: ElephantFootFixer,
}

#[derive(Clone)]
pub struct SupportParameters {
    pub auto_placement: PlacementConfig,
    pub preset: SupportPreset,
    pub mesh_resolution: u32,

    pub default_lift: Milimeters,
    pub raft_height: Milimeters,
    pub raft_offset: Milimeters,
}

impl PostProcessing {
    pub fn process(
        &self,
        config: &mut SliceConfig,
        layers: &mut Vec<Layer>,
        progress: CombinedProgress<2>,
    ) {
        self.variable_layer_height
            .post_slice(config, layers, progress[0].clone());
        self.elephant_foot_fixer
            .post_slice(config, layers, progress[1].clone());
    }
}

impl Default for SliceParameters {
    fn default() -> Self {
        Self {
            supersample: Default::default(),
            anisotropic_supersample: false,
            exposure_remap: Default::default(),

            layer_height: Milimeters::new(0.05),
            exposure: ExposureConfig {
                exposure_time: Seconds::new(3.0),
                ..Default::default()
            },
            bottom_exposure: ExposureConfig {
                exposure_time: Seconds::new(30.0),
                ..Default::default()
            },
            bottom_height: Height::Distance(Milimeters::new(0.5)),
            transition_height: Height::Distance(Milimeters::new(0.2)),

            post_processing: Default::default(),
        }
    }
}

impl Default for SupportParameters {
    fn default() -> Self {
        Self {
            auto_placement: PlacementConfig::default(),
            preset: SupportPreset::MDEIUM,
            mesh_resolution: 20,

            default_lift: Milimeters::new(5.0),
            raft_height: Milimeters::new(1.0),
            raft_offset: Milimeters::new(1.0),
        }
    }
}
