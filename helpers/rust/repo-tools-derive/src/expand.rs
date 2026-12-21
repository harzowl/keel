//! Generate arguments, TOML structs and resolution code.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Ident, LitStr};

mod leaf;
mod root;
mod runtime;

use crate::model::{Field, FieldKind, Schema, UiAttr, UiKind, UiRange};

/// One field's generated pieces, assembled into a single impl by `expand`.
struct FieldPart {
    /// TOML field declaration; empty when the field opted out of the file.
    file: TokenStream,

    /// Clap argument statements or section recursion.
    arg: TokenStream,

    /// Resolution binding for this field.
    resolve: TokenStream,

    /// Expression used to build a value in generated `Self { ... }`.
    ///
    /// The expression is evaluated during resolution before struct construction.
    value: TokenStream,

    /// `--set` target or nested target recursion.
    target: TokenStream,

    /// Const collection or nested collection recursion.
    collect: TokenStream,

    /// Optional leaf metadata.
    meta: Option<TokenStream>,

    /// Optional section metadata.
    section_meta: Option<TokenStream>,

    /// Statement writing this field into a default TOML document.
    default_doc: TokenStream,
}

impl Schema {
    /// Emits the hidden TOML struct, the inherent helpers and, for a root, the
    /// command and loaders.
    pub(crate) fn expand(self) -> syn::Result<TokenStream> {
        let name = &self.name;
        let file_name = format_ident!("__SettingsSchema{}File", name);
        let parts = self
            .fields
            .iter()
            .map(field_part)
            .collect::<syn::Result<Vec<_>>>()?;
        let file_fields = parts
            .iter()
            .filter(|part| !part.file.is_empty())
            .map(|part| &part.file);
        let cli = add_args(&parts);
        let resolve = resolve(&self, &parts, &file_name);
        let collect = collect_targets(&parts);
        let collect_fields = collect_const_fields(&parts);
        let meta = field_meta(&parts);
        let accessors = self.accessors();
        let default = self.default_impl();
        let sections = parts
            .iter()
            .filter_map(|part| part.section_meta.as_ref())
            .collect::<Vec<_>>();
        let default_document = default_document(name, &parts);
        let child_sections = if self.prefix.is_none() {
            quote! {
                #[doc(hidden)]
                pub(crate) const CHILD_SECTIONS: &'static [::repo_tools::config::SectionMeta] = &[
                    #(#sections),*
                ];
            }
        } else {
            TokenStream::new()
        };
        let root = if self.prefix.is_some() {
            Some(root::expand_root(name, &self, &file_name, &sections)?)
        } else {
            None
        };

        Ok(quote! {
            #[doc(hidden)]
            #[derive(Clone, ::repo_tools::config::serde::Deserialize, Default)]
            #[serde(default, deny_unknown_fields)]
            pub(crate) struct #file_name {
                #(#file_fields,)*
            }

            impl #name {
                #meta
                #cli
                #resolve
                #collect
                #collect_fields
                #child_sections
            }

            #accessors
            #default
            #default_document
            #root
        })
    }
}

/// Splits a field into its generated pieces.
fn field_part(field: &Field) -> syn::Result<FieldPart> {
    match &field.kind {
        FieldKind::Section { section } => {
            Ok(section_part(field, field.attrs.ident.clone(), section))
        }
        FieldKind::Leaf { .. } => FieldPart::leaf(field),
    }
}

/// Builds the pieces for a nested section.
fn section_part(field: &Field, ident: Ident, section: &Ident) -> FieldPart {
    let section_file = file_name(section);
    let key = ident.to_string();
    let key_lit = LitStr::new(&key, field.attrs.ident.span());
    let section_path = format!("{key}.");
    let docs = LitStr::new(&field.attrs.docs.join("\n"), field.attrs.ident.span());
    let in_ui = section_in_ui(field);
    let ui = ui_tokens(field.attrs.ui);
    let range = range_tokens(field.attrs.range, field.attrs.ident.span());

    FieldPart {
        file: quote!(#ident: Option<#section_file>),
        arg: quote! {
            command = #section::add_args(
                command,
                &format!("{path}{}", #section_path),
                env_prefix,
            );
        },
        resolve: quote! {
            let #ident = #section::resolve(
                matches,
                file.as_ref().and_then(|file| file.#ident.clone()),
                &format!("{path}{}", #section_path),
                config_path,
                env_prefix,
                audit,
            )?;
        },
        value: quote!(#ident),
        target: quote! {
            #section::collect_set_targets(&format!("{path}{}", #section_path), out);
        },
        collect: quote! {
            #section::collect_fields(buf, len);
        },
        meta: None,
        section_meta: Some(section_meta_tokens(
            key_lit.clone(),
            docs,
            section,
            in_ui,
            ui,
            range,
        )),
        default_doc: section_default_doc_tokens(section, &ident, key_lit),
    }
}

/// Builds [`repo_tools::config::SectionMeta`] tokens for one nested section.
fn section_meta_tokens(
    key: LitStr,
    docs: LitStr,
    section: &Ident,
    in_ui: TokenStream,
    ui: TokenStream,
    range: TokenStream,
) -> TokenStream {
    quote!(::repo_tools::config::SectionMeta {
        key: #key,
        docs: #docs,
        fields: #section::FIELDS,
        children: #section::CHILD_SECTIONS,
        in_ui: #in_ui,
        ui: #ui,
        range: #range,
    })
}

/// Builds default-document tokens that insert one nested section table.
fn section_default_doc_tokens(section: &Ident, ident: &Ident, key_lit: LitStr) -> TokenStream {
    quote! {
        let mut section = ::repo_tools::config::toml::Table::new();
        <#section as ::repo_tools::config::DefaultDocument>::write_default_document(
            &self.#ident,
            &mut section,
        );
        table.insert(#key_lit.to_owned(), ::repo_tools::config::toml::Value::Table(section));
    }
}

/// Builds the optional section page metadata token.
fn section_in_ui(field: &Field) -> TokenStream {
    match &field.attrs.in_ui {
        Some(UiAttr::Page { label }) => {
            let label = LitStr::new(label, field.attrs.ident.span());

            quote!(Some(#label))
        }
        Some(UiAttr::Hide) | None => quote!(None),
    }
}

/// Builds `add_args`, which collects the flags of this struct and its sections.
fn add_args(parts: &[FieldPart]) -> TokenStream {
    let body = parts.iter().map(|part| &part.arg);

    quote! {
        pub(crate) fn add_args(
            mut command: ::repo_tools::config::clap::Command,
            path: &str,
            env_prefix: &str,
        ) -> ::repo_tools::config::clap::Command {
            #(#body)*
            command
        }
    }
}

/// Builds `resolve`, which merges the sources into `Self`.
fn resolve(schema: &Schema, parts: &[FieldPart], file_name: &Ident) -> TokenStream {
    let body = parts.iter().map(|part| &part.resolve);
    let values = parts.iter().map(|part| &part.value);
    let checks = conflict_checks(schema);

    quote! {
        pub(crate) fn resolve(
            matches: &::repo_tools::config::clap::ArgMatches,
            file: Option<#file_name>,
            path: &str,
            config_path: &::std::path::Path,
            env_prefix: &str,
            audit: &mut ::repo_tools::config::ConfigAudit,
        ) -> Result<Self, ::repo_tools::config::ConfigError> {
            #(#body)*
            #(#checks)*
            Ok(Self { #(#values),* })
        }
    }
}

/// Builds one runtime check for each conflicting sibling pair.
fn conflict_checks(schema: &Schema) -> Vec<TokenStream> {
    let mut checks = Vec::new();

    for (index, field) in schema.fields.iter().enumerate() {
        for target in &field.attrs.conflicts {
            if let Some(check) = conflict_check(schema, index, target) {
                checks.push(check);
            }
        }
    }

    checks
}

/// Builds the runtime check for one conflicting pair when it is first seen.
fn conflict_check(schema: &Schema, index: usize, target: &str) -> Option<TokenStream> {
    let other = schema
        .fields
        .iter()
        .position(|candidate| candidate.attrs.ident == target)?;

    if other <= index {
        return None;
    }

    let field = &schema.fields[index];
    let peer = &schema.fields[other];
    let left = &field.attrs.ident;
    let right = &peer.attrs.ident;
    let left_key = LitStr::new(&field.attrs.ident.to_string(), field.attrs.ident.span());
    let right_key = LitStr::new(&peer.attrs.ident.to_string(), field.attrs.ident.span());

    Some(quote! {
        if #left && #right {
            return Err(::repo_tools::config::ConfigError::Conflict {
                left: format!("{path}{}", #left_key),
                right: format!("{path}{}", #right_key),
            });
        }
    })
}

/// Builds `FIELDS` from leaf metadata; sections publish their own.
fn field_meta(parts: &[FieldPart]) -> TokenStream {
    let entries = parts.iter().filter_map(|part| part.meta.as_ref());
    quote! {
        pub(crate) const FIELDS: &'static [::repo_tools::config::FieldMeta] = &[
            #(#entries),*
        ];

    }
}

/// Builds the default config document writer for one settings struct.
fn default_document(name: &Ident, parts: &[FieldPart]) -> TokenStream {
    let writes = parts.iter().map(|part| &part.default_doc);

    quote! {
        impl ::repo_tools::config::DefaultDocument for #name {
            fn write_default_document(&self, table: &mut ::repo_tools::config::toml::Table) {
                #(#writes)*
            }
        }
    }
}

/// Builds `collect_set_targets`, which pushes every leaf's dotted path.
fn collect_targets(parts: &[FieldPart]) -> TokenStream {
    let body = parts.iter().map(|part| &part.target);

    quote! {
        pub(crate) fn collect_set_targets(path: &str, out: &mut Vec<String>) {
            #(#body)*
        }
    }
}

/// Builds a const function that gathers every leaf, including nested sections.
fn collect_const_fields(parts: &[FieldPart]) -> TokenStream {
    let sections = parts.iter().map(|part| &part.collect);

    quote! {
        #[doc(hidden)]
        pub const fn collect_fields(
            buf: &mut [Option<::repo_tools::config::FieldMeta>],
            len: &mut usize,
        ) {
            let mut index = 0;
            while index < Self::FIELDS.len() {
                ::repo_tools::config::push_field(buf, len, Self::FIELDS[index]);
                index += 1;
            }
            #(#sections)*
        }
    }
}

/// Builds an `Option<UiControl>` metadata expression.
pub(super) fn ui_tokens(ui: Option<UiKind>) -> TokenStream {
    match ui {
        Some(UiKind::Toggle) => quote!(Some(::repo_tools::config::UiControl::Toggle)),
        Some(UiKind::Slider) => quote!(Some(::repo_tools::config::UiControl::Slider)),
        Some(UiKind::Options) => quote!(Some(::repo_tools::config::UiControl::Options)),
        None => quote!(None),
    }
}

/// Builds an `Option<UiRange>` metadata expression.
pub(super) fn range_tokens(range: Option<UiRange>, span: proc_macro2::Span) -> TokenStream {
    match range {
        Some(range) => {
            let min = syn::LitFloat::new(&format!("{:?}", range.min), span);
            let max = syn::LitFloat::new(&format!("{:?}", range.max), span);
            let step = syn::LitFloat::new(&format!("{:?}", range.step), span);

            quote!(Some(::repo_tools::config::UiRange {
                min: #min,
                max: #max,
                step: #step,
            }))
        }
        None => quote!(None),
    }
}

/// Builds an `Option<UiOverride>` metadata expression.
pub(super) fn field_in_ui_tokens(in_ui: Option<&UiAttr>, span: proc_macro2::Span) -> TokenStream {
    match in_ui {
        Some(UiAttr::Hide) => quote!(Some(::repo_tools::config::UiOverride::Hide)),
        Some(UiAttr::Page { label }) => {
            let page = LitStr::new(label, span);

            quote!(Some(::repo_tools::config::UiOverride::Page { page: #page }))
        }
        None => quote!(None),
    }
}

/// Names the hidden `__SettingsSchema...File` struct that mirrors one settings struct.
fn file_name(section: &Ident) -> Ident {
    format_ident!("__SettingsSchema{}File", section)
}
