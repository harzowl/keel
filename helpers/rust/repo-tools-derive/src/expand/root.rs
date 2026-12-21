//! Generate the root command, loader, documentation and schema validation.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Ident, LitStr};

use crate::model::Schema;

/// Builds the unique check, `SECTIONS`, `markdown`, `command` and the loaders.
pub(crate) fn expand_root(
    name: &Ident,
    schema: &Schema,
    file_name: &Ident,
    sections: &[&TokenStream],
) -> syn::Result<TokenStream> {
    let prefix = schema
        .prefix
        .as_ref()
        .ok_or_else(|| syn::Error::new_spanned(name, "root needs a prefix"))?;
    let file = schema
        .file
        .as_ref()
        .ok_or_else(|| syn::Error::new_spanned(name, "root needs a file name"))?;
    let title = schema.title.as_deref().unwrap_or(prefix);
    let app = schema.app.clone().unwrap_or_else(|| title.to_lowercase());
    let env_prefix = format!("{prefix}_");
    let file = LitStr::new(file, proc_macro2::Span::call_site());
    let title = LitStr::new(title, proc_macro2::Span::call_site());
    let app = LitStr::new(&app, proc_macro2::Span::call_site());
    let env_prefix = LitStr::new(&env_prefix, proc_macro2::Span::call_site());
    let command = command_fn(&env_prefix, &app);
    let load = load_fn();
    let load_trait = load_trait(name, file_name, &file, &app, &env_prefix);
    let documentation = documentation(&title, &env_prefix, &file, &app, sections);

    Ok(quote! {
        const _: () = {
            let mut fields = [None; 256];
            let mut len = 0;
            #name::collect_fields(&mut fields, &mut len);
            ::repo_tools::config::validate_unique(&fields, len);
        };

        impl #name {
            #documentation
            #command
            #load
        }

        #load_trait
    })
}

/// Builds the generated reference metadata and renderer.
fn documentation(
    title: &LitStr,
    prefix: &LitStr,
    file: &LitStr,
    app: &LitStr,
    sections: &[&TokenStream],
) -> TokenStream {
    quote! {
        /// Sections in declaration order, used by the generated reference.
        pub const SECTIONS: &'static [::repo_tools::config::SectionMeta] = &[
            #(#sections),*
        ];

        /// Renders the end-user reference from this schema.
        #[must_use]
        pub fn markdown() -> String {
            ::repo_tools::config::render_markdown(#title, #prefix, #file, #app, Self::SECTIONS)
        }
    }
}

/// Builds `command`, adding `--config` and `--set` on top of the field flags.
fn command_fn(env_prefix: &LitStr, app: &LitStr) -> TokenStream {
    quote! {
        /// Builds the clap command for these settings.
        #[must_use]
        pub fn command() -> ::repo_tools::config::clap::Command {
            let mut command = ::repo_tools::config::clap::Command::new(#app)
                .version(env!("CARGO_PKG_VERSION"))
                .color(::repo_tools::config::clap::ColorChoice::Auto);
            command = Self::add_args(command, "", #env_prefix);
            command
                .arg(
                    ::repo_tools::config::clap::Arg::new("config")
                        .long("config")
                        .short('c')
                        .env(format!("{}CONFIG", #env_prefix))
                        .hide_env_values(true)
                        .value_name("FILE")
                        .value_parser(::repo_tools::config::clap::value_parser!(
                            ::std::path::PathBuf
                        ))
                        .help("TOML config file. Defaults to the platform config directory."),
                )
                .arg(
                    ::repo_tools::config::clap::Arg::new("set")
                        .long("set")
                        .value_name("KEY=VALUE")
                        .action(::repo_tools::config::clap::ArgAction::Append)
                        .value_parser(::repo_tools::config::clap::value_parser!(String))
                        .help("Set one setting as section.field=value. Conflicts with a dedicated option."),
                )
        }
    }
}

/// Builds `try_load_from` (rewrite `--set`, parse, read TOML, merge), `load`
/// and the configuration builder entry point.
fn load_fn() -> TokenStream {
    quote! {
        /// Parses settings from explicit arguments instead of the process arguments.
        pub fn try_load_from(
            args: impl IntoIterator<Item = impl Into<std::ffi::OsString>>,
        ) -> Result<Self, ::repo_tools::config::ConfigError> {
            Self::try_load_from_with_audit(args).map(|loaded| loaded.values.settings)
        }

        /// Parses settings and returns the assignment audit trail.
        pub fn try_load_from_with_audit(
            args: impl IntoIterator<Item = impl Into<std::ffi::OsString>>,
        ) -> Result<
            ::repo_tools::config::SettingsLoad<Self>,
            ::repo_tools::config::ConfigError,
        > {
            <Self as ::repo_tools::config::LoadSettings>::load_from_options(
                args.into_iter().map(Into::into).collect(),
                &::repo_tools::config::LoadOptions::default(),
            )
        }

        /// Loads settings from the process arguments.
        pub fn load() -> Result<Self, ::repo_tools::config::ConfigError> {
            Self::try_load_from(std::env::args_os())
        }

        /// Creates a builder that can configure trace support and default-file generation.
        #[must_use]
        pub fn builder() -> ::repo_tools::config::ConfigBuilder<Self> {
            ::repo_tools::config::ConfigBuilder::new()
        }
    }
}

/// Builds the `LoadSettings` implementation for a derived root.
pub(crate) fn load_trait(
    name: &Ident,
    file_name: &Ident,
    file: &LitStr,
    app: &LitStr,
    env_prefix: &LitStr,
) -> TokenStream {
    let body = load_trait_body(file_name, file, app, env_prefix);

    quote! {
        impl ::repo_tools::config::LoadSettings for #name {
            fn load_from_options(
                args: Vec<std::ffi::OsString>,
                options: &::repo_tools::config::LoadOptions,
            ) -> Result<
                ::repo_tools::config::SettingsLoad<Self>,
                ::repo_tools::config::ConfigError,
            > {
                #body
            }
        }
    }
}

/// Builds the body tokens for `load_from_options` without extra wrapper nesting.
fn load_trait_body(
    file_name: &Ident,
    file: &LitStr,
    app: &LitStr,
    env_prefix: &LitStr,
) -> TokenStream {
    quote! {
        let mut targets = Vec::new();
        Self::collect_set_targets("", &mut targets);
        let args = ::repo_tools::config::apply_set_args(args, &targets)?;
        let matches = Self::command()
            .try_get_matches_from(args)
            .map_err(|source| ::repo_tools::config::ConfigError::Cli { source })?;
        let config = matches.get_one::<std::path::PathBuf>("config").cloned();
        let explicit = config.is_some();
        let config_path = config.unwrap_or_else(|| ::repo_tools::config::default_config_path(#app, #file));
        let mut audit = ::repo_tools::config::ConfigAudit::new();
        let text = ::repo_tools::config::read_config(&config_path, explicit)?;
        let file = match text.as_deref() {
            Some(text) => Some(::repo_tools::config::parse_config::<#file_name>(
                text,
                &config_path,
                &targets,
            )?),
            None => None,
        };
        let settings = Self::resolve(
            &matches,
            file,
            "",
            &config_path,
            #env_prefix,
            &mut audit,
        )?;
        if !explicit && options.write_default_config {
            ::repo_tools::config::write_missing_config::<Self>(
                &config_path, text.as_deref(), Self::SECTIONS, &mut audit,
            )?;
        }
        Ok(::repo_tools::config::SettingsLoad {
            values: ::repo_tools::config::SettingsValues { settings },
            audit,
        })
    }
}
