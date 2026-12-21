//! Field classification and type normalization for struct checks.

use quote::ToTokens;
use syn::{Field, Type};

/// Standard container families counted by the container-bag check.
pub(super) const CONTAINER_FAMILIES: [&str; 7] = [
    "Vec", "Option", "BTreeMap", "HashMap", "BTreeSet", "HashSet", "VecDeque",
];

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
