#[asset_macro::source("../printers.toml")]
pub const DEFAULT_PRINTERS: PrinterPresets;

#[asset_macro::source("../teapot.stl")]
pub const TEAPOT: Stl;

pub struct PrinterPreset {
    pub name: &'static str,
    pub guid: u32,
    pub validated: bool,

    pub resolution: [u32; 2],
    pub volume: [f32; 3],
}

pub struct Mesh {
    pub verts: &'static [[f32; 3]],
    pub faces: &'static [[u32; 3]],
}
