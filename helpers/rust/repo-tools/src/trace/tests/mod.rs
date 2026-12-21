use super::*;
use crate::trace::writer::TraceWriter;

use std::fs;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use tracing_subscriber::layer::SubscriberExt;

#[test]
fn daily_log_uses_program_and_date() {
    let path = daily_log_path(Path::new("/logs"), "demoapp", "2026-12-20");

    assert_eq!(path, PathBuf::from("/logs/demoapp-2026-12-20.log"));
}

#[test]
fn daily_log_rotates_on_date_boundary() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut log = DailyLog::new(dir.path().to_path_buf(), "demoapp".to_owned());

    log.write_on("2026-12-20", b"first\n").expect("write");
    log.write_on("2026-12-21", b"second\n").expect("write");
    log.flush_file().expect("flush");

    let first = fs::read_to_string(dir.path().join("demoapp-2026-12-20.log")).expect("first");
    let second = fs::read_to_string(dir.path().join("demoapp-2026-12-21.log")).expect("second");

    assert_eq!(first, "first\n");
    assert_eq!(second, "second\n");
}

#[test]
fn trace_writer_emits_valid_json_with_escaping() {
    let mut writer = TraceWriter::new(Vec::new());

    writer.event("B", 10.0, 0, "name\"quoted", "app::test", "key=line\nvalue");
    writer.complete(30.0, 20.0, 0, "frame", "repo_tools::frame", "frame_us=20");
    writer.finish();

    let text = String::from_utf8(writer.finish_output()).expect("utf-8 trace");

    assert!(text.starts_with("[\n"));
    assert!(text.ends_with("\n]\n"));
    assert!(text.contains("\"ph\":\"B\""));
    assert!(text.contains("\"ph\":\"X\""));
    assert!(text.contains("name\\\"quoted"));
    assert!(text.contains("key=line\\nvalue"));
}

/// Emits one selected frame event and one excluded group span into a trace file.
fn emit_trace_fixture(path: &Path) {
    let selection = TraceSelection {
        enabled: true,
        record_all: false,
        record_frame: true,
        groups: vec!["cpu".to_owned()],
    };
    let groups = vec![
        TraceTargetGroup::builder()
            .name("cpu")
            .targets(vec!["app::cpu".to_owned()])
            .build(),
    ];
    let TraceSetup { layer, guard } =
        TraceSetup::open(path, selection, groups).expect("trace layer");
    let subscriber = tracing_subscriber::registry().with(layer);

    tracing::subscriber::with_default(subscriber, || {
        let span = tracing::info_span!(target: "app::cpu", "selected_span", value = 7_u64);
        let _enter = span.enter();
        let other = tracing::info_span!(target: "app::gpu", "excluded_span");

        let _other = other.enter();
        tracing::event!(
            name: "frame",
            target: "repo_tools::frame",
            Level::TRACE,
            frame_us = 123_u64
        );
    });
    drop(guard);
}

#[test]
fn trace_layer_records_selected_groups_and_frames_only() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let path = std::env::temp_dir().join(format!(
        "repo-tools-trace-test-{}-{stamp}.json",
        std::process::id()
    ));

    emit_trace_fixture(&path);

    let text = fs::read_to_string(&path).expect("read trace report");

    let _ = fs::remove_file(&path);

    assert!(text.contains("\"name\":\"selected_span\""));
    assert!(text.contains("value=7"));
    assert!(text.contains("\"ph\":\"X\""));
    assert!(text.contains("frame_us=123"));
    assert!(!text.contains("excluded_span"));
}

#[test]
fn filters_follow_trace_state() {
    let disabled = TraceOptions::builder()
        .program_name("app")
        .log_dir("logs")
        .default_filter("warn")
        .trace_filter("debug")
        .build();
    let mut enabled = disabled.clone();

    enabled.selection.enabled = true;

    assert_eq!(disabled.effective_filter(), "warn");
    assert_eq!(enabled.effective_filter(), "debug");
}

#[test]
fn frame_timer_reports_only_after_first_frame() {
    let mut timer = FrameTimer::default();

    assert!(timer.record().is_none());
    assert!(timer.record().is_some());
}

/// Shared byte buffer used to capture formatted console output.
#[derive(Clone, Default)]
struct ConsoleBuffer {
    /// Captured output bytes.
    bytes: Arc<Mutex<Vec<u8>>>,
}

/// Writer handle for one formatted console record.
struct ConsoleWriter {
    /// Captured output bytes.
    bytes: Arc<Mutex<Vec<u8>>>,
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for ConsoleBuffer {
    type Writer = ConsoleWriter;

    fn make_writer(&'a self) -> Self::Writer {
        ConsoleWriter {
            bytes: Arc::clone(&self.bytes),
        }
    }
}

impl io::Write for ConsoleWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.bytes.lock().expect("buffer").extend_from_slice(buffer);

        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn console_layer_emits_ansi_colors_by_default() {
    let buffer = ConsoleBuffer::default();
    let subscriber = tracing_subscriber::registry().with(console_layer(buffer.clone()));

    tracing::subscriber::with_default(subscriber, || {
        tracing::info!(target: "repo_tools::test", "colored console line");
    });

    let output = String::from_utf8(buffer.bytes.lock().expect("buffer").clone())
        .expect("utf8 console output");

    assert!(output.contains('\u{1b}'), "{output:?}");
    assert!(output.contains("colored console line"), "{output:?}");
}
