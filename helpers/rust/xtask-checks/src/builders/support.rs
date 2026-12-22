//! Attribute and type helpers for builder checks.

use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Attribute, Expr, FnArg, Meta, Pat, Receiver, ReceiverKind, ReturnType, Token, Type, Visibility,
};

/// Human-readable explicit-Default message.
pub(super) fn explicit_default_message() -> &'static str {
    "explicit #[builder(default = Default::default())] duplicates the field default; use bare #[builder(default)]"
}

/// Parses the top-level metas of one `#[builder(...)]` attribute.
fn builder_metas(attr: &Attribute) -> Option<Punctuated<Meta, Token![,]>> {
    if !path_ends_with(attr.path(), "builder") {
        return None;
    }

    let Meta::List(list) = &attr.meta else {
        return None;
    };
    let parser = Punctuated::<Meta, Token![,]>::parse_terminated;

    parser.parse2(list.tokens.clone()).ok()
}

/// Finds an explicit `Default::default()` inside a `#[builder(...)]` attribute.
pub(super) fn explicit_default_default(attr: &Attribute) -> Option<proc_macro2::Span> {
    let parsed = builder_metas(attr)?;

    parsed.into_iter().find_map(|meta| {
        let Meta::NameValue(name_value) = meta else {
            return None;
        };

        if path_ends_with(&name_value.path, "default") && is_default_default_call(&name_value.value)
        {
            Some(name_value.span())
        } else {
            None
        }
    })
}

/// Returns whether an expression is an empty `Default::default()` call.
fn is_default_default_call(expr: &Expr) -> bool {
    let Expr::Call(call) = expr else {
        return false;
    };
    let Expr::Path(path) = call.func.as_ref() else {
        return false;
    };
    let segments: Vec<_> = path.path.segments.iter().collect();

    segments.len() >= 2
        && call.args.is_empty()
        && segments[segments.len() - 1].ident == "default"
        && segments[segments.len() - 2].ident == "Default"
}

/// Returns whether a type derives the named trait.
pub(super) fn derives(attrs: &[Attribute], name: &str) -> bool {
    for attr in attrs {
        if !attr.path().is_ident("derive") {
            continue;
        }

        let Meta::List(list) = &attr.meta else {
            continue;
        };
        let parser = Punctuated::<syn::Path, Token![,]>::parse_terminated;

        if let Ok(paths) = parser.parse2(list.tokens.clone())
            && paths.iter().any(|path| path_ends_with(path, name))
        {
            return true;
        }
    }

    false
}

/// Returns whether a path's final segment matches a name.
pub(super) fn path_ends_with(path: &syn::Path, name: &str) -> bool {
    path.segments
        .last()
        .is_some_and(|segment| segment.ident == name)
}

/// Returns whether an item carries a named attribute.
pub(super) fn has_attribute(attrs: &[Attribute], name: &str) -> bool {
    attrs.iter().any(|attr| path_ends_with(attr.path(), name))
}

/// Returns whether visibility is unrestricted public.
pub(super) fn is_public(visibility: &Visibility) -> bool {
    matches!(visibility, Visibility::Public(_))
}

/// Returns the declared type name for an impl self type.
pub(super) fn type_ident(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(path) if path.qself.is_none() => path
            .path
            .segments
            .last()
            .map(|segment| segment.ident.to_string()),
        Type::Group(group) => type_ident(&group.elem),
        Type::Paren(paren) => type_ident(&paren.elem),
        _ => None,
    }
}

/// Returns the method receiver when one is declared.
pub(super) fn receiver(inputs: &Punctuated<FnArg, Token![,]>) -> Option<&Receiver> {
    inputs.iter().find_map(|input| match input {
        FnArg::Receiver(receiver) => Some(receiver),
        FnArg::Typed(_) => None,
    })
}

/// Returns whether a receiver consumes self by value.
pub(super) fn consuming_self(receiver: Option<&Receiver>) -> bool {
    receiver.is_some_and(|receiver| matches!(receiver.kind, ReceiverKind::Value))
}

/// Returns whether the return type is exactly Self.
pub(super) fn returns_self(output: &ReturnType) -> bool {
    let ReturnType::Type(_, ty) = output else {
        return false;
    };

    is_self_type(ty)
}

/// Returns whether the return type wraps Self in Self, Option or Result.
pub(super) fn returns_constructor(output: &ReturnType) -> bool {
    let ReturnType::Type(_, ty) = output else {
        return false;
    };

    constructor_type(ty)
}

/// Returns whether a type is Self, Option<Self> or Result<Self, E>.
fn constructor_type(ty: &Type) -> bool {
    if is_self_type(ty) {
        return true;
    }

    let Type::Path(path) = ty else {
        return false;
    };
    let Some(segment) = path.path.segments.last() else {
        return false;
    };

    if segment.ident != "Option" && segment.ident != "Result" {
        return false;
    }

    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return false;
    };

    arguments
        .args
        .iter()
        .next()
        .is_some_and(|argument| match argument {
            syn::GenericArgument::Type(inner) => constructor_type(inner),
            _ => false,
        })
}

/// Returns whether a type path names Self.
fn is_self_type(ty: &Type) -> bool {
    let Type::Path(path) = ty else {
        return false;
    };

    path.qself.is_none()
        && path.path.segments.len() == 1
        && path
            .path
            .segments
            .first()
            .is_some_and(|segment| segment.ident == "Self")
}

/// Collects plain input parameter identifiers.
pub(super) fn input_names(
    inputs: &Punctuated<FnArg, Token![,]>,
) -> std::collections::HashSet<String> {
    let mut names = std::collections::HashSet::new();

    for input in inputs {
        let FnArg::Typed(argument) = input else {
            continue;
        };

        if let Pat::Ident(ident) = argument.pat.as_ref()
            && ident.subpat.is_none()
        {
            names.insert(ident.ident.to_string());
        }
    }

    names
}

/// Returns a plain identifier or one wrapped in parentheses or a reference.
pub(super) fn direct_ident(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Path(path) if path.qself.is_none() => path.path.get_ident().map(ToString::to_string),
        Expr::Paren(paren) => direct_ident(&paren.expr),
        Expr::Reference(reference) => direct_ident(&reference.expr),
        _ => None,
    }
}

/// Returns the top-level `start_fn` name configured on a builder struct.
pub(super) fn builder_start_fn(attrs: &[Attribute]) -> Option<String> {
    top_level_builder_fn_name(attrs, "start_fn")
}

/// Returns the top-level `finish_fn` name configured on a builder struct.
pub(super) fn builder_finish_fn(attrs: &[Attribute]) -> Option<String> {
    top_level_builder_fn_name(attrs, "finish_fn")
}

/// Parses a top-level `#[builder(start_fn = name)]` or `start_fn(name = ...)`.
fn top_level_builder_fn_name(attrs: &[Attribute], attribute: &str) -> Option<String> {
    for attr in attrs {
        let Some(parsed) = builder_metas(attr) else {
            continue;
        };

        if let Some(name) = parsed
            .iter()
            .find_map(|meta| builder_fn_name(meta, attribute))
        {
            return Some(name);
        }
    }

    None
}

/// Extracts one named builder function configuration from a meta.
fn builder_fn_name(meta: &Meta, attribute: &str) -> Option<String> {
    match meta {
        Meta::NameValue(name_value) if path_ends_with(&name_value.path, attribute) => {
            expression_ident(&name_value.value)
        }
        Meta::List(nested) if path_ends_with(&nested.path, attribute) => {
            nested_builder_name(&nested.tokens)
        }
        _ => None,
    }
}

/// Extracts the `name = ...` value from a nested builder list.
fn nested_builder_name(tokens: &proc_macro2::TokenStream) -> Option<String> {
    let parser = Punctuated::<syn::MetaNameValue, Token![,]>::parse_terminated;
    let values = parser.parse2(tokens.clone()).ok()?;

    values.into_iter().find_map(|value| {
        if path_ends_with(&value.path, "name") {
            expression_ident(&value.value)
        } else {
            None
        }
    })
}

/// Returns the identifier held by a path expression.
fn expression_ident(expr: &Expr) -> Option<String> {
    let Expr::Path(path) = expr else {
        return None;
    };

    path.path.get_ident().map(ToString::to_string)
}

/// Returns whether a member carries the named builder flag.
pub(super) fn has_builder_flag(attrs: &[Attribute], flag: &str) -> bool {
    for attr in attrs {
        let Some(parsed) = builder_metas(attr) else {
            continue;
        };

        if parsed.iter().any(|meta| meta_has_flag(meta, flag)) {
            return true;
        }
    }

    false
}

/// Returns whether one builder meta names the requested flag.
fn meta_has_flag(meta: &Meta, flag: &str) -> bool {
    match meta {
        Meta::Path(path) => path_ends_with(path, flag),
        Meta::NameValue(name_value) => path_ends_with(&name_value.path, flag),
        Meta::List(nested) => path_ends_with(&nested.path, flag),
    }
}

/// Returns whether a field type is syntactically `Option<T>`.
pub(super) fn is_option_type(ty: &Type) -> bool {
    match ty {
        Type::Path(path) if path.qself.is_none() => path
            .path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "Option"),
        Type::Group(group) => is_option_type(&group.elem),
        Type::Paren(paren) => is_option_type(&paren.elem),
        _ => false,
    }
}
