//! Parse the settings schema.

mod attrs;
mod conflict;
mod default;
mod option;
mod ui;

pub(crate) use attrs::docs_for;
use attrs::{FieldConfig, FieldFlags, parse_field_attr, parse_root_attr};
pub(crate) use default::kebab_value;
use option::OptionShape;
use syn::{Data, DeriveInput, Expr, Field as SynField, Fields, Ident, PathArguments, Type};
pub(crate) use ui::{
    UiAttr, UiFormat, UiKind, UiRange, is_bool_type, is_numeric_type, validate_ui_type,
};

/// Validated derive input: root attributes plus fields in declaration order.
pub(crate) struct Schema {
    /// Type that receives the generated impls.
    pub(crate) name: Ident,

    /// Environment prefix for root settings.
    pub(crate) prefix: Option<String>,

    /// Config file name for root settings.
    pub(crate) file: Option<String>,

    /// Human-readable product name for generated documentation.
    pub(crate) title: Option<String>,

    /// Application directory and command name used for default paths.
    pub(crate) app: Option<String>,

    /// Fields in declaration order.
    pub(crate) fields: Vec<Field>,
}

/// Field-level attributes shared by section and leaf settings.
pub(crate) struct FieldAttributes {
    /// Field name, also the TOML key, `--set` segment and env-suffix root.
    pub(crate) ident: Ident,

    /// Doc comment lines; they become help text and reference prose.
    pub(crate) docs: Vec<String>,

    /// `None` without `cli`; otherwise the explicit char or the name's first letter.
    pub(crate) short: Option<char>,

    /// In-app placement override for this field.
    pub(crate) in_ui: Option<UiAttr>,

    /// In-app control type for this section or leaf.
    pub(crate) ui: Option<UiKind>,

    /// Slider bounds for this section or leaf.
    pub(crate) range: Option<UiRange>,

    /// Slider value format for this leaf.
    pub(crate) format: Option<UiFormat>,

    /// Original external setting name for generated documentation.
    pub(crate) legacy_field: Option<String>,

    /// Sibling boolean fields that cannot be enabled together with this one.
    pub(crate) conflicts: Vec<String>,

    /// Whether the resolved value is redacted in the audit trail.
    pub(crate) secret: bool,
}

/// A section or leaf parsed from one field in the settings struct.
pub(crate) struct Field {
    /// Parsed naming, documentation and UI attributes for the field.
    pub(crate) attrs: FieldAttributes,

    /// Section or leaf, chosen by `#[config(section)]`.
    pub(crate) kind: FieldKind,
}

/// How one field participates in the generated command, file and metadata.
pub(crate) enum FieldKind {
    /// A nested settings struct.
    Section {
        /// Type whose `add_args`, `resolve` and `FIELDS` the generated code calls.
        section: Ident,
    },

    /// A scalar setting.
    Leaf {
        /// Whether the settings field is `Option<T>`.
        optional: bool,

        /// Inner type used by clap and serde.
        inner: Box<Type>,

        /// Whether the type implements `ValueEnum`.
        value_enum: bool,

        /// Value used when the switch is present without a value.
        implicit: Option<Box<Expr>>,

        /// Whether a value is required after merging.
        required: bool,

        /// Applied when every source is empty.
        default: Box<DefaultValue>,

        /// Whether a dedicated command-line option is generated.
        cli: bool,

        /// Whether an environment alias is generated.
        env: bool,

        /// Whether the setting belongs in the TOML file and `--set`.
        config: bool,

        /// Human-readable default for generated documentation.
        default_text: Option<String>,
    },
}

/// How a leaf gets its fallback value.
#[derive(Clone, Default)]
pub(crate) enum DefaultValue {
    /// No fallback: the field must be optional or marked required.
    #[default]
    None,

    /// Uses the field type's `Default` implementation.
    ///
    /// The generated loader falls back to `Default::default()` when the key is
    /// absent and no explicit default expression is configured.
    Default,

    /// `#[config(default = ...)]`; the expression builds the fallback.
    Expr {
        /// Expression that produces the fallback value.
        default_expr: Box<Expr>,
    },
}

impl Schema {
    /// Parses and validates the derive input, rejecting non-structs and unnamed fields.
    pub(crate) fn parse(derive_input: DeriveInput) -> syn::Result<Self> {
        let name = derive_input.ident;
        let Data::Struct(struct_data) = derive_input.data else {
            return Err(syn::Error::new_spanned(name, "settings must be a struct"));
        };
        let Fields::Named(fields) = struct_data.fields else {
            return Err(syn::Error::new_spanned(
                name,
                "settings must have named fields",
            ));
        };
        let mut schema = Self {
            name,
            prefix: None,
            file: None,
            title: None,
            app: None,
            fields: Vec::new(),
        };

        for attr in &derive_input.attrs {
            if attr.path().is_ident("config") {
                attr.parse_nested_meta(|meta| parse_root_attr(&meta, &mut schema))?;
            }
        }

        for field in fields.named {
            schema.fields.push(parse_field(field)?);
        }

        schema.normalize_conflicts()?;

        if schema.prefix.is_some() && schema.file.is_none() {
            return Err(syn::Error::new_spanned(
                schema.name,
                "root settings need #[config(file = \"...\")]",
            ));
        }

        Ok(schema)
    }
}

/// Parses one named field.
fn parse_field(field: SynField) -> syn::Result<Field> {
    let ident = field
        .ident
        .clone()
        .ok_or_else(|| syn::Error::new_spanned(&field, "field needs a name"))?;
    let docs = docs_for(&field.attrs, &ident, "settings field")?;
    let config = parse_field_config(&field, &ident)?;

    let short = derive_short(&ident, &config)?;
    let kind = field_kind(&field.ty, &ident, &config)?;
    validate_kind(&field, &kind)?;

    if matches!(kind, FieldKind::Section { .. }) && config.legacy_field.is_some() {
        return Err(syn::Error::new_spanned(
            field,
            "sections cannot set legacy_field; put it on a leaf setting",
        ));
    }

    if matches!(kind, FieldKind::Section { .. }) && !config.conflicts.is_empty() {
        return Err(syn::Error::new_spanned(
            field,
            "sections cannot set conflict; put it on boolean leaf settings",
        ));
    }

    let range = validate_ui(&field, &config)?;

    let attrs = FieldAttributes {
        ident,
        docs,
        short,
        in_ui: config.ui.in_ui,
        ui: config.ui.ui,
        range,
        format: config.ui.format,
        legacy_field: config.legacy_field,
        conflicts: config.conflicts,
        secret: config.flags.secret,
    };

    Ok(Field { attrs, kind })
}

/// Parses the field's `#[config(...)]` attributes.
fn parse_field_config(field: &SynField, ident: &Ident) -> syn::Result<FieldConfig> {
    let mut config = FieldConfig {
        flags: FieldFlags {
            config: true,
            ..FieldFlags::default()
        },
        ..FieldConfig::default()
    };

    for attr in &field.attrs {
        if attr.path().is_ident("config") {
            attr.parse_nested_meta(|meta| parse_field_attr(&meta, &mut config, ident))?;
        }
    }

    Ok(config)
}

/// Validates in-app attributes and assembles slider bounds.
fn validate_ui(field: &SynField, config: &FieldConfig) -> syn::Result<Option<UiRange>> {
    if config.flags.section
        && config
            .ui
            .in_ui
            .as_ref()
            .is_some_and(|ui_attr| matches!(ui_attr, UiAttr::Hide))
    {
        return Err(syn::Error::new_spanned(
            field,
            "sections use #[config(in_ui = \"Page\")]; only fields can use in_ui = false",
        ));
    }

    validate_ui_type(field, config)?;

    let has_range = config.ui.min.is_some() || config.ui.max.is_some() || config.ui.step.is_some();

    if has_range && config.ui.ui != Some(UiKind::Slider) {
        return Err(syn::Error::new_spanned(
            field,
            "min, max and step need #[config(ui = \"slider\")]",
        ));
    }

    if config.ui.ui == Some(UiKind::Slider) && !has_range {
        return Err(syn::Error::new_spanned(
            field,
            "#[config(ui = \"slider\")] needs min, max and step",
        ));
    }

    if !has_range {
        return Ok(None);
    }

    let min = config.ui.min.expect("checked all range attributes");
    let max = config.ui.max.expect("checked all range attributes");
    let step = config.ui.step.expect("checked all range attributes");

    if min >= max || step <= 0.0 {
        return Err(syn::Error::new_spanned(
            field,
            "slider range needs min < max and step > 0",
        ));
    }

    Ok(Some(UiRange { min, max, step }))
}

/// Picks the short from the name and rejects reserved `c`/`h` or a short
/// without `cli`.
fn derive_short(ident: &Ident, config: &FieldConfig) -> syn::Result<Option<char>> {
    if !config.flags.cli {
        if config.short.is_some() {
            return Err(syn::Error::new_spanned(
                ident,
                "#[config(short)] needs #[config(cli)]",
            ));
        }

        return Ok(None);
    }

    if matches!(ident.to_string().as_str(), "config" | "set" | "help") {
        return Err(syn::Error::new_spanned(
            ident,
            "this name is reserved by the generated command line",
        ));
    }

    let short = config.short.map(|explicit| {
        explicit.unwrap_or_else(|| {
            ident
                .to_string()
                .chars()
                .next()
                .expect("field name is not empty")
        })
    });

    if matches!(short, Some('c' | 'h')) {
        return Err(syn::Error::new_spanned(
            ident,
            "'c' and 'h' are reserved for --config and --help",
        ));
    }

    Ok(short)
}

/// Builds the field kind from its role and type.
fn field_kind(ty: &Type, ident: &Ident, config: &FieldConfig) -> syn::Result<FieldKind> {
    if config.flags.section {
        return Ok(FieldKind::Section {
            section: type_ident(ty, ident)?,
        });
    }

    let OptionShape { optional, inner } = OptionShape::from_type(ty);
    let default_text = config
        .default_text
        .clone()
        .or_else(|| config.default.infer_text(&inner, config.flags.value_enum));

    Ok(FieldKind::Leaf {
        optional,
        inner: Box::new(inner),
        value_enum: config.flags.value_enum,
        implicit: config.implicit.clone().map(Box::new),
        required: config.flags.required,
        default: Box::new(config.default.clone()),
        cli: config.flags.cli,
        env: config.flags.env,
        config: config.flags.config,
        default_text,
    })
}

/// Validates fallback and role requirements.
fn validate_kind(field: &SynField, kind: &FieldKind) -> syn::Result<()> {
    validate_required(field, kind)?;
    validate_roles(field, kind)?;

    validate_default(field, kind)
}

/// Requires a default or `required` on a non-optional leaf.
fn validate_required(field: &SynField, kind: &FieldKind) -> syn::Result<()> {
    if let FieldKind::Leaf {
        optional: false,
        required: false,
        default,
        ..
    } = kind
        && matches!(**default, DefaultValue::None)
    {
        return Err(syn::Error::new_spanned(
            field,
            "add #[config(required)] or #[config(default)] to a non-optional setting",
        ));
    }

    Ok(())
}

/// Checks the combinations of `no_config`, `cli`, `env` and `implicit`.
fn validate_roles(field: &SynField, kind: &FieldKind) -> syn::Result<()> {
    if let FieldKind::Leaf {
        config: false,
        cli: false,
        env: false,
        ..
    } = kind
    {
        return Err(syn::Error::new_spanned(
            field,
            "#[config(no_config)] needs #[config(cli)] or #[config(env)]",
        ));
    }

    if let FieldKind::Leaf {
        cli: false,
        implicit: Some(_),
        ..
    } = kind
    {
        return Err(syn::Error::new_spanned(
            field,
            "#[config(implicit = ...)] needs #[config(cli)]",
        ));
    }

    Ok(())
}

/// Requires a readable default when a fallback exists.
fn validate_default(field: &SynField, kind: &FieldKind) -> syn::Result<()> {
    if let FieldKind::Leaf {
        default,
        default_text: None,
        ..
    } = kind
        && !matches!(**default, DefaultValue::None)
    {
        return Err(syn::Error::new_spanned(
            field,
            "add #[config(default_text = \"...\")] so the generated reference can show the default",
        ));
    }

    Ok(())
}

/// Extracts the section type name and rejects generics and self-nesting.
fn type_ident(ty: &Type, ident: &Ident) -> syn::Result<Ident> {
    let Type::Path(path) = ty else {
        return Err(syn::Error::new_spanned(ty, "section needs a struct type"));
    };
    let Some(segment) = path.path.segments.last() else {
        return Err(syn::Error::new_spanned(ty, "section needs a struct type"));
    };

    if !matches!(segment.arguments, PathArguments::None) {
        return Err(syn::Error::new_spanned(ty, "section cannot be generic"));
    }

    if segment.ident == *ident {
        return Err(syn::Error::new_spanned(ty, "section cannot contain itself"));
    }

    Ok(segment.ident.clone())
}
