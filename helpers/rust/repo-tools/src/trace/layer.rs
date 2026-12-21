//! Subscriber layer that turns selected spans and events into trace events.

use std::cell::Cell;
use std::fs::File;
use std::io::{self, BufWriter};
use std::marker::PhantomData;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use tracing::field::{Field, Visit};
use tracing::span;
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context as LayerContext;
use tracing_subscriber::registry::LookupSpan;

use super::writer::TraceWriter;
use super::{TraceSelection, TraceTargetGroup};

thread_local! {
    /// Stable per-thread trace id assigned on first event.
    static THREAD_ID: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Keeps the trace writer alive and flushes the report on drop.
pub(super) struct TraceGuard {
    /// Shared writer flushed when this guard drops.
    writer: Arc<Mutex<TraceWriter<BufWriter<File>>>>,
}

/// Trace report layer and its flush guard created together.
pub(super) struct TraceSetup<S> {
    /// Report layer installed in the subscriber registry.
    pub(super) layer: TraceLayer<S>,

    /// Flush guard kept alive until shutdown.
    pub(super) guard: TraceGuard,
}

/// Runtime writer, clock and thread-state shared by one trace layer.
pub(super) struct TraceRuntime<S> {
    /// Shared writer; the guard finishes the file after the layer stops.
    writer: Arc<Mutex<TraceWriter<BufWriter<File>>>>,

    /// Timestamp origin for every event in this report.
    start: Instant,

    /// Counter behind stable per-thread ids.
    next_tid: AtomicUsize,

    /// Binds the runtime to `S` without storing a subscriber.
    _subscriber: PhantomData<fn() -> S>,
}

/// Writes one Chrome Trace Event Format report.
pub(super) struct TraceLayer<S> {
    /// Writer, clock and thread-id state for this report.
    runtime: TraceRuntime<S>,

    /// Selects which spans and frame events are recorded.
    selection: TraceSelection,

    /// Repository-defined target groups matched by selected group names.
    groups: Vec<TraceTargetGroup>,
}

impl<S> TraceSetup<S> {
    /// Opens the trace report file and creates its layer and flush guard.
    pub(super) fn open(
        path: &Path,
        selection: TraceSelection,
        groups: Vec<TraceTargetGroup>,
    ) -> io::Result<Self> {
        let file = File::create(path)?;
        let writer = Arc::new(Mutex::new(TraceWriter::new(BufWriter::new(file))));
        let guard = TraceGuard {
            writer: Arc::clone(&writer),
        };

        Ok(Self {
            layer: TraceLayer {
                runtime: TraceRuntime {
                    writer,
                    start: Instant::now(),
                    next_tid: AtomicUsize::new(0),
                    _subscriber: PhantomData,
                },
                selection,
                groups,
            },
            guard,
        })
    }
}

impl<S> TraceLayer<S> {
    /// Returns microseconds since report creation.
    fn timestamp(&self) -> f64 {
        self.runtime.start.elapsed().as_nanos() as f64 / 1000.0
    }

    /// Returns a stable numeric id for the current thread.
    fn thread_id(&self) -> usize {
        THREAD_ID.with(|cell| {
            if let Some(tid) = cell.get() {
                return tid;
            }

            let tid = self.runtime.next_tid.fetch_add(1, Ordering::Relaxed);
            cell.set(Some(tid));

            tid
        })
    }

    /// Writes one begin, end or instant event.
    fn write(&self, phase: &str, name: &str, target: &str, fields: &str) {
        let ts = self.timestamp();
        let tid = self.thread_id();

        if let Ok(mut writer) = self.runtime.writer.lock() {
            writer.event(phase, ts, tid, name, target, fields);
        }
    }

    /// Writes one complete event with a duration.
    fn write_complete(&self, ts: f64, duration_us: f64, name: &str, target: &str, fields: &str) {
        let tid = self.thread_id();

        if let Ok(mut writer) = self.runtime.writer.lock() {
            writer.complete(ts, duration_us, tid, name, target, fields);
        }
    }

    /// Reports whether one target belongs to a selected trace group.
    fn records_span(&self, target: &str) -> bool {
        if !self.selection.enabled {
            return false;
        }

        if self.selection.record_all {
            return true;
        }

        self.groups.iter().any(|group| {
            self.selection.groups.iter().any(|name| name == &group.name)
                && group
                    .targets
                    .iter()
                    .any(|prefix| target.starts_with(prefix))
        })
    }

    /// Frame events follow the frame flag; other items follow their target.
    fn records(&self, metadata: &tracing::Metadata<'_>) -> bool {
        if metadata.name() == "frame" {
            self.selection.enabled && self.selection.record_frame
        } else {
            self.records_span(metadata.target())
        }
    }
}

/// Returns one span whose metadata should be recorded in this layer.
fn recorded_span<'a, S>(
    layer: &TraceLayer<S>,
    id: &span::Id,
    context: &'a LayerContext<'_, S>,
) -> Option<tracing_subscriber::registry::SpanRef<'a, S>>
where
    S: Subscriber + for<'span> LookupSpan<'span>,
{
    let span = context.span(id)?;

    layer.records(span.metadata()).then_some(span)
}

impl<S> Layer<S> for TraceLayer<S>
where
    S: Subscriber + for<'span> LookupSpan<'span>,
{
    fn on_new_span(
        &self,
        attrs: &span::Attributes<'_>,
        id: &span::Id,
        context: LayerContext<'_, S>,
    ) {
        let Some(span) = recorded_span(self, id, &context) else {
            return;
        };
        let mut fields = RecordedFields::default();

        attrs.record(&mut fields);
        span.extensions_mut().insert(SpanFields {
            text: fields.text,
            frame_us: fields.frame_us,
        });
    }

    fn on_record(&self, id: &span::Id, values: &span::Record<'_>, context: LayerContext<'_, S>) {
        let Some(span) = recorded_span(self, id, &context) else {
            return;
        };
        let mut additions = RecordedFields::default();

        values.record(&mut additions);

        let mut extensions = span.extensions_mut();

        if let Some(fields) = extensions.get_mut::<SpanFields>() {
            fields.text = merge_fields(&fields.text, &additions.text);

            if additions.frame_us.is_some() {
                fields.frame_us = additions.frame_us;
            }
        }
    }

    fn on_enter(&self, id: &span::Id, context: LayerContext<'_, S>) {
        write_span_phase(self, "B", id, context);
    }

    fn on_exit(&self, id: &span::Id, context: LayerContext<'_, S>) {
        write_span_phase(self, "E", id, context);
    }

    fn on_event(&self, event: &Event<'_>, _context: LayerContext<'_, S>) {
        let metadata = event.metadata();

        if !self.records(metadata) {
            return;
        }

        let mut fields = RecordedFields::default();

        event.record(&mut fields);

        if metadata.name() == "frame"
            && let Some(frame_us) = fields.frame_us
        {
            let ts = self.timestamp();

            self.write_complete(
                ts - frame_us as f64,
                frame_us as f64,
                metadata.name(),
                metadata.target(),
                &fields.text,
            );

            return;
        }

        self.write("i", metadata.name(), metadata.target(), &fields.text);
    }
}

/// Writes one begin or end event for a recordable span.
fn write_span_phase<S>(
    layer: &TraceLayer<S>,
    phase: &str,
    id: &span::Id,
    context: LayerContext<'_, S>,
) where
    S: Subscriber + for<'span> LookupSpan<'span>,
{
    let Some(span) = context.span(id) else {
        return;
    };
    let metadata = span.metadata();

    if metadata.name() == "frame" || !layer.records_span(metadata.target()) {
        return;
    }

    layer.write(
        phase,
        metadata.name(),
        metadata.target(),
        &span_fields(&span),
    );
}

/// Replaces recorded fields by name while keeping original field order.
fn merge_fields(existing: &str, additions: &str) -> String {
    if additions.is_empty() {
        return existing.to_string();
    }

    let mut fields: Vec<(String, String)> = existing
        .split(';')
        .filter_map(|entry| entry.split_once('='))
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();

    for entry in additions.split(';') {
        let Some((name, value)) = entry.split_once('=') else {
            continue;
        };

        if let Some(existing) = fields.iter_mut().find(|(key, _)| key == name) {
            existing.1 = value.to_owned();
        } else {
            fields.push((name.to_owned(), value.to_owned()));
        }
    }

    fields
        .into_iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join(";")
}

/// Reads back the `field=value` text stored when a span was created.
fn span_fields<S>(span: &tracing_subscriber::registry::SpanRef<'_, S>) -> String
where
    S: Subscriber + for<'span> LookupSpan<'span>,
{
    span.extensions()
        .get::<SpanFields>()
        .map(|fields| fields.text.clone())
        .unwrap_or_default()
}

/// Span fields stored at creation so enter and exit agree.
struct SpanFields {
    /// `field=value` pairs joined by `;`.
    text: String,

    /// Duration in microseconds when the field is `frame_us`.
    frame_us: Option<u64>,
}

/// Collects one span or event's fields as text plus the frame duration.
#[derive(Default)]
struct RecordedFields {
    /// `field=value` pairs joined by `;`.
    text: String,

    /// Duration in microseconds when the field is `frame_us`.
    frame_us: Option<u64>,
}

impl RecordedFields {
    /// Appends `name=value`, inserting the separator after the first pair.
    fn push(&mut self, field: &Field, value: impl std::fmt::Display) {
        if !self.text.is_empty() {
            self.text.push(';');
        }

        self.text.push_str(field.name());
        self.text.push('=');
        self.text.push_str(&value.to_string());
    }
}

impl Visit for RecordedFields {
    fn record_u64(&mut self, field: &Field, value: u64) {
        if field.name() == "frame_us" {
            self.frame_us = Some(value);
        }

        self.push(field, value);
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.push(field, value);
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.push(field, value);
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.push(field, value);
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.push(field, format_args!("{value:?}"));
    }
}

impl Drop for TraceGuard {
    fn drop(&mut self) {
        if let Ok(mut writer) = self.writer.lock() {
            writer.finish();
        }
    }
}
