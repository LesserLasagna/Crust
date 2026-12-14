//! Structured stderr logging with per-record home-directory redaction.

use std::io::{self, Write};
use tracing_subscriber::prelude::*;

/// Buffers complete records so a path split across writes is still scrubbed.
pub struct RedactingWriter<W: Write> {
    inner: W,
    home: Option<String>,
    pending: Vec<u8>,
}

impl<W: Write> RedactingWriter<W> {
    /// Wraps a destination and redacts the given home directory.
    pub fn new(inner: W, home: Option<String>) -> Self {
        Self {
            inner,
            home: home.filter(|home| home.len() > 1),
            pending: Vec::new(),
        }
    }

    fn emit(&mut self, length: usize) -> io::Result<()> {
        let mut record =
            String::from_utf8_lossy(self.pending.get(..length).unwrap_or_default()).into_owned();
        if let Some(home) = &self.home {
            record = record.replace(home, "~");
            if let Ok(escaped) = serde_json::to_string(home) {
                let escaped = escaped.trim_matches('"');
                record = record.replace(escaped, "~");
            }
        }
        self.inner.write_all(record.as_bytes())?;
        self.pending.drain(..length);
        Ok(())
    }
}

impl<W: Write> Write for RedactingWriter<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.pending.extend_from_slice(bytes);
        while let Some(at) = self.pending.iter().position(|byte| *byte == b'\n') {
            self.emit(at + 1)?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.emit(self.pending.len())?;
        self.inner.flush()
    }
}

impl<W: Write> Drop for RedactingWriter<W> {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

#[expect(
    clippy::redundant_pub_crate,
    reason = "logging setup is private to the application crate"
)]
pub(super) fn initialize() {
    let home = std::env::var("HOME").ok();
    let filter = tracing_subscriber::EnvFilter::try_from_env("CRUST_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn,crust_app=info"));
    let logs = sentry::integrations::tracing::LogLayer::new().with_filter(
        tracing_subscriber::filter::filter_fn(|metadata| {
            metadata.target() == "crust_app::telemetry"
        }),
    );
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(
            tracing_subscriber::fmt::layer()
                .json()
                .with_writer(move || RedactingWriter::new(io::stderr(), home.clone())),
        )
        .with(logs)
        .try_init();
}
