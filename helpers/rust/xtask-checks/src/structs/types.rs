//! Field container classification for struct checks.

use syn::Type;

/// Standard container families counted by the container-bag check.
pub(super) const CONTAINER_FAMILIES: [&str; 7] = [
    "Vec", "Option", "BTreeMap", "HashMap", "BTreeSet", "HashSet", "VecDeque",
];

/// One field captured from a struct or enum variant.
pub(super) struct FieldInfo {
    /// Outer container family when the field is a standard container.
    pub(super) container: Option<&'static str>,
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
