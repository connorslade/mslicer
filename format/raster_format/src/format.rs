use ctb_format as ctb;
use ctb_format::ExportOptions as CtbExportOptions;
use goo_format::ExportOptions as GooExportOptions;
use nanodlp_format::ExportOptions as NanoDlpExportOptions;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    Goo,
    Ctb,
    NanoDlp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LazyFormat {
    Goo,
    Ctb(ctb::LazyFormat),
    NanoDlp,
}

pub enum FileExport {
    Goo(GooExportOptions),
    Ctb(CtbExportOptions),
    NanoDlp(NanoDlpExportOptions),
}

impl Format {
    pub const ALL: [Self; 3] = [Self::Goo, Self::Ctb, Self::NanoDlp];

    pub fn name(&self) -> &str {
        match self {
            Format::Goo => "Elegoo",
            Format::Ctb => "Chitu Legacy",
            Format::NanoDlp => "NanoDLP",
        }
    }

    pub fn extension(&self) -> &str {
        match self {
            Format::Goo => "goo",
            Format::Ctb => "ctb",
            Format::NanoDlp => "nanodlp",
        }
    }
}

impl LazyFormat {
    pub fn from_extension(extension: &str) -> Option<Self> {
        Some(match extension.to_lowercase().as_str() {
            "goo" => Self::Goo,
            "ctb" => Self::Ctb(ctb::LazyFormat::Unknown),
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
