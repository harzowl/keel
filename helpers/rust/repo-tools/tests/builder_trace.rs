//! Config-builder trace integration and deferred audit flush tests.

use repo_tools::config::SettingsSchema;
use repo_tools::trace::{TraceOptions, current_utc_date};

#[derive(Debug, Clone, PartialEq, SettingsSchema)]
#[config(
    prefix = "BUILDERAPP",
    file = "builder.toml",
    title = "Builder",
    app = "repo-tools-builder-app"
)]
struct Settings {
    /// Filesystem paths.
    #[config(section)]
    paths: Paths,
}

#[derive(Debug, Clone, PartialEq, SettingsSchema)]
struct Paths {
    /// Directory holding input data.
    #[config(cli, env, default = "/default".to_string(), default_text = "/default")]
    data_dir: String,

    /// Private token that must stay out of logs.
    #[config(secret, default = "builder-secret".to_string(), default_text = "builder-secret")]
    token: String,
}

#[test]
fn builder_initializes_trace_and_flushes_assignments_after_init() {
    let logs = tempfile::tempdir().expect("logs");
    let log_dir = logs.path().join("nested/logs");
    let options = TraceOptions::builder()
        .program_name("builder-app")
        .log_dir(log_dir.clone())
        .console(false)
        .default_filter("info")
        .trace_filter("debug")
        .build();
    let loaded = Settings::builder()
        .args(["app", "--set", "paths.data_dir=/from-set"])
        .write_default_config(false)
        .assign("paths.dynamic", "dynamic-value")
        .trace(options)
        .load()
        .expect("load with trace");
    let guards = loaded.guards.as_ref().expect("trace guards");
    let expected_log = log_dir.join(format!("builder-app-{}.log", current_utc_date()));

    assert_eq!(guards.log_path(), expected_log);
    assert!(guards.trace_path().is_none());
    assert!(
        loaded
            .audit
            .assignments()
            .iter()
            .any(|assignment| assignment.detail.key == "paths.dynamic")
    );
    drop(loaded);

    let text = std::fs::read_to_string(&expected_log).expect("log file");

    assert!(text.contains("paths.data_dir"));
    assert!(text.contains("/from-set"));
    assert!(text.contains("--set"));
    assert!(text.contains("paths.dynamic"));
    assert!(text.contains("dynamic builder assignment"));
    assert!(text.contains("paths.token"));
    assert!(text.contains("[redacted]"));
    assert!(!text.contains("builder-secret"));
}
