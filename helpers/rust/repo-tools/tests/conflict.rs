//! Mutually exclusive setting tests.

use repo_tools::config::AgentConfig;

#[derive(Debug, AgentConfig)]
#[config(prefix = "EXAMPLE", file = "conflict-test.toml", title = "Conflict")]
struct Settings {
    /// Graphics mode options.
    #[config(section)]
    graphics: Graphics,
}

#[derive(Debug, AgentConfig)]
struct Graphics {
    /// Whether HDR mode runs.
    #[config(default = true)]
    hdr: bool,

    /// Whether standalone bloom runs.
    #[config(default = false, conflict = ["hdr"])]
    bloom: bool,
}

fn load(values: &[&str]) -> Result<Settings, repo_tools::config::ConfigError> {
    Settings::try_load_from(values.iter().map(std::ffi::OsString::from))
}

#[test]
fn conflict_metadata_and_reference_are_symmetric() {
    let graphics = Settings::SECTIONS
        .iter()
        .find(|section| section.key == "graphics")
        .expect("graphics section");
    let field = |key: &str| {
        graphics
            .fields
            .iter()
            .find(|field| field.binding.key == key)
            .expect("field")
    };

    assert_eq!(field("hdr").behavior.conflicts, ["bloom"]);
    assert_eq!(field("bloom").behavior.conflicts, ["hdr"]);
    assert!(Settings::markdown().contains("- Conflicts: `hdr`"));
}

#[test]
fn both_enabled_settings_are_rejected() {
    let error = load(&["example", "--set", "graphics.bloom=true"]).expect_err("conflict");

    assert!(error.to_string().contains("graphics.hdr"), "{error}");
    assert!(error.to_string().contains("graphics.bloom"), "{error}");

    let settings = load(&[
        "example",
        "--set",
        "graphics.hdr=false",
        "--set",
        "graphics.bloom=true",
    ])
    .expect("one mode");

    assert!(!settings.graphics.hdr);
    assert!(settings.graphics.bloom);
}

#[test]
fn enabling_one_toggle_disables_the_other() {
    let mut settings = Settings::default();

    assert!(settings.graphics.hdr);
    assert!(!settings.graphics.bloom);
    assert!(settings.set_in_ui_value(
        "graphics",
        "bloom",
        repo_tools::config::UiValue::Bool {
            setting_value: true
        }
    ));
    assert!(settings.graphics.bloom);
    assert!(!settings.graphics.hdr);
    assert!(settings.set_in_ui_value(
        "graphics",
        "hdr",
        repo_tools::config::UiValue::Bool {
            setting_value: true
        }
    ));
    assert!(settings.graphics.hdr);
    assert!(!settings.graphics.bloom);
}
