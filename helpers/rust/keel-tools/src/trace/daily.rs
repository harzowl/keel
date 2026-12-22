//! Daily log files named `<program>-<UTC date>.log`.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use time::OffsetDateTime;

/// Appends log lines to one daily file and rotates on the UTC date boundary.
pub(super) struct DailyLog {
    /// Directory receiving the daily log files.
    directory: PathBuf,

    /// Program prefix used in every log file name.
    program: String,

    /// UTC date of the currently open file.
    current_date: Option<String>,

    /// Open file handle for `current_date`.
    file: Option<File>,
}

impl DailyLog {
    /// Creates a daily log writer; files are opened lazily on first write.
    pub(super) fn new(directory: PathBuf, program: String) -> Self {
        Self {
            directory,
            program,
            current_date: None,
            file: None,
        }
    }

    /// Returns the daily log file name for one UTC date.
    pub(super) fn file_name(program: &str, date: &str) -> String {
        format!("{program}-{date}.log")
    }

    /// Writes one byte slice using the current UTC date for rotation.
    pub(super) fn write_now(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let date = utc_date();

        self.write_on(&date, bytes)
    }

    /// Writes bytes to the file for an explicit UTC date; used by rotation tests.
    pub(super) fn write_on(&mut self, date: &str, bytes: &[u8]) -> io::Result<usize> {
        if self.current_date.as_deref() != Some(date) {
            self.open(date)?;
        }

        let Some(file) = self.file.as_mut() else {
            return Err(io::Error::other("daily log file is not open"));
        };

        file.write_all(bytes)?;

        Ok(bytes.len())
    }

    /// Opens the daily file for `date`, creating it when missing.
    fn open(&mut self, date: &str) -> io::Result<()> {
        let path = self.directory.join(Self::file_name(&self.program, date));
        let file = OpenOptions::new().create(true).append(true).open(path)?;

        self.file = Some(file);
        self.current_date = Some(date.to_owned());

        Ok(())
    }

    /// Flushes the currently open daily file when one exists.
    pub(super) fn flush_file(&mut self) -> io::Result<()> {
        if let Some(file) = self.file.as_mut() {
            file.flush()?;
        }

        Ok(())
    }
}

impl Write for DailyLog {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.write_now(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flush_file()
    }
}

/// Returns the UTC date formatted as `YYYY-MM-DD`.
pub fn utc_date() -> String {
    let now = OffsetDateTime::now_utc();

    format!(
        "{:04}-{:02}-{:02}",
        now.year(),
        u8::from(now.month()),
        now.day()
    )
}

/// Returns the path of one daily log file under `log_dir`.
#[must_use]
pub fn daily_log_path(log_dir: &Path, program: &str, date: &str) -> PathBuf {
    log_dir.join(DailyLog::file_name(program, date))
}
