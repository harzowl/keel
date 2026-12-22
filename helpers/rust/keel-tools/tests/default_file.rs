//! Default config file creation, opt-out and preservation tests.

use keel_tools::config::{SettingsSchema, default_config_path};

const APP: &str = "keel-tools-default-app";
const FILE: &str = "default.toml";

#[derive(Debug, Clone, PartialEq, SettingsSchema)]
#[config(
    prefix = "DEFAULTAPP",
    file = "default.toml",
    title = "Default",
    app = "keel-tools-default-app"
)]
struct Settings {
    /// Filesystem paths.
    #[config(section)]
    paths: Paths,

    /// Diagnostics section.
    #[config(section)]
    diagnostics: Diagnostics,
}

#[derive(Debug, Clone, PartialEq, SettingsSchema)]
struct Paths {
    /// Directory holding input data.
    #[config(cli, env, default = "/default".to_string(), default_text = "/default")]
    data_dir: String,

    /// Private token written with the defaults.
    #[config(secret, default = "top-secret".to_string(), default_text = "top-secret")]
    token: String,
}

#[derive(Debug, Clone, PartialEq, SettingsSchema)]
struct Diagnostics {
    /// Trace verbosity level.
    #[config(default = 1)]
    level: u32,
}

fn load() -> Result<Settings, keel_tools::config::ConfigError> {
    Settings::try_load_from(["app"])
}

#[test]
#[serial_test::serial]
fn missing_default_file_is_created_and_round_trips() {
    let home = tempfile::tempdir().expect("home");

    temp_env::with_var("XDG_CONFIG_HOME", Some(home.path()), || {
        let path = default_config_path(APP, FILE);

        assert!(!path.exists());

        let first = load().expect("first load");

        assert_eq!(first, Settings::default());
        assert!(path.exists());
        assert!(path.parent().expect("parent").is_dir());

        let text = std::fs::read_to_string(&path).expect("default file");

        assert!(text.contains("# Directory holding input data."));
        assert!(text.contains("[paths]"));
        assert!(text.contains("data_dir = \"/default\""));
        assert!(text.contains("token = \"top-secret\""));

        let second = load().expect("second load");

        assert_eq!(second, first);
        assert_eq!(std::fs::read_to_string(&path).expect("unchanged"), text);
    });
}

#[test]
#[serial_test::serial]
fn existing_default_file_keeps_values_and_fills_missing_from_defaults() {
    let home = tempfile::tempdir().expect("home");
    let path = home.path().join(APP).join(FILE);
    let existing = "# Existing comment.\n[paths]\ndata_dir = \"/existing\"\n";

    std::fs::create_dir_all(path.parent().expect("parent")).expect("config dir");
    std::fs::write(&path, existing).expect("write config");

    temp_env::with_var("XDG_CONFIG_HOME", Some(home.path()), || {
        let settings =
            Settings::try_load_from(["app", "--data-dir", "/cli", "--set", "paths.token=written"])
                .expect("load existing");

        assert_eq!(settings.paths.data_dir, "/cli");

        let text = std::fs::read_to_string(&path).expect("content");

        assert!(text.starts_with(existing), "{text}");
        assert!(text.contains("data_dir = \"/existing\""), "{text}");
        assert!(text.contains("token = \"top-secret\""), "{text}");
        assert!(!text.contains("written"), "{text}");
        assert!(text.contains("[diagnostics]"), "{text}");
        assert!(text.contains("level = 1"), "{text}");

        let reloaded = load().expect("reload filled config");

        assert_eq!(reloaded.paths.data_dir, "/existing");
        assert_eq!(reloaded.paths.token, "top-secret");
        assert_eq!(reloaded.diagnostics.level, 1);
    });
}

#[test]
#[serial_test::serial]
fn missing_default_file_uses_defaults_despite_runtime_overrides() {
    let home = tempfile::tempdir().expect("home");

    temp_env::with_var("XDG_CONFIG_HOME", Some(home.path()), || {
        let path = default_config_path(APP, FILE);
        let settings =
            Settings::try_load_from(["app", "--data-dir", "/cli"]).expect("load first run");
        let text = std::fs::read_to_string(&path).expect("default file");

        assert_eq!(settings.paths.data_dir, "/cli");
        assert!(text.contains("data_dir = \"/default\""), "{text}");
        assert!(!text.contains("/cli"), "{text}");
        assert!(text.contains("token = \"top-secret\""), "{text}");
        assert_eq!(load().expect("reload").paths.data_dir, "/default");
    });
}

#[test]
#[serial_test::serial]
fn existing_complete_default_file_stays_byte_identical() {
    let home = tempfile::tempdir().expect("home");

    temp_env::with_var("XDG_CONFIG_HOME", Some(home.path()), || {
        let path = default_config_path(APP, FILE);
        let first = load().expect("create default");
        let text = std::fs::read_to_string(&path).expect("default file");
        let second = load().expect("reload default");

        assert_eq!(second, first);
        assert_eq!(std::fs::read_to_string(&path).expect("unchanged"), text);
    });
}

#[test]
fn explicit_config_file_is_not_filled() {
    let directory = tempfile::tempdir().expect("config dir");
    let path = directory.path().join("explicit.toml");
    let existing = "[paths]\ndata_dir = \"/explicit\"\n";

    std::fs::write(&path, existing).expect("write config");

    let settings =
        Settings::try_load_from(["app", "--config", path.to_str().expect("config path")])
            .expect("load explicit config");

    assert_eq!(settings.paths.data_dir, "/explicit");
    assert_eq!(std::fs::read_to_string(&path).expect("unchanged"), existing);
}

#[test]
#[serial_test::serial]
fn opt_out_does_not_create_or_fill_default_file() {
    let home = tempfile::tempdir().expect("home");

    temp_env::with_var("XDG_CONFIG_HOME", Some(home.path()), || {
        let path = default_config_path(APP, FILE);
        let loaded = Settings::builder()
            .args(["app"])
            .write_default_config(false)
            .load()
            .expect("load without writing");

        assert!(!path.exists());
        assert_eq!(loaded.values.settings, Settings::default());

        let existing = "[paths]\ndata_dir = \"/existing\"\n";

        std::fs::create_dir_all(path.parent().expect("parent")).expect("config dir");
        std::fs::write(&path, existing).expect("write config");

        Settings::builder()
            .args(["app"])
            .write_default_config(false)
            .load()
            .expect("load existing without writing");

        assert_eq!(std::fs::read_to_string(&path).expect("unchanged"), existing);
    });
}
