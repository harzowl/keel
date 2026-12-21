//! Configuration audit source attribution and redaction tests.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use repo_tools::config::{AgentConfig, AssignmentSource, ConfigAudit, Loaded, SettingAssignment};
use tracing_subscriber::fmt::MakeWriter;

const FILE: &str = "audit.toml";

#[derive(Debug, Clone, PartialEq, AgentConfig)]
#[config(
    prefix = "AUDITAPP",
    file = "audit.toml",
    title = "Audit",
    app = "repo-tools-audit-app"
)]
struct Settings {
    /// Filesystem paths.
    #[config(section)]
    paths: Paths,

    /// Diagnostics section.
    #[config(section)]
    diagnostics: Diagnostics,
}

#[derive(Debug, Clone, PartialEq, AgentConfig)]
struct Paths {
    /// Directory holding input data.
    #[config(cli, env, default = "/default".to_string(), default_text = "/default")]
    data_dir: String,

    /// Private token that must be redacted.
    #[config(secret, default = "top-secret".to_string(), default_text = "top-secret")]
    token: String,
}

#[derive(Debug, Clone, PartialEq, AgentConfig)]
struct Diagnostics {
    /// Trace verbosity level.
    #[config(default = 1)]
    level: u32,
}

#[derive(Clone, Default)]
struct Buffer(Arc<Mutex<Vec<u8>>>);

struct BufferWriter(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for BufferWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("buffer").extend_from_slice(bytes);

        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Buffer {
    type Writer = BufferWriter;

    fn make_writer(&'a self) -> Self::Writer {
        BufferWriter(Arc::clone(&self.0))
    }
}

fn load(args: &[&str]) -> Loaded<Settings> {
    Settings::builder()
        .args(args.iter().map(std::ffi::OsString::from))
        .write_default_config(false)
        .load()
        .expect("load")
}

fn assignment<'a>(audit: &'a ConfigAudit, key: &str) -> &'a SettingAssignment {
    audit
        .assignments()
        .iter()
        .find(|assignment| assignment.detail.key == key)
        .expect("assignment")
}

#[test]
fn records_each_source_with_key_value_and_origin() {
    let default = load(&["app"]);

    assert_eq!(
        assignment(&default.audit, "paths.data_dir").source,
        AssignmentSource::Default
    );
    assert!(
        assignment(&default.audit, "paths.data_dir")
            .detail
            .resolved_value
            .contains("/default")
    );

    let cli = load(&["app", "--data-dir", "/cli", "--set", "diagnostics.level=4"]);

    assert_eq!(
        assignment(&cli.audit, "paths.data_dir").source,
        AssignmentSource::DedicatedOption {
            option: "--data-dir".to_owned(),
        }
    );
    assert!(
        assignment(&cli.audit, "paths.data_dir")
            .detail
            .resolved_value
            .contains("/cli")
    );
    assert_eq!(
        assignment(&cli.audit, "diagnostics.level").source,
        AssignmentSource::Set
    );
    assert_eq!(
        assignment(&cli.audit, "diagnostics.level")
            .detail
            .resolved_value,
        "4"
    );

    temp_env::with_var("AUDITAPP_DATA_DIR", Some("/env"), || {
        let env = load(&["app"]);

        assert_eq!(
            assignment(&env.audit, "paths.data_dir").source,
            AssignmentSource::Environment {
                name: "AUDITAPP_DATA_DIR".to_owned(),
            }
        );
        assert!(
            assignment(&env.audit, "paths.data_dir")
                .detail
                .resolved_value
                .contains("/env")
        );
    });

    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join(FILE);

    std::fs::write(&path, "[paths]\ndata_dir = \"/file\"\n").expect("config");

    let path_string = path.to_str().expect("path");
    let file = load(&["app", "--config", path_string]);

    assert_eq!(
        assignment(&file.audit, "paths.data_dir").source,
        AssignmentSource::Toml {
            path: PathBuf::from(&path),
            key: "paths.data_dir".to_owned(),
        }
    );
    assert!(
        assignment(&file.audit, "paths.data_dir")
            .detail
            .resolved_value
            .contains("/file")
    );
}

#[test]
fn audit_log_display_omits_local_config_directories() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join(FILE);

    std::fs::write(&path, "[paths]\ndata_dir = \"/file\"\n").expect("config");

    let path_string = path.to_str().expect("path");
    let loaded = load(&["app", "--config", path_string]);
    let buffer = Buffer::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(buffer.clone())
        .with_ansi(false)
        .finish();

    tracing::subscriber::with_default(subscriber, || loaded.audit.flush());

    let output = String::from_utf8(buffer.0.lock().expect("buffer").clone()).expect("utf8");
    let parent = dir.path().to_str().expect("utf-8 tempdir");

    assert!(
        output.contains("toml audit.toml#paths.data_dir"),
        "{output}"
    );
    assert!(!output.contains(parent), "{output}");
}

#[test]
fn secret_value_is_redacted_in_audit_output() {
    let loaded = load(&["app"]);
    let token = assignment(&loaded.audit, "paths.token");

    assert!(token.detail.secret);
    assert_eq!(token.detail.resolved_value, "[redacted]");

    let buffer = Buffer::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(buffer.clone())
        .with_ansi(false)
        .finish();

    tracing::subscriber::with_default(subscriber, || loaded.audit.flush());

    let output = String::from_utf8(buffer.0.lock().expect("buffer").clone()).expect("utf8");

    assert!(output.contains("paths.token"));
    assert!(output.contains("compiled default"));
    assert!(output.contains("[redacted]"));
    assert!(!output.contains("top-secret"));
}

#[test]
fn dynamic_builder_assignments_are_recorded_and_redactable() {
    let loaded = Settings::builder()
        .args(["app"])
        .write_default_config(false)
        .assign("paths.runtime", "/runtime")
        .assign_secret("paths.runtime_secret", "raw-secret")
        .load()
        .expect("load");
    let visible = assignment(&loaded.audit, "paths.runtime");

    assert_eq!(visible.source, AssignmentSource::Dynamic);
    assert_eq!(visible.detail.resolved_value, "/runtime");
    assert!(!visible.detail.secret);

    let secret = assignment(&loaded.audit, "paths.runtime_secret");

    assert_eq!(secret.source, AssignmentSource::Dynamic);
    assert_eq!(secret.detail.resolved_value, "[redacted]");
    assert!(secret.detail.secret);
    assert!(!format!("{:?}", loaded.audit).contains("raw-secret"));
}

#[test]
#[serial_test::serial]
fn default_file_write_is_recorded_in_audit() {
    let home = tempfile::tempdir().expect("home");

    temp_env::with_var("XDG_CONFIG_HOME", Some(home.path()), || {
        let loaded = Settings::builder()
            .args(["app"])
            .load()
            .expect("load with default");
        let record = loaded
            .audit
            .assignments()
            .iter()
            .find(|assignment| assignment.detail.key == "config.file")
            .expect("file record");

        assert!(matches!(
            &record.source,
            AssignmentSource::DefaultConfigFile { created: true, .. }
        ));
    });
}
