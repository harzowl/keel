//! Field attributes and documentation parsing.

use syn::meta::ParseNestedMeta;
use syn::{Attribute, Expr, ExprLit, Ident, Lit, LitStr, Meta, Token};

use super::{DefaultValue, Schema, UiAttr, UiFormat, UiKind};

/// Boolean role and surface flags parsed from one field attribute list.
#[derive(Default)]
pub(crate) struct FieldFlags {
    /// Set by `#[config(section)]`; recurses instead of generating a leaf.
    pub(crate) section: bool,

    /// `#[config(value_enum)]`: generated metadata uses the type's `VALUES` constant.
    pub(crate) value_enum: bool,

    /// Reject the load when no source supplies a value.
    pub(crate) required: bool,

    /// Redact this field's value in the configuration audit trail.
    pub(crate) secret: bool,

    /// Dedicated command-line option.
    pub(crate) cli: bool,

    /// Environment alias.
    pub(crate) env: bool,

    /// TOML file and `--set` support; cleared by `#[config(no_config)]`.
    pub(crate) config: bool,
}

/// In-app UI attributes parsed from one field attribute list.
#[derive(Default)]
pub(crate) struct FieldUiConfig {
    /// In-app page link on a section or placement override on a leaf.
    pub(crate) in_ui: Option<UiAttr>,

    /// In-app control kind for this section default or leaf.
    pub(crate) ui: Option<UiKind>,

    /// Slider value format for this leaf.
    pub(crate) format: Option<UiFormat>,

    /// Slider minimum.
    pub(crate) min: Option<f32>,

    /// Slider maximum.
    pub(crate) max: Option<f32>,

    /// Slider step.
    pub(crate) step: Option<f32>,
}

/// Field attributes as parsed, before they become a `FieldKind`.
#[derive(Default)]
pub(crate) struct FieldConfig {
    /// Boolean role and surface flags selected by attribute flags.
    pub(crate) flags: FieldFlags,

    /// `None` disables the short; `Some(None)` derives it from the field name and
    /// `Some(Some(c))` uses `c`.
    pub(crate) short: Option<Option<char>>,

    /// Value used when the flag is present without one.
    pub(crate) implicit: Option<Expr>,

    /// Fallback after every source is checked.
    pub(crate) default: DefaultValue,

    /// Human-readable default for documentation.
    pub(crate) default_text: Option<String>,

    /// Original external setting name for generated documentation.
    pub(crate) legacy_field: Option<String>,

    /// Other boolean field keys that cannot be enabled together with this one.
    pub(crate) conflicts: Vec<String>,

    /// In-app UI control, range, format and placement attributes.
    pub(crate) ui: FieldUiConfig,
}

/// Parses one root `#[config(...)]` attribute.
pub(crate) fn parse_root_attr(meta: &ParseNestedMeta<'_>, schema: &mut Schema) -> syn::Result<()> {
    if meta.path.is_ident("prefix") {
        schema.prefix = Some(root_value(meta)?);

        return Ok(());
    }

    if meta.path.is_ident("file") {
        schema.file = Some(root_value(meta)?);

        return Ok(());
    }

    if meta.path.is_ident("title") {
        schema.title = Some(root_value(meta)?);

        return Ok(());
    }

    if meta.path.is_ident("app") {
        schema.app = Some(root_value(meta)?);

        return Ok(());
    }

    Err(meta.error("expected prefix, file, title or app"))
}

/// Reads the string literal of `prefix`, `file` or `title`.
fn root_value(meta: &ParseNestedMeta<'_>) -> syn::Result<String> {
    Ok(meta.value()?.parse::<LitStr>()?.value())
}

/// Dispatches one `#[config(...)]` entry and rejects unknown names.
pub(crate) fn parse_field_attr(
    meta: &ParseNestedMeta<'_>,
    config: &mut FieldConfig,
    ident: &Ident,
) -> syn::Result<()> {
    if parse_flag(meta, config)? || parse_value(meta, config)? || parse_conflict(meta, config)? {
        return Ok(());
    }

    Err(meta.error(format!("unknown attribute for field '{ident}'")))
}

/// Parses boolean attributes; returns whether one matched.
fn parse_flag(meta: &ParseNestedMeta<'_>, config: &mut FieldConfig) -> syn::Result<bool> {
    if meta.path.is_ident("section") {
        config.flags.section = true;
    } else if meta.path.is_ident("required") {
        config.flags.required = true;
    } else if meta.path.is_ident("cli") {
        config.flags.cli = true;
    } else if meta.path.is_ident("env") {
        config.flags.env = true;
    } else if meta.path.is_ident("no_config") {
        config.flags.config = false;
    } else if meta.path.is_ident("value_enum") {
        config.flags.value_enum = true;
    } else if meta.path.is_ident("secret") {
        config.flags.secret = true;
    } else {
        return Ok(false);
    }

    Ok(true)
}

/// Parses value attributes; returns whether one matched.
fn parse_value(meta: &ParseNestedMeta<'_>, config: &mut FieldConfig) -> syn::Result<bool> {
    if parse_scalar_value(meta, config)? {
        return Ok(true);
    }

    parse_ui_value(meta, config)
}

/// Parses scalar metadata attributes such as short, implicit and default.
fn parse_scalar_value(meta: &ParseNestedMeta<'_>, config: &mut FieldConfig) -> syn::Result<bool> {
    if meta.path.is_ident("short") {
        config.short = Some(if meta.input.is_empty() || meta.input.peek(Token![,]) {
            None
        } else {
            Some(meta.value()?.parse::<syn::LitChar>()?.value())
        });
    } else if meta.path.is_ident("implicit") {
        config.implicit = Some(meta.value()?.parse()?);
    } else if meta.path.is_ident("default") {
        config.default = if meta.input.is_empty() || meta.input.peek(Token![,]) {
            DefaultValue::Default
        } else {
            DefaultValue::Expr {
                default_expr: Box::new(meta.value()?.parse()?),
            }
        };
    } else if meta.path.is_ident("default_text") {
        config.default_text = Some(meta.value()?.parse::<LitStr>()?.value());
    } else if meta.path.is_ident("legacy_field") {
        let original_name = meta.value()?.parse::<LitStr>()?.value();

        if original_name.trim().is_empty() {
            return Err(meta.error("legacy_field needs the original setting name"));
        }

        config.legacy_field = Some(original_name);
    } else {
        return Ok(false);
    }

    Ok(true)
}

/// Parses in-app metadata attributes such as control, range and format.
fn parse_ui_value(meta: &ParseNestedMeta<'_>, config: &mut FieldConfig) -> syn::Result<bool> {
    if meta.path.is_ident("in_ui") {
        config.ui.in_ui = Some(parse_in_ui(meta)?);
    } else if meta.path.is_ident("ui") {
        let control_name = meta.value()?.parse::<LitStr>()?.value();
        config.ui.ui = Some(match control_name.as_str() {
            "toggle" => UiKind::Toggle,
            "slider" => UiKind::Slider,
            "options" => UiKind::Options,
            _ => {
                return Err(meta.error("ui must be one of: toggle, slider, options"));
            }
        });
    } else if meta.path.is_ident("min") {
        config.ui.min = Some(parse_number(meta)?);
    } else if meta.path.is_ident("max") {
        config.ui.max = Some(parse_number(meta)?);
    } else if meta.path.is_ident("step") {
        config.ui.step = Some(parse_number(meta)?);
    } else if meta.path.is_ident("format") {
        let format_name = meta.value()?.parse::<LitStr>()?.value();
        config.ui.format = Some(match format_name.as_str() {
            "number" => UiFormat::Number,
            "clock" => UiFormat::Clock,
            _ => return Err(meta.error("format must be one of: number, clock")),
        });
    } else {
        return Ok(false);
    }

    Ok(true)
}

/// Parses `conflict` into the field's conflict list; returns whether it matched.
fn parse_conflict(meta: &ParseNestedMeta<'_>, config: &mut FieldConfig) -> syn::Result<bool> {
    if !meta.path.is_ident("conflict") {
        return Ok(false);
    }

    config.conflicts = parse_conflicts(meta)?;

    Ok(true)
}

/// Parses one field name or a list of field names for `conflict`.
fn parse_conflicts(meta: &ParseNestedMeta<'_>) -> syn::Result<Vec<String>> {
    let expr: syn::Expr = meta.value()?.parse()?;
    let values = match expr {
        syn::Expr::Array(array) => array.elems.into_iter().collect::<Vec<_>>(),
        other => vec![other],
    };
    let mut conflicts = Vec::new();

    for expr_value in values {
        let syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(name),
            ..
        }) = expr_value
        else {
            return Err(meta.error("conflict expects field names as strings"));
        };
        let name = name.value();

        if name.trim().is_empty() {
            return Err(meta.error("conflict field name cannot be empty"));
        }

        conflicts.push(name);
    }

    if conflicts.is_empty() {
        return Err(meta.error("conflict needs at least one field name"));
    }

    Ok(conflicts)
}

/// Parses a string page or explicit `false` hide value for `in_ui`.
fn parse_in_ui(meta: &ParseNestedMeta<'_>) -> syn::Result<UiAttr> {
    let expr: syn::Expr = meta.value()?.parse()?;

    match expr {
        syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(page),
            ..
        }) => Ok(UiAttr::Page {
            label: page.value(),
        }),
        syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Bool(hide_flag),
            ..
        }) if !hide_flag.value() => Ok(UiAttr::Hide),
        _ => Err(meta.error("in_ui expects a page name or false")),
    }
}

/// Parses a float or integer literal, including a leading minus sign.
fn parse_number(meta: &ParseNestedMeta<'_>) -> syn::Result<f32> {
    fn literal_number(expr: syn::Expr) -> Option<f32> {
        match expr {
            syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Float(number),
                ..
            }) => number.base10_parse::<f32>().ok(),
            syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Int(number),
                ..
            }) => number.base10_parse::<f32>().ok(),
            syn::Expr::Unary(unary) if matches!(unary.op, syn::UnOp::Neg(_)) => {
                literal_number(*unary.expr).map(|number| -number)
            }
            _ => None,
        }
    }

    let expr: syn::Expr = meta.value()?.parse()?;

    literal_number(expr).ok_or_else(|| meta.error("expected a number"))
}

/// Joins the doc lines and rejects empty, name-only or very short text, because
/// it becomes help and reference prose.
pub(crate) fn docs_for(attrs: &[Attribute], ident: &Ident, what: &str) -> syn::Result<Vec<String>> {
    let mut lines = Vec::new();

    for attr in attrs {
        if attr.path().is_ident("doc")
            && let Meta::NameValue(name_value) = &attr.meta
            && let Expr::Lit(ExprLit {
                lit: Lit::Str(text),
                ..
            }) = &name_value.value
        {
            lines.push(text.value().trim().to_string());
        }
    }

    let joined = lines.join(" ");
    let normalized = joined.trim_end_matches('.').trim().to_lowercase();
    let field_name = ident.to_string().replace('_', " ").to_lowercase();

    if normalized.is_empty() || normalized == field_name {
        return Err(syn::Error::new_spanned(
            ident,
            format!("{what} needs a description that explains what it controls"),
        ));
    }

    if joined.chars().count() < 12 {
        return Err(syn::Error::new_spanned(
            ident,
            format!("{what} description is too short"),
        ));
    }

    Ok(lines)
}
