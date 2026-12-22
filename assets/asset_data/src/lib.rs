#[asset_macro::source("../printers.toml")]
pub const DEFAULT_PRINTERS: PrinterPresets;

#[asset_macro::source("../teapot.stl")]
pub const TEAPOT: Stl;

pub struct PrinterPreset {
    pub name: &'static str,
    pub guid: u64,
    pub validated: bool,
    pub export: ExportOverrides,

    pub resolution: [u32; 2],
    pub volume: [f32; 3],
}

pub struct ExportOverrides {
    pub preferred: u8,
    pub ctb_version: Option<u8>,
    pub goo_per_layer: Option<bool>,
}

pub struct Mesh {
    pub verts: &'static [[f32; 3]],
    pub faces: &'static [[u32; 3]],
}
