#![deny(unsafe_code)]

//! Schema-generated application settings.
//!
//! Settings are declared once with [`AgentConfig`]. The default surface is
//! TOML plus `--set`; a field opts into a dedicated command-line option with
//! `#[config(cli)]` and into an environment alias with `#[config(env)]`.
//!
//! Priority is dedicated option, then `--set`, then environment, then TOML,
//! then the compiled default. A dedicated option and `--set` for the same
//! field are rejected together instead of silently choosing one.
//!
//! ```no_run
//! #[derive(repo_tools::config::AgentConfig)]
//! #[config(prefix = "EXAMPLE", file = "example.toml", title = "Example", app = "example")]
//! struct Settings {
//!     /// Directory containing the application input data.
//!     #[config(cli, env, required)]
//!     input_dir: std::path::PathBuf,
//! }
//!
//! let settings = Settings::load().expect("settings");
//! println!("{}", settings.input_dir.display());
//! ```

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

mod args;
mod audit;
mod builder;
mod default_file;
mod meta;
mod paths;

#[cfg(test)]
mod tests;

pub use audit::{AssignmentDetail, AssignmentSource, ConfigAudit, SettingAssignment};
pub use builder::{ConfigBuilder, Loaded, SettingsLoad, SettingsValues};
pub use default_file::{
    DefaultConfigWrite, DefaultDocument, default_document, insert_default_value,
    render_default_config,
};
pub use meta::{
    FieldBehavior, FieldBinding, FieldDocumentation, FieldMeta, FieldUi, SectionMeta, UiControl,
    UiFormat, UiOverride, UiRange, UiValue, ValueMeta,
};
pub use paths::{default_cache_dir, default_config_dir, default_config_path, default_data_dir};

pub use clap;
pub use repo_tools_derive::{AgentConfig, AgentValueEnum};
pub use serde;
pub use toml;

/// Why settings could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// I/O failure opening or reading a config file, separate from parse errors.
    #[error("cannot read {path}: {source}")]
    Read {
        /// Path shown in the error so callers can report the file that failed.
        path: PathBuf,

        /// Original I/O failure, preserved so callers can inspect the kind.
        source: std::io::Error,
    },

    /// TOML syntax or structure failure, separate from filesystem errors.
    #[error("cannot parse {path}: {source}")]
    Parse {
        /// Path shown in the error so callers can report the file that failed.
        path: PathBuf,

        /// Parser error with the line and column that rejected the document.
        source: toml::de::Error,
    },

    /// `--set` appeared without a value.
    #[error("--set needs KEY=VALUE")]
    SetMissingValue,

    /// `--set` had no `=`.
    #[error("--set expects KEY=VALUE, got '{pair}'")]
    SetFormat {
        /// Pair exactly as the user wrote it.
        pair: String,
    },

    /// A `--set` path matched no field in the schema.
    #[error("unknown setting '{setting_path}'{hint}")]
    UnknownSetting {
        /// Dotted setting path that was not found.
        setting_path: String,

        /// Suggestion or fallback text after the quoted path.
        hint: String,
    },

    /// A TOML key named an unknown setting.
    #[error("cannot parse {path}: unknown setting '{setting_path}'{hint}")]
    UnknownConfigKey {
        /// Config file that contained the key.
        path: PathBuf,

        /// Dotted setting path that was not found.
        setting_path: String,

        /// Suggestion or fallback text after the quoted path.
        hint: String,
    },

    /// A required setting was not provided by any source.
    #[error("missing required setting '{key}'")]
    Missing {
        /// Dotted setting path.
        key: String,
    },

    /// A dedicated option and `--set` target the same field.
    #[error("--set {path} duplicates --{option}; pass one or the other")]
    SetConflicts {
        /// Dotted setting path passed to `--set`.
        path: String,

        /// Dedicated long option supplied on the same command line.
        option: &'static str,
    },

    /// Two mutually exclusive settings are both enabled.
    #[error("settings '{left}' and '{right}' conflict; enable only one")]
    Conflict {
        /// Dotted path of the first enabled setting.
        left: String,

        /// Dotted path of the second enabled setting.
        right: String,
    },

    /// The command line was invalid.
    #[error(transparent)]
    Cli {
        /// Clap's error, including help and usage text.
        #[from]
        source: clap::Error,
    },

    /// A config file could not be written.
    #[error("cannot write {path}: {source}")]
    Write {
        /// Config path that could not be written.
        path: PathBuf,

        /// Underlying filesystem error.
        source: std::io::Error,
    },

    /// Trace initialization failed.
    #[error(transparent)]
    Trace {
        /// Shared trace initialization error.
        #[from]
        source: crate::trace::TraceError,
    },
}

/// Replaces `--set KEY=VALUE` with hidden clap arguments.
///
/// The hidden arguments give `--set` the same parsers as dedicated options
/// without showing a second flag in help. Callers resolve the conflict between a
/// dedicated option and `--set` after parsing, because clap knows whether the
/// value came from a flag or from the environment.
///
/// ```text
/// args    = ["app", "--set", "paths.data_dir=/data"]
/// targets = ["paths.data_dir"]
/// result  = ["app", "--set.paths.data_dir=/data"]
/// ```
pub fn apply_set_args(
    args: Vec<OsString>,
    targets: &[String],
) -> Result<Vec<OsString>, ConfigError> {
    let args::SetArguments { mut kept, pairs } = args::SetArguments::split(args)?;
    let mut values = HashMap::new();

    for pair in pairs {
        let (setting_path, setting_value) = pair
            .split_once('=')
            .ok_or_else(|| ConfigError::SetFormat { pair: pair.clone() })?;

        if !targets.iter().any(|target| target == setting_path) {
            return Err(unknown_setting(setting_path, targets));
        }

        values.insert(setting_path.to_string(), setting_value.to_string());
    }

    for (setting_path, setting_value) in values {
        kept.push(OsString::from(format!(
            "--set.{setting_path}={setting_value}"
        )));
    }

    Ok(kept)
}

/// Builds the unknown-setting error with the closest candidate.
fn unknown_setting(setting_path: &str, candidates: &[String]) -> ConfigError {
    ConfigError::UnknownSetting {
        setting_path: setting_path.to_string(),
        hint: suggestion_hint(setting_path, candidates),
    }
}

/// Builds the unknown-key error for a config file.
fn unknown_config_key(setting_path: &str, candidates: &[String], path: &Path) -> ConfigError {
    ConfigError::UnknownConfigKey {
        path: path.to_path_buf(),
        setting_path: setting_path.to_string(),
        hint: suggestion_hint(setting_path, candidates),
    }
}

/// Returns the suffix after the quoted path: a suggestion or a `--help`
/// pointer.
fn suggestion_hint(setting_path: &str, candidates: &[String]) -> String {
    suggest(setting_path, candidates).map_or_else(
        || "; run --help to list settings".to_string(),
        |suggestion| format!("; did you mean '{suggestion}'?"),
    )
}

/// Picks the highest-scoring Jaro–Winkler candidate above `0.82`.
fn suggest(requested_path: &str, candidates: &[String]) -> Option<String> {
    candidates
        .iter()
        .map(|candidate| (strsim::jaro_winkler(requested_path, candidate), candidate))
        .filter(|(score, _)| *score > 0.82)
        .max_by(|left, right| left.0.total_cmp(&right.0))
        .map(|(_, candidate)| candidate.clone())
}

/// Appends one field to the compile-time uniqueness buffer.
///
/// # Panics
///
/// Panics when the settings tree holds more fields than the buffer allows.
pub const fn push_field(buf: &mut [Option<FieldMeta>], len: &mut usize, field: FieldMeta) {
    assert!(
        *len < buf.len(),
        "too many settings; raise the config field limit"
    );
    buf[*len] = Some(field);
    *len += 1;
}

/// Rejects duplicate long names, environment names and short options.
///
/// The derive calls this from a constant, so a collision inside the settings
/// tree fails the build instead of panicking on the first run.
///
/// # Panics
///
/// Panics when two fields share a long name, environment suffix or short option.
pub const fn validate_unique(fields: &[Option<FieldMeta>], len: usize) {
    let mut left = 0;

    while left < len {
        let Some(a) = fields[left] else {
            panic!("settings field buffer is not contiguous");
        };
        let mut right = left + 1;

        while right < len {
            let Some(b) = fields[right] else {
                panic!("settings field buffer is not contiguous");
            };

            if let (Some(left), Some(right)) = (a.binding.long, b.binding.long)
                && str_eq(left, right)
            {
                panic!("duplicate config option name; pick a different field name");
            }

            if let (Some(left), Some(right)) = (a.binding.env, b.binding.env)
                && str_eq(left, right)
            {
                panic!("duplicate config environment name; rename one field");
            }

            if let (Some(left), Some(right)) = (a.binding.short, b.binding.short)
                && left == right
            {
                panic!("duplicate config short option; remove one #[config(short)]");
            }

            right += 1;
        }

        left += 1;
    }
}

/// Byte-wise equality usable in a `const fn`, where `str::eq` is not.
const fn str_eq(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();

    if left.len() != right.len() {
        return false;
    }

    let mut index = 0;

    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }

        index += 1;
    }

    true
}

/// Options controlling one generated settings load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadOptions {
    /// Whether a missing default file is created from compiled defaults.
    pub write_default_config: bool,
}

impl Default for LoadOptions {
    fn default() -> Self {
        Self {
            write_default_config: true,
        }
    }
}

/// Generated settings that can load from explicit arguments with audit tracking.
pub trait LoadSettings: Sized {
    /// Loads settings and returns the assignment audit trail.
    fn load_from_options(
        args: Vec<std::ffi::OsString>,
        options: &LoadOptions,
    ) -> Result<SettingsLoad<Self>, ConfigError>;
}

/// Reads a config file, creating the default file when missing and enabled.
pub fn read_config_with_default<T: DefaultDocument + Default>(
    path: &Path,
    explicit: bool,
    options: &LoadOptions,
    sections: &[SectionMeta],
    audit: &mut ConfigAudit,
) -> Result<Option<String>, ConfigError> {
    let text = read_config(path, explicit)?;

    if text.is_none() && options.write_default_config {
        let defaults = default_document(&T::default());
        let written = DefaultConfigWrite::write(path, sections, &defaults)?;

        audit.record_default_file(&written.path, written.created);
    }

    Ok(text)
}

/// Reads a config file.
///
/// A missing default file is allowed; a missing explicit file is an error.
pub fn read_config(path: &Path, explicit: bool) -> Result<Option<String>, ConfigError> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && !explicit => Ok(None),
        Err(source) => Err(ConfigError::Read {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Parses a config document after validating every key against the schema.
///
/// The schema-aware pass turns `deny_unknown_fields` into a dotted path with a
/// suggestion, so a misspelled TOML key fails the same way as a misspelled
/// `--set` path.
pub fn parse_config<T: DeserializeOwned>(
    text: &str,
    path: &Path,
    known: &[String],
) -> Result<T, ConfigError> {
    let document: toml::Value = toml::from_str(text).map_err(|source| ConfigError::Parse {
        path: path.to_path_buf(),
        source,
    })?;
    let mut found = Vec::new();
    flatten_keys("", &document, &mut found);

    for key in found {
        if !known
            .iter()
            .any(|known| known == &key || known.starts_with(&format!("{key}.")))
        {
            return Err(unknown_config_key(&key, known, path));
        }
    }

    toml::from_str(text).map_err(|source| ConfigError::Parse {
        path: path.to_path_buf(),
        source,
    })
}

/// Collects every table and leaf path from a TOML value.
fn flatten_keys(prefix: &str, node: &toml::Value, out: &mut Vec<String>) {
    let Some(table) = node.as_table() else {
        if !prefix.is_empty() {
            out.push(prefix.to_string());
        }

        return;
    };

    for (key, child) in table {
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };

        if child.is_table() {
            out.push(path.clone());
        }

        flatten_keys(&path, child, out);
    }
}

mod markdown;

pub use markdown::{render_markdown, title_case};
