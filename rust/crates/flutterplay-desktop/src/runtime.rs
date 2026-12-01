//! The core of the program: one `AppRuntime` that starts at the start of the program and ends at the quit.
//!
//! The objects do not need the runtime to exist. They register at `qt_support::dispatcher::global()`. The updates come when the runtime runs.
//!
//! The platform waits in `prepare` until `Backend::start` calls `start_pending`. So all objects register before the core sends its first
//! state: the order of the start does not matter for them.

use std::sync::{Arc, Mutex};

use flutterplay_core::{Core, CoreConfig, Platform};
use flutterplay_desktop_logic::runtime::AppRuntime;
use flutterplay_platform::SecretStore;

use crate::qt_support::dispatcher;

static RUNTIME: Mutex<Option<AppRuntime>> = Mutex::new(None);
static PENDING: Mutex<Option<(CoreConfig, Platform)>> = Mutex::new(None);
static DATA_DIR: Mutex<Option<String>> = Mutex::new(None);
static SECRETS: Mutex<Option<Arc<dyn SecretStore>>> = Mutex::new(None);

fn runtime() -> std::sync::MutexGuard<'static, Option<AppRuntime>> {
    RUNTIME
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn pending() -> std::sync::MutexGuard<'static, Option<(CoreConfig, Platform)>> {
    PENDING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Keep the platform for the start. A second call replaces the platform that did not start yet.
pub fn prepare(config: CoreConfig, platform: Platform) {
    *DATA_DIR
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(platform.paths.data_dir());
    *SECRETS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::clone(&platform.secrets));
    *pending() = Some((config, platform));
}

/// The data folder of the application, as the platform of the last `prepare` gives it. `None` before the first `prepare`.
pub fn data_dir() -> Option<String> {
    DATA_DIR
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// The secret store of the application, as the platform of the last `prepare` gives it. `None` before the first `prepare`.
pub fn secrets() -> Option<Arc<dyn SecretStore>> {
    SECRETS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// Start the core with the platform of `prepare`. Nothing happens without a platform, or when the core runs already.
pub fn start_pending() {
    if let Some((config, platform)) = pending().take() {
        start(config, platform);
    }
}

/// Start the core and the pump, then flush initial queued Qt updates. A second call does nothing.
/// The updates go to the global dispatcher.
pub fn start(config: CoreConfig, platform: Platform) {
    let started = {
        let mut runtime = runtime();
        if runtime.is_none() {
            *runtime = Some(AppRuntime::start(config, platform, dispatcher::global()));
            true
        } else {
            false
        }
    };
    if started {
        crate::backend::flush_queued_events();
    }
}

/// The handle of the core. `None` before `start` and after `shutdown`.
pub fn core() -> Option<Core> {
    runtime().as_ref().map(|runtime| runtime.core().clone())
}

/// Return the tokio runtime handle of the core while the core runs.
pub fn core_handle() -> Option<tokio::runtime::Handle> {
    core().map(|core| core.runtime_handle().clone())
}

/// Let the core write its state and stop it. The call blocks. A call without a runtime does nothing.
pub fn shutdown() {
    pending().take();
    let runtime = runtime().take();
    if let Some(runtime) = runtime {
        runtime.shutdown();
    }
}
