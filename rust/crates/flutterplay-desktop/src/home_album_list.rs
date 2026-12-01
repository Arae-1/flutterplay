//! `HomeAlbumList`, the list of albums of one kind on the Home page. It is the Rust port of the C++ class `HomeAlbumList`
//! (`src/ui/glue/homealbumlist.h`). The rules that need no Qt are in `flutterplay_desktop_logic::home_album_list`.
//!
//! The model shows the list that the core holds, then asks the server when the list is old, or when `refresh` runs. The core reads the
//! lists and sends the requests; the model only decides when to ask. The model reads again when the server changes (a new
//! `server_epoch`), when the library becomes ready, and when the offline mode changes. An answer of an older read is dropped.
//!
//! NAMES. The C++ class `HomeAlbumList` is still in the program until the cutover ends, so this class is in the namespace `Flutterplay::Rust`.
//! The `session` property names the Rust `Backend`, which takes the place of the C++ `Session` in the contract (`Session.json`).

use std::pin::Pin;
use std::time::{SystemTime, UNIX_EPOCH};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QModelIndex, QString, QVariant};
use flutterplay_core::{HomeAlbums, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::home_album_list::{is_current, should_reload_after_skipped_fetch};
use flutterplay_desktop_logic::library_model::{Entity, Record};
use flutterplay_types::Album;

use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::session_watch::{Observed, SessionWatch, observe, seed_from_backend};
use crate::qt_support::variant::field_variant;
use crate::runtime;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qbytearray.h");
        type QByteArray = cxx_qt_lib::QByteArray;
        include!("cxx-qt-lib/qhash_i32_QByteArray.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/core/qlist/qlist_i32.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
    }

    // The session of the QML pages. It is the Rust object of the backend (its C++ name is Flutterplay::Backend).
    unsafe extern "C++" {
        include!("flutterplay_desktop/src/backend.cxxqt.h");
        #[namespace = "Flutterplay"]
        type Backend;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(*mut Backend, session, READ, WRITE = set_session, NOTIFY = session_changed)]
        #[qproperty(QString, kind, READ, WRITE = set_kind, NOTIFY = kind_changed)]
        #[qproperty(bool, loading, READ, NOTIFY = loading_changed)]
        #[qproperty(i32, count, READ, NOTIFY = count_changed)]
        #[qproperty(bool, loaded, READ, NOTIFY = loaded_changed)]
        type HomeAlbumList = super::HomeAlbumListRust;

        #[qsignal]
        fn session_changed(self: Pin<&mut HomeAlbumList>);
        #[qsignal]
        fn kind_changed(self: Pin<&mut HomeAlbumList>);
        #[qsignal]
        fn loading_changed(self: Pin<&mut HomeAlbumList>);
        #[qsignal]
        fn count_changed(self: Pin<&mut HomeAlbumList>);
        #[qsignal]
        fn loaded_changed(self: Pin<&mut HomeAlbumList>);

        /// Set the session of the page. A null session shows nothing.
        unsafe fn set_session(self: Pin<&mut HomeAlbumList>, session: *mut Backend);
        /// Set the kind ("recent", "frequent", "newest", or "random") and show its list.
        fn set_kind(self: Pin<&mut HomeAlbumList>, kind: &QString);
        /// Ask the server for the list now, also when the cached list is current. Nothing happens in offline mode.
        #[qinvokable]
        fn refresh(self: Pin<&mut HomeAlbumList>);
        /// The album in a row as an Album value. Invalid for a wrong row.
        #[qinvokable]
        fn item(self: &HomeAlbumList, row: i32) -> QVariant;

        #[cxx_override]
        fn data(self: &HomeAlbumList, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        fn row_count(self: &HomeAlbumList, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn role_names(self: &HomeAlbumList) -> QHash_i32_QByteArray;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        fn begin_reset_model(self: Pin<&mut HomeAlbumList>);
        #[inherit]
        fn end_reset_model(self: Pin<&mut HomeAlbumList>);
        #[inherit]
        fn index(self: &HomeAlbumList, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;
        #[inherit]
        #[qsignal]
        fn data_changed(
            self: Pin<&mut HomeAlbumList>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );
    }

    impl cxx_qt::Threading for HomeAlbumList {}
}

pub use ffi::HomeAlbumList;

/// The state of the model.
pub struct HomeAlbumListRust {
    session: *mut ffi::Backend,
    kind: QString,
    loading: bool,
    loaded: bool,
    count: i32,
    /// The time of the list that the cache holds, in milliseconds since 1 January 1970. 0 when it holds none.
    fetched_at_ms: i64,
    rows: Vec<Record>,
    /// Changes with each read and each request. The object drops the answer of an older one.
    generation: u64,
    /// The server number, the library state, and the offline mode that the model saw last.
    watch: SessionWatch,
    /// The subscription to the core. It exists once a session is set.
    registration: Option<Registration>,
}

impl Default for HomeAlbumListRust {
    fn default() -> Self {
        Self {
            session: std::ptr::null_mut(),
            kind: QString::default(),
            loading: false,
            loaded: false,
            count: 0,
            fetched_at_ms: 0,
            rows: Vec::new(),
            generation: 0,
            watch: SessionWatch::default(),
            registration: None,
        }
    }
}

/// The time now in milliseconds since 1 January 1970.
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

/// Core updates that can require `HomeAlbumList` to re-read its list: session/offline changes or a library change.
#[derive(Default)]
struct HomeUpdate {
    observed: Option<Observed>,
    library_changed: bool,
}

impl Delta for HomeUpdate {
    fn merge(&mut self, newer: Self) {
        if let Some(newer_observed) = newer.observed {
            match &mut self.observed {
                Some(existing) => existing.merge(newer_observed),
                None => self.observed = Some(newer_observed),
            }
        }
        self.library_changed |= newer.library_changed;
    }
}

impl HomeAlbumList {
    unsafe fn set_session(mut self: Pin<&mut Self>, session: *mut ffi::Backend) {
        if self.rust().session == session {
            return;
        }
        self.as_mut().rust_mut().get_mut().session = session;
        if !session.is_null() {
            // SAFETY: `session` is a live `Flutterplay::Backend` on the Qt thread.
            unsafe {
                seed_from_backend(
                    &mut self.as_mut().rust_mut().get_mut().watch,
                    session.cast(),
                );
            }
            if self.rust().registration.is_none() {
                self.as_mut().subscribe_to_core();
            }
        }
        self.as_mut().session_changed();
        self.reload();
    }

    /// Reload when the server changes, when the library becomes ready, when the offline mode changes, or when the library changes.
    fn subscribe_to_core(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| {
                if matches!(update, Update::LibraryChanged { .. }) {
                    Some(HomeUpdate {
                        observed: None,
                        library_changed: true,
                    })
                } else {
                    observe(update).map(|observed| HomeUpdate {
                        observed: Some(observed),
                        library_changed: false,
                    })
                }
            },
            Self::apply_update,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }

    fn apply_update(mut self: Pin<&mut Self>, update: HomeUpdate) {
        let session_changed = update.observed.is_some_and(|observed| {
            self.as_mut()
                .rust_mut()
                .get_mut()
                .watch
                .changed_by(&observed)
        });
        if session_changed || (update.library_changed && !self.rust().loading) {
            self.reload();
        }
    }

    fn set_kind(mut self: Pin<&mut Self>, kind: &QString) {
        if self.rust().kind == *kind {
            return;
        }
        self.as_mut().rust_mut().get_mut().kind = kind.clone();
        self.as_mut().kind_changed();
        self.reload();
    }

    fn set_loading(mut self: Pin<&mut Self>, loading: bool) {
        if self.rust().loading != loading {
            self.as_mut().rust_mut().get_mut().loading = loading;
            self.as_mut().loading_changed();
        }
    }

    fn set_loaded(mut self: Pin<&mut Self>, loaded: bool) {
        if self.rust().loaded != loaded {
            self.as_mut().rust_mut().get_mut().loaded = loaded;
            self.as_mut().loaded_changed();
        }
    }

    /// Show the albums of a list. The object replaces the rows only when they actually changed,
    /// so reloading identical cached rows does not reset the QML view or re-request cover art.
    fn set_albums(mut self: Pin<&mut Self>, albums: Vec<Album>) {
        let next: Vec<Record> = albums.into_iter().map(Record::Album).collect();
        if self.rust().rows == next {
            return;
        }
        let before = self.rust().count;
        self.as_mut().begin_reset_model();
        self.as_mut().rust_mut().get_mut().rows = next;
        self.as_mut().end_reset_model();
        let after = self.rust().rows.len() as i32;
        if before != after {
            self.as_mut().rust_mut().get_mut().count = after;
            self.as_mut().count_changed();
        }
    }

    /// Show the cached list, then ask the server when the list is old. The page has no list without a session and a kind.
    fn reload(self: Pin<&mut Self>) {
        self.start_read(true);
    }

    /// Read the cached list from the core. When `allow_fetch` is true, an expired or missing list then asks the server.
    fn start_read(mut self: Pin<&mut Self>, allow_fetch: bool) {
        let (generation, kind) = {
            let state = self.as_mut().rust_mut().get_mut();
            state.generation += 1;
            (state.generation, state.kind.to_string())
        };
        self.as_mut().set_loading(false);
        if self.rust().session.is_null() || kind.is_empty() {
            self.as_mut().rust_mut().get_mut().fetched_at_ms = 0;
            self.as_mut().set_albums(Vec::new());
            self.as_mut().set_loaded(false);
            return;
        }
        let thread = self.qt_thread();
        match runtime::core() {
            Some(core) => {
                let handle = core.runtime_handle().clone();
                handle.spawn(async move {
                    let result = core
                        .home_albums(kind)
                        .await
                        .map_err(|error| error.to_string());
                    let _ =
                        thread.queue(move |list| list.finish_read(generation, result, allow_fetch));
                });
            }
            None => {
                let _ = thread.queue(move |list| {
                    list.finish_read(
                        generation,
                        Err("no core is running".to_string()),
                        allow_fetch,
                    )
                });
            }
        }
    }

    fn finish_read(
        mut self: Pin<&mut Self>,
        generation: u64,
        result: Result<HomeAlbums, String>,
        allow_fetch: bool,
    ) {
        if generation != self.rust().generation {
            return;
        }
        match result {
            Ok(list) => {
                self.as_mut().rust_mut().get_mut().fetched_at_ms = list.fetched_at_ms;
                self.as_mut().set_albums(list.albums);
                self.as_mut().set_loaded(true);
                if allow_fetch {
                    self.fetch(false);
                }
            }
            Err(error) => {
                // A page without a server has no list. The list stays empty and not loaded.
                eprintln!("flutterplay_desktop: the album list cannot be read: {error}");
                self.as_mut().rust_mut().get_mut().fetched_at_ms = 0;
                self.as_mut().set_albums(Vec::new());
                self.as_mut().set_loaded(false);
            }
        }
    }

    /// Ask the server for the list. Without `force` the request goes out only when the list is not current, and never in offline mode.
    /// A request that runs makes the model loading until its answer comes.
    fn fetch(mut self: Pin<&mut Self>, force: bool) {
        let kind = self.rust().kind.to_string();
        if self.rust().session.is_null()
            || kind.is_empty()
            || self.rust().loading
            || self.rust().watch.is_offline()
        {
            return;
        }
        if !force && is_current(self.rust().fetched_at_ms, now_ms(), &kind) {
            return;
        }
        let generation = {
            let state = self.as_mut().rust_mut().get_mut();
            state.generation += 1;
            state.generation
        };
        self.as_mut().set_loading(true);
        let thread = self.qt_thread();
        match runtime::core() {
            Some(core) => {
                let handle = core.runtime_handle().clone();
                handle.spawn(async move {
                    let result = core
                        .refresh_home_albums(kind, force)
                        .await
                        .map_err(|error| error.to_string());
                    let _ = thread.queue(move |list| list.finish_fetch(generation, result));
                });
            }
            None => {
                let _ = thread.queue(move |list| {
                    list.finish_fetch(generation, Err("no core is running".to_string()))
                });
            }
        }
    }

    fn finish_fetch(
        mut self: Pin<&mut Self>,
        generation: u64,
        result: Result<Option<HomeAlbums>, String>,
    ) {
        if generation != self.rust().generation {
            return;
        }
        self.as_mut().set_loading(false);
        match result {
            Ok(Some(list)) => {
                self.as_mut().rust_mut().get_mut().fetched_at_ms = list.fetched_at_ms;
                self.as_mut().set_albums(list.albums);
            }
            // The core skipped the request because the store already has a current list or the application is offline.
            // If this model still holds no current list online, read the store so a concurrent or earlier fetch is shown.
            Ok(None) => {
                let kind = self.rust().kind.to_string();
                if should_reload_after_skipped_fetch(
                    self.rust().watch.is_offline(),
                    self.rust().fetched_at_ms,
                    now_ms(),
                    &kind,
                ) {
                    self.start_read(false);
                }
            }
            Err(error) => eprintln!("flutterplay_desktop: the album list request failed: {error}"),
        }
    }

    fn refresh(self: Pin<&mut Self>) {
        self.fetch(true);
    }

    fn item(&self, row: i32) -> QVariant {
        match usize::try_from(row)
            .ok()
            .and_then(|index| self.rust().rows.get(index))
        {
            Some(Record::Album(album)) => crate::library_model::album_gadget(album),
            _ => QVariant::default(),
        }
    }

    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            self.rust().rows.len() as i32
        }
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        if !index.is_valid() || index.parent().is_valid() {
            return QVariant::default();
        }
        let state = self.rust();
        let (Some(record), Some(name)) = (
            usize::try_from(index.row())
                .ok()
                .and_then(|row| state.rows.get(row)),
            Entity::Album.role_name(role),
        ) else {
            return QVariant::default();
        };
        match record.value(name) {
            Some(value) => field_variant(value),
            None => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut names = QHash::<QHashPair_i32_QByteArray>::default();
        for (index, name) in Entity::Album.roles().iter().enumerate() {
            names.insert(
                flutterplay_desktop_logic::fields::FIRST_ROLE + index as i32,
                QByteArray::from(*name),
            );
        }
        names
    }
}
