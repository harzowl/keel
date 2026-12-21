#![deny(unsafe_code)]

//! Derive macros behind `#[derive(SettingsSchema)]` and
//! `#[derive(SettingsValueEnum)]`.

mod expand;
mod model;
mod value;

use proc_macro::TokenStream;

/// Generates CLI arguments, environment mappings, TOML parsing and `--set`
/// resolution from one settings struct.
#[proc_macro_derive(SettingsSchema, attributes(config))]
pub fn derive(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);

    match model::Schema::parse(input).and_then(|schema| schema.expand()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Generates a documented clap `ValueEnum`, `Display`, `FromStr` and TOML
/// `Deserialize`.
///
/// Every variant needs a doc description; the description becomes the possible
/// value's help. `#[value(label = "...")]` adds the UI label to generated
/// metadata; consumers read it instead of mapping the spelling again.
#[proc_macro_derive(SettingsValueEnum, attributes(value))]
pub fn value(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);

    match value::expand(input) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}
