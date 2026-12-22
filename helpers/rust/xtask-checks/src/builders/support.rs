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

/// Finds an explicit `Default::default()` inside a `#[builder(...)]` attribute.
pub(super) fn explicit_default_default(attr: &Attribute) -> Option<proc_macro2::Span> {
    if !path_ends_with(attr.path(), "builder") {
        return None;
    }

    let Meta::List(list) = &attr.meta else {
        return None;
    };
    let parser = Punctuated::<Meta, Token![,]>::parse_terminated;
    let parsed = parser.parse2(list.tokens.clone()).ok()?;

    for meta in parsed {
        let Meta::NameValue(name_value) = meta else {
            continue;
        };

        if !path_ends_with(&name_value.path, "default") {
            continue;
        }

        let Expr::Call(call) = &name_value.value else {
            continue;
        };
        let Expr::Path(path) = call.func.as_ref() else {
            continue;
        };
        let segments: Vec<_> = path.path.segments.iter().collect();
        let is_default_default = segments.len() >= 2
            && segments[segments.len() - 1].ident == "default"
            && segments[segments.len() - 2].ident == "Default";

        if is_default_default && call.args.is_empty() {
            return Some(name_value.span());
        }
    }

    None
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
