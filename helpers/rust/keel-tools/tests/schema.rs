//! Schema generation tests.

use std::path::PathBuf;

use keel_tools::config::SettingsSchema;
use keel_tools::config::clap::ColorChoice;
use serial_test::serial;

const PATHS: &str = r#"
[paths]
input_dir = "/file-input"
data_dir = "/file-data"

[diagnostics]
trace = "frame"
"#;

const RUNTIME: &str = r#"
[paths]
input_dir = "/file-input"
"#;

const UNKNOWN_KEY: &str = r#"
[paths]
input_dir = "/input"
nope = 1
"#;

#[derive(Debug, PartialEq, SettingsSchema)]
#[config(
    prefix = "EXAMPLE",
    file = "example.toml",
    title = "Test",
    app = "example"
)]
struct Settings {
    /// Filesystem paths used by Example.
    #[config(section)]
    paths: Paths,

    /// Diagnostic output settings.
    #[config(section)]
    diagnostics: Diagnostics,

    /// Runtime tuning values.
    #[config(section)]
    runtime: Runtime,
}

#[derive(Debug, PartialEq, SettingsSchema)]
struct Paths {
    /// Directory containing the application input data.
    ///
    /// Required unless provided by the command line or environment.
    #[config(cli, env, required)]
    input_dir: PathBuf,

    /// Directory for logs, saves, traces and the default config file.
    ///
    /// Created on first run. Defaults to the platform data directory.
    #[config(
        cli,
        env,
        default = keel_tools::config::default_data_dir("example"),
        default_text = "platform data directory"
    )]
    data_dir: PathBuf,
}

#[derive(Debug, PartialEq, SettingsSchema)]
struct Diagnostics {
    /// Which subsystems the trace report records.
    ///
    /// `off` disables tracing, `all` records every Example span, and `cpu`,
    /// `gpu` and `frame` select one group. A bare --trace means all.
    #[config(cli, env, value_enum, implicit = TraceTargets::All, default = TraceTargets::Off)]
    trace: TraceTargets,

    /// File to write the trace report to.
    ///
    /// Defaults to a timestamped file under <data-dir>/traces.
    #[config(cli, env)]
    trace_out: Option<PathBuf>,
}

#[derive(Debug, PartialEq, SettingsSchema)]
struct Runtime {
    /// Maximum number of queued scene builds.
    ///
    /// This is a config-only setting: TOML and `--set` only.
    #[config(default = 4)]
    scene_build_budget: usize,

    /// Runtime-only queue limit.
    ///
    /// This field is not part of TOML or `--set`; it must use its flag.
    #[config(no_config, cli, default = 1)]
    runtime_budget: usize,

    /// Environment-only queue limit.
    ///
    /// This field has no dedicated flag but still accepts the generated
    /// environment alias and `--set`.
    #[config(env, default = 2)]
    env_only_budget: usize,

    /// Whether to mute output for headless runs.
    #[config(cli, default = false)]
    mute_audio: bool,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, keel_tools::config::SettingsValueEnum)]
enum TraceTargets {
    /// Tracing is disabled.
    #[default]
    Off,

    /// Record every Example span and frame.
    All,

    /// Record CPU-side spans and frames.
    Cpu,

    /// Record GPU-side render spans.
    Gpu,

    /// Record only frame durations.
    Frame,
}

/// Serialises settings loads because environment variables are process-wide.
fn load(values: &[&str]) -> Result<Settings, keel_tools::config::ConfigError> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    let _guard = LOCK.lock().unwrap_or_else(|error| error.into_inner());

    Settings::try_load_from(values.iter().map(std::ffi::OsString::from))
}

/// Returns isolated config and data homes plus the data path as a string.
fn isolated() -> (tempfile::TempDir, tempfile::TempDir, String) {
    let config = tempfile::tempdir().expect("config home");
    let data = tempfile::tempdir().expect("data dir");
    let path = data.path().to_str().expect("path").to_string();

    (config, data, path)
}

/// Writes a temporary config file and returns its directory and path.
fn config(text: &str) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("example.toml");
    std::fs::write(&path, text).expect("config");

    (dir, path.to_str().expect("path").to_string())
}

#[test]
#[serial]
fn help_shows_descriptions_and_values() {
    let help = Settings::command()
        .color(ColorChoice::Never)
        .render_help()
        .to_string();

    assert!(
        help.contains("Directory containing the application input data"),
        "{help}"
    );
    assert!(
        help.contains("Which subsystems the trace report records"),
        "{help}"
    );
    assert!(
        help.contains("possible values: off, all, cpu, gpu, frame"),
        "{help}"
    );
    assert!(help.contains("--trace-out"), "{help}");
    assert!(help.contains("--config"), "{help}");
    assert!(help.contains("--set"), "{help}");
    assert!(!help.contains("scene-build-budget"), "{help}");
    assert!(!help.contains("env-only-budget"), "{help}");
}

#[test]
#[serial]
fn dedicated_option_beats_set_and_file() {
    let (_dir, path) = config(PATHS);

    let settings = load(&[
        "example",
        "--config",
        &path,
        "--input-dir",
        "/cli-input",
        "--set",
        "paths.data_dir=/set-data",
    ])
    .expect("load");

    assert_eq!(settings.paths.input_dir, PathBuf::from("/cli-input"));
    assert_eq!(settings.paths.data_dir, PathBuf::from("/set-data"));
    assert_eq!(settings.diagnostics.trace, TraceTargets::Frame);
}

#[test]
#[serial]
fn set_overrides_environment_style_and_file() {
    let (_dir, path) = config(PATHS);

    let settings = load(&[
        "example",
        "--config",
        &path,
        "--set",
        "diagnostics.trace=cpu",
    ])
    .expect("load");

    assert_eq!(settings.paths.input_dir, PathBuf::from("/file-input"));
    assert_eq!(settings.paths.data_dir, PathBuf::from("/file-data"));
    assert_eq!(settings.diagnostics.trace, TraceTargets::Cpu);
}

#[test]
#[serial]
fn generated_reference_includes_config_only_fields() {
    let markdown = Settings::markdown();

    assert!(
        markdown.contains("### `runtime.scene_build_budget`"),
        "{markdown}"
    );
    assert!(
        markdown.contains("--set runtime.scene_build_budget=<VALUE>"),
        "{markdown}"
    );
    assert!(
        markdown.contains("- `off` - Tracing is disabled."),
        "{markdown}"
    );
    assert!(!markdown.contains('\u{2014}'), "{markdown}");
    assert!(!markdown.contains('|'), "{markdown}");
}

#[test]
#[serial]
fn config_only_field_is_reachable_through_set() {
    let (_dir, path) = config(RUNTIME);

    let settings = load(&[
        "example",
        "--config",
        &path,
        "--set",
        "runtime.scene_build_budget=8",
    ])
    .expect("config-only setting");

    assert_eq!(settings.runtime.scene_build_budget, 8);
}

#[test]
#[serial]
fn no_config_field_rejects_set_and_uses_its_flag() {
    let (_dir, path) = config(RUNTIME);
    let error = load(&[
        "example",
        "--config",
        &path,
        "--input-dir",
        "/input",
        "--set",
        "runtime.runtime_budget=2",
    ])
    .expect_err("set must not reach a no_config field");

    assert!(
        error.to_string().contains("runtime.runtime_budget"),
        "{error}"
    );

    let settings = load(&[
        "example",
        "--config",
        &path,
        "--input-dir",
        "/input",
        "--runtime-budget",
        "2",
    ])
    .expect("flag");

    assert_eq!(settings.runtime.runtime_budget, 2);
}

#[test]
#[serial]
fn env_only_field_reads_the_generated_alias() {
    let (_dir, path) = config(RUNTIME);

    temp_env::with_var("EXAMPLE_ENV_ONLY_BUDGET", Some("7"), || {
        let settings = load(&["example", "--config", &path, "--input-dir", "/input"])
            .expect("environment-only setting");

        assert_eq!(settings.runtime.env_only_budget, 7);
    });
}

#[test]
#[serial]
fn dedicated_option_and_set_conflict() {
    let (_dir, path) = config(RUNTIME);

    let error = load(&[
        "example",
        "--config",
        &path,
        "--input-dir",
        "/cli-input",
        "--set",
        "paths.input_dir=/set-input",
    ])
    .expect_err("conflicting sources");

    assert!(error.to_string().contains("duplicates"), "{error}");
}

#[test]
#[serial]
fn unknown_set_suggests_the_closest_path() {
    let error = load(&[
        "example",
        "--set",
        "paths.data_dr=/y",
        "--input-dir",
        "/input",
    ])
    .expect_err("unknown setting");

    assert!(
        error.to_string().contains("did you mean 'paths.data_dir'"),
        "{error}"
    );
}

#[test]
#[serial]
fn bare_trace_means_all() {
    let (_dir, path) = config(RUNTIME);
    let default = load(&["example", "--config", &path]).expect("default");
    let bare = load(&["example", "--config", &path, "--trace"]).expect("bare trace");

    assert_eq!(default.diagnostics.trace, TraceTargets::Off);
    assert_eq!(bare.diagnostics.trace, TraceTargets::All);
}

#[test]
#[serial]
fn missing_required_is_an_error() {
    let (_dir, path) = config("");

    let error = load(&["example", "--config", &path]).expect_err("missing input data");

    assert!(error.to_string().contains("paths.input_dir"), "{error}");
}

#[test]
#[serial]
fn unknown_set_key_is_an_error() {
    let error = load(&["example", "--set", "paths.nope=1", "--input-dir", "/input"])
        .expect_err("unknown setting");

    assert!(error.to_string().contains("paths.nope"), "{error}");
}

#[test]
#[serial]
fn environment_beats_file_and_set_beats_environment() {
    let (_dir, path) = config(PATHS);

    temp_env::with_vars(
        [
            ("EXAMPLE_INPUT_DIR", Some("/env-input")),
            ("EXAMPLE_PATHS_DATA_DIR", Some("/wrong-env")),
        ],
        || {
            let settings =
                load(&["example", "--config", &path]).expect("environment wins over the file");

            assert_eq!(settings.paths.input_dir, PathBuf::from("/env-input"));
            assert_eq!(settings.paths.data_dir, PathBuf::from("/file-data"));
        },
    );

    temp_env::with_var("EXAMPLE_INPUT_DIR", Some("/env-input"), || {
        let settings = load(&[
            "example",
            "--config",
            &path,
            "--set",
            "paths.input_dir=/set-input",
        ])
        .expect("set wins over the environment");

        assert_eq!(settings.paths.input_dir, PathBuf::from("/set-input"));
    });
}

#[test]
#[serial]
fn unknown_file_key_is_an_error() {
    let (_dir, path) = config(UNKNOWN_KEY);

    let error = load(&["example", "--config", &path]).expect_err("unknown key");

    assert!(error.to_string().contains("nope"), "{error}");
}

#[test]
#[serial]
fn unknown_file_key_suggests_the_closest_path() {
    let (_dir, path) = config(
        r#"
[paths]
input_dir = "/input"
data_dr = "/wrong"
"#,
    );

    let error = load(&["example", "--config", &path]).expect_err("unknown key");

    assert!(
        error.to_string().contains("did you mean 'paths.data_dir'"),
        "{error}"
    );
}

#[test]
#[serial]
fn missing_explicit_config_is_an_error() {
    let error = load(&["example", "--config", "/nope/example.toml"]).expect_err("missing file");

    assert!(error.to_string().contains("/nope/example.toml"), "{error}");
}

#[test]
#[serial]
fn missing_default_file_is_ignored() {
    let (config_home, data_dir, data) = isolated();

    temp_env::with_var("XDG_CONFIG_HOME", Some(config_home.path()), || {
        let settings = load(&[
            "example",
            "--data-dir",
            data.as_str(),
            "--input-dir",
            "/input",
        ])
        .expect("load without a config file");

        assert_eq!(settings.paths.input_dir, PathBuf::from("/input"));
        assert_eq!(settings.paths.data_dir, data_dir.path());
    });
}

#[test]
#[serial]
fn default_config_file_lives_under_the_config_directory() {
    let (config_home, _data_dir, data) = isolated();
    let config_dir = config_home.path().join("example");
    std::fs::create_dir_all(&config_dir).expect("config dir");
    std::fs::write(
        config_dir.join("example.toml"),
        r#"
[paths]
input_dir = "/from-config-dir"
"#,
    )
    .expect("config");

    temp_env::with_var("XDG_CONFIG_HOME", Some(config_home.path()), || {
        let settings = load(&["example", "--data-dir", data.as_str()]).expect("load default file");

        assert_eq!(settings.paths.input_dir, PathBuf::from("/from-config-dir"));
    });
}

#[test]
fn generated_command_handles_version_flag() {
    let error = Settings::command()
        .try_get_matches_from(["example", "--version"])
        .expect_err("version exits through clap");

    assert_eq!(error.kind(), clap::error::ErrorKind::DisplayVersion);
    assert!(
        error
            .render()
            .to_string()
            .contains(env!("CARGO_PKG_VERSION")),
        "{}",
        error.render()
    );
}

#[test]
#[serial]
fn boolean_cli_flag_is_a_bare_switch() {
    let (_dir, path) = config(PATHS);
    let defaults = load(&["example", "--config", &path]).expect("load defaults");

    assert!(!defaults.runtime.mute_audio);

    let muted = load(&["example", "--config", &path, "--mute-audio"]).expect("load muted settings");

    assert!(muted.runtime.mute_audio);
    assert!(Settings::markdown().contains("### `--mute-audio`"));
}
