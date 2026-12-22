//! Shared trace runtime tests for naming, selection, output and guards.

use keel_tools::trace::{
    TraceError, TraceOptions, TraceSelection, TraceTargetGroup, current_utc_date,
};

#[test]
fn trace_init_names_daily_log_and_writes_selected_events() {
    let root = tempfile::tempdir().expect("tempdir");
    let log_dir = root.path().join("missing/logs");
    let trace_path = root.path().join("custom/trace.json");
    let selection = TraceSelection {
        enabled: true,
        record_all: false,
        record_frame: true,
        groups: vec!["cpu".to_owned()],
    };
    let target_group = TraceTargetGroup::builder()
        .name("cpu")
        .targets(vec!["app::cpu".to_owned()])
        .build();
    let options = TraceOptions::builder()
        .program_name("demoapp")
        .log_dir(log_dir.clone())
        .console(false)
        .default_filter("info")
        .trace_filter("trace")
        .trace_output(trace_path.clone())
        .target_groups(vec![target_group])
        .selection(selection)
        .build();

    assert!(!log_dir.exists());

    let guards = options.init().expect("trace init");

    assert_eq!(
        guards
            .log_path()
            .file_name()
            .and_then(|name| name.to_str())
            .expect("file name"),
        format!("demoapp-{}.log", current_utc_date())
    );
    assert_eq!(guards.trace_path(), Some(trace_path.as_path()));
    assert!(log_dir.is_dir());

    {
        let span = tracing::info_span!(target: "app::cpu", "shared_span", value = 7_u64);
        let _enter = span.enter();

        tracing::info!(target: "app::cpu", "shared-log-line");
    }

    {
        let span = tracing::info_span!(target: "app::gpu", "excluded_span");
        let _enter = span.enter();
    }

    let log_path = guards.log_path().to_path_buf();
    let mut timer = guards.frame_timer();

    let _ = timer.record();
    let _ = timer.record();
    drop(guards);

    let log = std::fs::read_to_string(log_path).expect("log file");

    assert!(log.contains("logging started"));
    assert!(log.contains("shared-log-line"));
    assert!(!log.contains('\u{1b}'), "{log:?}");

    let trace = std::fs::read_to_string(&trace_path).expect("trace report");

    assert!(trace.contains("shared_span"));
    assert!(trace.contains("value=7"));
    assert!(trace.contains("frame_us="));
    assert!(trace.contains("\"ph\":\"X\""));
    assert!(trace.ends_with("]\n"));
    assert!(!trace.contains("excluded_span"));
}

#[test]
fn trace_init_rejects_program_names_with_path_separators() {
    let root = tempfile::tempdir().expect("tempdir");
    let options = TraceOptions::builder()
        .program_name("bad/name")
        .log_dir(root.path())
        .build();
    let error = match options.init() {
        Ok(_) => panic!("expected invalid program name error"),
        Err(error) => error,
    };

    assert!(matches!(error, TraceError::InvalidProgramName { .. }));
    assert!(error.to_string().contains("bad/name"));
}
