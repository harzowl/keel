//! Type-shape helpers shared by ownership resolution.

use std::collections::HashSet;

use super::super::{TypeDecl, TypeKey};

/// Strips references, parentheses and groups from the outside of a type.
pub(super) fn strip_type_wrappers(mut ty: &syn::Type) -> &syn::Type {
    loop {
        match ty {
            syn::Type::Reference(reference) => ty = &reference.elem,
            syn::Type::Paren(paren) => ty = &paren.elem,
            syn::Type::Group(group) => ty = &group.elem,
            _ => return ty,
        }
    }
}

/// Unwraps `Option` and `Result` to inspect the success type.
pub(super) fn unwrap_success(ty: &syn::Type) -> &syn::Type {
    let stripped = strip_type_wrappers(ty);

    if let syn::Type::Path(path) = stripped
        && is_wrapper_path(&path.path)
        && let Some(inner) = first_type_argument(&path.path)
    {
        return unwrap_success(inner);
    }

    stripped
}

/// Returns whether a path names `Option` or `Result`.
fn is_wrapper_path(path: &syn::Path) -> bool {
    path.segments
        .last()
        .is_some_and(|segment| segment.ident == "Option" || segment.ident == "Result")
}

/// Returns the first type argument of the final path segment.
fn first_type_argument(path: &syn::Path) -> Option<&syn::Type> {
    let final_segment = path.segments.last()?;
    let syn::PathArguments::AngleBracketed(arguments) = &final_segment.arguments else {
        return None;
    };

    arguments.args.iter().find_map(|argument| match argument {
        syn::GenericArgument::Type(ty) => Some(ty),
        _ => None,
    })
}

/// Returns whether a path names a tracked standard collection.
pub(super) fn is_collection_path(path: &syn::Path) -> bool {
    let Some(final_segment) = path.segments.last() else {
        return false;
    };
    let name = final_segment.ident.to_string();

    name == "Vec"
        || name == "VecDeque"
        || name == "HashSet"
        || name == "BTreeSet"
        || name == "HashMap"
        || name == "BTreeMap"
}

/// Returns whether a path starts with a module keyword or workspace crate.
pub(super) fn is_rooted(leading_segment: &str, crates: &HashSet<String>) -> bool {
    let keyword =
        leading_segment == "crate" || leading_segment == "self" || leading_segment == "super";

    keyword || crates.contains(leading_segment)
}

impl TypeDecl {
    /// Appends this local type once while preserving traversal order.
    pub(super) fn record_local<'a>(
        &'a self,
        seen: &mut HashSet<TypeKey>,
        out: &mut Vec<&'a TypeDecl>,
    ) {
        if seen.insert(self.key.clone()) {
            out.push(self);
        }
    }
}
