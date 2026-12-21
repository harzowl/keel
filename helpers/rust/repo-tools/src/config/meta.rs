//! Schema metadata exposed to help, documentation and in-app settings.

/// A linked setting's current value read or written by the in-app panel.
#[derive(Debug, Clone, PartialEq)]
pub enum UiValue {
    /// Boolean toggle state.
    Bool {
        /// Current toggle value.
        value: bool,
    },

    /// Text spelling of an enumerated value.
    Text {
        /// Current spelling or requested replacement.
        value: String,
    },

    /// Numeric slider value.
    Number {
        /// Current value on the slider's numeric range.
        value: f32,
    },
}

/// One accepted spelling and the help text shown for it in CLI help and the
/// generated reference.
#[derive(Debug, Clone, Copy)]
pub struct ValueMeta {
    /// Kebab-case spelling written in TOML and after `--set`.
    pub name: &'static str,

    /// Explicit UI label from `#[value(label = "...")]`, when the setting declares one.
    pub label: Option<&'static str>,

    /// Description from the variant's doc comment, shown in help and the reference.
    pub help: &'static str,
}

impl ValueMeta {
    /// Returns the UI label, falling back to title-cased value words.
    #[must_use]
    pub fn display_label(&self) -> String {
        self.label.map_or_else(
            || super::title_case(&self.name.replace('-', "_")),
            str::to_string,
        )
    }
}

/// The kind of in-app settings control a linked field uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiControl {
    /// An on/off switch.
    Toggle,

    /// A bounded numeric slider.
    Slider,

    /// One choice among the field's enumerated values.
    Options,
}

impl UiControl {
    /// Returns the lowercase spelling used in [`FieldMeta`] docs and public output.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Toggle => "toggle",
            Self::Slider => "slider",
            Self::Options => "options",
        }
    }
}

/// How an in-app slider renders its numeric value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiFormat {
    /// Plain number using the step's decimal precision.
    Number,

    /// Hours and minutes, `hh:mm`.
    Clock,
}

impl UiFormat {
    /// Returns the lowercase spelling used in schema docs and attributes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Clock => "clock",
        }
    }
}

/// Bounds and increment for a slider UI control.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiRange {
    /// Smallest value.
    pub min: f32,

    /// Largest value.
    pub max: f32,

    /// Increment between allowed slider values.
    ///
    /// The generated UI rounds values to multiples of this positive step within
    /// the configured range.
    pub step: f32,
}

/// A leaf setting's explicit placement override for the in-app UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiOverride {
    /// Hide this field even when its section is linked to an in-app page.
    Hide,

    /// Put this field on a specific in-app page, overriding its section.
    Page {
        /// In-app page title.
        page: &'static str,
    },
}

/// External names connecting one field to CLI, environment and config sources.
#[derive(Debug, Clone, Copy)]
pub struct FieldBinding {
    /// Key within its section, for example `trace` in `diagnostics.trace`.
    pub key: &'static str,

    /// Long option without dashes, when the field opted into `cli`.
    pub long: Option<&'static str>,

    /// Short option, when the field opted into `cli` and `short`.
    pub short: Option<char>,

    /// Environment suffix without the root prefix, when the field opted into `env`.
    pub env: Option<&'static str>,

    /// Original external setting name when this setting mirrors another configuration source.
    pub legacy_field: Option<&'static str>,
}

/// Surface participation and mutual-exclusion metadata for one field.
#[derive(Debug, Clone, Copy)]
pub struct FieldBehavior {
    /// Whether the field belongs in TOML and `--set`.
    pub config: bool,

    /// Whether the field has no default and must be supplied.
    pub required: bool,

    /// Whether the dedicated flag may appear without a value.
    pub implicit: bool,

    /// Whether the dedicated flag is a bare boolean switch without a value.
    pub switch: bool,

    /// Field keys in the same section that cannot be enabled at the same time.
    pub conflicts: &'static [&'static str],
}

/// Documentation and accepted values rendered for one field.
#[derive(Debug, Clone, Copy)]
pub struct FieldDocumentation {
    /// Field documentation, shared by help and the generated reference.
    pub docs: &'static str,

    /// Human-readable default, when one exists.
    pub default: Option<&'static str>,

    /// Accepted values, when the field is a settings enum.
    pub values: &'static [ValueMeta],
}

/// In-app control, range and placement metadata for one field.
#[derive(Debug, Clone, Copy)]
pub struct FieldUi {
    /// In-app settings control for this field, when it specifies one.
    pub control: Option<UiControl>,

    /// Bounds for a slider control, when this field specifies them.
    pub range: Option<UiRange>,

    /// Slider value format, when this field specifies one.
    pub format: Option<UiFormat>,

    /// Per-field override of the section's in-app page.
    pub placement: Option<UiOverride>,
}

/// One leaf in the flattened settings tree.
#[derive(Debug, Clone, Copy)]
pub struct FieldMeta {
    /// External names used by CLI flags, environment aliases and config keys.
    pub binding: FieldBinding,

    /// Surface participation, requirement and conflict metadata.
    pub behavior: FieldBehavior,

    /// Help text, default text and enum values shown to users.
    pub documentation: FieldDocumentation,

    /// In-app control, range, display format and page placement.
    pub in_app: FieldUi,
}

/// One `[section]` in the generated reference and a prefix in every `--set` path.
#[derive(Debug, Clone, Copy)]
pub struct SectionMeta {
    /// TOML section name and `--set` prefix.
    pub key: &'static str,

    /// Text rendered under the section heading in the generated reference.
    pub docs: &'static str,

    /// Leaf settings in declaration order.
    pub fields: &'static [FieldMeta],

    /// Nested sections directly beneath this section in declaration order.
    pub children: &'static [SectionMeta],

    /// In-app settings page this section is linked into, when linked.
    pub in_ui: Option<&'static str>,

    /// Default in-app control for fields in this section.
    pub ui: Option<UiControl>,

    /// Default slider bounds for fields in this section.
    pub range: Option<UiRange>,
}

/// Joins one parent section path with a child section key.
#[must_use]
pub(crate) fn join_section_path(parent: &str, key: &str) -> String {
    if parent.is_empty() {
        key.to_owned()
    } else {
        format!("{parent}.{key}")
    }
}
