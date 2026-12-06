//! Captures what this test binary logs, to check the diagnostic log's lines.
use std::sync::{Mutex, Once};

static LINES: Mutex<Vec<(log::Level, String)>> = Mutex::new(Vec::new());

struct Capture;
impl log::Log for Capture {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Debug
    }
    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            let mut lines = LINES.lock().unwrap_or_else(|e| e.into_inner());
            lines.push((record.level(), record.args().to_string()));
        }
    }
    fn flush(&self) {}
}

/// Installs the capture once for the whole test binary.
pub(crate) fn install() {
    static CAPTURE: Capture = Capture;
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let _ = log::set_logger(&CAPTURE);
        log::set_max_level(log::LevelFilter::Debug);
    });
}

/// The first line logged at `level` that starts with `prefix`.
pub(crate) fn find(level: log::Level, prefix: &str) -> Option<String> {
    LINES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(at, line)| *at == level && line.starts_with(prefix))
        .map(|(_, line)| line.clone())
}

/// All lines logged at `level` that start with `prefix`.
pub(crate) fn all(level: log::Level, prefix: &str) -> Vec<String> {
    LINES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|(at, line)| *at == level && line.starts_with(prefix))
        .map(|(_, line)| line.clone())
        .collect()
}
