//! The core of the program: one `AppRuntime` that starts at the start of the program and ends at the quit.
//!
//! The objects do not need the runtime to exist. They register at `qt_support::dispatcher::global()`. The updates come when the runtime runs.

use std::sync::Mutex;

use araeplay_core::{Core, CoreConfig, Platform};
use araeplay_desktop_logic::runtime::AppRuntime;

use crate::qt_support::dispatcher;

static RUNTIME: Mutex<Option<AppRuntime>> = Mutex::new(None);

fn runtime() -> std::sync::MutexGuard<'static, Option<AppRuntime>> {
    RUNTIME
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Start the core and the pump. A second call does nothing. The updates go to the global dispatcher.
pub fn start(config: CoreConfig, platform: Platform) {
    let mut runtime = runtime();
    if runtime.is_none() {
        *runtime = Some(AppRuntime::start(config, platform, dispatcher::global()));
    }
}

/// The handle of the core. `None` before `start` and after `shutdown`.
pub fn core() -> Option<Core> {
    runtime().as_ref().map(|runtime| runtime.core().clone())
}

/// Let the core write its state and stop it. The call blocks. A call without a runtime does nothing.
pub fn shutdown() {
    let runtime = runtime().take();
    if let Some(runtime) = runtime {
        runtime.shutdown();
    }
}
