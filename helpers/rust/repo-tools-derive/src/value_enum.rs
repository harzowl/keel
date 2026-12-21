//! Derive a documented `ValueEnum`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, Ident, LitStr};

use crate::model::{docs_for, kebab_value};

/// One documented enum variant.
struct Variant {
    /// Source identifier whose name derives the kebab-case spelling.
    ident: Ident,

    /// Kebab-case spelling written in TOML and on the command line.
    spelling: LitStr,

    /// Optional UI label from `#[value(label = "...")]`.
    label: Option<LitStr>,

    /// Help text from the variant doc comment.
    help: LitStr,
}

/// Emits `VALUES`, `ValueEnum`, `Display`, `FromStr` and `Deserialize` for one enum.
pub(crate) fn expand(derive_input: DeriveInput) -> syn::Result<TokenStream> {
    let name = &derive_input.ident;
    let variants = parse(&derive_input)?;
    let values = values_const(name, &variants);
    let value_enum = value_enum_impl(name, &variants);
    let display = display_impl(name, &variants);
    let from_str = from_str_impl(name, &variants);
    let deserialize = deserialize_impl(name, &variants);
    let serialize = serialize_impl(name);

    Ok(quote! {
        #values
        #value_enum
        #display
        #from_str
        #deserialize
        #serialize
    })
}

/// Parses and validates the enum variants.
fn parse(derive_input: &DeriveInput) -> syn::Result<Vec<Variant>> {
    let name = &derive_input.ident;
    let Data::Enum(enum_data) = &derive_input.data else {
        return Err(syn::Error::new_spanned(
            name,
            "settings values must be an enum",
        ));
    };
    let mut variants = Vec::new();

    for variant in &enum_data.variants {
        let Fields::Unit = variant.fields else {
            return Err(syn::Error::new_spanned(
                &variant.ident,
                "settings value variants cannot hold data",
            ));
        };

        let docs = docs_for(&variant.attrs, &variant.ident, "enum variant")?;
        let label = parse_label(&variant.attrs)?;
        variants.push(Variant {
            ident: variant.ident.clone(),
            spelling: LitStr::new(&kebab_value(&variant.ident), variant.ident.span()),
            label,
            help: LitStr::new(&docs.join(" "), variant.ident.span()),
        });
    }

    if variants.is_empty() {
        return Err(syn::Error::new_spanned(
            name,
            "settings value enums need at least one variant",
        ));
    }

    Ok(variants)
}

/// Reads optional `#[value(label = "...")]` on a variant.
fn parse_label(attrs: &[syn::Attribute]) -> syn::Result<Option<LitStr>> {
    let mut label = None;

    for attr in attrs {
        if !attr.path().is_ident("value") {
            continue;
        }

        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident("label") {
                return Err(meta.error("expected label = \"...\""));
            }

            if label.is_some() {
                return Err(meta.error("duplicate label"));
            }

            label = Some(meta.value()?.parse::<LitStr>()?);

            Ok(())
        })?;
    }

    Ok(label)
}

/// Builds the metadata constant used by generated reference pages.
fn values_const(name: &Ident, variants: &[Variant]) -> TokenStream {
    let entries = variants.iter().map(|variant| {
        let spelling = &variant.spelling;
        let label = match &variant.label {
            Some(label) => quote!(Some(#label)),
            None => quote!(None),
        };
        let help = &variant.help;
        quote! {
            ::repo_tools::config::ValueMeta {
                name: #spelling,
                label: #label,
                help: #help,
            }
        }
    });

    quote! {
        impl #name {
            /// Spellings the parser accepts, in declaration order, read by `leaf_meta`.
            pub const VALUES: &'static [::repo_tools::config::ValueMeta] = &[
                #(#entries),*
            ];
        }
    }
}

/// Builds the `ValueEnum` impl, pairing each variant with its help text.
fn value_enum_impl(name: &Ident, variants: &[Variant]) -> TokenStream {
    let values = variants.iter().map(|variant| {
        let ident = &variant.ident;

        quote!(Self::#ident)
    });
    let possible = possible_body(variants);

    quote! {
        impl ::repo_tools::config::clap::ValueEnum for #name {
            fn value_variants<'a>() -> &'a [Self]
            where
                Self: 'a,
            {
                &[#(#values),*]
            }

            fn to_possible_value(
                &self,
            ) -> Option<::repo_tools::config::clap::builder::PossibleValue> {
                #possible
            }
        }
    }
}

/// Matches each variant to its `PossibleValue` and help.
fn possible_body(variants: &[Variant]) -> TokenStream {
    let arms = variants.iter().map(|variant| {
        let ident = &variant.ident;
        let spelling = &variant.spelling;
        let help = &variant.help;
        quote! {
            Self::#ident => Some(
                ::repo_tools::config::clap::builder::PossibleValue::new(#spelling).help(#help)
            ),
        }
    });

    quote! {
        match self {
            #(#arms)*
        }
    }
}

/// Builds `Display`, which prints the kebab spelling that `Deserialize` accepts.
fn display_impl(name: &Ident, variants: &[Variant]) -> TokenStream {
    let body = display_body(variants);

    quote! {
        impl ::std::fmt::Display for #name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                #body
            }
        }
    }
}

/// Writes the kebab-case value for each variant.
fn display_body(variants: &[Variant]) -> TokenStream {
    let arms = value_arms(
        variants,
        |variant_ident, spelling| quote!(Self::#variant_ident => f.write_str(#spelling),),
    );

    quote! {
        match self {
            #(#arms)*
        }
    }
}

/// Builds `FromStr`, which parses the same spellings as `Deserialize`.
fn from_str_impl(name: &Ident, variants: &[Variant]) -> TokenStream {
    let body = from_str_body(variants);

    quote! {
        impl ::std::str::FromStr for #name {
            type Err = ::std::string::String;

            fn from_str(spelling: &str) -> ::std::result::Result<Self, Self::Err> {
                #body
            }
        }
    }
}

/// Parses a spelling into its variant and lists the accepted ones on failure.
fn from_str_body(variants: &[Variant]) -> TokenStream {
    let arms = value_arms(
        variants,
        |variant_ident, spelling| quote!(#spelling => Ok(Self::#variant_ident),),
    );
    let values = variants.iter().map(|variant| &variant.spelling);

    quote! {
        match spelling {
            #(#arms)*
            _ => ::std::result::Result::Err(::std::format!(
                "unknown value '{}'; expected one of: {}",
                spelling,
                [#(#values),*].join(", ")
            )),
        }
    }
}

/// Builds the TOML `Deserialize` implementation.
fn deserialize_impl(name: &Ident, variants: &[Variant]) -> TokenStream {
    let body = deserialize_body(variants);

    quote! {
        impl<'de> ::repo_tools::config::serde::Deserialize<'de> for #name {
            fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
            where
                D: ::repo_tools::config::serde::Deserializer<'de>,
            {
                #body
            }
        }
    }
}

/// Accepts only the kebab spellings and rejects everything else.
fn deserialize_body(variants: &[Variant]) -> TokenStream {
    let values = variants.iter().map(|variant| &variant.spelling);

    quote! {
        let spelling = <::std::string::String as ::repo_tools::config::serde::Deserialize<'de>>::deserialize(deserializer)?;

        <Self as ::std::str::FromStr>::from_str(&spelling).map_err(|_| {
            <D::Error as ::repo_tools::config::serde::de::Error>::unknown_variant(
                &spelling,
                &[#(#values),*],
            )
        })
    }
}

/// Maps a variant's name and value into match arms.
fn value_arms(
    variants: &[Variant],
    body: impl Fn(&Ident, &LitStr) -> TokenStream,
) -> Vec<TokenStream> {
    variants
        .iter()
        .map(|variant| body(&variant.ident, &variant.spelling))
        .collect()
}

/// Builds `Serialize`, writing the same kebab spelling as `Display`.
fn serialize_impl(name: &Ident) -> TokenStream {
    quote! {
        impl ::repo_tools::config::serde::Serialize for #name {
            fn serialize<S>(&self, serializer: S) -> ::std::result::Result<S::Ok, S::Error>
            where
                S: ::repo_tools::config::serde::Serializer,
            {
                serializer.serialize_str(&self.to_string())
            }
        }
    }
}
