//! Help and metadata helpers for one leaf.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{LitStr, Type};

use super::super::{field_in_ui_tokens, range_tokens, ui_tokens};
use super::{Leaf, short_value};
use crate::model::UiFormat;

/// Returns the short help text: the first paragraph plus required/default facts.
pub(super) fn help_text(leaf: &Leaf) -> String {
    let mut text = leaf
        .docs
        .split("\n\n")
        .next()
        .unwrap_or_default()
        .trim()
        .to_string();

    if leaf.required {
        text.push_str("\n\nRequired.");
    }

    if let Some(default) = &leaf.default_text {
        text.push_str(&format!("\n\nDefault: {default}."));
    }

    text
}

/// Returns a literal option for generated metadata.
pub(super) fn option_lit(value: Option<&str>, span: proc_macro2::Span) -> TokenStream {
    match value {
        Some(value) => {
            let value = LitStr::new(value, span);

            quote!(Some(#value))
        }
        None => quote!(None),
    }
}

/// Enum types need the explicit `EnumValueParser`; other types use `value_parser!`.
pub(super) fn parser(inner: &Type, value_enum: bool) -> TokenStream {
    if value_enum {
        quote! {
            ::repo_tools::config::clap::builder::ValueParser::new(
                ::repo_tools::config::clap::builder::EnumValueParser::<#inner>::new()
            )
        }
    } else {
        quote!(::repo_tools::config::clap::value_parser!(#inner))
    }
}

/// Builds the `FieldMeta` entry that the reference and uniqueness check read.
pub(super) fn leaf_meta(leaf: &Leaf) -> TokenStream {
    let key = &leaf.key;
    let docs = LitStr::new(&leaf.docs, leaf.ident.span());
    let long = option_lit(leaf.long.as_deref(), leaf.ident.span());
    let env = option_lit(leaf.env.as_deref(), leaf.ident.span());
    let legacy_field = option_lit(leaf.legacy_field.as_deref(), leaf.ident.span());
    let conflicts = leaf
        .conflicts
        .iter()
        .map(|name| LitStr::new(name, leaf.ident.span()))
        .collect::<Vec<_>>();
    let default = option_lit(leaf.default_text.as_deref(), leaf.ident.span());
    let short = short_value(leaf.short);
    let required = leaf.required;
    let config = leaf.config;
    let implicit = leaf.implicit.is_some();
    let values = if leaf.value_enum {
        let inner = &leaf.inner;

        quote!(#inner::VALUES)
    } else {
        quote!(&[])
    };
    let ui = ui_tokens(leaf.ui);
    let range = range_tokens(leaf.range, leaf.ident.span());
    let format = format_tokens(leaf.format);
    let in_ui = field_in_ui_tokens(leaf.in_ui.as_ref(), leaf.ident.span());

    quote!(::repo_tools::config::FieldMeta {
        key: #key,
        long: #long,
        short: #short,
        env: #env,
        legacy_field: #legacy_field,
        conflicts: &[#(#conflicts),*],
        docs: #docs,
        required: #required,
        default: #default,
        values: #values,
        config: #config,
        implicit: #implicit,
        ui: #ui,
        range: #range,
        format: #format,
        in_ui: #in_ui,
    })
}

/// Builds an `Option<UiFormat>` metadata expression.
fn format_tokens(format: Option<UiFormat>) -> TokenStream {
    match format {
        Some(UiFormat::Number) => quote!(Some(::repo_tools::config::UiFormat::Number)),
        Some(UiFormat::Clock) => quote!(Some(::repo_tools::config::UiFormat::Clock)),
        None => quote!(None),
    }
}
