use std::path::PathBuf;

use anyhow::bail;
use proc_macro2::TokenStream;

mod printers;
mod stl;

pub fn handle(ty: &str, file: PathBuf) -> anyhow::Result<TokenStream> {
    match ty {
        "PrinterPresets" => printers::handle(file),
        "Stl" => stl::handle(file),
        x => bail!("Unknown format: {x:?}"),
    }
}
