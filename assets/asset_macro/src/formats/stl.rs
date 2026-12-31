use std::{fs, path::PathBuf};

use proc_macro2::TokenStream;
use quote::quote;

use common::{progress::Progress, serde::SliceDeserializer};
use mesh_format::Format;

pub fn handle(file: PathBuf) -> anyhow::Result<TokenStream> {
    let data = fs::read(file)?;
    let des = SliceDeserializer::new(&data);
    let mesh = mesh_format::load_mesh(des, Format::Stl, &Progress::new())?;

    let faces = mesh.faces.iter().map(|&[x, y, z]| quote! { [#x, #y, #z]});
    let verts = mesh.verts.iter().map(|p| {
        let [x, y, z] = [p.x, p.y, p.z];
        quote! { [#x, #y, #z]}
    });

    Ok(quote! {
        Mesh = Mesh {
            verts: &[#(#verts),*],
            faces: &[#(#faces),*],
        }
    })
}
