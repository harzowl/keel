#![deny(unsafe_code)]

//! Derive macros behind `#[derive(AgentConfig)]` and
//! `#[derive(AgentValueEnum)]`.

mod expand;
mod model;
mod value_enum;

use proc_macro::TokenStream;

/// Generates CLI arguments, environment mappings, TOML parsing and `--set`
/// resolution from one settings struct.
#[proc_macro_derive(AgentConfig, attributes(config))]
pub fn derive(derive_input: TokenStream) -> TokenStream {
    let derive_input = syn::parse_macro_input!(derive_input as syn::DeriveInput);

    match model::Schema::parse(derive_input).and_then(|schema| schema.expand()) {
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
#[proc_macro_derive(AgentValueEnum, attributes(value))]
pub fn value_enum(derive_input: TokenStream) -> TokenStream {
    let derive_input = syn::parse_macro_input!(derive_input as syn::DeriveInput);

    match value_enum::expand(derive_input) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}
