//! Configuration loading builder with optional trace setup.

use std::marker::PhantomData;

use crate::trace::{TraceGuards, TraceOptions};

use super::{ConfigAudit, ConfigError, LoadOptions, LoadSettings};

/// Resolved settings values grouped separately from audit and guard state.
pub struct SettingsValues<S> {
    /// Settings instance produced by the generated loader.
    pub settings: S,
}

/// Settings values paired with the assignment audit trail from one load.
pub struct SettingsLoad<S> {
    /// Resolved settings values grouped for composition with audit state.
    pub values: SettingsValues<S>,

    /// Recorded setting assignments and their sources.
    pub audit: ConfigAudit,
}

/// Settings returned by the configuration builder with their audit trail and guards.
pub struct Loaded<S> {
    /// Resolved settings values grouped for composition with runtime state.
    pub values: SettingsValues<S>,

    /// Trace guards that must stay alive until shutdown.
    pub guards: Option<TraceGuards>,

    /// Recorded setting assignments and their sources.
    pub audit: ConfigAudit,
}

/// Closure that builds trace options after settings are loaded.
type TraceBuilder<S> = Box<dyn FnOnce(&S) -> TraceOptions>;

/// One dynamic assignment queued before the load resolves.
struct DynamicAssignment {
    /// Dotted setting path assigned by the caller.
    key: String,

    /// Value recorded in the audit trail.
    recorded_value: String,

    /// Whether the audit value is redacted.
    secret: bool,
}

/// Configures one settings load and optional shared trace initialization.
pub struct ConfigBuilder<S> {
    /// Explicit argument vector; `None` uses the process arguments.
    args: Option<Vec<std::ffi::OsString>>,

    /// Whether a missing default config file is created.
    write_default_config: bool,

    /// Deferred trace options or settings-dependent builder.
    trace: Option<TraceRequest<S>>,

    /// Dynamic assignments recorded before loading completes.
    dynamic: Vec<DynamicAssignment>,

    /// Keeps the settings type parameter without storing a value.
    marker: PhantomData<fn() -> S>,
}

/// One deferred trace initialization request.
enum TraceRequest<S> {
    /// Ready-made trace options.
    Options {
        /// Options passed directly to the shared trace initializer.
        options: TraceOptions,
    },

    /// Callback deriving trace options from loaded settings.
    WithSettings {
        /// Closure called with the loaded settings to produce trace options.
        build: TraceBuilder<S>,
    },
}

impl<S> Default for ConfigBuilder<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> ConfigBuilder<S> {
    /// Creates a builder that writes missing default files and uses process arguments.
    #[must_use]
    pub fn new() -> Self {
        Self {
            args: None,
            write_default_config: true,
            trace: None,
            dynamic: Vec::new(),
            marker: PhantomData,
        }
    }

    /// Uses explicit arguments instead of the process arguments.
    #[must_use]
    pub fn args(mut self, args: impl IntoIterator<Item = impl Into<std::ffi::OsString>>) -> Self {
        self.args = Some(args.into_iter().map(Into::into).collect());

        self
    }

    /// Enables or opts out of creating a missing default config file.
    #[must_use]
    pub fn write_default_config(mut self, enabled: bool) -> Self {
        self.write_default_config = enabled;

        self
    }

    /// Enables shared trace support with explicit repository options.
    #[must_use]
    pub fn trace(mut self, options: TraceOptions) -> Self {
        self.trace = Some(TraceRequest::Options { options });

        self
    }

    /// Enables shared trace support using options derived from loaded settings.
    #[must_use]
    pub fn trace_with(mut self, build: impl FnOnce(&S) -> TraceOptions + 'static) -> Self {
        self.trace = Some(TraceRequest::WithSettings {
            build: Box::new(build),
        });

        self
    }

    /// Records one dynamic assignment with the value visible in the audit trail.
    #[must_use]
    pub fn assign(self, key: impl Into<String>, setting_value: impl Into<String>) -> Self {
        self.record_dynamic(key, setting_value, false)
    }

    /// Records one dynamic assignment whose value is redacted.
    #[must_use]
    pub fn assign_secret(self, key: impl Into<String>, setting_value: impl Into<String>) -> Self {
        self.record_dynamic(key, setting_value, true)
    }

    /// Appends one dynamic assignment with its redaction flag.
    fn record_dynamic(
        mut self,
        key: impl Into<String>,
        setting_value: impl Into<String>,
        secret: bool,
    ) -> Self {
        self.dynamic.push(DynamicAssignment {
            key: key.into(),
            recorded_value: setting_value.into(),
            secret,
        });

        self
    }
}

impl<S: LoadSettings> ConfigBuilder<S> {
    /// Loads settings, applies dynamic assignments, initializes optional tracing and flushes the audit trail.
    pub fn load(self) -> Result<Loaded<S>, ConfigError> {
        let options = LoadOptions {
            write_default_config: self.write_default_config,
        };
        let args = self.args.unwrap_or_else(|| std::env::args_os().collect());
        let SettingsLoad {
            values: SettingsValues { settings },
            mut audit,
        } = S::load_from_options(args, &options)?;

        for assignment in self.dynamic {
            audit.record_dynamic(assignment.key, assignment.recorded_value, assignment.secret);
        }

        let guards = match self.trace {
            Some(TraceRequest::Options { options }) => Some(options.init()?),
            Some(TraceRequest::WithSettings { build }) => {
                let options = build(&settings);

                Some(options.init()?)
            }
            None => None,
        };

        audit.flush();

        Ok(Loaded {
            values: SettingsValues { settings },
            guards,
            audit,
        })
    }
}
