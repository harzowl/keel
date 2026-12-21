//! Configuration assignment audit records and trace flushing.

use std::fmt;
use std::path::PathBuf;

/// Source that supplied one resolved configuration value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssignmentSource {
    /// Dedicated command-line option.
    DedicatedOption {
        /// Long option name including leading dashes.
        option: String,
    },

    /// `--set KEY=VALUE` override.
    Set,

    /// Environment variable alias.
    Environment {
        /// Environment variable name that supplied the value.
        name: String,
    },

    /// TOML config file key.
    Toml {
        /// File path that was read.
        path: PathBuf,

        /// Dotted setting key inside the file.
        key: String,
    },

    /// Compiled-in default.
    Default,

    /// Dynamic assignment from the configuration builder.
    Dynamic,

    /// Default config file generation or inspection.
    DefaultConfigFile {
        /// Path written or inspected.
        path: PathBuf,

        /// Whether the loader created the file in this run.
        created: bool,
    },
}

/// Reduces a config path to its last component so logs avoid local directories.
fn visible_file_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || "config".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

impl fmt::Display for AssignmentSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DedicatedOption { option } => write!(formatter, "dedicated option {option}"),
            Self::Set => write!(formatter, "--set"),
            Self::Environment { name } => write!(formatter, "environment {name}"),
            Self::Toml { path, key } => {
                write!(formatter, "toml {}#{key}", visible_file_name(path))
            }
            Self::Default => write!(formatter, "compiled default"),
            Self::Dynamic => write!(formatter, "dynamic builder assignment"),
            Self::DefaultConfigFile { path, created } => write!(
                formatter,
                "default config file {} ({})",
                visible_file_name(path),
                if *created { "created" } else { "existing" }
            ),
        }
    }
}

/// Dotted key, rendered value and redaction state of one recorded assignment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignmentDetail {
    /// Dotted setting key such as `paths.input_dir`.
    pub key: String,

    /// Resolved value text; already redacted for secret fields.
    pub resolved_value: String,

    /// Whether the owning field opted into redaction.
    pub secret: bool,
}

/// One recorded setting assignment with its dotted key, value and source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingAssignment {
    /// Dotted setting key, resolved value text and redaction state.
    pub detail: AssignmentDetail,

    /// Source that supplied the value.
    pub source: AssignmentSource,
}

/// Collection of assignment records held by a loaded configuration.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ConfigAudit {
    /// Records in resolution order.
    assignments: Vec<SettingAssignment>,
}

impl ConfigAudit {
    /// Creates an empty audit trail.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one resolved setting assignment.
    pub fn record(
        &mut self,
        key: impl Into<String>,
        resolved_value: impl Into<String>,
        source: AssignmentSource,
        secret: bool,
    ) {
        self.assignments.push(SettingAssignment {
            detail: AssignmentDetail {
                key: key.into(),
                resolved_value: resolved_value.into(),
                secret,
            },
            source,
        });
    }

    /// Records one dynamic builder assignment.
    pub fn record_dynamic(
        &mut self,
        key: impl Into<String>,
        recorded_value: impl Into<String>,
        secret: bool,
    ) {
        let audit_value = if secret {
            "[redacted]".to_owned()
        } else {
            recorded_value.into()
        };

        self.record(key, audit_value, AssignmentSource::Dynamic, secret);
    }

    /// Records the default config file path and whether it was created.
    pub fn record_default_file(&mut self, path: &std::path::Path, created: bool) {
        self.assignments.push(SettingAssignment {
            detail: AssignmentDetail {
                key: "config.file".to_owned(),
                resolved_value: visible_file_name(path),
                secret: false,
            },
            source: AssignmentSource::DefaultConfigFile {
                path: path.to_path_buf(),
                created,
            },
        });
    }

    /// Returns every recorded assignment in order.
    #[must_use]
    pub fn assignments(&self) -> &[SettingAssignment] {
        &self.assignments
    }

    /// Appends records from another audit trail.
    pub fn extend(&mut self, other: &Self) {
        self.assignments.extend(other.assignments.iter().cloned());
    }

    /// Emits every assignment through the shared trace logger.
    pub fn flush(&self) {
        for assignment in &self.assignments {
            let display_value = if assignment.detail.secret {
                "[redacted]"
            } else {
                assignment.detail.resolved_value.as_str()
            };

            tracing::info!(
                target: "repo_tools::config",
                key = %assignment.detail.key,
                value = %display_value,
                source = %assignment.source,
                "setting assigned"
            );
        }
    }
}
