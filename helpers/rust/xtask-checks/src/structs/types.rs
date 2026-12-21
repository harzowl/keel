//! Field type normalization and classification for struct checks.

use std::collections::HashSet;

use quote::ToTokens;
use syn::{Field, Type};

/// Standard container families counted by the container-bag check.
pub(super) const CONTAINER_FAMILIES: [&str; 7] = [
    "Vec", "Option", "BTreeMap", "HashMap", "BTreeSet", "HashSet", "VecDeque",
];

/// Classification of one field type.
pub(super) enum FieldKind {
    /// Container or collection field, neither leaf nor composite.
    Collection,

    /// Workspace-declared struct or enum type.
    Composite {
        /// Composite type name.
        name: String,
    },

    /// Primitive, string or non-workspace standalone type.
    Leaf,
}

/// One field captured from a struct or enum variant.
pub(super) struct FieldInfo {
    /// Field name, or a positional name for tuple fields.
    pub(super) name: String,

    /// Outer container family when the field is a standard container.
    pub(super) container: Option<&'static str>,

    /// Declared field type.
    pub(super) ty: Type,
}

impl FieldInfo {
    /// Builds field information from one syntax field.
    pub(super) fn from_field(field: &Field, index: usize) -> Self {
        let name = field
            .ident
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("field {index}"));

        Self {
            name,
            container: container_family(&field.ty),
            ty: field.ty.clone(),
        }
    }
}

/// Returns the outer container family of a field type.
pub(super) fn container_family(ty: &Type) -> Option<&'static str> {
    let ty = peel(ty);
    let Type::Path(path) = ty else {
        return None;
    };
    let name = path.path.segments.last()?.ident.to_string();

    CONTAINER_FAMILIES
        .into_iter()
        .find(|family| *family == name)
}

impl FieldKind {
    /// Classifies one field type against the workspace type declarations.
    pub(super) fn classify(ty: &Type, workspace: &HashSet<String>) -> Self {
        if container_family(ty).is_some() {
            return Self::Collection;
        }

        let ty = peel(ty);

        if matches!(ty, Type::Array(_) | Type::Slice(_) | Type::Tuple(_)) {
            return Self::Collection;
        }

        let Type::Path(path) = ty else {
            return Self::Leaf;
        };

        if path.qself.is_some() {
            return Self::Leaf;
        }

        let Some(segment) = path.path.segments.last() else {
            return Self::Leaf;
        };
        let name = segment.ident.to_string();

        if workspace.contains(&name) && !is_primitive_or_string(&name) {
            Self::Composite { name }
        } else {
            Self::Leaf
        }
    }
}

/// Returns whether a type name is a primitive or string spelling.
fn is_primitive_or_string(name: &str) -> bool {
    matches!(
        name,
        "bool"
            | "char"
            | "str"
            | "String"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "f32"
            | "f64"
    )
}

/// Normalizes a type to a whitespace-free token spelling.
pub(super) fn normalized_type(ty: &Type) -> String {
    ty.to_token_stream()
        .to_string()
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect()
}

/// Strips references, parentheses and groups around a type.
fn peel(mut ty: &Type) -> &Type {
    loop {
        match ty {
            Type::Reference(reference) => ty = &reference.elem,
            Type::Paren(paren) => ty = &paren.elem,
            Type::Group(group) => ty = &group.elem,
            _ => return ty,
        }
    }
}
