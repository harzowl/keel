//! Inferred default text tests.

use keel_tools::config::{SettingsSchema, SettingsValueEnum};

#[derive(Debug, SettingsSchema)]
#[config(prefix = "EXAMPLE", file = "default-text.toml", title = "Defaults")]
struct Settings {
    /// Tuning values with different default forms.
    #[config(section)]
    values: Values,
}

#[derive(Debug, SettingsSchema)]
struct Values {
    /// Whether the feature is enabled by default.
    #[config(default = true)]
    enabled: bool,

    /// Number of items created by default.
    #[config(default = 7)]
    count: u32,

    /// Ratio used when no value is supplied.
    #[config(default = 2.0)]
    ratio: f32,

    /// Signed offset used when no value is supplied.
    #[config(default = -4)]
    offset: i32,

    /// Primitive boolean default inferred from the type.
    #[config(default)]
    flag: bool,

    /// Primitive numeric default inferred from the type.
    #[config(default)]
    zero: i64,

    /// Value-enum default inferred from the variant path.
    #[config(value_enum, default = Mode::Fast)]
    mode: Mode,
}

/// Modes used to check enum-path default inference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, SettingsValueEnum)]
enum Mode {
    /// Fast processing mode.
    Fast,

    /// Slow processing mode.
    Slow,
}

fn field(key: &str) -> &'static keel_tools::config::FieldMeta {
    let values = Settings::SECTIONS
        .iter()
        .find(|section| section.key == "values")
        .expect("values section");

    values
        .fields
        .iter()
        .find(|field| field.binding.key == key)
        .expect("field")
}

#[test]
fn default_text_is_inferred_from_default_values() {
    let settings = Settings::default();

    assert!(settings.values.enabled);
    assert_eq!(settings.values.count, 7);
    assert!((settings.values.ratio - 2.0).abs() < f32::EPSILON);
    assert_eq!(settings.values.offset, -4);
    assert!(!settings.values.flag);
    assert_eq!(settings.values.zero, 0);
    assert_eq!(settings.values.mode, Mode::Fast);

    let expected = [
        ("enabled", "true"),
        ("count", "7"),
        ("ratio", "2"),
        ("offset", "-4"),
        ("flag", "false"),
        ("zero", "0"),
        ("mode", "fast"),
    ];

    for (key, text) in expected {
        assert_eq!(field(key).documentation.default, Some(text), "{key}");
    }

    let markdown = Settings::markdown();

    for (key, text) in expected {
        assert!(
            markdown.contains(&format!("- Default: {text}")),
            "{key}: {markdown}"
        );
    }
}
