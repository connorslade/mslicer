use raster_format::{
    CtbExportOptions, FileExport, Format, GooExportOptions, NanoDlpExportOptions, ctb,
};

use crate::core::slice::result::SliceResult;

#[derive(Default, Clone)]
pub struct ExportConfig {
    pub ctb: CtbExportConfig,
    pub goo: GooExportConfig,
    pub nanodlp: NanoDlpExportConfig,
}

#[derive(Clone)]
pub struct CtbExportConfig {
    pub format: ctb::Format,
    pub per_layer_settings: bool,
}

#[derive(Clone)]
pub struct GooExportConfig {
    pub per_layer_settings: bool,
}

#[derive(Clone)]
pub struct NanoDlpExportConfig {}

impl ExportConfig {
    pub fn make(&self, format: Format, result: &SliceResult) -> FileExport {
        match format {
            Format::Goo => FileExport::Goo(GooExportOptions {
                per_layer_settings: self.goo.per_layer_settings,
                volume: None,
            }),
            Format::Ctb => FileExport::Ctb(CtbExportOptions {
                version: self.ctb.format,
                per_layer_settings: self.ctb.per_layer_settings,
            }),
            Format::NanoDlp => FileExport::NanoDlp(NanoDlpExportOptions {
                voxels: result.voxels,
            }),
        }
    }

    pub fn supports_variable_layer_height(&self, format: Format) -> bool {
        match format {
            Format::Goo => self.goo.per_layer_settings,
            Format::Ctb => self.ctb.per_layer_settings,
            Format::NanoDlp => false,
        }
    }
}

impl Default for CtbExportConfig {
    fn default() -> Self {
        Self {
            format: ctb::Format::V5,
            per_layer_settings: true,
        }
    }
}

impl Default for GooExportConfig {
    fn default() -> Self {
        Self {
            per_layer_settings: true,
        }
    }
}

impl Default for NanoDlpExportConfig {
    fn default() -> Self {
        Self {}
    }
}
