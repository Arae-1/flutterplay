// SPDX-License-Identifier: GPL-3.0-or-later
//! Logging helpers for the group crate.

use std::sync::{Arc, Mutex, OnceLock};

type LogSink = Arc<dyn Fn(&str) + Send + Sync>;

static TEST_SINK: OnceLock<Mutex<Option<LogSink>>> = OnceLock::new();

fn sink_cell() -> &'static Mutex<Option<LogSink>> {
    TEST_SINK.get_or_init(|| Mutex::new(None))
}

/// Set an optional log sink for tests and return the previous sink.
pub fn set_log_sink(sink: Option<LogSink>) -> Option<LogSink> {
    let mut guard = sink_cell().lock().unwrap_or_else(|e| e.into_inner());
    std::mem::replace(&mut *guard, sink)
}

/// Emit one warning line for the group module.
pub fn group_warn(message: &str) {
    let sink = {
        let guard = sink_cell().lock().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    };
    if let Some(cb) = sink {
        cb(message);
    } else {
        eprintln!("flutterplay.group: warn: {message}");
    }
}

/// Emit one debug line for the sync module.
pub fn sync_debug(message: &str) {
    let sink = {
        let guard = sink_cell().lock().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    };
    if let Some(cb) = sink {
        cb(message);
    } else {
        eprintln!("flutterplay.group.sync: {message}");
    }
}
