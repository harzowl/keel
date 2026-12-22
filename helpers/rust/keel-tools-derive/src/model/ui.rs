//! In-app UI metadata parsed from field attributes.

use quote::ToTokens;
use syn::Field as SynField;

use super::attrs::FieldConfig;

/// In-app placement override parsed from a field attribute.
#[derive(Clone)]
pub(crate) enum UiAttr {
    /// `in_ui = false`.
    Hide,

    /// `in_ui = "Page"`.
    Page {
        /// In-app page name.
        label: String,
    },
}

/// UI control type parsed from `ui = "..."`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum UiKind {
    /// `ui = "toggle"`.
    Toggle,

    /// `ui = "slider"`.
    Slider,

    /// `ui = "options"`.
    Options,
}

/// Slider formatting parsed from `format = "..."`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum UiFormat {
    /// Plain numeric text.
    Number,

    /// Hours and minutes, `hh:mm`.
    Clock,
}

/// Slider bounds parsed from `min`, `max` and `step`.
#[derive(Clone, Copy)]
pub(crate) struct UiRange {
    /// Smallest value.
    pub(crate) min: f32,

    /// Largest value.
    pub(crate) max: f32,

    /// Increment between allowed slider values.
    ///
    /// The slider rounds values to multiples of this positive step within the
    /// configured range.
    pub(crate) step: f32,
}

/// Validates that an explicit UI control matches the field type.
pub(crate) fn validate_ui_type(field: &SynField, config: &FieldConfig) -> syn::Result<()> {
    if config.flags.section {
        return Ok(());
    }

    let Some(ui) = config.ui.ui else {
        return Ok(());
    };
    let ty = field.ty.to_token_stream().to_string();
    let valid = match ui {
        UiKind::Toggle => is_bool_type(&ty),
        UiKind::Options => config.flags.value_enum,
        UiKind::Slider => is_numeric_type(&ty),
    };

    if valid {
        return Ok(());
    }

    Err(syn::Error::new_spanned(
        field,
        "ui control does not match the field type",
    ))
}

/// Returns whether a type spelling is the boolean primitive.
pub(crate) fn is_bool_type(ty: &str) -> bool {
    ty == "bool"
}

/// Returns whether a type spelling is a supported numeric primitive.
pub(crate) fn is_numeric_type(ty: &str) -> bool {
    matches!(ty, "f32" | "f64" | "i32" | "i64" | "u32" | "u64" | "usize")
}
