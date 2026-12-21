//! Diagnostic text helpers for function ownership findings.

use super::super::{FirstParam, TypeDecl};

impl FirstParam {
    /// Returns the rendered reference prefix for this first parameter.
    pub(super) fn parameter_prefix(&self) -> &'static str {
        if !self.borrowed {
            ""
        } else if self.mutable {
            "&mut "
        } else {
            "&"
        }
    }
}

/// Returns a clause noting the defining crate for cross-crate owners.
pub(super) fn defining_crate_suffix(current_crate: &str, target: &TypeDecl) -> &'static str {
    if target.key.crate_name == current_crate {
        ""
    } else {
        " in its defining crate"
    }
}

/// Returns the placement action for a construction owner.
pub(super) fn construction_action(current_crate: &str, target: &TypeDecl) -> String {
    if target.key.crate_name == current_crate {
        format!("move to impl {} as an associated function", target.key.name)
    } else {
        format!(
            "move to an associated function in the defining crate of {} or a role-named owner",
            target.key.name
        )
    }
}

/// Renders one type for deterministic diagnostic text.
pub(super) fn render_type(ty: &syn::Type) -> String {
    match ty {
        syn::Type::Path(path) => render_path(&path.path),
        syn::Type::Reference(reference) => format!(
            "&{}{}",
            if reference.mutability.is_some() {
                "mut "
            } else {
                ""
            },
            render_type(&reference.elem)
        ),
        syn::Type::Paren(paren) => render_type(&paren.elem),
        syn::Type::Group(group) => render_type(&group.elem),
        _ => "type".to_owned(),
    }
}

/// Renders one path with its type arguments.
fn render_path(path: &syn::Path) -> String {
    path.segments
        .iter()
        .map(render_segment)
        .collect::<Vec<_>>()
        .join("::")
}

/// Renders one path segment with generic type arguments.
fn render_segment(segment: &syn::PathSegment) -> String {
    let mut text = segment.ident.to_string();
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return text;
    };
    let rendered: Vec<String> = arguments
        .args
        .iter()
        .filter_map(|argument| match argument {
            syn::GenericArgument::Type(ty) => Some(render_type(ty)),
            _ => None,
        })
        .collect();

    if rendered.is_empty() {
        return text;
    }

    text.push('<');
    text.push_str(&rendered.join(", "));
    text.push('>');

    text
}
