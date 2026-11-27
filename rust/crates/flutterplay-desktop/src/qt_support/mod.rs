//! The adapters between the plain rules of `flutterplay_desktop_logic` and the Qt objects of this crate.
//!
//! - `dispatcher`: the registration of a QObject for the updates of the core, through its `CxxQtThread`,
//! - `cleared`: the local channel of the queue clears that the program applies at once,
//! - `marks`: the local channel of the marks that the program applies at once (annotations and the search results),
//! - `rows`: the `RowsHost` of a cxx-qt list model, made by a macro,
//! - `ticker`: a timer on its own thread that calls the object on its Qt thread,
//! - `session_watch`: the server number, the library state, and the offline mode that the list objects watch,
//! - `variant`: the conversion of a song, an album, and an artist to a `QVariantMap`.

pub mod cleared;
pub mod dispatcher;
pub mod marks;
pub mod rows;
pub mod session_watch;
pub mod ticker;
pub mod variant;
