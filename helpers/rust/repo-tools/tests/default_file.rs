//! Default config file creation, opt-out and preservation tests.

use repo_tools::config::{SettingsSchema, default_config_path};

const APP: &str = "repo-tools-default-app";
const FILE: &str = "default.toml";

#[derive(Debug, Clone, PartialEq, SettingsSchema)]
#[config(
    prefix = "DEFAULTAPP",
    file = "default.toml",
    title = "Default",
    app = "repo-tools-default-app"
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

fn load() -> Result<Settings, repo_tools::config::ConfigError> {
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
fn existing_default_file_is_not_modified() {
    let home = tempfile::tempdir().expect("home");
    let path = home.path().join(APP).join(FILE);

    std::fs::create_dir_all(path.parent().expect("parent")).expect("config dir");
    std::fs::write(&path, "[paths]\ndata_dir = \"/existing\"\n").expect("write config");

    temp_env::with_var("XDG_CONFIG_HOME", Some(home.path()), || {
        let settings = load().expect("load existing");

        assert_eq!(settings.paths.data_dir, "/existing");
        assert_eq!(
            std::fs::read_to_string(&path).expect("content"),
            "[paths]\ndata_dir = \"/existing\"\n"
        );
    });
}

#[test]
#[serial_test::serial]
fn opt_out_does_not_create_default_file() {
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
    });
}
