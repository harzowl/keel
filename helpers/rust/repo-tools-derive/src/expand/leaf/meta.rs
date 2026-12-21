//! Help and metadata helpers for one leaf.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{LitStr, Type};

use super::super::{field_in_ui_tokens, range_tokens, ui_tokens};
use super::{Leaf, short_value};
use crate::model::UiFormat;

impl Leaf {
    /// Returns the short help text: the first paragraph plus required/default facts.
    pub(super) fn help_text(&self) -> String {
        let mut text = self
            .docs
            .split("\n\n")
            .next()
            .unwrap_or_default()
            .trim()
            .to_string();

        if self.required {
            text.push_str("\n\nRequired.");
        }

        if let Some(default) = &self.default_text {
            text.push_str(&format!("\n\nDefault: {default}."));
        }

        text
    }

    /// Builds the `FieldMeta` entry that the reference and uniqueness check read.
    pub(super) fn meta(&self) -> TokenStream {
        let key = &self.key;
        let docs = LitStr::new(&self.docs, self.ident.span());
        let long = option_lit(self.long.as_deref(), self.ident.span());
        let env = option_lit(self.env.as_deref(), self.ident.span());
        let legacy_field = option_lit(self.legacy_field.as_deref(), self.ident.span());
        let conflicts = self
            .conflicts
            .iter()
            .map(|name| LitStr::new(name, self.ident.span()))
            .collect::<Vec<_>>();
        let default = option_lit(self.default_text.as_deref(), self.ident.span());
        let short = short_value(self.short);
        let required = self.required;
        let config = self.config;
        let implicit = self.implicit.is_some();
        let values = if self.value_enum {
            let inner = &self.inner;

            quote!(#inner::VALUES)
        } else {
            quote!(&[])
        };
        let ui = ui_tokens(self.ui);
        let range = range_tokens(self.range, self.ident.span());
        let format = format_tokens(self.format);
        let in_ui = field_in_ui_tokens(self.in_ui.as_ref(), self.ident.span());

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

/// Builds an `Option<UiFormat>` metadata expression.
fn format_tokens(format: Option<UiFormat>) -> TokenStream {
    match format {
        Some(UiFormat::Number) => quote!(Some(::repo_tools::config::UiFormat::Number)),
        Some(UiFormat::Clock) => quote!(Some(::repo_tools::config::UiFormat::Clock)),
        None => quote!(None),
    }
}
