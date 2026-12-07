use std::{fs, path::PathBuf};

use asset_types::inner::printers;
use proc_macro2::TokenStream;
use quote::quote;

pub fn handle(file: PathBuf) -> anyhow::Result<TokenStream> {
    let data = fs::read(file)?;
    let parsed = toml::from_slice::<printers::PrinterPresets>(&data)?;
    let mut entries = parsed.brands.into_iter().collect::<Vec<_>>();
    entries.sort_by(|(a, _), (b, _)| a.cmp(b));

    let keys = entries.iter().map(|(key, _)| key.as_str());
    let values = entries
        .iter()
        .map(|(_, presets)| presets.iter().map(tokenize_value).collect::<Vec<_>>());

    Ok(quote! {
        &[(&str, &[::asset_types::PrinterPreset])] = &[
            #((#keys, &[
                #(#values),*
            ])),*
        ]
    })
}

fn tokenize_value(printer: &printers::PrinterPreset) -> TokenStream {
    let printers::PrinterPreset {
        name,
        resolution: [res_x, res_y],
        volume: [vol_x, vol_y, vol_z],
        validated,
    } = printer;

    quote! {
        ::asset_types::PrinterPreset {
            name: #name,
            resolution: ::nalgebra::Vector2::new(#res_x, #res_y),
            volume: ::nalgebra::Vector3::new(#vol_x, #vol_y, #vol_z),
            validated: #validated
        }
    }
}
