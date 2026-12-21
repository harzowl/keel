//! Default configuration file rendering and atomic creation.

use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::Serialize;
use toml::{Table, Value};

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
pub fn insert_default_value<T: Serialize>(table: &mut Table, key: &str, setting_value: &T) {
    if let Ok(converted) = Value::try_from(setting_value) {
        table.insert(key.to_owned(), converted);
    }
}

/// Builds a TOML value from a settings value implementing [`DefaultDocument`].
#[must_use]
pub fn default_document<T: DefaultDocument>(settings_value: &T) -> Value {
    let mut table = Table::new();

    settings_value.write_default_document(&mut table);

    Value::Table(table)
}

impl DefaultConfigWrite {
    /// Writes the compiled defaults to a missing default config file.
    ///
    /// Returns `created = false` without modifying an existing file, and
    /// writes atomically so an interrupted write leaves no partial file.
    pub(super) fn write(
        path: &Path,
        sections: &[SectionMeta],
        defaults: &Value,
    ) -> Result<Self, ConfigError> {
        if path.exists() {
            return Ok(Self {
                path: path.to_path_buf(),
                created: false,
            });
        }

        let text = render_default_config(sections, defaults);

        atomic_write(path, text.as_bytes())?;

        Ok(Self {
            path: path.to_path_buf(),
            created: true,
        })
    }
}

/// Renders schema comments and compiled defaults into TOML text.
#[must_use]
pub fn render_default_config(sections: &[SectionMeta], defaults: &Value) -> String {
    let mut out =
        String::from("# Default configuration generated from the compiled schema defaults.\n");
    let root = defaults.as_table();

    for section in sections {
        if let Some(table) = root
            .and_then(|table| table.get(section.key))
            .and_then(Value::as_table)
        {
            render_section(&mut out, section, table);
        }
    }

    out
}

/// Appends one schema section and its documented fields.
fn render_section(out: &mut String, section: &SectionMeta, table: &Table) {
    let _ = writeln!(out);
    write_comment_block(out, section.docs);

    if !table.is_empty() {
        let _ = writeln!(out, "[{}]", section.key);
    }

    for field in section.fields {
        if !field.behavior.config {
            continue;
        }

        let Some(field_value) = table.get(field.binding.key) else {
            continue;
        };

        write_comment_block(out, field.documentation.docs);

        let _ = writeln!(out, "{} = {}", field.binding.key, format_value(field_value));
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
fn format_value(toml_value: &Value) -> String {
    match toml_value {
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
        .map(|(key, field_value)| format!("{key} = {}", format_value(field_value)))
        .collect::<Vec<_>>()
        .join(", ");

    format!("{{ {items} }}")
}

/// Quotes one TOML basic string with control characters escaped.
fn quote_toml_string(text: &str) -> String {
    let mut out = String::from("\"");

    for character in text.chars() {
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

/// Writes bytes to a sibling temporary file and renames it into place.
fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), ConfigError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| write_error(path, source))?;
    }

    let temporary = temp_path(path);
    let write_result = atomic_write_with(path, &temporary, |file| file.write_all(bytes));

    if write_result.is_err() {
        let _ = fs::remove_file(&temporary);
    }

    write_result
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
pub(super) fn atomic_write_with(
    destination: &Path,
    temporary: &Path,
    apply: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> Result<(), ConfigError> {
    let write_result = write_temp_file(destination, temporary, apply);

    if write_result.is_err() {
        let _ = fs::remove_file(temporary);

        return write_result;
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

/// Settings types that can describe their compiled defaults as a TOML table.
pub trait DefaultDocument {
    /// Adds this settings value's config fields to `table`.
    fn write_default_document(&self, table: &mut Table);
}
