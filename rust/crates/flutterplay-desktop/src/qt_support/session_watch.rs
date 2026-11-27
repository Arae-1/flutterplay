//! What the list objects of the pages see of the session: the number of the server, whether the library is ready, and the offline mode.
//! Re-exported from `flutterplay_desktop_logic::session_watch`.

pub use flutterplay_desktop_logic::session_watch::{Observed, SessionWatch, observe};

/// Seed `watch` with the server epoch, readiness, and offline state currently shown by `backend`.
///
/// # Safety
/// `backend` must be null or point at a live `Flutterplay::Backend` on the Qt thread.
pub(crate) unsafe fn seed_from_backend(
    watch: &mut SessionWatch,
    backend: *const crate::backend::Backend,
) {
    if !backend.is_null() {
        // SAFETY: the caller guarantees `backend` is a live `Backend` on the Qt thread.
        let (epoch, ready, offline) = unsafe { (&*backend).watch_snapshot() };
        watch.seed(epoch, ready, offline);
    }
}
