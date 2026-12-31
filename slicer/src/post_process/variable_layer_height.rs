use serde::{Deserialize, Serialize};
use tracing::info;

use common::{
    container::rle::difference,
    progress::Progress,
    slice::{Height, Layer, SliceConfig},
    units::{Milimeter, Seconds},
};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct VariableLayerHeight {
    pub enabled: bool,

    /// Maximum allowed value deviation (value/mm²)
    pub threshold: f32,
    /// Max number of layers to be merged
    pub max_layers: u8,
    /// Exposure time added per layer (sec)
    pub exposure: Seconds,
}

impl VariableLayerHeight {
    pub fn post_slice(
        &self,
        config: &mut SliceConfig,
        layers: &mut Vec<Layer>,
        progress: Progress,
    ) {
        if !self.enabled {
            return;
        }

        progress.set_total(layers.len() as _);

        let px_per_mm = (config.platform_resolution.cast::<f32>())
            .component_div(&config.platform_size.xy().map(|x| x.get::<Milimeter>()));
        let px2_per_mm2 = px_per_mm.x * px_per_mm.y;
        let threshold = self.threshold * px2_per_mm2 * 255.0;

        let mut i = 0;
        let mut merged = 0;
        let mut counter = 0;

        while i < layers.len() - 1 {
            // If next layer is identical, remove and merge into current
            if merged < self.max_layers.saturating_sub(1)
                && (difference(&layers[i].data, &layers[i + 1].data) as f32) < threshold
            {
                let old = layers.remove(i + 1);
                let new = &mut layers[i];

                new.exposure.exposure_time = new.exposure.exposure_time + self.exposure;
                new.height = old.height;

                merged += 1;
                counter += 1;
            } else {
                merged = 0;
                i += 1;
            }
        }

        // Manually convert first/transition heights to counts since there is no
        // longer a consistent layer height to convert with.
        if counter > 0 {
            let first_height = config.first_layers.distance(config.slice_height);
            let transition_height = config.transition_layers.distance(config.slice_height);

            let first_layers = layers.iter().position(|x| x.height > first_height);
            let transition_layers = layers.iter().position(|x| x.height > transition_height);

            config.first_layers = Height::Layers(first_layers.unwrap_or_default() as u32);
            config.transition_layers = Height::Layers(transition_layers.unwrap_or_default() as u32);
        }

        info!("Merged {counter} layers");
        progress.set_finished();
    }
}

impl Default for VariableLayerHeight {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold: 0.5,
            max_layers: 2,
            exposure: Seconds::new(0.5),
        }
    }
}
