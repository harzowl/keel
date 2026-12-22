//! Cohesive leaf fact records shared by generated code helpers.

use syn::{Expr, Ident, Type};

use crate::model::{DefaultValue, UiAttr, UiFormat, UiKind, UiRange};

/// Core names, documentation and parsed type shared by leaf generators.
pub(super) struct LeafCore {
    /// Rust field name; the source of the generated key, long option and env name.
    pub(super) ident: Ident,

    /// Last segment of the clap id and `--set` path, for example `data_dir`.
    pub(super) key: String,

    /// Type clap and serde see; the inner type when the field is `Option<T>`.
    pub(super) inner: Type,

    /// Documentation joined into one string for help and reference output.
    pub(super) docs: String,
}

/// Generated command-line and environment names for one leaf.
pub(super) struct LeafCli {
    /// Whether a dedicated command-line flag is generated.
    pub(super) cli: bool,

    /// Generated long option, when `cli` is set.
    pub(super) long: Option<String>,

    /// Generated short option, when `cli` and `short` are set.
    pub(super) short: Option<char>,

    /// Environment suffix, when `env` is set.
    pub(super) env: Option<String>,

    /// Original external setting name for generated documentation.
    pub(super) legacy_field: Option<String>,
}

/// Surface participation, value shape and exclusivity flags for one leaf.
pub(super) struct LeafFlags {
    /// Whether the field belongs in TOML and `--set`.
    pub(super) config: bool,

    /// Whether the field is `Option<T>`.
    pub(super) optional: bool,

    /// Whether the value is required after merging.
    pub(super) required: bool,

    /// Whether the type implements `ValueEnum`.
    pub(super) value_enum: bool,

    /// Whether the field is a boolean switch.
    pub(super) boolean: bool,

    /// Whether this field's audit value is redacted.
    pub(super) secret: bool,

    /// Sibling boolean fields that conflict with this one.
    pub(super) conflicts: Vec<String>,
}

/// Fallback value and documentation selected when sources omit a leaf.
pub(super) struct LeafFallback {
    /// Fallback applied when no source supplies a value.
    pub(super) default: DefaultValue,

    /// Default shown in help and the generated reference.
    pub(super) default_text: Option<String>,

    /// Value a bare flag resolves to, for example `--trace` meaning all.
    pub(super) implicit: Option<Expr>,
}

/// In-app control and placement overrides for one leaf.
pub(super) struct LeafUi {
    /// In-app control kind override.
    pub(super) control: Option<UiKind>,

    /// Slider bounds override.
    pub(super) range: Option<UiRange>,

    /// Slider value format override.
    pub(super) format: Option<UiFormat>,

    /// In-app page placement override.
    pub(super) in_ui: Option<UiAttr>,
}

/// Resolved leaf facts shared by every code generator for the field.
pub(super) struct Leaf {
    /// Field names, documentation and parsed value type.
    pub(super) core: LeafCore,

    /// Command-line and environment binding metadata.
    pub(super) cli: LeafCli,

    /// Surface participation and conflict flags.
    pub(super) flags: LeafFlags,

    /// Default fallback and implicit flag value metadata.
    pub(super) fallback: LeafFallback,

    /// In-app control and placement overrides.
    pub(super) ui: LeafUi,
}
