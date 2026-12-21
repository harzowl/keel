//! Optional field type extraction.

use syn::{GenericArgument, PathArguments, Type};

/// Optionality flag and inner value type extracted from one field type.
pub(super) struct OptionShape {
    /// Whether the field type is `Option<T>`.
    pub(super) optional: bool,

    /// Inner value type, or the original type when not optional.
    pub(super) inner: Type,
}

impl OptionShape {
    /// Splits `Option<T>` into its optional flag and inner type.
    pub(super) fn from_type(ty: &Type) -> Self {
        let Type::Path(path) = ty else {
            return Self {
                optional: false,
                inner: ty.clone(),
            };
        };
        let Some(segment) = path.path.segments.last() else {
            return Self {
                optional: false,
                inner: ty.clone(),
            };
        };

        if segment.ident != "Option" {
            return Self {
                optional: false,
                inner: ty.clone(),
            };
        }

        let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
            return Self {
                optional: false,
                inner: ty.clone(),
            };
        };
        let mut types = arguments.args.iter().filter_map(|argument| match argument {
            GenericArgument::Type(ty) => Some(ty.clone()),
            _ => None,
        });

        let Some(inner) = types.next() else {
            return Self {
                optional: false,
                inner: ty.clone(),
            };
        };

        Self {
            optional: true,
            inner,
        }
    }
}
