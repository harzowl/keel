//! Legacy field metadata tests.

use repo_tools::config::SettingsSchema;

#[derive(Debug, SettingsSchema)]
#[config(
    prefix = "EXAMPLE",
    file = "legacy-value-test.toml",
    title = "LegacyValue"
)]
struct Settings {
    /// Runtimeplay tuning values.
    #[config(section)]
    runtime: Runtime,
}

#[derive(Debug, SettingsSchema)]
struct Runtime {
    /// A renamed setting with the original external name recorded.
    #[config(default = 3, legacy_field = "legacySettingName")]
    custom_named_setting: i32,
}

#[test]
fn schema_metadata_and_reference_include_the_legacy_field() {
    let runtime = Settings::SECTIONS
        .iter()
        .find(|section| section.key == "runtime")
        .expect("runtime section");
    let field = runtime
        .fields
        .iter()
        .find(|field| field.binding.key == "custom_named_setting")
        .expect("field");

    assert_eq!(field.binding.legacy_field, Some("legacySettingName"));

    let settings = Settings {
        runtime: Runtime {
            custom_named_setting: 3,
        },
    };
    assert_eq!(settings.runtime.custom_named_setting, 3);

    let markdown = Settings::markdown();

    assert!(
        markdown.contains("- Legacy field: `legacySettingName`"),
        "{markdown}"
    );
    assert!(
        markdown.contains("### `runtime.custom_named_setting`"),
        "{markdown}"
    );
}
