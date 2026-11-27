//! `GroupText`, the texts about a group for the user. It is the Rust port of the C++ class `GroupText` (`src/ui/glue/grouptext.h`). The
//! texts are in `src/ui/shim/grouptexts.cpp` (the same msgids and contexts). The class has no state: every method maps a number of the
//! group to its text.
//!
//! NAMES. The C++ class `GroupText` is still in the program, so this class is in the namespace `Flutterplay::Rust`. QML sees the name
//! `GroupText` through the registration in `src/ui/qmltypes.h`. The methods are instance methods here (the C++ ones are static).

use cxx_qt_lib::QString;

pub use ffi::GroupText;
use ffi::{error_text, mode_text, reconnecting_text, refusal_text};

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/grouptexts.h");
        #[rust_name = "error_text"]
        fn groupErrorText(reason: i32) -> QString;
        #[rust_name = "mode_text"]
        fn groupModeText(mode: i32) -> QString;
        #[rust_name = "reconnecting_text"]
        fn groupReconnectingText() -> QString;
        #[rust_name = "refusal_text"]
        fn groupRefusalText(result: i32, winner_name: &QString) -> QString;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        type GroupText = super::GroupTextRust;

        /// The text for a value of GroupGuestTransport::Error. Empty for Error::None.
        #[qinvokable]
        fn error(self: &GroupText, reason: i32) -> QString;
        /// The name of a group mode (a value of GroupMode).
        #[qinvokable]
        fn mode(self: &GroupText, mode: i32) -> QString;
        /// The text that a member shows while it joins the group again.
        #[qinvokable]
        fn reconnecting(self: &GroupText) -> QString;
        /// The text for a value of CommandResult. "winnerName" is the member whose command won. Empty for Ok.
        #[qinvokable]
        fn refusal(self: &GroupText, result: i32, winner_name: &QString) -> QString;
    }
}

/// The state of the Rust object GroupText. It has none.
#[derive(Default)]
pub struct GroupTextRust;

impl GroupText {
    fn error(&self, reason: i32) -> QString {
        error_text(reason)
    }

    fn mode(&self, mode: i32) -> QString {
        mode_text(mode)
    }

    fn reconnecting(&self) -> QString {
        reconnecting_text()
    }

    fn refusal(&self, result: i32, winner_name: &QString) -> QString {
        refusal_text(result, winner_name)
    }
}
