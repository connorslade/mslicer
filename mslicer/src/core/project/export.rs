use raster_format::ctb;

#[derive(Default, Clone)]
pub struct ExportConfig {
    pub ctb: CtbExportConfig,
    pub goo: GooExportConfig,
    pub nanodlp: NanoDlpExportConfig,
}

#[derive(Clone)]
pub struct CtbExportConfig {
    pub per_layer_settings: bool,
}

#[derive(Clone)]
pub struct GooExportConfig {
    pub format: ctb::Format,
    pub per_layer_settings: bool,
}

#[derive(Clone)]
pub struct NanoDlpExportConfig {}

impl Default for CtbExportConfig {
    fn default() -> Self {
        Self {
            per_layer_settings: true,
        }
    }
}

impl Default for GooExportConfig {
    fn default() -> Self {
        Self {
            format: ctb::Format::V5,
            per_layer_settings: true,
        }
    }
}

impl Default for NanoDlpExportConfig {
    fn default() -> Self {
        Self {}
    }
}

// impl ExportConfig {
//     pub fn for_format(&self, format: Format) -> FileExport {
//         match format {
//             Format::Goo => FileExport::Goo(GooExportOptions {
//                 per_layer_settings: self.goo..,
//                 volume: todo!(),
//             }),
//             Format::Ctb => FileExport::Ctb(self.ctb.clone()),
//             Format::NanoDlp => FileExport::NanoDlp(self.nanodlp.clone()),
//         }
//     }
// }
