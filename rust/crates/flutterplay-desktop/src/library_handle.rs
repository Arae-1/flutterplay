//! `LibraryService`, the object that tells the models that the library cache changed. It is the Rust port of the signal `libraryChanged`
//! of the C++ class `LibraryService` (`src/core/library/libraryservice.h`). The jobs of the C++ class (`run`, `open`, `listeningStats`)
//! are queries of the core (`Core::songs`, `Core::listening_stats`, and the others): QML never calls them.
//!
//! The core sends `Update::LibraryChanged` when the rows change. The object sends the signal `libraryChanged` for each batch of them.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use flutterplay_core::Update;
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};

use crate::backend::LibraryService;
use crate::qt_support::dispatcher::subscribe;

/// The state of `LibraryService`. The object keeps only its registration.
#[derive(Default)]
pub struct LibraryServiceRust {
    registration: Option<Registration>,
}

/// The newest revision of the library. Several changes before the object runs give one signal.
struct Revision(u64);

impl Delta for Revision {
    fn merge(&mut self, newer: Self) {
        self.0 = newer.0;
    }
}

impl cxx_qt::Initialize for LibraryService {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::LibraryChanged { revision } => Some(Revision(*revision)),
                _ => None,
            },
            Self::apply_revision,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl LibraryService {
    fn apply_revision(self: Pin<&mut Self>, _revision: Revision) {
        self.library_changed();
    }
}
