use super::*;

use std::io::Write as _;

#[test]
fn interrupted_default_write_leaves_no_partial_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let target = dir.path().join("config.toml");
    let temp = dir.path().join(".config.toml.tmp");

    let result = default_file::atomic_write_with(&target, &temp, |file| {
        file.write_all(b"partial")?;

        Err(std::io::Error::other("interrupted"))
    });

    assert!(result.is_err());
    assert!(!target.exists());
    assert!(!temp.exists());
}

/// Builds a one-section schema fixture with a single string setting.
fn paths_section_fixture() -> [SectionMeta; 1] {
    [SectionMeta {
        key: "paths",
        docs: "Filesystem paths.",
        fields: &[FieldMeta {
            binding: FieldBinding {
                key: "data_dir",
                long: None,
                short: None,
                env: None,
                legacy_field: None,
            },
            behavior: FieldBehavior {
                config: true,
                required: false,
                implicit: false,
                switch: false,
                conflicts: &[],
            },
            documentation: FieldDocumentation {
                docs: "Data directory.",
                default: Some("\"/data\""),
                values: &[],
            },
            in_app: FieldUi {
                control: None,
                range: None,
                format: None,
                placement: None,
            },
        }],
        children: &[],
        in_ui: None,
        ui: None,
        range: None,
    }]
}

#[test]
fn default_document_renders_sections_and_comments() {
    let sections = paths_section_fixture();
    let mut table = toml::Table::new();

    table.insert(
        "data_dir".to_owned(),
        toml::Value::String("/data".to_owned()),
    );

    let mut root = toml::Table::new();

    root.insert("paths".to_owned(), toml::Value::Table(table));

    let text = render_default_config(&sections, &toml::Value::Table(root));

    assert!(text.contains("# Filesystem paths."));
    assert!(text.contains("# Data directory."));
    assert!(text.contains("[paths]"));
    assert!(text.contains("data_dir = \"/data\""));
}
