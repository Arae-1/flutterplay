//! `Annotations`, the marks that the user sets on library items: the stars of songs, albums, and artists, and the rating of a song. It is
//! the Rust port of the C++ class `Annotations` (`src/ui/glue/annotations.h`).
//!
//! A mark takes effect at once: the object publishes it to the search results (`qt_support::marks`) and sends the command to the core.
//! The core changes the play queue and the library cache, and it puts the earlier value back when the server refuses the call. The
//! object then shows the reason in `errorMessage`, with the name of the item.
//!
//! The item of a call is a Song, an Album, or an Artist value. The shim `src/ui/shim/annotations.h` reads the value (the gadgets are C++
//! values). The rules are in `flutterplay_desktop_logic::annotations`.
//!
//! NAMES. The C++ class `Annotations` is still in the program until the cutover ends, so this class is in the namespace `Flutterplay::Rust`.

use std::collections::HashMap;
use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QVariant};
use flutterplay_core::{Command, MarkChange, MarkFailure, Update, now_iso_utc};
use flutterplay_desktop_logic::annotations::{MarkApplied, bounded_rating, reverted};
use flutterplay_desktop_logic::backend::message_of;
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_types::ItemKind;

use ffi::{
    mark_id_of, mark_item_valid, mark_kind_of, mark_name_of, rating_failed_text, star_failed_text,
};

use crate::backend::translate;
use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::marks::publish;
use crate::runtime;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/core/qlist/qlist_QVariant.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
    }

    // The item values of a QVariant (src/ui/shim/annotations.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/annotations.h");
        #[rust_name = "mark_kind_of"]
        fn markKindOf(item: &QVariant) -> i32;
        #[rust_name = "mark_id_of"]
        fn markIdOf(item: &QVariant) -> QString;
        #[rust_name = "mark_name_of"]
        fn markNameOf(item: &QVariant) -> QString;
        #[rust_name = "mark_item_valid"]
        fn markItemValid(item: &QVariant) -> bool;
        #[rust_name = "star_failed_text"]
        fn starFailedText(starred: bool, name: &QString, reason: &QString) -> QString;
        #[rust_name = "rating_failed_text"]
        fn ratingFailedText(name: &QString, reason: &QString) -> QString;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(QString, error_message, READ, NOTIFY = error_changed)]
        type Annotations = super::AnnotationsRust;

        #[qsignal]
        fn error_changed(self: Pin<&mut Annotations>);

        /// Star an item or take its star away. The item can be a Song, an Album, or an Artist.
        #[qinvokable]
        fn set_starred(self: Pin<&mut Annotations>, item: &QVariant, starred: bool);
        /// Star or unstar multiple items at once.
        #[qinvokable]
        fn set_starred_many(self: Pin<&mut Annotations>, items: &QList_QVariant, starred: bool);
        /// Set the rating of a song from 1 to 5. A rating of 0 takes the rating away.
        #[qinvokable]
        fn set_rating(self: Pin<&mut Annotations>, song: &QVariant, rating: i32);
        #[qinvokable]
        fn dismiss_error(self: Pin<&mut Annotations>);
    }

    impl cxx_qt::Threading for Annotations {}
    impl cxx_qt::Initialize for Annotations {}
}

pub use ffi::Annotations;

/// The state of the object: the reason of the last refused mark, and the names of the items that have a mark in the calls.
#[derive(Default)]
pub struct AnnotationsRust {
    error_message: QString,
    /// The name of each item that the object marked. The core does not send the name in a refused mark.
    names: HashMap<(i32, String), String>,
    registration: Option<Registration>,
}

/// The refused marks that the core sends to the object.
struct RefusedMarks(Vec<MarkFailure>);

impl Delta for RefusedMarks {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

impl cxx_qt::Initialize for Annotations {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::MarkFailed(failure) => Some(RefusedMarks(vec![failure.clone()])),
                _ => None,
            },
            Self::apply_refused,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

/// The number of a kind, as the shim gives it (0 for a song, 1 for an album, 2 for an artist).
fn kind_code(kind: ItemKind) -> i32 {
    match kind {
        ItemKind::Song => 0,
        ItemKind::Album => 1,
        ItemKind::Artist => 2,
    }
}

fn kind_of(code: i32) -> ItemKind {
    match code {
        1 => ItemKind::Album,
        2 => ItemKind::Artist,
        _ => ItemKind::Song,
    }
}

impl Annotations {
    fn apply_refused(mut self: Pin<&mut Self>, refused: RefusedMarks) {
        for failure in refused.0 {
            self.as_mut().refuse(failure);
        }
    }

    /// The core put the earlier value back. The object puts it in its results, and it shows the reason.
    fn refuse(self: Pin<&mut Self>, failure: MarkFailure) {
        let key = (kind_code(failure.kind), failure.item_id.clone());
        let name = self.rust().names.get(&key).cloned().unwrap_or_default();
        let message = message_of(&failure.error);
        let reason = translate(message.text, &message.detail, message.number);
        let name = QString::from(name.as_str());
        let text = match failure.change {
            MarkChange::Star => star_failed_text(true, &name, &reason),
            MarkChange::Unstar => star_failed_text(false, &name, &reason),
            MarkChange::Rating => rating_failed_text(&name, &reason),
        };
        publish(&reverted(&failure));
        self.set_error(text);
    }

    fn set_error(mut self: Pin<&mut Self>, text: QString) {
        if self.rust().error_message == text {
            return;
        }
        self.as_mut().rust_mut().get_mut().error_message = text;
        self.as_mut().error_changed();
    }

    /// The marks of one call: the name, the error text is cleared, the copies change, and the command goes to the core.
    fn mark(mut self: Pin<&mut Self>, kind: ItemKind, id: &str, name: String) {
        crate::qt_support::marks::remember_name(kind, id, &name);
        self.as_mut()
            .rust_mut()
            .get_mut()
            .names
            .insert((kind_code(kind), id.to_owned()), name);
        self.set_error(QString::default());
    }

    fn set_starred(mut self: Pin<&mut Self>, item: &QVariant, starred: bool) {
        if !mark_item_valid(item) {
            return;
        }
        let kind = kind_of(mark_kind_of(item));
        let id = mark_id_of(item).to_string();
        let name = mark_name_of(item).to_string();
        self.as_mut().mark(kind, &id, name);
        // The text is a time stamp like the one of the server. The copies need it to be not empty.
        let starred_at = if starred {
            now_iso_utc()
        } else {
            String::new()
        };
        publish(&MarkApplied::Starred {
            kind,
            id: id.clone(),
            starred_at,
        });
        let command = if starred {
            Command::Star { kind, id }
        } else {
            Command::Unstar { kind, id }
        };
        send(command);
    }

    fn set_starred_many(mut self: Pin<&mut Self>, items: &ffi::QList_QVariant, starred: bool) {
        for item in items.iter() {
            self.as_mut().set_starred(item, starred);
        }
    }

    fn set_rating(mut self: Pin<&mut Self>, song: &QVariant, rating: i32) {
        if !mark_item_valid(song) || mark_kind_of(song) != 0 {
            return;
        }
        let id = mark_id_of(song).to_string();
        let name = mark_name_of(song).to_string();
        let rating = bounded_rating(rating);
        self.as_mut().mark(ItemKind::Song, &id, name);
        publish(&MarkApplied::Rating {
            id: id.clone(),
            rating,
        });
        send(Command::SetRating {
            song_id: id,
            rating,
        });
    }

    fn dismiss_error(self: Pin<&mut Self>) {
        self.set_error(QString::default());
    }
}

/// Send a command to the core. Without a running core nothing happens.
fn send(command: Command) {
    if let Some(core) = runtime::core() {
        core.send(command);
    }
}
