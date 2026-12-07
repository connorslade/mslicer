use std::path::PathBuf;

use proc_macro::TokenStream;
use quote::quote;
use syn::{
    Attribute, Ident, LitStr, Visibility,
    parse::Parse,
    parse_macro_input,
    token::{Colon, Const, Semi},
};

mod formats;

#[proc_macro_attribute]
pub fn source(attr: TokenStream, item: TokenStream) -> TokenStream {
    let source = parse_macro_input!(attr as InputSource);
    let constant = parse_macro_input!(item as InputConstant);

    let out = expand(source, constant)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into();

    out
}

fn expand(source: InputSource, constant: InputConstant) -> syn::Result<proc_macro2::TokenStream> {
    let base = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let file = PathBuf::from(base).join(source.literal.value());

    if !file.exists() {
        return Err(syn::Error::new(source.literal.span(), "File not found"));
    }

    let ty = constant.ty.to_string();
    match formats::handle(&ty, file) {
        Ok(tt) => {
            let InputConstant {
                attrs, vis, ident, ..
            } = constant;
            Ok(quote! {
                #(#attrs)*
                #vis const #ident: #tt;
            })
        }
        Err(err) => Err(syn::Error::new(constant.ty.span(), err)),
    }
}

struct InputSource {
    literal: LitStr,
}

impl Parse for InputSource {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        Ok(Self {
            literal: input.parse::<LitStr>()?,
        })
    }
}

struct InputConstant {
    attrs: Vec<Attribute>,
    vis: Visibility,
    ident: Ident,
    ty: Ident,
}

impl Parse for InputConstant {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let attrs = input.call(Attribute::parse_outer)?;
        let vis = input.parse::<Visibility>()?;
        input.parse::<Const>()?;

        let ident = input.parse::<Ident>()?;
        input.parse::<Colon>()?;
        let ty = input.parse::<Ident>()?;
        input.parse::<Semi>()?;

        Ok(Self {
            attrs,
            vis,
            ident,
            ty,
        })
    }
}
