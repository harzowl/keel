//! Build resolution tokens with source attribution and audit recording.

use proc_macro2::TokenStream;
use quote::quote;
use syn::LitStr;

use super::{
    CliSource, Leaf, SourceTokens, cli_source, env_source, file_source, resolved_value, set_source,
};

/// One condition and source expression checked in precedence order.
struct SourceCheck {
    /// Condition deciding whether this source supplied a value.
    condition: TokenStream,

    /// Assignment source expression recorded when the condition holds.
    source: TokenStream,
}

impl Leaf {
    /// OR-chains sources in precedence order and records the winning source.
    pub(super) fn resolve(&self) -> TokenStream {
        let ident = &self.core.ident;
        let key = &self.core.key;
        let secret = self.flags.secret;
        let mut tokens = vec![quote! {
            let id = format!("{path}{}", #key);
        }];
        let mut sources = Vec::new();

        bindings(self, &mut tokens, &mut sources);

        let source_expr = source_expression(source_checks(self));

        tokens.push(quote! {
            let assignment_source = #source_expr;
        });

        let combined_source = sources
            .into_iter()
            .reduce(|left, right| quote!(#left.or(#right)))
            .expect("every leaf has at least one source");
        let resolved_source = resolved_value(self, &combined_source);

        tokens.push(quote! {
            let #ident = #resolved_source;
            let audit_value = if #secret {
                "[redacted]".to_owned()
            } else {
                format!("{:?}", #ident)
            };
            audit.record(id.clone(), audit_value, assignment_source, #secret);
        });

        quote!(#(#tokens)*)
    }
}

/// Pushes every source binding and its option token in precedence order.
fn bindings(leaf: &Leaf, tokens: &mut Vec<TokenStream>, sources: &mut Vec<TokenStream>) {
    if leaf.flags.config {
        let SourceTokens { binding, source } = set_source(leaf);
        tokens.push(binding);
        sources.push(source);
    }

    if leaf.cli.cli {
        let CliSource {
            binding,
            conflict,
            source,
        } = cli_source(leaf);
        tokens.push(binding);

        if let Some(conflict) = conflict {
            tokens.push(conflict);
        }

        sources.push(source);
    }

    if leaf.cli.env.is_some() && !leaf.cli.cli {
        let SourceTokens { binding, source } = env_source(leaf);
        tokens.push(binding);
        sources.push(source);
    }

    if leaf.flags.config {
        let SourceTokens { binding, source } = file_source(leaf);
        tokens.push(binding);
        sources.push(source);
    }
}

/// Builds source-detection entries in precedence order.
fn source_checks(leaf: &Leaf) -> Vec<SourceCheck> {
    let mut checks = Vec::new();

    if leaf.flags.config {
        checks.push(source_check(
            quote!(set.is_some()),
            quote!(::repo_tools::config::AssignmentSource::Set),
        ));
    }

    if leaf.cli.cli
        && let Some(source) = cli_source_expr(leaf)
    {
        checks.push(source_check(quote!(cli.is_some()), source));
    }

    if leaf.cli.env.is_some()
        && !leaf.cli.cli
        && let Some(source) = env_source_expr(leaf)
    {
        checks.push(source_check(quote!(env_value.is_some()), source));
    }

    if leaf.flags.config {
        checks.push(source_check(
            quote!(file_value.is_some()),
            quote! {
                ::repo_tools::config::AssignmentSource::Toml {
                    path: config_path.to_path_buf(),
                    key: id.clone(),
                }
            },
        ));
    }

    checks
}

/// Builds one condition and source-expression check.
fn source_check(condition: TokenStream, source: TokenStream) -> SourceCheck {
    SourceCheck { condition, source }
}

/// Builds the dedicated-option or environment source for a CLI field.
fn cli_source_expr(leaf: &Leaf) -> Option<TokenStream> {
    let lit_long = leaf.cli.long.as_ref()?;
    let long = LitStr::new(lit_long, leaf.core.ident.span());

    if let Some(env) = leaf.cli.env.as_ref() {
        let env = LitStr::new(env, leaf.core.ident.span());

        return Some(cli_env_source(&long, &env));
    }

    Some(cli_option_source(&long))
}

/// Builds the source expression for a CLI field that also accepts an env alias.
fn cli_env_source(long: &LitStr, env: &LitStr) -> TokenStream {
    quote! {
        if matches.value_source(&id)
            == Some(::repo_tools::config::clap::parser::ValueSource::EnvVariable)
        {
            ::repo_tools::config::AssignmentSource::Environment {
                name: format!("{env_prefix}{}", #env),
            }
        } else {
            ::repo_tools::config::AssignmentSource::DedicatedOption {
                option: format!("--{}", #long),
            }
        }
    }
}

/// Builds the dedicated-option source expression for one long option.
fn cli_option_source(long: &LitStr) -> TokenStream {
    quote! {
        ::repo_tools::config::AssignmentSource::DedicatedOption {
            option: format!("--{}", #long),
        }
    }
}

/// Builds the environment source for an environment-only field.
fn env_source_expr(leaf: &Leaf) -> Option<TokenStream> {
    let env = leaf.cli.env.as_ref()?;
    let env = LitStr::new(env, leaf.core.ident.span());

    Some(quote! {
        ::repo_tools::config::AssignmentSource::Environment {
            name: format!("{env_prefix}{}", #env),
        }
    })
}

/// Folds source checks into a default fallback expression.
fn source_expression(checks: Vec<SourceCheck>) -> TokenStream {
    let mut source_expr = quote!(::repo_tools::config::AssignmentSource::Default);

    for SourceCheck { condition, source } in checks.into_iter().rev() {
        source_expr = quote! {
            if #condition {
                #source
            } else {
                #source_expr
            }
        };
    }

    source_expr
}
