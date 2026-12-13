use crate::format::Format;

pub enum FileExport {
    Goo(GooExportOptions),
    CtbEncrypted(CtbEncryptedExportOptions),
    CtbLegacy(CtbLegacyExportOptions),
    NanoDlp(NanoDlpExportOptions),
}

#[derive(Default, Clone)]
pub struct ExportOptions {
    pub goo: GooExportOptions,
    pub ctb_encrypted: CtbEncryptedExportOptions,
    pub ctb_legacy: CtbLegacyExportOptions,
    pub nanodlp: NanoDlpExportOptions,
}

#[derive(Default, Clone)]
pub struct GooExportOptions {
    pub per_layer_settings: bool,
}

#[derive(Default, Clone)]
pub struct CtbEncryptedExportOptions {
    pub per_layer_settings: bool,
}

#[derive(Default, Clone)]
pub struct CtbLegacyExportOptions {
    pub per_layer_settings: bool,
}

#[derive(Default, Clone)]
pub struct NanoDlpExportOptions {
    pub voxels: u64,
}

impl FileExport {
    pub fn as_format(&self) -> Format {
        match self {
            FileExport::Goo(..) => Format::Goo,
            FileExport::CtbEncrypted(..) => Format::CtbEncrypted,
            FileExport::CtbLegacy(..) => Format::CtbLegacy,
            FileExport::NanoDlp(..) => Format::NanoDlp,
        }
    }

    pub fn supports_variable_layer_height(&self) -> bool {
        match self {
            FileExport::Goo(options) => options.per_layer_settings,
            FileExport::CtbEncrypted(options) => options.per_layer_settings,
            FileExport::CtbLegacy(options) => options.per_layer_settings,
            FileExport::NanoDlp(..) => false,
        }
    }
}

impl ExportOptions {
    pub fn for_format(&self, format: Format) -> FileExport {
        match format {
            Format::Goo => FileExport::Goo(self.goo.clone()),
            Format::CtbEncrypted => FileExport::CtbEncrypted(self.ctb_encrypted.clone()),
            Format::CtbLegacy => FileExport::CtbLegacy(self.ctb_legacy.clone()),
            Format::NanoDlp => FileExport::NanoDlp(self.nanodlp.clone()),
        }
    }
}
