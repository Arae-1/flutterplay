//! `Playlists`, the playlists of the server and the actions that change them. It is the Rust port of the C++ class `Playlists`
//! (`src/ui/glue/playlists.h`).
//!
//! The object keeps a snapshot of the playlists of the cache. It splits them into the playlists of the active user and the playlists
//! that other users share. A write goes to the core as a command. The core answers with `Update::PlaylistDone` or
//! `Update::PlaylistFailed`, and the object shows the text of the answer and emits its signal.
//!
//! The calls that take a list of songs read the songs of the list here (on a thread), and then send the ids to the core. The export
//! goes to the core too. The core writes the file, or it gives the code to the object for the clipboard.
//!
//! NAMES. The C++ class `Playlists` is still in the program until the cutover ends, so this class is in the namespace `Flutterplay::Rust`.
//! The C++ functions that take a default argument (for example `createPlaylist(QString)`) are not in this class: the QML calls take all
//! arguments of the overloads that are kept (see `Playlists.rust-omit.json`).

use std::collections::HashMap;
use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QMap, QMapPair_QString_QVariant, QString, QUrl, QVariant};
use flutterplay_core::{
    Command, CoreError, PageRequest, PlaylistEvent, PlaylistExport, PlaylistExportError, Update,
};
use flutterplay_desktop_logic::backend::message_of;
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::playlists::{
    name_or_fallback, queue_code_error_number, split_owned,
};
use flutterplay_desktop_logic::song_query::song_query_from_list;
use flutterplay_store::{LibraryEntity, LibraryQuery};
use flutterplay_types::Playlist;

use ffi::{
    copy_to_clipboard, file_cannot_be_written_text, playlist_code_copied_text,
    playlist_created_text, playlist_deleted_text, playlist_private_text, playlist_renamed_text,
    playlist_saved_text, playlist_shared_text, playlist_song_id, smart_playlist_updated_text,
    song_removed_text, songs_added_text,
};

// The texts of a queue code and the path of a file URL are shared with the object QueueSharing. The C++ function has one bridge.
pub(crate) use ffi::{local_path_of, queue_code_error_text};

use crate::backend::translate;
use crate::library_model::playlist_gadget;
use crate::qt_support::dispatcher::subscribe;
use crate::runtime;
use crate::search::block_on_core;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("cxx-qt-lib/core/qlist/qlist_i32.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        include!("cxx-qt-lib/core/qlist/qlist_QVariant.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
        include!("cxx-qt-lib/core/qlist/qlist_QString.h");
        type QList_QString = cxx_qt_lib::QList<cxx_qt_lib::QString>;
        include!("cxx-qt-lib/core/qmap/qmap_QString_QVariant.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
    }

    // The texts and the clipboard (src/ui/shim/playlists.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/playlists.h");
        #[rust_name = "playlist_song_id"]
        fn playlistSongId(value: &QVariant) -> QString;
        #[rust_name = "queue_code_error_text"]
        fn queueCodeErrorText(code: i32) -> QString;
        #[rust_name = "playlist_created_text"]
        fn playlistCreatedText(name: &QString) -> QString;
        #[rust_name = "playlist_renamed_text"]
        fn playlistRenamedText(name: &QString) -> QString;
        #[rust_name = "smart_playlist_updated_text"]
        fn smartPlaylistUpdatedText(name: &QString) -> QString;
        #[rust_name = "playlist_shared_text"]
        fn playlistSharedText() -> QString;
        #[rust_name = "playlist_private_text"]
        fn playlistPrivateText() -> QString;
        #[rust_name = "playlist_deleted_text"]
        fn playlistDeletedText(name: &QString) -> QString;
        #[rust_name = "songs_added_text"]
        fn songsAddedText(count: i32, name: &QString) -> QString;
        #[rust_name = "song_removed_text"]
        fn songRemovedText(name: &QString) -> QString;
        #[rust_name = "playlist_code_copied_text"]
        fn playlistCodeCopiedText() -> QString;
        #[rust_name = "playlist_saved_text"]
        fn playlistSavedText() -> QString;
        #[rust_name = "file_cannot_be_written_text"]
        fn fileCannotBeWrittenText() -> QString;
        #[rust_name = "copy_to_clipboard"]
        fn copyToClipboard(text: &QString);
        #[rust_name = "local_path_of"]
        fn localPathOf(url: &QUrl) -> QString;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(QList_QVariant, owned_playlists, READ = owned_playlists_list, NOTIFY = playlists_changed)]
        #[qproperty(i32, owned_count, READ = owned_count_value, NOTIFY = playlists_changed)]
        #[qproperty(i32, shared_count, READ = shared_count_value, NOTIFY = playlists_changed)]
        #[qproperty(i32, revision, READ = revision_value, NOTIFY = playlists_changed)]
        type Playlists = super::PlaylistsRust;

        #[qsignal]
        fn playlists_changed(self: Pin<&mut Playlists>);
        #[qsignal]
        fn playlist_created(self: Pin<&mut Playlists>, id: &QString, name: &QString);
        #[qsignal]
        fn playlist_renamed(self: Pin<&mut Playlists>, id: &QString, name: &QString);
        #[qsignal]
        fn smart_playlist_updated(self: Pin<&mut Playlists>, id: &QString, name: &QString);
        #[qsignal]
        fn playlist_deleted(self: Pin<&mut Playlists>, id: &QString);
        #[qsignal]
        fn message(self: Pin<&mut Playlists>, text: &QString);
        #[qsignal]
        fn error_occurred(self: Pin<&mut Playlists>, text: &QString);

        fn owned_playlists_list(self: &Playlists) -> QList_QVariant;
        fn owned_count_value(self: &Playlists) -> i32;
        fn shared_count_value(self: &Playlists) -> i32;
        fn revision_value(self: &Playlists) -> i32;

        /// The playlist with the id, or an invalid value when the cache does not hold it.
        #[qinvokable]
        fn playlist(self: &Playlists, playlist_id: &QString) -> QVariant;
        /// True when the active user owns the playlist with the id.
        #[qinvokable]
        fn is_owned(self: &Playlists, playlist_id: &QString) -> bool;
        /// True when the tracks of the playlist with the id can be edited directly.
        #[qinvokable]
        fn is_tracks_editable(self: &Playlists, playlist_id: &QString) -> bool;

        /// Create a playlist that is private and empty (C++ `createPlaylist(QString)`).
        #[qinvokable]
        #[cxx_name = "createPlaylist"]
        fn create_playlist_name(self: Pin<&mut Playlists>, name: &QString);
        /// Create a playlist without songs (C++ `createPlaylist(QString,bool)`).
        #[qinvokable]
        #[cxx_name = "createPlaylist"]
        fn create_playlist_flag(self: Pin<&mut Playlists>, name: &QString, is_public: bool);
        /// Create a playlist with the songs of a list of ids (C++ `createPlaylist(QString,bool,QStringList)`).
        #[qinvokable]
        #[cxx_name = "createPlaylist"]
        fn create_playlist(
            self: Pin<&mut Playlists>,
            name: &QString,
            is_public: bool,
            song_ids: &QList_QString,
        );
        #[qinvokable]
        fn create_playlist_with_song(
            self: Pin<&mut Playlists>,
            name: &QString,
            is_public: bool,
            song: &QVariant,
        );
        #[qinvokable]
        fn create_playlist_from_list(
            self: Pin<&mut Playlists>,
            name: &QString,
            is_public: bool,
            list: &QMap_QString_QVariant,
        );
        /// Create a private playlist with the songs of the queue (C++ `createPlaylistFromQueue(QString)`).
        #[qinvokable]
        #[cxx_name = "createPlaylistFromQueue"]
        fn create_playlist_from_queue_name(self: Pin<&mut Playlists>, name: &QString);
        #[qinvokable]
        fn create_playlist_from_queue(self: Pin<&mut Playlists>, name: &QString, is_public: bool);
        #[qinvokable]
        fn create_smart_playlist(
            self: Pin<&mut Playlists>,
            name: &QString,
            comment: &QString,
            is_public: bool,
            rules_json: &QString,
        );
        #[qinvokable]
        fn update_smart_playlist(
            self: Pin<&mut Playlists>,
            playlist_id: &QString,
            name: &QString,
            comment: &QString,
            is_public: bool,
            rules_json: &QString,
        );

        #[qinvokable]
        fn add_song(self: Pin<&mut Playlists>, playlist_id: &QString, song: &QVariant);
        #[qinvokable]
        fn add_songs(self: Pin<&mut Playlists>, playlist_id: &QString, song_ids: &QList_QString);
        #[qinvokable]
        fn add_list(self: Pin<&mut Playlists>, playlist_id: &QString, list: &QMap_QString_QVariant);
        #[qinvokable]
        fn add_lists(
            self: Pin<&mut Playlists>,
            playlist_id: &QString,
            kind: &QString,
            ids: &QList_QString,
        );

        #[qinvokable]
        fn remove_song_at(self: Pin<&mut Playlists>, playlist_id: &QString, row: i32);
        #[qinvokable]
        fn remove_songs_at(self: Pin<&mut Playlists>, playlist_id: &QString, rows: &QList_i32);
        #[qinvokable]
        fn move_song(self: Pin<&mut Playlists>, playlist_id: &QString, from_row: i32, to_row: i32);
        #[qinvokable]
        fn rename(self: Pin<&mut Playlists>, playlist_id: &QString, name: &QString);
        #[qinvokable]
        fn set_public(self: Pin<&mut Playlists>, playlist_id: &QString, is_public: bool);
        #[qinvokable]
        fn remove(self: Pin<&mut Playlists>, playlist_id: &QString);
        #[qinvokable]
        fn remove_many(self: Pin<&mut Playlists>, playlist_ids: &QList_QString);

        /// Copy the code of a playlist to the clipboard.
        #[qinvokable]
        fn copy_code(self: Pin<&mut Playlists>, playlist_id: &QString);
        /// Save the code of a playlist to a local file.
        #[qinvokable]
        fn save_to_file(self: Pin<&mut Playlists>, playlist_id: &QString, file: &QUrl);
    }

    impl cxx_qt::Threading for Playlists {}
    impl cxx_qt::Initialize for Playlists {}
}

pub use ffi::Playlists;

/// What the object takes from the core: a change of the session, of the cache, of the offline mode, and the answers of the writes.
pub enum Feed {
    /// The user name and the number of the server. A new server or a new user reads the playlists again.
    Session {
        user_name: String,
        epoch: u64,
    },
    /// The library cache changed.
    Library,
    Offline(bool),
    Event(PlaylistEvent),
    Refused(CoreError),
    Export(PlaylistExport),
}

/// The feeds of the core that wait for the object.
pub struct Feeds(Vec<Feed>);

impl Delta for Feeds {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// The state of the object: the snapshot of the playlists, and the values of the session.
#[derive(Default)]
pub struct PlaylistsRust {
    owned: Vec<Playlist>,
    shared_count: i32,
    by_id: HashMap<String, Playlist>,
    user_name: String,
    epoch: Option<u64>,
    offline: bool,
    revision: i32,
    /// Changes with each read. The object drops an answer of an older read.
    serial: u64,
    registration: Option<Registration>,
}

impl cxx_qt::Initialize for Playlists {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| {
                let feed = match update {
                    Update::Session(state) => Feed::Session {
                        user_name: state.user_name.clone(),
                        epoch: state.server_epoch,
                    },
                    Update::LibraryChanged { .. } => Feed::Library,
                    Update::Offline(state) => Feed::Offline(state.is_offline()),
                    Update::PlaylistDone(event) => Feed::Event(event.clone()),
                    Update::PlaylistFailed(error) => Feed::Refused(error.clone()),
                    Update::PlaylistExport(export) => Feed::Export(export.clone()),
                    _ => return None,
                };
                Some(Feeds(vec![feed]))
            },
            Self::apply_feeds,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl Playlists {
    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        for feed in feeds.0 {
            match feed {
                Feed::Session { user_name, epoch } => {
                    let changed = {
                        let state = self.as_mut().rust_mut().get_mut();
                        let changed = state.epoch != Some(epoch) || state.user_name != user_name;
                        state.epoch = Some(epoch);
                        state.user_name = user_name;
                        changed
                    };
                    if changed {
                        self.as_mut().reload();
                    }
                }
                Feed::Library => self.as_mut().reload(),
                Feed::Offline(offline) => self.as_mut().rust_mut().get_mut().offline = offline,
                Feed::Event(event) => self.as_mut().apply_event(event),
                Feed::Refused(error) => {
                    let message = message_of(&error);
                    let text = translate(message.text, &message.detail, message.number);
                    self.as_mut().error_occurred(&text);
                }
                Feed::Export(export) => self.as_mut().apply_export(export),
            }
        }
    }

    /// Read the playlists of the cache on a thread. The answer comes back with its serial.
    fn reload(mut self: Pin<&mut Self>) {
        let serial = {
            let state = self.as_mut().rust_mut().get_mut();
            state.serial += 1;
            state.serial
        };
        let Some(core) = runtime::core() else {
            return;
        };
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let query = LibraryQuery {
                entity: LibraryEntity::Playlist,
                ..LibraryQuery::default()
            };
            let page = PageRequest {
                offset: 0,
                limit: 10_000,
            };
            if let Ok(answer) = block_on_core(core.playlists(query, page)) {
                let _ = thread.queue(move |object| object.apply_snapshot(serial, answer.items));
            }
        });
    }

    fn apply_snapshot(mut self: Pin<&mut Self>, serial: u64, playlists: Vec<Playlist>) {
        if serial != self.rust().serial {
            return;
        }
        let user_name = self.rust().user_name.clone();
        let (owned, shared) = split_owned(playlists.clone(), &user_name);
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.by_id = playlists.into_iter().map(|p| (p.id.clone(), p)).collect();
            state.owned = owned;
            state.shared_count = i32::try_from(shared).unwrap_or(i32::MAX);
            state.revision += 1;
        }
        self.as_mut().playlists_changed();
    }

    /// The fallback name of a playlist: the name that the snapshot has.
    fn snapshot_name(&self, id: &str) -> String {
        self.rust()
            .by_id
            .get(id)
            .map(|playlist| playlist.name.clone())
            .unwrap_or_default()
    }

    fn apply_event(mut self: Pin<&mut Self>, event: PlaylistEvent) {
        match event {
            PlaylistEvent::Created { id, name } => {
                let qname = QString::from(name.as_str());
                if !id.is_empty() {
                    let qid = QString::from(id.as_str());
                    self.as_mut().playlist_created(&qid, &qname);
                }
                let text = playlist_created_text(&qname);
                self.as_mut().message(&text);
            }
            PlaylistEvent::Renamed { id, name } => {
                let qid = QString::from(id.as_str());
                let qname = QString::from(name.as_str());
                self.as_mut().playlist_renamed(&qid, &qname);
                let text = playlist_renamed_text(&qname);
                self.as_mut().message(&text);
            }
            PlaylistEvent::Visibility { public, .. } => {
                let text = if public {
                    playlist_shared_text()
                } else {
                    playlist_private_text()
                };
                self.as_mut().message(&text);
            }
            PlaylistEvent::SongsAdded { id, name, count } => {
                let name = name_or_fallback(&name, &self.snapshot_name(&id));
                let text = songs_added_text(
                    i32::try_from(count).unwrap_or(i32::MAX),
                    &QString::from(name.as_str()),
                );
                self.as_mut().message(&text);
            }
            PlaylistEvent::SongRemoved { id, name } => {
                let name = name_or_fallback(&name, &self.snapshot_name(&id));
                let text = song_removed_text(&QString::from(name.as_str()));
                self.as_mut().message(&text);
            }
            PlaylistEvent::Deleted { id, name } => {
                let name = name_or_fallback(&name, &self.snapshot_name(&id));
                let qid = QString::from(id.as_str());
                self.as_mut().playlist_deleted(&qid);
                let text = playlist_deleted_text(&QString::from(name.as_str()));
                self.as_mut().message(&text);
            }
            PlaylistEvent::SmartUpdated { id, name } => {
                let name = name_or_fallback(&name, &self.snapshot_name(&id));
                let qid = QString::from(id.as_str());
                let qname = QString::from(name.as_str());
                self.as_mut().smart_playlist_updated(&qid, &qname);
                let text = smart_playlist_updated_text(&qname);
                self.as_mut().message(&text);
                self.as_mut().reload();
            }
        }
    }

    fn apply_export(mut self: Pin<&mut Self>, export: PlaylistExport) {
        match export {
            PlaylistExport::Copied { code, .. } => {
                copy_to_clipboard(&QString::from(code.as_str()));
                let text = playlist_code_copied_text();
                self.as_mut().message(&text);
            }
            PlaylistExport::Saved { .. } => {
                let text = playlist_saved_text();
                self.as_mut().message(&text);
            }
            PlaylistExport::Failed(PlaylistExportError::Code(error)) => {
                let text = queue_code_error_text(queue_code_error_number(error));
                self.as_mut().error_occurred(&text);
            }
            PlaylistExport::Failed(PlaylistExportError::FileWrite) => {
                let text = file_cannot_be_written_text();
                self.as_mut().error_occurred(&text);
            }
        }
    }

    fn owned_playlists_list(&self) -> QList<QVariant> {
        let mut list = QList::<QVariant>::default();
        for playlist in &self.rust().owned {
            list.append(playlist_gadget(playlist));
        }
        list
    }

    fn owned_count_value(&self) -> i32 {
        i32::try_from(self.rust().owned.len()).unwrap_or(i32::MAX)
    }

    fn shared_count_value(&self) -> i32 {
        self.rust().shared_count
    }

    fn revision_value(&self) -> i32 {
        self.rust().revision
    }

    fn playlist(&self, playlist_id: &QString) -> QVariant {
        match self.rust().by_id.get(&playlist_id.to_string()) {
            Some(playlist) => playlist_gadget(playlist),
            None => QVariant::default(),
        }
    }

    fn is_owned(&self, playlist_id: &QString) -> bool {
        let state = self.rust();
        state
            .by_id
            .get(&playlist_id.to_string())
            .is_some_and(|playlist| {
                flutterplay_desktop_logic::playlists::is_owned(playlist, &state.user_name)
            })
    }

    fn is_tracks_editable(&self, playlist_id: &QString) -> bool {
        self.rust()
            .by_id
            .get(&playlist_id.to_string())
            .is_none_or(Playlist::is_tracks_editable)
    }

    fn send(&self, command: Command) {
        if let Some(core) = runtime::core() {
            core.send(command);
        }
    }

    fn create_playlist_name(self: Pin<&mut Self>, name: &QString) {
        self.create(name, false, Vec::new());
    }

    fn create_playlist_flag(self: Pin<&mut Self>, name: &QString, is_public: bool) {
        self.create(name, is_public, Vec::new());
    }

    fn create_playlist(
        self: Pin<&mut Self>,
        name: &QString,
        is_public: bool,
        song_ids: &QList<QString>,
    ) {
        self.create(name, is_public, strings_of(song_ids));
    }

    fn create_playlist_with_song(
        self: Pin<&mut Self>,
        name: &QString,
        is_public: bool,
        song: &QVariant,
    ) {
        let id = playlist_song_id(song).to_string();
        if id.is_empty() {
            return;
        }
        self.create(name, is_public, vec![id]);
    }

    /// A thread reads the songs of a list. The core makes the playlist with their ids.
    fn create_playlist_from_list(
        self: Pin<&mut Self>,
        name: &QString,
        is_public: bool,
        list: &QMap<QMapPair_QString_QVariant>,
    ) {
        let name = name.to_string().trim().to_owned();
        if name.is_empty() {
            return;
        }
        let offline = self.rust().offline;
        let keys = crate::playback::list_keys_of(list, false);
        std::thread::spawn(move || {
            let ids = read_list_ids(&keys, offline);
            send_command(Command::PlaylistCreate {
                name,
                public: is_public,
                song_ids: ids,
            });
        });
    }

    fn create_playlist_from_queue_name(self: Pin<&mut Self>, name: &QString) {
        self.send_write(Command::PlaylistCreateFromQueue {
            name: name.to_string(),
            public: false,
        });
    }

    fn create_playlist_from_queue(self: Pin<&mut Self>, name: &QString, is_public: bool) {
        self.send_write(Command::PlaylistCreateFromQueue {
            name: name.to_string(),
            public: is_public,
        });
    }

    fn create_smart_playlist(
        self: Pin<&mut Self>,
        name: &QString,
        comment: &QString,
        is_public: bool,
        rules_json: &QString,
    ) {
        let name = name.to_string().trim().to_owned();
        if name.is_empty() {
            return;
        }
        self.send_write(Command::SmartPlaylistCreate {
            name,
            comment: comment.to_string(),
            public: is_public,
            rules_json: rules_json.to_string(),
        });
    }

    fn update_smart_playlist(
        self: Pin<&mut Self>,
        playlist_id: &QString,
        name: &QString,
        comment: &QString,
        is_public: bool,
        rules_json: &QString,
    ) {
        let id = playlist_id.to_string();
        let name = name.to_string().trim().to_owned();
        if id.is_empty() || name.is_empty() {
            return;
        }
        self.send_write(Command::SmartPlaylistUpdate {
            id,
            name,
            comment: comment.to_string(),
            public: is_public,
            rules_json: rules_json.to_string(),
        });
    }

    fn create(&self, name: &QString, is_public: bool, song_ids: Vec<String>) {
        self.send_write(Command::PlaylistCreate {
            name: name.to_string(),
            public: is_public,
            song_ids,
        });
    }

    fn send_write(&self, command: Command) {
        self.send(command);
    }

    fn add_song(self: Pin<&mut Self>, playlist_id: &QString, song: &QVariant) {
        let id = playlist_song_id(song).to_string();
        if id.is_empty() {
            return;
        }
        self.add_ids(playlist_id, vec![id]);
    }

    fn add_songs(self: Pin<&mut Self>, playlist_id: &QString, song_ids: &QList<QString>) {
        self.add_ids(playlist_id, strings_of(song_ids));
    }

    fn add_list(
        self: Pin<&mut Self>,
        playlist_id: &QString,
        list: &QMap<QMapPair_QString_QVariant>,
    ) {
        let id = playlist_id.to_string();
        if id.is_empty() {
            return;
        }
        let offline = self.rust().offline;
        let keys = crate::playback::list_keys_of(list, false);
        std::thread::spawn(move || {
            let ids = read_list_ids(&keys, offline);
            if !ids.is_empty() {
                send_command(Command::PlaylistAddSongs { id, song_ids: ids });
            }
        });
    }

    fn add_lists(
        self: Pin<&mut Self>,
        playlist_id: &QString,
        kind: &QString,
        ids: &QList<QString>,
    ) {
        let target_id = playlist_id.to_string();
        let kind = kind.to_string();
        let source_ids = strings_of(ids);
        if target_id.is_empty() || source_ids.is_empty() {
            return;
        }
        let offline = self.rust().offline;
        std::thread::spawn(move || {
            let mut song_ids = Vec::new();
            for source_id in source_ids {
                let keys = match kind.as_str() {
                    "album" => flutterplay_desktop_logic::song_query::ListKeys {
                        album_id: source_id,
                        artist_id: String::new(),
                        genre: String::new(),
                        playlist_id: String::new(),
                        starred_only: false,
                        sort: None,
                    },
                    "artist" => flutterplay_desktop_logic::song_query::ListKeys {
                        album_id: String::new(),
                        artist_id: source_id,
                        genre: String::new(),
                        playlist_id: String::new(),
                        starred_only: false,
                        sort: Some(flutterplay_desktop_logic::song_query::SortValue::Text(
                            "album".to_owned(),
                        )),
                    },
                    "playlist" => flutterplay_desktop_logic::song_query::ListKeys {
                        album_id: String::new(),
                        artist_id: String::new(),
                        genre: String::new(),
                        playlist_id: source_id,
                        starred_only: false,
                        sort: None,
                    },
                    _ => return,
                };
                song_ids.extend(read_list_ids(&keys, offline));
            }
            if !song_ids.is_empty() {
                send_command(Command::PlaylistAddSongs {
                    id: target_id,
                    song_ids,
                });
            }
        });
    }

    fn add_ids(&self, playlist_id: &QString, song_ids: Vec<String>) {
        let id = playlist_id.to_string();
        if id.is_empty() || song_ids.is_empty() {
            return;
        }
        self.send(Command::PlaylistAddSongs { id, song_ids });
    }

    fn remove_song_at(self: Pin<&mut Self>, playlist_id: &QString, row: i32) {
        let id = playlist_id.to_string();
        let Ok(row) = usize::try_from(row) else {
            return;
        };
        if id.is_empty() {
            return;
        }
        self.send(Command::PlaylistRemoveAt { id, row });
    }

    fn remove_songs_at(self: Pin<&mut Self>, playlist_id: &QString, rows: &QList<i32>) {
        let id = playlist_id.to_string();
        if id.is_empty() {
            return;
        }
        let mut parsed: Vec<usize> = rows
            .iter()
            .filter_map(|&r| usize::try_from(r).ok())
            .collect();
        parsed.sort_unstable_by(|a, b| b.cmp(a));
        parsed.dedup();
        for row in parsed {
            self.send(Command::PlaylistRemoveAt {
                id: id.clone(),
                row,
            });
        }
    }

    fn move_song(self: Pin<&mut Self>, playlist_id: &QString, from_row: i32, to_row: i32) {
        let id = playlist_id.to_string();
        let (Ok(from), Ok(to)) = (usize::try_from(from_row), usize::try_from(to_row)) else {
            return;
        };
        if id.is_empty() || from == to {
            return;
        }
        self.send(Command::PlaylistMove { id, from, to });
    }

    fn rename(self: Pin<&mut Self>, playlist_id: &QString, name: &QString) {
        let id = playlist_id.to_string();
        if id.is_empty() {
            return;
        }
        self.send(Command::PlaylistRename {
            id,
            name: name.to_string(),
        });
    }

    fn set_public(self: Pin<&mut Self>, playlist_id: &QString, is_public: bool) {
        let id = playlist_id.to_string();
        if id.is_empty() {
            return;
        }
        self.send(Command::PlaylistSetPublic {
            id,
            public: is_public,
        });
    }

    fn remove(self: Pin<&mut Self>, playlist_id: &QString) {
        let id = playlist_id.to_string();
        if id.is_empty() {
            return;
        }
        self.send(Command::PlaylistDelete { id });
    }

    fn remove_many(self: Pin<&mut Self>, playlist_ids: &QList<QString>) {
        for playlist_id in playlist_ids.iter() {
            let id = playlist_id.to_string();
            if !id.is_empty() {
                self.send(Command::PlaylistDelete { id });
            }
        }
    }

    fn copy_code(self: Pin<&mut Self>, playlist_id: &QString) {
        let id = playlist_id.to_string();
        if id.is_empty() {
            return;
        }
        self.send(Command::PlaylistExport { id, file: None });
    }

    fn save_to_file(self: Pin<&mut Self>, playlist_id: &QString, file: &QUrl) {
        let id = playlist_id.to_string();
        if id.is_empty() {
            return;
        }
        // An empty path (a URL that is not local) makes the core fail the write, as the C++ class does.
        let path = local_path_of(file).to_string();
        self.send(Command::PlaylistExport {
            id,
            file: Some(path),
        });
    }
}

fn strings_of(list: &QList<QString>) -> Vec<String> {
    list.iter().map(|text| text.to_string()).collect()
}

/// Send a command from a thread of the object. Without a running core nothing happens.
fn send_command(command: Command) {
    if let Some(core) = runtime::core() {
        core.send(command);
    }
}

/// The ids of the songs of a list, as the library gives them (C++ `readListSongIds`). A list without a server gives none.
fn read_list_ids(
    keys: &flutterplay_desktop_logic::song_query::ListKeys,
    offline: bool,
) -> Vec<String> {
    const PAGE_LIMIT: i32 = 1000;
    let Some(core) = runtime::core() else {
        return Vec::new();
    };
    let query = song_query_from_list(keys, offline);
    let mut ids = Vec::new();
    let mut offset = 0;
    loop {
        let page = PageRequest {
            offset,
            limit: PAGE_LIMIT,
        };
        let Ok(answer) = block_on_core(core.songs(query.clone(), page)) else {
            return ids;
        };
        if answer.items.is_empty() {
            break;
        }
        let fetched = i32::try_from(answer.items.len()).unwrap_or(i32::MAX);
        ids.extend(
            answer
                .items
                .into_iter()
                .map(|song| song.id)
                .filter(|id| !id.is_empty()),
        );
        offset = offset.saturating_add(fetched);
        if offset >= answer.total_count {
            break;
        }
    }
    ids
}
