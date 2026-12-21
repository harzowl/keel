//! Shared console, daily-file and Chrome Trace Event Format runtime.
//!
//! Log files are named `<program>-<UTC date>.log` and rotate when the UTC date
//! changes. Trace reports use the same UTC date in their default file name and
//! record timestamps in microseconds from report creation.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use tracing::Level;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::Layer as _;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

mod daily;
mod layer;
mod writer;

use daily::{DailyLog, daily_log_path, utc_date};
use layer::{TraceGuard, TraceLayer, TraceSetup};

pub use daily::utc_date as current_utc_date;

/// Set once a trace report is opened; gates frame timing helpers.
static TRACE_ENABLED: AtomicBool = AtomicBool::new(false);

/// Installs the shared panic hook only once per process.
static PANIC_HOOK: Once = Once::new();

/// A log or trace destination could not be prepared.
#[derive(Debug)]
pub enum TraceError {
    /// The program name would escape the log directory.
    InvalidProgramName {
        /// Rejected program name containing a path separator or control byte.
        program_name: String,
    },

    /// The log directory could not be created.
    LogDirectory {
        /// Underlying filesystem error.
        source: io::Error,
    },

    /// The trace report parent directory could not be created.
    TraceDirectory {
        /// Underlying filesystem error.
        source: io::Error,
    },

    /// The trace report file could not be created.
    TraceReport {
        /// Underlying filesystem error.
        source: io::Error,
    },
}

impl fmt::Display for TraceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidProgramName { program_name } => {
                write!(
                    formatter,
                    "program name '{program_name}' cannot contain path separators or control bytes"
                )
            }
            Self::LogDirectory { source } => {
                write!(formatter, "cannot create log directory: {source}")
            }
            Self::TraceDirectory { source } => {
                write!(formatter, "cannot create trace directory: {source}")
            }
            Self::TraceReport { source } => {
                write!(formatter, "cannot create trace report: {source}")
            }
        }
    }
}

impl std::error::Error for TraceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidProgramName { .. } => None,
            Self::LogDirectory { source }
            | Self::TraceDirectory { source }
            | Self::TraceReport { source } => Some(source),
        }
    }
}

/// One repository-defined group of tracing target prefixes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceTargetGroup {
    /// Group name referenced by [`TraceSelection::groups`].
    pub name: String,

    /// Target prefixes recorded when the group is selected.
    pub targets: Vec<String>,
}

impl TraceTargetGroup {
    /// Creates a target group for one repository subsystem.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        targets: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            name: name.into(),
            targets: targets.into_iter().map(Into::into).collect(),
        }
    }
}

/// Selects whether tracing runs and which groups and frame events it records.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TraceSelection {
    /// Enables the trace report writer and trace-level filter.
    pub enabled: bool,

    /// Records every target instead of only selected groups.
    pub record_all: bool,

    /// Records synthetic frame-duration events.
    pub record_frame: bool,

    /// Names of [`TraceTargetGroup`] entries recorded when `record_all` is false.
    pub groups: Vec<String>,
}

/// Repository-specific options for the shared trace stack.
#[derive(Debug, Clone)]
pub struct TraceOptions {
    /// Program name used for daily log files and trace report defaults.
    pub program_name: String,

    /// Directory receiving daily log files and default trace reports.
    pub log_dir: PathBuf,

    /// Whether the console mirror is enabled in addition to the daily file.
    pub console: bool,

    /// Panic log target; the panic message is logged before the default hook runs.
    pub panic_target: String,

    /// Filter used when tracing is disabled.
    pub default_filter: String,

    /// Filter used when tracing is enabled.
    pub trace_filter: String,

    /// Trace report destination; `None` selects a dated path under the log directory.
    pub trace_output: Option<PathBuf>,

    /// Selected trace groups and frame events.
    pub selection: TraceSelection,

    /// Repository-defined target groups.
    pub target_groups: Vec<TraceTargetGroup>,
}

impl TraceOptions {
    /// Creates options for one program and log directory.
    #[must_use]
    pub fn new(program_name: impl Into<String>, log_dir: impl Into<PathBuf>) -> Self {
        let program_name = program_name.into();

        Self {
            panic_target: program_name.clone(),
            program_name,
            log_dir: log_dir.into(),
            console: true,
            default_filter: "info".to_owned(),
            trace_filter: "debug".to_owned(),
            trace_output: None,
            selection: TraceSelection::default(),
            target_groups: Vec::new(),
        }
    }

    /// Enables or disables the console mirror.
    #[must_use]
    pub fn with_console(mut self, enabled: bool) -> Self {
        self.console = enabled;

        self
    }

    /// Sets the filter used when tracing is disabled.
    #[must_use]
    pub fn with_default_filter(mut self, filter: impl Into<String>) -> Self {
        self.default_filter = filter.into();

        self
    }

    /// Sets the filter used when tracing is enabled.
    #[must_use]
    pub fn with_trace_filter(mut self, filter: impl Into<String>) -> Self {
        self.trace_filter = filter.into();

        self
    }

    /// Overrides the trace report output path.
    #[must_use]
    pub fn with_trace_output(mut self, path: impl Into<PathBuf>) -> Self {
        self.trace_output = Some(path.into());

        self
    }

    /// Sets the selected groups, frame flag and trace enable state.
    #[must_use]
    pub fn with_selection(mut self, selection: TraceSelection) -> Self {
        self.selection = selection;

        self
    }

    /// Adds one repository target group.
    #[must_use]
    pub fn with_target_group(mut self, group: TraceTargetGroup) -> Self {
        self.target_groups.push(group);

        self
    }

    /// Sets the panic log target.
    #[must_use]
    pub fn with_panic_target(mut self, target: impl Into<String>) -> Self {
        self.panic_target = target.into();

        self
    }

    /// Returns the effective subscriber filter for the current trace state.
    #[must_use]
    pub fn effective_filter(&self) -> String {
        if self.selection.enabled {
            self.trace_filter.clone()
        } else {
            self.default_filter.clone()
        }
    }
}

/// Keeps the daily log writer and optional trace report alive until shutdown.
pub struct TraceGuards {
    /// Flushes the non-blocking daily log writer when dropped.
    _file: tracing_appender::non_blocking::WorkerGuard,

    /// Flushes the trace report when dropped; absent when tracing is off.
    _trace: Option<TraceGuard>,

    /// Initial daily log file path for diagnostics and tests.
    log_path: PathBuf,

    /// Trace report path when tracing is enabled.
    trace_path: Option<PathBuf>,
}

impl TraceGuards {
    /// Returns the daily log path computed when logging started.
    #[must_use]
    pub fn log_path(&self) -> &Path {
        &self.log_path
    }

    /// Returns the trace report path when tracing is enabled.
    #[must_use]
    pub fn trace_path(&self) -> Option<&Path> {
        self.trace_path.as_deref()
    }

    /// Creates a frame timer for this trace stack.
    #[must_use]
    pub fn frame_timer(&self) -> FrameTimer {
        FrameTimer::default()
    }
}

/// Reports whether the shared trace report is currently enabled.
#[must_use]
pub fn enabled() -> bool {
    TRACE_ENABLED.load(Ordering::Relaxed)
}

/// Installs the panic hook, console and daily-file logging, and optional trace report.
pub fn init(options: &TraceOptions) -> Result<TraceGuards, TraceError> {
    validate_program_name(&options.program_name)?;

    std::fs::create_dir_all(&options.log_dir)
        .map_err(|source| TraceError::LogDirectory { source })?;

    let date = utc_date();
    let log_path = daily_log_path(&options.log_dir, &options.program_name, &date);
    let daily = DailyLog::new(options.log_dir.clone(), options.program_name.clone());
    let (writer, file_guard) = tracing_appender::non_blocking(daily);
    let file_layer = tracing_subscriber::fmt::layer()
        .with_writer(writer)
        .with_ansi(false);
    let main_filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(options.effective_filter()));
    let console_filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(&options.default_filter));
    let console_layer = tracing_subscriber::fmt::layer()
        .with_writer(io::stderr)
        .with_ansi(false);

    let trace_file = trace_report_path(options);
    let trace = open_trace_layer(options, trace_file.as_deref())?;

    install_panic_hook(&options.panic_target);

    let console_optional = options.console.then_some(console_layer);
    let registry = tracing_subscriber::registry()
        .with(main_filter)
        .with(console_optional.with_filter(console_filter))
        .with(file_layer)
        .with(trace.layer);

    registry.try_init().ok();

    if let Some(path) = &trace_file {
        TRACE_ENABLED.store(true, Ordering::Relaxed);
        tracing::info!(file = %file_name(path), "writing trace report");
    }

    tracing::info!(log = %file_name(&log_path), "logging started");

    Ok(TraceGuards {
        _file: file_guard,
        _trace: trace.guard,
        log_path,
        trace_path: trace_file,
    })
}

/// Rejects a program name that could create a file outside the log directory.
fn validate_program_name(name: &str) -> Result<(), TraceError> {
    if name.is_empty()
        || name
            .chars()
            .any(|character| character == '/' || character == '\\' || character.is_control())
    {
        return Err(TraceError::InvalidProgramName {
            program_name: name.to_owned(),
        });
    }

    Ok(())
}

/// Returns the selected trace report path when tracing is enabled.
fn trace_report_path(options: &TraceOptions) -> Option<PathBuf> {
    options.selection.enabled.then(|| {
        options
            .trace_output
            .clone()
            .unwrap_or_else(|| default_trace_path(options))
    })
}

/// Optional trace report layer and its flush guard.
struct TraceLayers<S> {
    /// Report layer when tracing is enabled.
    layer: Option<TraceLayer<S>>,

    /// Flush guard paired with the report layer.
    guard: Option<TraceGuard>,
}

/// Opens the optional trace report layer and its flush guard.
fn open_trace_layer<S>(
    options: &TraceOptions,
    trace_file: Option<&Path>,
) -> Result<TraceLayers<S>, TraceError> {
    let Some(path) = trace_file else {
        return Ok(TraceLayers {
            layer: None,
            guard: None,
        });
    };

    ensure_trace_parent(path)?;

    let TraceSetup { layer, guard } = TraceLayer::open(
        path,
        options.selection.clone(),
        options.target_groups.clone(),
    )
    .map_err(|source| TraceError::TraceReport { source })?;

    Ok(TraceLayers {
        layer: Some(layer),
        guard: Some(guard),
    })
}

/// Creates the parent directory of a trace report when missing.
fn ensure_trace_parent(path: &Path) -> Result<(), TraceError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| TraceError::TraceDirectory { source })?;
    }

    Ok(())
}

/// Returns the default trace report path using the shared UTC date convention.
fn default_trace_path(options: &TraceOptions) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis());
    let date = utc_date();

    options
        .log_dir
        .join("traces")
        .join(format!("{}-{date}-{stamp}.json", options.program_name))
}

/// Reduces a path to its last component so logs avoid host directories.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || "trace".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Installs a panic hook that logs the panic through the shared trace target.
fn install_panic_hook(target: &str) {
    let target = target.to_owned();
    let default = std::panic::take_hook();

    PANIC_HOOK.call_once(move || {
        std::panic::set_hook(Box::new(move |info| {
            tracing::error!(target: "repo_tools::trace", panic_target = %target, %info, "panic");
            default(info);
        }));
    });
}

/// Records frame durations as complete trace events when tracing is enabled.
#[derive(Default)]
pub struct FrameTimer {
    /// Previous frame timestamp; absent until the second frame.
    last: Option<Instant>,
}

impl FrameTimer {
    /// Creates a frame timer that emits shared frame trace events.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one frame boundary and emits a trace event after the first frame.
    pub fn record(&mut self) -> Option<u64> {
        let now = Instant::now();
        let last = self.last.replace(now)?;
        let micros = now
            .duration_since(last)
            .as_micros()
            .min(u128::from(u64::MAX)) as u64;

        tracing::event!(
            name: "frame",
            target: "repo_tools::frame",
            Level::TRACE,
            frame_us = micros
        );

        Some(micros)
    }
}

#[cfg(test)]
mod tests;
