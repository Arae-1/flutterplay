//! `LibraryModel`, the list of albums, artists, songs, genres, or playlists of a page. It is the Rust port of the C++ class `LibraryModel`
//! (`src/core/library/librarymodel.h`). The rules that need no Qt are in `flutterplay_desktop_logic::library_model`.
//!
//! The model reads the pages through the core (`Core::albums` and the others). A page gives the rows and the total count from one read
//! of the core, as the C++ `LibraryService::run` did. The model reloads when the core sends `Update::LibraryChanged`, and when the
//! number of the server changes (`SessionState::server_epoch`). An answer of an older query is dropped.

use std::pin::Pin;
use std::sync::{Arc, Mutex};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QModelIndex, QString, QVariant};
use flutterplay_core::{Core, PageRequest, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::library_model::{Entity, PAGE_SIZE, Record, can_update_in_place};
use flutterplay_store::LibraryQuery;

use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::variant::{
    album_map, artist_map, field_variant, genre_map, playlist_map, song_map,
};
use crate::runtime;
use crate::sort_spec::SortSpec;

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
        include!("cxx-qt-lib/core/qmap/qmap_QString_QVariant.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
    }

    // The value types and the library service of the C++ side. The service is the Rust object of the backend.
    unsafe extern "C++" {
        include!("flutterplay_desktop/src/backend.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type LibraryService;
    }

    // The value type of the C++ core, in the namespace Flutterplay (see src/ui/shim/sortspec.h).
    #[namespace = "Flutterplay"]
    unsafe extern "C++" {
        include!("ui/shim/sortspec.h");
        type SortSpec = super::SortSpec;
    }

    // The makers of the record gadgets (src/ui/shim/records.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/records.h");
        #[rust_name = "record_album"]
        fn recordAlbum(fields: &QMap_QString_QVariant) -> QVariant;
        #[rust_name = "record_artist"]
        fn recordArtist(fields: &QMap_QString_QVariant) -> QVariant;
        #[rust_name = "record_song"]
        fn recordSong(fields: &QMap_QString_QVariant) -> QVariant;
        #[rust_name = "record_genre"]
        fn recordGenre(fields: &QMap_QString_QVariant) -> QVariant;
        #[rust_name = "record_playlist"]
        fn recordPlaylist(fields: &QMap_QString_QVariant) -> QVariant;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(*mut LibraryService, library, READ, WRITE = set_library, NOTIFY = library_service_changed)]
        #[qproperty(QString, entity, READ = entity_name, WRITE = set_entity, NOTIFY = entity_changed)]
        #[qproperty(SortSpec, sort, READ, WRITE = set_sort, NOTIFY = sort_changed)]
        #[qproperty(QString, album_id, READ, WRITE = set_album_id, NOTIFY = album_id_changed)]
        #[qproperty(QString, artist_id, READ, WRITE = set_artist_id, NOTIFY = artist_id_changed)]
        #[qproperty(QString, genre, READ, WRITE = set_genre, NOTIFY = genre_changed)]
        #[qproperty(QString, playlist_id, READ, WRITE = set_playlist_id, NOTIFY = playlist_id_changed)]
        #[qproperty(QString, playlist_owner, READ, WRITE = set_playlist_owner, NOTIFY = filter_changed)]
        #[qproperty(bool, shared_playlists_only, READ, WRITE = set_shared_playlists_only, NOTIFY = filter_changed)]
        #[qproperty(bool, starred_only, READ, WRITE = set_starred_only, NOTIFY = starred_only_changed)]
        #[qproperty(bool, playable_only, READ, WRITE = set_playable_only, NOTIFY = playable_only_changed)]
        #[qproperty(i32, total_count, READ, NOTIFY = total_count_changed)]
        #[qproperty(bool, loading, READ, NOTIFY = loading_changed)]
        type LibraryModel = super::LibraryModelRust;

        /// The name of the entity, as the page uses it. "album" for an unknown name.
        fn entity_name(self: &LibraryModel) -> QString;
        #[qsignal]
        fn library_service_changed(self: Pin<&mut LibraryModel>);
        #[qsignal]
        fn entity_changed(self: Pin<&mut LibraryModel>);
        #[qsignal]
        fn sort_changed(self: Pin<&mut LibraryModel>);
        #[qsignal]
        fn album_id_changed(self: Pin<&mut LibraryModel>);
        #[qsignal]
        fn artist_id_changed(self: Pin<&mut LibraryModel>);
        #[qsignal]
        fn genre_changed(self: Pin<&mut LibraryModel>);
        #[qsignal]
        fn playlist_id_changed(self: Pin<&mut LibraryModel>);
        #[qsignal]
        fn playlist_owner_changed(self: Pin<&mut LibraryModel>);
        #[qsignal]
        fn shared_playlists_only_changed(self: Pin<&mut LibraryModel>);
        #[qsignal]
        fn starred_only_changed(self: Pin<&mut LibraryModel>);
        #[qsignal]
        fn playable_only_changed(self: Pin<&mut LibraryModel>);
        #[qsignal]
        fn filter_changed(self: Pin<&mut LibraryModel>);
        #[qsignal]
        fn total_count_changed(self: Pin<&mut LibraryModel>);
        #[qsignal]
        fn loading_changed(self: Pin<&mut LibraryModel>);

        /// Set the library to read. A null library reads nothing.
        unsafe fn set_library(self: Pin<&mut LibraryModel>, library: *mut LibraryService);
        fn set_entity(self: Pin<&mut LibraryModel>, name: &QString);
        fn set_sort(self: Pin<&mut LibraryModel>, sort: &SortSpec);
        fn set_album_id(self: Pin<&mut LibraryModel>, value: &QString);
        fn set_artist_id(self: Pin<&mut LibraryModel>, value: &QString);
        fn set_genre(self: Pin<&mut LibraryModel>, value: &QString);
        fn set_playlist_id(self: Pin<&mut LibraryModel>, value: &QString);
        fn set_playlist_owner(self: Pin<&mut LibraryModel>, value: &QString);
        fn set_shared_playlists_only(self: Pin<&mut LibraryModel>, value: bool);
        fn set_starred_only(self: Pin<&mut LibraryModel>, value: bool);
        fn set_playable_only(self: Pin<&mut LibraryModel>, value: bool);

        /// The item in a row as a record gadget (Album, Song, and so on). Invalid for a wrong row.
        #[qinvokable]
        fn item(self: &LibraryModel, row: i32) -> QVariant;
        #[qinvokable]
        fn load_all(self: Pin<&mut LibraryModel>);

        #[cxx_override]
        fn data(self: &LibraryModel, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        fn row_count(self: &LibraryModel, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn role_names(self: &LibraryModel) -> QHash_i32_QByteArray;
        #[cxx_override]
        fn can_fetch_more(self: &LibraryModel, parent: &QModelIndex) -> bool;
        #[cxx_override]
        fn fetch_more(self: Pin<&mut LibraryModel>, parent: &QModelIndex);
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        fn begin_reset_model(self: Pin<&mut LibraryModel>);
        #[inherit]
        fn end_reset_model(self: Pin<&mut LibraryModel>);
        #[inherit]
        unsafe fn begin_insert_rows(
            self: Pin<&mut LibraryModel>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_insert_rows(self: Pin<&mut LibraryModel>);
        #[inherit]
        fn index(self: &LibraryModel, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;
        #[inherit]
        #[qsignal]
        fn data_changed(
            self: Pin<&mut LibraryModel>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );
    }

    impl cxx_qt::Threading for LibraryModel {}
}

pub use ffi::LibraryModel;

/// The change that the model reloads for: the library changed, or the server changed. The model reads the rows again.
struct Reload;

impl Delta for Reload {
    fn merge(&mut self, _newer: Self) {}
}

/// The state of the model.
pub struct LibraryModelRust {
    library: *mut ffi::LibraryService,
    entity: QString,
    sort: SortSpec,
    album_id: QString,
    artist_id: QString,
    genre: QString,
    playlist_id: QString,
    playlist_owner: QString,
    shared_playlists_only: bool,
    starred_only: bool,
    playable_only: bool,
    total_count: i32,
    loading: bool,
    kind: Entity,
    rows: Vec<Record>,
    /// Changes with every reset and reload. The model drops an answer of an older generation.
    generation: u64,
    /// The subscription to the core. It exists once a library is set.
    registration: Option<Registration>,
    /// The server number that the model read last. A new number reloads.
    epoch: Arc<Mutex<Option<u64>>>,
}

impl Default for LibraryModelRust {
    fn default() -> Self {
        Self {
            library: std::ptr::null_mut(),
            entity: QString::from("album"),
            sort: SortSpec::default(),
            album_id: QString::default(),
            artist_id: QString::default(),
            genre: QString::default(),
            playlist_id: QString::default(),
            playlist_owner: QString::default(),
            shared_playlists_only: false,
            starred_only: false,
            playable_only: false,
            total_count: -1,
            loading: false,
            kind: Entity::Album,
            rows: Vec::new(),
            generation: 0,
            registration: None,
            epoch: Arc::new(Mutex::new(None)),
        }
    }
}

/// The query of the rows, from the state of the model.
fn query_of(model: &LibraryModelRust) -> LibraryQuery {
    LibraryQuery {
        entity: model.kind.store(),
        sort: model.sort.to_store(),
        album_id: model.album_id.to_string(),
        artist_id: model.artist_id.to_string(),
        genre: model.genre.to_string(),
        playlist_id: model.playlist_id.to_string(),
        playlist_owner: model.playlist_owner.to_string(),
        shared_playlists_only: model.shared_playlists_only,
        starred_only: model.starred_only,
        playable_only: model.playable_only,
        text: String::new(),
    }
}

/// Read one page on the core runtime. The core gives the rows and the total count of one read.
async fn read_page(
    core: Core,
    kind: Entity,
    query: LibraryQuery,
    offset: i32,
    limit: i32,
) -> Result<(Vec<Record>, i32), String> {
    let request = PageRequest { offset, limit };
    let page = match kind {
        Entity::Album => core.albums(query, request).await.map(|page| {
            (
                page.items.into_iter().map(Record::Album).collect(),
                page.total_count,
            )
        }),
        Entity::Artist => core.artists(query, request).await.map(|page| {
            (
                page.items.into_iter().map(Record::Artist).collect(),
                page.total_count,
            )
        }),
        Entity::Song => core.songs(query, request).await.map(|page| {
            (
                page.items.into_iter().map(Record::Song).collect(),
                page.total_count,
            )
        }),
        Entity::Genre => core.genres(query, request).await.map(|page| {
            (
                page.items.into_iter().map(Record::Genre).collect(),
                page.total_count,
            )
        }),
        Entity::Playlist => core.playlists(query, request).await.map(|page| {
            (
                page.items.into_iter().map(Record::Playlist).collect(),
                page.total_count,
            )
        }),
    };
    page.map_err(|error| error.to_string())
}

/// An album as an Album gadget in a QVariant. The Home page lists use it too. The bridge of this module declares the maker once.
/// The Playlist gadget of a playlist of the server (the fields of the record, as the list models make them).
pub(crate) fn playlist_gadget(playlist: &flutterplay_types::Playlist) -> QVariant {
    ffi::record_playlist(&playlist_map(playlist))
}

pub(crate) fn album_gadget(album: &flutterplay_types::Album) -> QVariant {
    ffi::record_album(&album_map(album))
}

/// A song as a Song gadget in a QVariant. The play queue and the search results use it too.
pub(crate) fn song_gadget(song: &flutterplay_types::Song) -> QVariant {
    ffi::record_song(&song_map(song))
}

/// An artist as an Artist gadget in a QVariant. The artist page uses it too.
pub(crate) fn artist_gadget(artist: &flutterplay_types::Artist) -> QVariant {
    ffi::record_artist(&artist_map(artist))
}

/// The record of a row as a gadget in a QVariant.
fn record_variant(record: &Record) -> QVariant {
    match record {
        Record::Album(album) => ffi::record_album(&album_map(album)),
        Record::Artist(artist) => ffi::record_artist(&artist_map(artist)),
        Record::Song(song) => ffi::record_song(&song_map(song)),
        Record::Genre(genre) => ffi::record_genre(&genre_map(genre)),
        Record::Playlist(playlist) => ffi::record_playlist(&playlist_map(playlist)),
    }
}

impl LibraryModel {
    fn entity_name(&self) -> QString {
        QString::from(self.rust().kind.name())
    }

    /// Set the library to read. A null library reads nothing. The model reloads when the core changes the library or the server.
    unsafe fn set_library(mut self: Pin<&mut Self>, library: *mut ffi::LibraryService) {
        if self.rust().library == library {
            return;
        }
        self.as_mut().rust_mut().get_mut().library = library;
        if !library.is_null() && self.rust().registration.is_none() {
            self.as_mut().subscribe_to_core();
        }
        self.as_mut().reset();
        self.as_mut().library_service_changed();
    }

    /// Reload when the library changes (`Update::LibraryChanged`) or the server changes (a new `server_epoch`).
    fn subscribe_to_core(mut self: Pin<&mut Self>) {
        let epoch = Arc::clone(&self.rust().epoch);
        let registration = subscribe(
            self.qt_thread(),
            move |update| match update {
                Update::LibraryChanged { .. } => Some(Reload),
                Update::Session(state) => {
                    let mut last = epoch
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    // The first number that the model sees is not a change: the model reads at its first request.
                    let previous = last.replace(state.server_epoch);
                    previous
                        .filter(|number| *number != state.server_epoch)
                        .map(|_| Reload)
                }
                _ => None,
            },
            Self::apply_reload,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }

    fn apply_reload(self: Pin<&mut Self>, _reload: Reload) {
        self.refresh();
    }

    /// Start again with an empty list. The view then asks for the first page.
    fn reset(mut self: Pin<&mut Self>) {
        self.as_mut().begin_reset_model();
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.rows.clear();
            state.generation += 1;
        }
        self.as_mut().set_pending(false);
        self.as_mut().end_reset_model();
        self.as_mut().set_total(-1);
    }

    fn set_pending(mut self: Pin<&mut Self>, pending: bool) {
        if self.rust().loading != pending {
            self.as_mut().rust_mut().get_mut().loading = pending;
            self.as_mut().loading_changed();
        }
    }

    fn set_total(mut self: Pin<&mut Self>, total: i32) {
        if self.rust().total_count != total {
            self.as_mut().rust_mut().get_mut().total_count = total;
            self.as_mut().total_count_changed();
        }
    }

    fn set_entity(mut self: Pin<&mut Self>, name: &QString) {
        let kind = Entity::from_name(&name.to_string());
        if kind == self.rust().kind {
            return;
        }
        self.as_mut().begin_reset_model();
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.kind = kind;
            state.entity = QString::from(kind.name());
            state.rows.clear();
            state.generation += 1;
        }
        self.as_mut().set_pending(false);
        self.as_mut().end_reset_model();
        self.as_mut().entity_changed();
        self.as_mut().set_total(-1);
    }

    /// Change one value of the query. The model starts again when the value is new. `changed` sends the signal of the value.
    fn change_query(mut self: Pin<&mut Self>, changed: impl FnOnce(Pin<&mut Self>)) {
        self.as_mut().reset();
        changed(self.as_mut());
    }

    fn set_sort(mut self: Pin<&mut Self>, sort: &SortSpec) {
        if self.rust().sort.to_store() == sort.to_store() {
            return;
        }
        self.as_mut().rust_mut().get_mut().sort = SortSpec {
            field: sort.field.clone(),
            descending: sort.descending,
        };
        self.change_query(|model| model.sort_changed());
    }

    fn set_album_id(mut self: Pin<&mut Self>, value: &QString) {
        if self.rust().album_id == *value {
            return;
        }
        self.as_mut().rust_mut().get_mut().album_id = value.clone();
        self.change_query(|model| model.album_id_changed());
    }

    fn set_artist_id(mut self: Pin<&mut Self>, value: &QString) {
        if self.rust().artist_id == *value {
            return;
        }
        self.as_mut().rust_mut().get_mut().artist_id = value.clone();
        self.change_query(|model| model.artist_id_changed());
    }

    fn set_genre(mut self: Pin<&mut Self>, value: &QString) {
        if self.rust().genre == *value {
            return;
        }
        self.as_mut().rust_mut().get_mut().genre = value.clone();
        self.change_query(|model| model.genre_changed());
    }

    fn set_playlist_id(mut self: Pin<&mut Self>, value: &QString) {
        if self.rust().playlist_id == *value {
            return;
        }
        self.as_mut().rust_mut().get_mut().playlist_id = value.clone();
        self.change_query(|mut model| {
            model.as_mut().playlist_id_changed();
            model.filter_changed();
        });
    }

    fn set_playlist_owner(mut self: Pin<&mut Self>, value: &QString) {
        if self.rust().playlist_owner == *value {
            return;
        }
        self.as_mut().rust_mut().get_mut().playlist_owner = value.clone();
        self.change_query(|mut model| {
            model.as_mut().playlist_owner_changed();
            model.filter_changed();
        });
    }

    fn set_shared_playlists_only(mut self: Pin<&mut Self>, value: bool) {
        if self.rust().shared_playlists_only == value {
            return;
        }
        self.as_mut().rust_mut().get_mut().shared_playlists_only = value;
        self.change_query(|mut model| {
            model.as_mut().shared_playlists_only_changed();
            model.filter_changed();
        });
    }

    fn set_starred_only(mut self: Pin<&mut Self>, value: bool) {
        if self.rust().starred_only == value {
            return;
        }
        self.as_mut().rust_mut().get_mut().starred_only = value;
        self.change_query(|mut model| {
            model.as_mut().starred_only_changed();
            model.filter_changed();
        });
    }

    fn set_playable_only(mut self: Pin<&mut Self>, value: bool) {
        if self.rust().playable_only == value {
            return;
        }
        self.as_mut().rust_mut().get_mut().playable_only = value;
        self.change_query(|mut model| {
            model.as_mut().playable_only_changed();
            model.filter_changed();
        });
    }

    /// Read the rows of the first page again. The rows stay when the identities and total count are the same (only the data changed).
    fn refresh(mut self: Pin<&mut Self>) {
        if self.rust().library.is_null() {
            return;
        }
        let (generation, limit, query, kind) = {
            let state = self.as_mut().rust_mut().get_mut();
            state.generation += 1;
            let limit = (state.rows.len() as i32).max(PAGE_SIZE);
            (state.generation, limit, query_of(state), state.kind)
        };
        self.as_mut().set_pending(true);
        let thread = self.qt_thread();
        match runtime::core() {
            Some(core) => {
                let handle = core.runtime_handle().clone();
                handle.spawn(async move {
                    let result = read_page(core, kind, query, 0, limit).await;
                    let _ = thread.queue(move |model| model.finish_refresh(generation, result));
                });
            }
            None => {
                let _ = thread.queue(move |model| {
                    model.finish_refresh(generation, Err("no core is running".to_string()))
                });
            }
        }
    }

    fn finish_refresh(
        mut self: Pin<&mut Self>,
        generation: u64,
        result: Result<(Vec<Record>, i32), String>,
    ) {
        if generation != self.rust().generation {
            return;
        }
        let (rows, total) = match result {
            Ok(page) => page,
            Err(error) => {
                self.as_mut().set_pending(false);
                eprintln!("flutterplay_desktop: the library list cannot be read: {error}");
                return;
            }
        };
        let old_total = self.rust().total_count;
        if can_update_in_place(&self.rust().rows, old_total, &rows, total) {
            self.as_mut().set_pending(false);
            let count = rows.len();
            self.as_mut().rust_mut().get_mut().rows = rows;
            if count > 0 {
                let last = self
                    .as_ref()
                    .index(count as i32 - 1, 0, &QModelIndex::default());
                let first = self.as_ref().index(0, 0, &QModelIndex::default());
                self.as_mut()
                    .data_changed(&first, &last, &cxx_qt_lib::QList::<i32>::default());
            }
        } else {
            self.as_mut().begin_reset_model();
            let was_loading = {
                let state = self.as_mut().rust_mut().get_mut();
                state.rows = rows;
                state.total_count = total;
                std::mem::replace(&mut state.loading, false)
            };
            self.as_mut().end_reset_model();
            if was_loading && !self.rust().loading {
                self.as_mut().loading_changed();
            }
            if old_total != total {
                self.as_mut().total_count_changed();
            }
        }
    }

    fn can_fetch_more(&self, parent: &QModelIndex) -> bool {
        !parent.is_valid()
            && !self.rust().library.is_null()
            && !self.rust().loading
            && (self.rust().total_count < 0
                || (self.rust().rows.len() as i64) < i64::from(self.rust().total_count))
    }

    /// Read the next page. The model stays loading until the rows are in, so a second request for the same rows does not start.
    fn fetch_more(mut self: Pin<&mut Self>, parent: &QModelIndex) {
        if !self.can_fetch_more(parent) {
            return;
        }
        let (generation, offset, query, kind) = {
            let state = self.as_mut().rust_mut().get_mut();
            (
                state.generation,
                state.rows.len() as i32,
                query_of(state),
                state.kind,
            )
        };
        self.as_mut().set_pending(true);
        let thread = self.qt_thread();
        match runtime::core() {
            Some(core) => {
                let handle = core.runtime_handle().clone();
                handle.spawn(async move {
                    let result = read_page(core, kind, query, offset, PAGE_SIZE).await;
                    let _ = thread.queue(move |model| model.finish_fetch(generation, result));
                });
            }
            None => {
                let _ = thread.queue(move |model| {
                    model.finish_fetch(generation, Err("no core is running".to_string()))
                });
            }
        }
    }

    fn finish_fetch(
        mut self: Pin<&mut Self>,
        generation: u64,
        result: Result<(Vec<Record>, i32), String>,
    ) {
        if generation != self.rust().generation {
            return;
        }
        let (rows, total) = match result {
            Ok(page) => page,
            Err(error) => {
                eprintln!("flutterplay_desktop: the library list cannot be read: {error}");
                self.as_mut().set_pending(false);
                return;
            }
        };
        // An empty page ends the list, also when the total says more: the cache changed meanwhile.
        let loaded = self.rust().rows.len() as i32;
        self.as_mut()
            .set_total(if rows.is_empty() { loaded } else { total });
        if !rows.is_empty() {
            let count = rows.len() as i32;
            // SAFETY: the rows are inserted after the last row, and the parent is the invalid index of the list.
            unsafe {
                self.as_mut()
                    .begin_insert_rows(&QModelIndex::default(), loaded, loaded + count - 1)
            };
            self.as_mut().rust_mut().get_mut().rows.extend(rows);
            // SAFETY: the matching call of begin_insert_rows.
            unsafe { self.as_mut().end_insert_rows() };
        }
        self.as_mut().set_pending(false);
    }

    fn load_all(mut self: Pin<&mut Self>) {
        const BATCH_LIMIT: i32 = 1000;
        let Some(core) = runtime::core() else {
            return;
        };
        let (mut offset, total_count, query, kind) = {
            let state = self.rust();
            (
                state.rows.len() as i32,
                state.total_count,
                query_of(state),
                state.kind,
            )
        };
        if offset >= total_count {
            return;
        }
        let mut extra = Vec::new();
        let mut latest_total = total_count;
        while offset < latest_total {
            match core.runtime_handle().block_on(read_page(
                core.clone(),
                kind,
                query.clone(),
                offset,
                BATCH_LIMIT,
            )) {
                Ok((rows, total)) => {
                    latest_total = total;
                    if rows.is_empty() {
                        latest_total = offset;
                        break;
                    }
                    offset += rows.len() as i32;
                    extra.extend(rows);
                }
                Err(error) => {
                    eprintln!("flutterplay_desktop: the library list cannot be read: {error}");
                    break;
                }
            }
        }
        self.as_mut().set_total(latest_total);
        if !extra.is_empty() {
            let loaded = self.rust().rows.len() as i32;
            let count = extra.len() as i32;
            // SAFETY: the rows are inserted after the last row, and the parent is the invalid index of the list.
            unsafe {
                self.as_mut()
                    .begin_insert_rows(&QModelIndex::default(), loaded, loaded + count - 1);
            }
            self.as_mut().rust_mut().get_mut().rows.extend(extra);
            // SAFETY: the matching call of begin_insert_rows.
            unsafe { self.as_mut().end_insert_rows() };
        }
    }

    fn item(&self, row: i32) -> QVariant {
        match usize::try_from(row)
            .ok()
            .and_then(|index| self.rust().rows.get(index))
        {
            Some(record) => record_variant(record),
            None => QVariant::default(),
        }
    }

    fn total_rows(&self) -> i32 {
        self.rust().rows.len() as i32
    }

    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            self.total_rows()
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
            state.kind.role_name(role),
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
        for (index, name) in self.rust().kind.roles().iter().enumerate() {
            names.insert(
                flutterplay_desktop_logic::fields::FIRST_ROLE + index as i32,
                QByteArray::from(*name),
            );
        }
        names
    }
}
