//! Logging initialisation with a bridge to the host application.
//!
//! Desktop builds log to stderr; when embedded in Flutter a callback can be
//! installed so lines also reach the UI.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::EnvFilter;

/// `(level, line)` where level is 0 when unknown.
pub type LogCallback = Arc<dyn Fn(u8, &str) + Send + Sync>;

const RING_CAPACITY: usize = 2000;

static CALLBACK: OnceLock<LogCallback> = OnceLock::new();
static INIT: OnceLock<()> = OnceLock::new();
static RING: OnceLock<Mutex<VecDeque<(u8, String)>>> = OnceLock::new();

fn ring() -> &'static Mutex<VecDeque<(u8, String)>> {
    RING.get_or_init(|| Mutex::new(VecDeque::with_capacity(RING_CAPACITY)))
}

/// Drain buffered log lines. The UI polls this instead of receiving callbacks,
/// which keeps ownership unambiguous across the FFI boundary.
pub fn drain() -> Vec<(u8, String)> {
    let mut guard = ring().lock().unwrap_or_else(|p| p.into_inner());
    guard.drain(..).collect()
}

fn push(level: u8, line: String) {
    let mut guard = ring().lock().unwrap_or_else(|p| p.into_inner());
    if guard.len() >= RING_CAPACITY {
        guard.pop_front();
    }
    guard.push_back((level, line));
}

pub fn set_callback(cb: LogCallback) {
    let _ = CALLBACK.set(cb);
}

pub fn init(level: &str) {
    INIT.get_or_init(|| {
        let filter = EnvFilter::try_new(level).unwrap_or_else(|_| EnvFilter::new("info"));
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_target(false)
            .with_ansi(false)
            .with_writer(CallbackWriter)
            .init();
    });
}

struct CallbackWriter;

impl<'a> MakeWriter<'a> for CallbackWriter {
    type Writer = CallbackWriterImpl;
    fn make_writer(&'a self) -> Self::Writer {
        CallbackWriterImpl { buf: String::new() }
    }
}

struct CallbackWriterImpl {
    buf: String,
}

impl Write for CallbackWriterImpl {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.buf.push_str(&String::from_utf8_lossy(buf));
        while let Some(pos) = self.buf.find('\n') {
            let line: String = self.buf.drain(..=pos).collect();
            emit_line(line.trim_end());
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for CallbackWriterImpl {
    fn drop(&mut self) {
        emit_line(self.buf.trim_end());
    }
}

fn emit_line(line: &str) {
    if line.is_empty() {
        return;
    }
    eprintln!("{line}");
    let level = level_from_line(line);
    push(level, line.to_string());
    if let Some(cb) = CALLBACK.get() {
        cb(level, line);
    }
}

fn level_from_line(line: &str) -> u8 {
    if line.contains(" ERROR ") {
        1
    } else if line.contains(" WARN ") {
        2
    } else if line.contains(" DEBUG ") {
        4
    } else if line.contains(" TRACE ") {
        5
    } else {
        3
    }
}
