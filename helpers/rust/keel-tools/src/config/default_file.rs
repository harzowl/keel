//! Default configuration file rendering and atomic creation.

use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::Serialize;
use toml::{Table, Value};
use toml_edit::{DocumentMut, Item, TableLike, Value as EditValue};

use super::meta::join_section_path;
use super::{ConfigError, SectionMeta};

/// Result of ensuring the default config file exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultConfigWrite {
    /// Path of the default config file.
    pub path: PathBuf,

    /// Whether this call created the file.
    pub created: bool,
}

/// Serializer helper that omits optional values that cannot be represented in TOML.
pub fn insert_default_value<T: Serialize>(table: &mut Table, key: &str, value: &T) {
    if let Ok(converted) = Value::try_from(value) {
        table.insert(key.to_owned(), converted);
    }
}

/// Builds a TOML value from a settings value implementing [`DefaultDocument`].
#[must_use]
pub fn default_document<T: DefaultDocument>(value: &T) -> Value {
    let mut table = Table::new();

    value.write_default_document(&mut table);

    Value::Table(table)
}

impl DefaultConfigWrite {
    /// Creates a missing default config file or adds missing settings to it.
    ///
    /// Existing keys, values, comments and ordering stay untouched. Missing
    /// schema settings are filled from `defaults`. Returns `None` when the file
    /// already contains every configured setting, and writes atomically so an
    /// interrupted write leaves no partial file.
    pub(super) fn write_missing(
        path: &Path,
        existing: Option<&str>,
        sections: &[SectionMeta],
        defaults: &Value,
    ) -> Result<Option<Self>, ConfigError> {
        match existing {
            None => {
                if path.exists() {
                    return Ok(None);
                }

                let text = render_default_config(sections, defaults);

                atomic_write(path, text.as_bytes())?;

                Ok(Some(Self {
                    path: path.to_path_buf(),
                    created: true,
                }))
            }
            Some(text) => {
                let Some(updated) = merge_missing_config(path, text, sections, defaults)? else {
                    return Ok(None);
                };

                atomic_replace(path, updated.as_bytes())?;

                Ok(Some(Self {
                    path: path.to_path_buf(),
                    created: false,
                }))
            }
        }
    }
}

/// Adds missing schema settings to an existing TOML document.
fn merge_missing_config(
    path: &Path,
    existing: &str,
    sections: &[SectionMeta],
    defaults: &Value,
) -> Result<Option<String>, ConfigError> {
    let mut document = existing
        .parse::<DocumentMut>()
        .map_err(|source| ConfigError::Update {
            path: path.to_path_buf(),
            source: Box::new(source),
        })?;
    let Some(defaults) = defaults.as_table() else {
        return Ok(None);
    };
    let mut changed = false;

    merge_sections(document.as_table_mut(), sections, defaults, &mut changed);

    if !changed {
        return Ok(None);
    }

    Ok(Some(document.to_string()))
}

/// Adds missing leaf settings and nested sections under one parent table.
fn merge_sections(
    table: &mut dyn TableLike,
    sections: &[SectionMeta],
    defaults: &Table,
    changed: &mut bool,
) {
    for section in sections {
        let Some(section_defaults) = defaults.get(section.key).and_then(Value::as_table) else {
            continue;
        };

        if table.contains_key(section.key) {
            if let Some(section_table) =
                table.get_mut(section.key).and_then(Item::as_table_like_mut)
            {
                merge_section(section_table, section, section_defaults, changed);
            }

            continue;
        }

        let mut section_table = toml_edit::Table::new();

        merge_section(&mut section_table, section, section_defaults, changed);

        if !section_table.is_empty() {
            table.insert(section.key, Item::Table(section_table));
            *changed = true;
        }
    }
}

/// Adds missing leaf settings and nested sections inside one section table.
fn merge_section(
    table: &mut dyn TableLike,
    section: &SectionMeta,
    defaults: &Table,
    changed: &mut bool,
) {
    for field in section.fields {
        if !field.behavior.config {
            continue;
        }

        let Some(value) = defaults.get(field.binding.key) else {
            continue;
        };

        if table.contains_key(field.binding.key) {
            continue;
        }

        table.insert(field.binding.key, Item::Value(edit_value(value)));
        *changed = true;
    }

    merge_sections(table, section.children, defaults, changed);
}

/// Converts one parsed TOML value into an editable TOML value.
fn edit_value(value: &Value) -> EditValue {
    match value {
        Value::String(text) => EditValue::from(text.clone()),
        Value::Integer(number) => EditValue::from(*number),
        Value::Float(number) => EditValue::from(*number),
        Value::Boolean(flag) => EditValue::from(*flag),
        Value::Datetime(datetime) => EditValue::from(*datetime),
        Value::Array(values) => {
            let mut array = toml_edit::Array::new();

            for item in values {
                array.push(edit_value(item));
            }

            EditValue::Array(array)
        }
        Value::Table(table) => {
            let mut inline = toml_edit::InlineTable::new();

            for (key, item) in table {
                inline.insert(key, edit_value(item));
            }

            EditValue::InlineTable(inline)
        }
    }
}

/// Renders schema comments and compiled defaults into TOML text.
#[must_use]
pub fn render_default_config(sections: &[SectionMeta], defaults: &Value) -> String {
    let mut out =
        String::from("# Default configuration generated from the compiled schema defaults.\n");
    let root = defaults.as_table();

    for section in sections {
        if let Some(table) = root.and_then(|table| nested_table(table, section.key)) {
            render_section(&mut out, section, table, "");
        }
    }

    out
}

/// Resolves one dotted section key into its TOML table.
fn nested_table<'a>(root: &'a Table, path: &str) -> Option<&'a Table> {
    let mut table = root;

    for part in path.split('.') {
        table = table.get(part)?.as_table()?;
    }

    Some(table)
}

/// Appends one schema section, its documented fields and nested sections.
fn render_section(out: &mut String, section: &SectionMeta, table: &Table, parent_path: &str) {
    let path = join_section_path(parent_path, section.key);
    let _ = writeln!(out);
    write_comment_block(out, section.docs);

    if !table.is_empty() {
        let _ = writeln!(out, "[{path}]");
    }

    for field in section.fields {
        if !field.behavior.config {
            continue;
        }

        let Some(value) = table.get(field.binding.key) else {
            continue;
        };

        write_comment_block(out, field.documentation.docs);

        let _ = writeln!(out, "{} = {}", field.binding.key, format_value(value));
    }

    for child in section.children {
        let Some(child_table) = table.get(child.key).and_then(Value::as_table) else {
            continue;
        };

        render_section(out, child, child_table, &path);
    }
}

/// Writes a documentation comment block before a TOML key or table.
fn write_comment_block(out: &mut String, docs: &str) {
    for line in docs.lines() {
        let trimmed = line.trim();

        if trimmed.is_empty() {
            let _ = writeln!(out, "#");
        } else {
            let _ = writeln!(out, "# {trimmed}");
        }
    }
}

/// Formats one TOML value in an inline, single-line representation.
fn format_value(value: &Value) -> String {
    match value {
        Value::String(text) => quote_toml_string(text),
        Value::Integer(number) => number.to_string(),
        Value::Float(number) => format!("{number:?}"),
        Value::Boolean(flag) => flag.to_string(),
        Value::Datetime(datetime) => datetime.to_string(),
        Value::Array(values) => format_inline(values, "[", "]"),
        Value::Table(table) => format_table(table),
    }
}

/// Joins formatted array items inside the requested delimiters.
fn format_inline(values: &[Value], open: &str, close: &str) -> String {
    let items = values
        .iter()
        .map(format_value)
        .collect::<Vec<_>>()
        .join(", ");

    format!("{open}{items}{close}")
}

/// Formats a table as an inline TOML map.
fn format_table(table: &Table) -> String {
    let items = table
        .iter()
        .map(|(key, item)| format!("{key} = {}", format_value(item)))
        .collect::<Vec<_>>()
        .join(", ");

    format!("{{ {items} }}")
}

/// Quotes one TOML basic string with control characters escaped.
fn quote_toml_string(value: &str) -> String {
    let mut out = String::from("\"");

    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            character if character.is_control() => {
                let _ = write!(out, "\\u{:04x}", character as u32);
            }
            character => out.push(character),
        }
    }

    out.push('"');

    out
}

/// Writes bytes to a sibling temporary file and returns its path.
fn write_sibling_temp(path: &Path, bytes: &[u8]) -> Result<PathBuf, ConfigError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| write_error(path, source))?;
    }

    let temp = temp_path(path);
    let result = write_temp_file(path, &temp, |file| file.write_all(bytes));

    if let Err(error) = result {
        let _ = fs::remove_file(&temp);

        return Err(error);
    }

    Ok(temp)
}

/// Writes bytes to a missing destination file without replacing an existing one.
fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), ConfigError> {
    let temp = write_sibling_temp(path, bytes)?;

    if path.exists() {
        let _ = fs::remove_file(&temp);

        return Ok(());
    }

    remove_temp_on_error(path, &temp, fs::rename(&temp, path))
}

/// Writes bytes atomically over an existing destination file.
fn atomic_replace(path: &Path, bytes: &[u8]) -> Result<(), ConfigError> {
    let temp = write_sibling_temp(path, bytes)?;

    if let Ok(metadata) = fs::metadata(path)
        && let Err(source) = fs::set_permissions(&temp, metadata.permissions())
    {
        let _ = fs::remove_file(&temp);

        return Err(write_error(path, source));
    }

    remove_temp_on_error(path, &temp, fs::rename(&temp, path))
}

/// Removes the temporary sibling when renaming into place fails.
fn remove_temp_on_error(
    path: &Path,
    temp: &Path,
    result: std::io::Result<()>,
) -> Result<(), ConfigError> {
    result.map_err(|source| {
        let _ = fs::remove_file(temp);

        write_error(path, source)
    })
}

/// Returns a unique sibling temporary path in the destination directory.
fn temp_path(path: &Path) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    let suffix = COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("config");

    path.with_file_name(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        suffix
    ))
}

/// Wraps one filesystem error with the destination path.
fn write_error(path: &Path, source: std::io::Error) -> ConfigError {
    ConfigError::Write {
        path: path.to_path_buf(),
        source,
    }
}

/// Writes through a temporary file and renames it into the final path.
#[cfg(test)]
pub(super) fn atomic_write_with(
    destination: &Path,
    temporary: &Path,
    apply: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> Result<(), ConfigError> {
    let result = write_temp_file(destination, temporary, apply);

    if result.is_err() {
        let _ = fs::remove_file(temporary);

        return result;
    }

    if destination.exists() {
        let _ = fs::remove_file(temporary);

        return Ok(());
    }

    fs::rename(temporary, destination).map_err(|source| write_error(destination, source))
}

/// Creates the temporary file and applies the caller's write closure.
fn write_temp_file<F>(destination: &Path, temporary: &Path, apply: F) -> Result<(), ConfigError>
where
    F: FnOnce(&mut File) -> std::io::Result<()>,
{
    let mut options = OpenOptions::new();

    options.write(true).create_new(true);

    let mut file = options
        .open(temporary)
        .map_err(|source| write_error(destination, source))?;

    apply(&mut file).map_err(|source| write_error(destination, source))?;
    file.sync_all()
        .map_err(|source| write_error(destination, source))?;

    Ok(())
}

/// Settings types that can describe their current values as a TOML table.
pub trait DefaultDocument {
    /// Adds this settings value's config fields to `table`.
    fn write_default_document(&self, table: &mut Table);
}
