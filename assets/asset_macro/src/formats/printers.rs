use std::{collections::HashMap, fs, path::PathBuf};

use serde::Deserialize;

use proc_macro2::TokenStream;
use quote::{ToTokens, quote};

pub fn handle(file: PathBuf) -> anyhow::Result<TokenStream> {
    let data = fs::read(file)?;
    let parsed = toml::from_slice::<PrinterPresets>(&data)?;
    let mut entries = parsed.brands.into_iter().collect::<Vec<_>>();
    entries.sort_by(|(a, _), (b, _)| a.cmp(b));

    let keys = entries.iter().map(|(key, _)| key.as_str());
    let values = entries.iter().map(|(_, presets)| presets);

    Ok(quote! {
        &[(&str, &[PrinterPreset])] = &[
            #((#keys, &[
                #(#values),*
            ])),*
        ]
    })
}

#[derive(Debug, Deserialize)]
pub struct PrinterPresets {
    #[serde(flatten)]
    pub brands: HashMap<String, Vec<PrinterPreset>>,
}

#[derive(Debug, Deserialize)]
pub struct PrinterPreset {
    pub id: u32,
    pub name: String,
    pub resolution: [u32; 2],
    pub volume: [f32; 3],
    #[serde(default)]
    pub validated: bool,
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
