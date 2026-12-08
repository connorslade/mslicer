use std::{collections::HashMap, fs, path::PathBuf};

use serde::Deserialize;

use proc_macro2::TokenStream;
use quote::{ToTokens, quote};

pub fn handle(file: PathBuf) -> anyhow::Result<TokenStream> {
    let data = fs::read(file)?;
    let parsed = toml::from_slice::<PrinterPresets>(&data)?;
    let mut entries = parsed.brands.into_iter().collect::<Vec<_>>();
    entries.sort_by(|a, b| a.1.priority.cmp(&b.1.priority).then_with(|| a.0.cmp(&b.0)));

    let keys = entries.iter().map(|(key, _)| key.as_str());
    let values = entries.iter().map(|(_, presets)| &presets.printers);

    Ok(quote! {
        &[(&str, &[PrinterPreset])] = &[
            #((#keys, &[
                #(#values),*
            ])),*
        ]
    })
}

#[derive(Debug, Deserialize)]
struct PrinterPresets {
    #[serde(flatten)]
    brands: HashMap<String, Brand>,
}

#[derive(Debug, Deserialize)]
struct Brand {
    #[serde(default = "max_priority")]
    priority: u32,
    printers: Vec<PrinterPreset>,
}

#[derive(Debug, Deserialize)]
struct PrinterPreset {
    id: u32,
    name: String,
    resolution: [u32; 2],
    volume: [f32; 3],
    #[serde(default)]
    validated: bool,
}

impl ToTokens for PrinterPreset {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        let PrinterPreset {
            id,
            name,
            resolution: [res_x, res_y],
            volume: [vol_x, vol_y, vol_z],
            validated,
        } = self;

        tokens.extend(quote! {
            PrinterPreset {
                name: #name,
                guid: #id,
                validated: #validated,

                resolution: [#res_x, #res_y],
                volume: [#vol_x, #vol_y, #vol_z],
            }
        });
    }
}

fn max_priority() -> u32 {
    u32::MAX
}
