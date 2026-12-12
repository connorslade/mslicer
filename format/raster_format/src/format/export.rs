use crate::format::RasterFormat;

pub enum RasterExportFormat {
    Goo(GooExportOptions),
    CtbEncrypted(CtbEncryptedExportOptions),
    CtbLegacy(CtbLegacyExportOptions),
    NanoDlp(NanoDlpExportOptions),
}

impl RasterExportFormat {
    pub fn as_format(&self) -> RasterFormat {
        match self {
            RasterExportFormat::Goo(..) => RasterFormat::Goo,
            RasterExportFormat::CtbEncrypted(..) => RasterFormat::CtbEncrypted,
            RasterExportFormat::CtbLegacy(..) => RasterFormat::CtbLegacy,
            RasterExportFormat::NanoDlp(..) => RasterFormat::NanoDlp,
        }
    }
}

#[derive(Default)]
pub struct GooExportOptions {
    pub per_layer_settings: bool,
}

#[derive(Default)]
pub struct CtbEncryptedExportOptions {
    pub per_layer_settings: bool,
}

#[derive(Default)]
pub struct CtbLegacyExportOptions {
    pub per_layer_settings: bool,
}

#[derive(Default)]
pub struct NanoDlpExportOptions {
    pub voxels: u64,
}
