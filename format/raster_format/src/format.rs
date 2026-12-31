use std::path::Path;

use serde::{Deserialize, Serialize};

use ctb_format as ctb;
pub use ctb_format::ExportOptions as CtbExportOptions;
pub use goo_format::ExportOptions as GooExportOptions;
pub use nanodlp_format::ExportOptions as NanoDlpExportOptions;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    Ctb,
    Goo,
    NanoDlp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LazyFormat {
    Ctb(ctb::LazyFormat),
    Goo,
    NanoDlp,
}

pub enum FileExport {
    Ctb(CtbExportOptions),
    Goo(GooExportOptions),
    NanoDlp(NanoDlpExportOptions),
}

impl Format {
    pub const ALL: [Self; 3] = [Self::Ctb, Self::Goo, Self::NanoDlp];

    pub fn name(&self) -> &str {
        match self {
            Format::Ctb => "Chitu",
            Format::Goo => "Elegoo",
            Format::NanoDlp => "NanoDLP",
        }
    }

    pub fn extension(&self) -> &str {
        match self {
            Format::Ctb => "ctb",
            Format::Goo => "goo",
            Format::NanoDlp => "nanodlp",
        }
    }
}

impl LazyFormat {
    pub fn from_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?;
        Self::from_extension(extension)
    }

    pub fn from_extension(extension: &str) -> Option<Self> {
        Some(match extension.to_lowercase().as_str() {
            "ctb" => Self::Ctb(ctb::LazyFormat::Unknown),
            "goo" => Self::Goo,
            "nanodlp" => Self::NanoDlp,
            _ => return None,
        })
    }
}

impl FileExport {
    pub fn as_format(&self) -> Format {
        match self {
            FileExport::Goo(..) => Format::Goo,
            FileExport::Ctb(..) => Format::Ctb,
            FileExport::NanoDlp(..) => Format::NanoDlp,
        }
    }

    pub fn supports_variable_layer_height(&self) -> bool {
        match self {
            FileExport::Goo(options) => options.per_layer_settings,
            FileExport::Ctb(options) => options.per_layer_settings,
            FileExport::NanoDlp(..) => false,
        }
    }
}
