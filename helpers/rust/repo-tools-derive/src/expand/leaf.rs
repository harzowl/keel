//! Generate one leaf setting.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Expr, Ident, LitChar, LitStr, Type};

mod audit;
mod meta;

use meta::parser;

use super::FieldPart;
use crate::model::{DefaultValue, Field, FieldKind, UiAttr, UiFormat, UiKind, UiRange};

// xtask: exempt struct-fields, container-bag, mixed-fields (config-record): resolved parser leaf metadata feeds every derive generator
/// Resolved leaf facts shared by every code generator for the field.
pub(super) struct Leaf {
    /// Rust field name; the source of `key`, `long` and `env`.
    ident: Ident,

    /// Last segment of the clap id and `--set` path, for example `data_dir`.
    key: String,

    /// Type clap and serde see; the inner type when the field is `Option<T>`.
    inner: Type,

    /// Documentation joined into one string.
    docs: String,

    /// Generated long option, when `cli` is set.
    long: Option<String>,

    /// Generated short option, when `cli` and `short` are set.
    short: Option<char>,

    /// Environment suffix, when `env` is set.
    env: Option<String>,

    /// Whether the field belongs in TOML and `--set`.
    config: bool,

    /// Whether a dedicated flag is generated.
    cli: bool,

    /// Whether the field is `Option<T>`.
    optional: bool,

    /// Whether the value is required after merging.
    required: bool,

    /// Fallback applied when no source supplies a value.
    default: DefaultValue,

    /// Default shown in help and the generated reference.
    default_text: Option<String>,

    /// Whether the type implements `ValueEnum`.
    value_enum: bool,

    /// Value a bare flag resolves to, for example `--trace` meaning all.
    implicit: Option<Expr>,

    /// In-app control kind override.
    ui: Option<UiKind>,

    /// Slider bounds override.
    range: Option<UiRange>,

    /// Slider value format override.
    format: Option<UiFormat>,

    /// In-app page placement override.
    in_ui: Option<UiAttr>,

    /// Original external setting name for generated documentation.
    legacy_field: Option<String>,

    /// Sibling boolean fields that conflict with this one.
    conflicts: Vec<String>,

    /// Whether this field's audit value is redacted.
    secret: bool,
}

impl Leaf {
    /// Reads the leaf facts from a parsed field.
    fn new(field: &Field) -> syn::Result<Self> {
        let FieldKind::Leaf {
            optional,
            inner,
            value_enum,
            implicit,
            required,
            default,
            cli,
            env,
            config,
            default_text,
        } = &field.kind
        else {
            return Err(syn::Error::new_spanned(
                &field.ident,
                "expected a leaf setting",
            ));
        };

        Ok(Self {
            ident: field.ident.clone(),
            key: field.ident.to_string(),
            inner: (**inner).clone(),
            docs: field.docs.join("\n"),
            long: cli.then(|| long_name(&field.ident)),
            short: field.short,
            env: env.then(|| env_name(&field.ident)),
            config: *config,
            cli: *cli,
            optional: *optional,
            required: *required,
            default: (**default).clone(),
            default_text: default_text.clone(),
            value_enum: *value_enum,
            implicit: implicit.as_deref().cloned(),
            ui: field.ui,
            range: field.range,
            format: field.format,
            in_ui: field.in_ui.clone(),
            legacy_field: field.legacy_field.clone(),
            conflicts: field.conflicts.clone(),
            secret: field.secret,
        })
    }
}

impl FieldPart {
    /// Builds the pieces for a leaf.
    pub(super) fn leaf(field: &Field) -> syn::Result<Self> {
        let leaf = Leaf::new(field)?;
        let ident = &leaf.ident;
        let key = leaf.key.clone();
        let arg = leaf_arg(&leaf);
        let resolve = leaf.resolve();
        let target = if leaf.config {
            quote! { out.push(format!("{path}{}", #key)); }
        } else {
            TokenStream::new()
        };
        let file = if leaf.config {
            let inner = &leaf.inner;

            quote!(#ident: Option<#inner>)
        } else {
            TokenStream::new()
        };

        Ok(Self {
            file,
            arg,
            resolve,
            value: quote!(#ident),
            target,
            collect: TokenStream::new(),
            meta: Some(leaf.meta()),
            section_meta: None,
            default_doc: default_doc_for(&leaf),
        })
    }
}

/// Builds the compiled-default write for this leaf when it belongs in TOML.
fn default_doc_for(leaf: &Leaf) -> TokenStream {
    if !leaf.config {
        return TokenStream::new();
    }

    let ident = &leaf.ident;
    let key = LitStr::new(&leaf.key, leaf.ident.span());

    quote! {
        ::repo_tools::config::insert_default_value(table, #key, &self.#ident);
    }
}

/// Adds up to three arguments: the visible flag, a hidden env alias and `--set`.
fn leaf_arg(leaf: &Leaf) -> TokenStream {
    let mut args = Vec::new();

    if leaf.cli {
        args.push(visible_arg(leaf));
    }

    if leaf.env.is_some() && !leaf.cli {
        args.push(env_arg(leaf));
    }

    if leaf.config {
        args.push(set_arg(leaf));
    }

    quote!(#(#args)*)
}

/// Builds the visible dedicated option.
fn visible_arg(leaf: &Leaf) -> TokenStream {
    let key = &leaf.key;
    let long = leaf.long.as_ref().expect("cli implies a long option");
    let value_name = value_name(&leaf.key);
    let help = LitStr::new(&leaf.help_text(), leaf.ident.span());
    let parser = parser(&leaf.inner, leaf.value_enum);
    let short = short_assign(leaf.short);
    let env = leaf.env.as_ref().map(|env| {
        quote! {
            arg = arg
                .env(format!("{env_prefix}{}", #env))
                .hide_env_values(true);
        }
    });
    let implicit = leaf.implicit.as_ref().map(implicit_arg);

    quote! {
        let id = format!("{path}{}", #key);
        let mut arg = ::repo_tools::config::clap::Arg::new(
            ::repo_tools::config::clap::builder::Str::from(id),
        )
            .long(#long)
            .value_name(#value_name)
            .help(#help)
            .value_parser(#parser);
        #short
        #env
        #implicit
        command = command.arg(arg);
    }
}

/// Builds a hidden environment-only argument.
fn env_arg(leaf: &Leaf) -> TokenStream {
    let key = &leaf.key;
    let env = leaf.env.as_ref().expect("checked by the caller");
    let parser = parser(&leaf.inner, leaf.value_enum);

    quote! {
        let env_id = format!("env.{path}{}", #key);
        let env_arg = ::repo_tools::config::clap::Arg::new(
            ::repo_tools::config::clap::builder::Str::from(env_id),
        )
            .long(format!("env.{path}{}", #key))
            .env(format!("{env_prefix}{}", #env))
            .hide_env_values(true)
            .hide(true)
            .value_parser(#parser);
        command = command.arg(env_arg);
    }
}

/// Builds a hidden argument used by `--set`.
fn set_arg(leaf: &Leaf) -> TokenStream {
    let key = &leaf.key;
    let value_name = value_name(&leaf.key);
    let parser = parser(&leaf.inner, leaf.value_enum);

    quote! {
        let set_id = format!("set.{path}{}", #key);
        let set_arg = ::repo_tools::config::clap::Arg::new(
            ::repo_tools::config::clap::builder::Str::from(set_id),
        )
            .long(format!("set.{path}{}", #key))
            .hide(true)
            .value_name(#value_name)
            .value_parser(#parser);
        command = command.arg(set_arg);
    }
}

/// Binding tokens and source expression for one resolved setting source.
struct SourceTokens {
    /// Token sequence that reads the parsed source value.
    binding: TokenStream,

    /// Expression referring to the bound value.
    source: TokenStream,
}

/// Binding, optional conflict guard and source for a dedicated option field.
struct CliSource {
    /// Token sequence that reads the parsed option value.
    binding: TokenStream,

    /// Conflict check emitted when both `--set` and the option are supplied.
    conflict: Option<TokenStream>,

    /// Expression referring to the bound option value.
    source: TokenStream,
}

/// Builds the `--set` binding.
fn set_source(leaf: &Leaf) -> SourceTokens {
    let key = &leaf.key;
    let inner = &leaf.inner;

    SourceTokens {
        binding: quote! {
            let set_id = format!("set.{path}{}", #key);
            let set = matches.get_one::<#inner>(&set_id).cloned();
        },
        source: quote!(set),
    }
}

/// Builds the dedicated-option binding and its conflict check.
fn cli_source(leaf: &Leaf) -> CliSource {
    let inner = &leaf.inner;
    let binding = quote! {
        let cli = matches.get_one::<#inner>(&id).cloned();
    };

    if !leaf.config {
        return CliSource {
            binding,
            conflict: None,
            source: quote!(cli),
        };
    }

    let long = leaf
        .long
        .as_ref()
        .map(|long| LitStr::new(long, leaf.ident.span()));
    let conflict = quote! {
        if set.is_some()
            && matches.value_source(&id)
                == Some(::repo_tools::config::clap::parser::ValueSource::CommandLine)
        {
            return Err(::repo_tools::config::ConfigError::SetConflicts {
                path: id.clone(),
                option: #long,
            });
        }
    };

    CliSource {
        binding,
        conflict: Some(conflict),
        source: quote!(cli),
    }
}

/// Builds the environment-only binding.
fn env_source(leaf: &Leaf) -> SourceTokens {
    let key = &leaf.key;
    let inner = &leaf.inner;

    SourceTokens {
        binding: quote! {
            let env_id = format!("env.{path}{}", #key);
            let env_value = matches.get_one::<#inner>(&env_id).cloned();
        },
        source: quote!(env_value),
    }
}

/// Builds the TOML fallback.
fn file_source(leaf: &Leaf) -> SourceTokens {
    let ident = &leaf.ident;

    SourceTokens {
        binding: quote! {
            let file_value = file
                .as_ref()
                .and_then(|file| file.#ident.clone());
        },
        source: quote!(file_value),
    }
}

/// Applies the optional/required/default rules to a source expression.
fn resolved_value(leaf: &Leaf, value: &TokenStream) -> TokenStream {
    if leaf.optional {
        return quote!(#value);
    }

    if leaf.required {
        return quote!(
            #value.ok_or_else(|| ::repo_tools::config::ConfigError::Missing { key: id.clone() })?
        );
    }

    match &leaf.default {
        DefaultValue::Default => quote!(#value.unwrap_or_default()),
        DefaultValue::Expr { value: expr } => quote!(#value.unwrap_or(#expr)),
        DefaultValue::None => quote!(#value.expect("macro validated the field")),
    }
}

/// Makes the flag take zero or one value and default to the expression's display text.
fn implicit_arg(value: &Expr) -> TokenStream {
    quote! {
        arg = arg
            .num_args(0..=1)
            .default_missing_value((#value).to_string());
    }
}

/// Adds `.short(c)` to the clap argument when a short exists.
fn short_assign(short: Option<char>) -> TokenStream {
    match short_char(short) {
        Some(short) => quote!(arg = arg.short(#short);),
        None => TokenStream::new(),
    }
}

/// Wraps the short in `Some` for `FieldMeta.short`.
fn short_value(short: Option<char>) -> TokenStream {
    match short_char(short) {
        Some(short) => quote!(Some(#short)),
        None => quote!(None),
    }
}

/// Converts the char into a literal for quoting into generated code.
fn short_char(short: Option<char>) -> Option<LitChar> {
    short.map(|short| LitChar::new(short, proc_macro2::Span::call_site()))
}

/// Replaces underscores with dashes for the long flag.
fn long_name(ident: &Ident) -> String {
    ident.to_string().replace('_', "-")
}

/// Uppercases the field name; the root prefix is prepended later.
fn env_name(ident: &Ident) -> String {
    ident.to_string().to_uppercase()
}

/// Upper-snake placeholder used in help and generated headings.
fn value_name(key: &str) -> String {
    key.to_uppercase().replace('-', "_")
}
