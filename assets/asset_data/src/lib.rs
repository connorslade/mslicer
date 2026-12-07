/// Many of these constants were taken from ChituBox v2.3.0 with
/// `scripts/scrape-chitu-profiles.ysh`. Validated printers are known to work
/// with mslicer.
#[asset_macro::source("../printers.toml")]
pub const DEFAULT_PRINTERS: PrinterPresets;

#[asset_macro::source("../teapot.stl")]
pub const TEAPOT: Stl;

pub struct PrinterPreset {
    pub name: &'static str,
    pub resolution: [u32; 2],
    pub volume: [f32; 3],
    pub validated: bool,
}

pub struct Mesh {
    pub verts: &'static [[f32; 3]],
    pub faces: &'static [[u32; 3]],
}
