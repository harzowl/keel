//! Nested section schema metadata, loading and generated references.

use std::ffi::OsString;

use repo_tools::config::{SettingsSchema, default_document, render_default_config};

/// Root settings containing a nested input table.
#[derive(Debug, PartialEq, SettingsSchema)]
#[config(
    prefix = "NESTED",
    file = "nested.toml",
    title = "Nested",
    app = "nested"
)]
struct NestedSettings {
    /// Input bindings.
    #[config(section)]
    inputs: Inputs,
}

/// Remappable viewer input bindings.
#[derive(Debug, PartialEq, SettingsSchema)]
struct Inputs {
    /// Forward movement key.
    #[config(default = "W".to_string(), default_text = "W")]
    move_up: String,

    /// Weapon category bindings.
    #[config(section)]
    weapon_categories: WeaponCategories,
}

/// Weapon category binding slots.
#[derive(Debug, PartialEq, SettingsSchema)]
struct WeaponCategories {
    /// Selects weapon category one.
    #[config(default = "1".to_string(), default_text = "1")]
    slot_1: String,
}

fn load(args: &[&str]) -> NestedSettings {
    NestedSettings::try_load_from(args.iter().map(OsString::from)).expect("load nested settings")
}

fn temp_config(text: &str) -> (tempfile::TempDir, String) {
    let directory = tempfile::tempdir().expect("config home");
    let path = directory.path().join("nested.toml");

    std::fs::write(&path, text).expect("write config");

    (directory, path.to_str().expect("config path").to_owned())
}

#[test]
fn nested_sections_load_and_advertise_full_paths() {
    let (_directory, path) = temp_config(
        r#"
[inputs]
move_up = "Up"

[inputs.weapon_categories]
slot_1 = "Q"
"#,
    );
    let settings = load(&["nested", "--config", &path]);
    let inputs = NestedSettings::SECTIONS
        .iter()
        .find(|section| section.key == "inputs")
        .expect("inputs section");

    assert_eq!(settings.inputs.move_up, "Up");
    assert_eq!(settings.inputs.weapon_categories.slot_1, "Q");
    assert_eq!(inputs.children.len(), 1);
    assert_eq!(inputs.children[0].key, "weapon_categories");
    assert_eq!(inputs.children[0].fields[0].binding.key, "slot_1");
}

#[test]
fn nested_sections_render_full_markdown_and_default_paths() {
    let markdown = NestedSettings::markdown();
    let defaults = default_document(&NestedSettings::default());
    let rendered = render_default_config(NestedSettings::SECTIONS, &defaults);

    assert!(markdown.contains("Inputs Weapon Categories"), "{markdown}");
    assert!(
        markdown.contains("`inputs.weapon_categories.slot_1`"),
        "{markdown}"
    );
    assert!(rendered.contains("[inputs]"), "{rendered}");
    assert!(rendered.contains("move_up = \"W\""), "{rendered}");
    assert!(
        rendered.contains("[inputs.weapon_categories]"),
        "{rendered}"
    );
    assert!(rendered.contains("slot_1 = \"1\""), "{rendered}");
}

#[test]
#[serial_test::serial]
fn nested_sections_fill_missing_default_settings() {
    let home = tempfile::tempdir().expect("config home");
    let path = home.path().join("nested").join("nested.toml");

    std::fs::create_dir_all(path.parent().expect("config parent")).expect("config dir");
    std::fs::write(&path, "[inputs]\nmove_up = \"Up\"\n").expect("write config");

    temp_env::with_var("XDG_CONFIG_HOME", Some(home.path()), || {
        let settings = load(&["nested"]);
        let text = std::fs::read_to_string(&path).expect("updated config");

        assert_eq!(settings.inputs.move_up, "Up");
        assert_eq!(settings.inputs.weapon_categories.slot_1, "1");
        assert!(text.contains("[inputs.weapon_categories]"), "{text}");
        assert!(text.contains("slot_1 = \"1\""), "{text}");
    });
}
