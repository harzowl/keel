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
            .core
            .docs
            .split("\n\n")
            .next()
            .unwrap_or_default()
            .trim()
            .to_string();

        if self.flags.required {
            text.push_str("\n\nRequired.");
        }

        if let Some(default) = &self.fallback.default_text {
            text.push_str(&format!("\n\nDefault: {default}."));
        }

        text
    }

    /// Builds the `FieldMeta` entry that the reference and uniqueness check read.
    pub(super) fn meta(&self) -> TokenStream {
        let span = self.core.ident.span();
        let key = &self.core.key;
        let docs = LitStr::new(&self.core.docs, span);
        let long = option_lit(self.cli.long.as_deref(), span);
        let env = option_lit(self.cli.env.as_deref(), span);
        let legacy_field = option_lit(self.cli.legacy_field.as_deref(), span);
        let conflicts = self
            .flags
            .conflicts
            .iter()
            .map(|name| LitStr::new(name, span))
            .collect::<Vec<_>>();
        let default = option_lit(self.fallback.default_text.as_deref(), span);
        let short = short_value(self.cli.short);
        let required = self.flags.required;
        let config = self.flags.config;
        let implicit = self.fallback.implicit.is_some();
        let switch = self.flags.boolean;
        let values = if self.flags.value_enum {
            let inner = &self.core.inner;

            quote!(#inner::VALUES)
        } else {
            quote!(&[])
        };
        let ui = ui_tokens(self.ui.control);
        let range = range_tokens(self.ui.range, span);
        let format = format_tokens(self.ui.format);
        let in_ui = field_in_ui_tokens(self.ui.in_ui.as_ref(), span);

        quote!(::keel_tools::config::FieldMeta {
            binding: ::keel_tools::config::FieldBinding {
                key: #key,
                long: #long,
                short: #short,
                env: #env,
                legacy_field: #legacy_field,
            },
            behavior: ::keel_tools::config::FieldBehavior {
                config: #config,
                required: #required,
                implicit: #implicit,
                switch: #switch,
                conflicts: &[#(#conflicts),*],
            },
            documentation: ::keel_tools::config::FieldDocumentation {
                docs: #docs,
                default: #default,
                values: #values,
            },
            in_app: ::keel_tools::config::FieldUi {
                control: #ui,
                range: #range,
                format: #format,
                placement: #in_ui,
            },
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
            ::keel_tools::config::clap::builder::ValueParser::new(
                ::keel_tools::config::clap::builder::EnumValueParser::<#inner>::new()
            )
        }
    } else {
        quote!(::keel_tools::config::clap::value_parser!(#inner))
    }
}

/// Builds an `Option<UiFormat>` metadata expression.
fn format_tokens(format: Option<UiFormat>) -> TokenStream {
    match format {
        Some(UiFormat::Number) => quote!(Some(::keel_tools::config::UiFormat::Number)),
        Some(UiFormat::Clock) => quote!(Some(::keel_tools::config::UiFormat::Clock)),
        None => quote!(None),
    }
}
