//! Render the generated end-user reference.

use std::fmt::Write as _;

use super::meta::join_section_path;
use super::{FieldMeta, SectionMeta};

/// Renders the end-user reference from the schema.
///
/// The output uses headings and bullets rather than tables so long
/// descriptions stay readable. Field docs are inserted verbatim, including
/// their code fences and examples.
#[must_use]
pub fn render_markdown(
    title: &str,
    prefix: &str,
    file: &str,
    app: &str,
    sections: &[SectionMeta],
) -> String {
    let mut out = String::new();

    render_markdown_header(&mut out, title, prefix, file, app);

    for section in sections {
        render_section(&mut out, section, prefix, "");
    }

    out
}

/// Writes the generated-file banner, title, precedence and environment notes.
fn render_markdown_header(out: &mut String, title: &str, prefix: &str, file: &str, app: &str) {
    let _ = writeln!(
        out,
        "<!-- Generated from the {title} settings schema. Do not edit. -->"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "# {title} configuration");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "{title} reads its settings from `{file}` in the platform config directory.\nThe default is `<config-dir>/{app}/{file}`; a missing default file is created from the compiled defaults, and missing settings are added to an existing default file without replacing existing values. Runtime overrides are never written.\nThe schema rejects unknown keys by dotted path."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "## Precedence");
    let _ = writeln!(out);
    let _ = writeln!(out, "1. Dedicated command-line option.");
    let _ = writeln!(out, "2. `--set section.field=value`.");
    let _ = writeln!(out, "3. `{prefix}*` environment variable.");
    let _ = writeln!(out, "4. `[section] field = ...` in `{file}`.");
    let _ = writeln!(out, "5. Built-in default.");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "A dedicated option and `--set` for the same field are rejected together."
    );
}

/// Renders one settings section heading, its fields and nested sections.
fn render_section(out: &mut String, section: &SectionMeta, prefix: &str, parent_path: &str) {
    let path = join_section_path(parent_path, section.key);
    let _ = writeln!(out);
    let _ = writeln!(out, "## {}", title_case(&path));
    let _ = writeln!(out);
    let _ = writeln!(out, "{}", section.docs.trim());

    if let Some(page) = section.in_ui {
        let _ = writeln!(out);
        let _ = writeln!(out, "In-app page: `{page}`.");
    }

    for field in section.fields {
        render_field(out, &path, field, prefix);
    }

    for child in section.children {
        render_section(out, child, prefix, &path);
    }
}

/// Renders the heading, source bullets, docs and possible values for one field.
fn render_field(out: &mut String, section: &str, field: &FieldMeta, prefix: &str) {
    let path = format!("{section}.{}", field.binding.key);
    let _ = writeln!(out);
    let _ = writeln!(out, "### {}", heading(field, &path));
    let _ = writeln!(out);
    render_binding_meta(out, &path, field, prefix);
    render_in_ui_meta(out, field);

    let _ = writeln!(out);
    let _ = writeln!(out, "{}", field.documentation.docs.trim());

    if !field.documentation.values.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "Possible values:");
        let _ = writeln!(out);

        for value in field.documentation.values {
            let _ = writeln!(out, "- `{}` - {}", value.name, value.help);
        }
    }
}

/// Renders environment, legacy, TOML, required, default and conflict bullets.
fn render_binding_meta(out: &mut String, path: &str, field: &FieldMeta, prefix: &str) {
    if let Some(env) = field.binding.env {
        let _ = writeln!(out, "- Environment: `{prefix}{env}`");
    }

    if let Some(legacy_field) = field.binding.legacy_field {
        let _ = writeln!(out, "- Legacy field: `{legacy_field}`");
    }

    if field.behavior.config {
        let _ = writeln!(out, "- TOML: `{path}`");
        let _ = writeln!(out, "- Override: `--set {path}=<VALUE>`");
    }

    if field.behavior.required {
        let _ = writeln!(out, "- Required");
    }

    if let Some(default) = field.documentation.default {
        let _ = writeln!(out, "- Default: {default}");
    }

    if !field.behavior.conflicts.is_empty() {
        let names = field
            .behavior
            .conflicts
            .iter()
            .map(|name| format!("`{name}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(out, "- Conflicts: {names}");
    }
}

/// Renders in-app control, range, format and override bullets.
fn render_in_ui_meta(out: &mut String, field: &FieldMeta) {
    if let Some(ui) = field.in_app.control {
        let _ = writeln!(out, "- In-app control: `{}`", ui.as_str());
    }

    if let Some(range) = field.in_app.range {
        let _ = writeln!(
            out,
            "- In-app range: {} to {} (step {})",
            range.min, range.max, range.step
        );
    }

    if let Some(format) = field.in_app.format {
        let _ = writeln!(out, "- In-app format: `{}`", format.as_str());
    }

    match field.in_app.placement {
        Some(super::UiOverride::Hide) => {
            let _ = writeln!(out, "- In-app: hidden");
        }
        Some(super::UiOverride::Page { page }) => {
            let _ = writeln!(out, "- In-app page: `{page}`");
        }
        None => {}
    }
}

/// Returns the heading for a field, using the flag when it has one.
fn heading(field: &FieldMeta, path: &str) -> String {
    field.binding.long.map_or_else(
        || format!("`{path}`"),
        |long| {
            if field.behavior.switch {
                return format!("`--{long}`");
            }

            let value = field.binding.key.to_uppercase().replace('-', "_");

            if field.behavior.implicit {
                format!("`--{long} [<{value}>]`")
            } else {
                format!("`--{long} <{value}>`")
            }
        },
    )
}

/// Converts `scene_build_budget` to `Scene Build Budget`.
#[must_use]
pub fn title_case(key: &str) -> String {
    let mut out = String::new();

    for (index, word) in key.split(['_', '-', '.']).enumerate() {
        if index > 0 {
            out.push(' ');
        }

        let mut chars = word.chars();

        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());

            for rest in chars {
                out.extend(rest.to_lowercase());
            }
        }
    }

    out
}
