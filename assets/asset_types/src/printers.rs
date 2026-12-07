use nalgebra::{Vector2, Vector3};

pub mod parse {
    use serde::Deserialize;
    use std::collections::HashMap;

    #[derive(Debug, Deserialize)]
    pub struct PrinterPresets {
        #[serde(flatten)]
        pub brands: HashMap<String, Vec<PrinterPreset>>,
    }

    #[derive(Debug, Deserialize)]
    pub struct PrinterPreset {
        pub name: String,
        pub resolution: [u32; 2],
        pub volume: [f32; 3],
        #[serde(default)]
        pub validated: bool,
    }
}

pub struct PrinterPreset {
    pub name: &'static str,
    pub resolution: Vector2<u32>,
    pub volume: Vector3<f32>,
    pub validated: bool,
}
