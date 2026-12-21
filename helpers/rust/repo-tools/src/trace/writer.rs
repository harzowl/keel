//! Incremental Chrome Trace Event Format writer.

use std::io::{self, Write};

/// Streams trace events into one JSON array.
pub(super) struct TraceWriter<W> {
    /// Destination writer; the opening bracket is written in `new`.
    writer: W,

    /// Whether a previous event was written, so a separator comes first.
    has_previous_event: bool,

    /// Once set, later writes and `finish` are ignored.
    finished: bool,
}

/// One event header before the shared name, category and fields.
struct EventHeader<'a> {
    /// Phase letter: `B`, `E`, `X` or `i`.
    phase: &'a str,

    /// Start timestamp in microseconds.
    ts: f64,

    /// Thread that produced the event.
    tid: usize,

    /// Optional complete-event duration in microseconds.
    duration_us: Option<f64>,

    /// Name shown in the trace viewer.
    name: &'a str,

    /// Trace category, usually the tracing target.
    target: &'a str,

    /// `field=value` text placed under `args.fields`.
    fields: &'a str,
}

impl<W: Write> TraceWriter<W> {
    /// Writes the opening bracket; call `finish` to close the array.
    pub(super) fn new(mut writer: W) -> Self {
        let _ = writer.write_all(b"[\n");

        Self {
            writer,
            has_previous_event: false,
            finished: false,
        }
    }

    /// Writes one begin, end or instant event.
    pub(super) fn event(
        &mut self,
        phase: &str,
        ts: f64,
        tid: usize,
        name: &str,
        target: &str,
        fields: &str,
    ) {
        if self.finished {
            return;
        }

        let header = EventHeader {
            phase,
            ts,
            tid,
            duration_us: None,
            name,
            target,
            fields,
        };

        if self.write_event(header).is_err() {
            self.finished = true;
        }
    }

    /// Writes one complete event with a duration.
    pub(super) fn complete(
        &mut self,
        ts: f64,
        duration_us: f64,
        tid: usize,
        name: &str,
        target: &str,
        fields: &str,
    ) {
        if self.finished {
            return;
        }

        let header = EventHeader {
            phase: "X",
            ts,
            tid,
            duration_us: Some(duration_us),
            name,
            target,
            fields,
        };

        if self.write_event(header).is_err() {
            self.finished = true;
        }
    }

    /// Writes the `X` form when a duration is present, the phase letter otherwise.
    fn write_event(&mut self, event: EventHeader<'_>) -> io::Result<()> {
        self.separator()?;

        if let Some(duration_us) = event.duration_us {
            write!(
                self.writer,
                "{{\"ph\":\"X\",\"pid\":1,\"ts\":{:.3},\"dur\":{duration_us:.3},\"tid\":{},\"name\":",
                event.ts, event.tid
            )?;
        } else {
            write!(
                self.writer,
                "{{\"ph\":\"{}\",\"pid\":1,\"ts\":{:.3},\"tid\":{},\"name\":",
                event.phase, event.ts, event.tid
            )?;
        }

        self.payload(event.name, event.target, event.fields)
    }

    /// Writes the shared name, category and fields payload.
    fn payload(&mut self, name: &str, target: &str, fields: &str) -> io::Result<()> {
        write_json_string(&mut self.writer, name)?;
        self.writer.write_all(b",\"cat\":")?;
        write_json_string(&mut self.writer, target)?;
        self.writer.write_all(b",\"args\":{\"fields\":")?;
        write_json_string(&mut self.writer, fields)?;

        self.writer.write_all(b"}}")
    }

    /// Writes the separator before every event except the first.
    fn separator(&mut self) -> io::Result<()> {
        if self.has_previous_event {
            self.writer.write_all(b",\n")?;
        }

        self.has_previous_event = true;

        Ok(())
    }

    /// Writes the closing bracket and flushes; later calls do nothing.
    pub(super) fn finish(&mut self) {
        if self.finished {
            return;
        }

        self.finished = true;

        let _ = self.writer.write_all(b"\n]\n");
        let _ = self.writer.flush();
    }

    /// Consumes the writer after finishing and returns its backing buffer.
    #[cfg(test)]
    pub(super) fn finish_output(mut self) -> W {
        self.finish();

        self.writer
    }
}

/// Writes one JSON string escaping quotes, backslashes and control bytes.
fn write_json_string(writer: &mut impl Write, json_text: &str) -> io::Result<()> {
    writer.write_all(b"\"")?;

    for byte in json_text.bytes() {
        match byte {
            b'"' => writer.write_all(b"\\\"")?,
            b'\\' => writer.write_all(b"\\\\")?,
            b'\n' => writer.write_all(b"\\n")?,
            b'\r' => writer.write_all(b"\\r")?,
            b'\t' => writer.write_all(b"\\t")?,
            0x00..=0x1f => write!(writer, "\\u{byte:04x}")?,
            _ => writer.write_all(&[byte])?,
        }
    }

    writer.write_all(b"\"")
}
