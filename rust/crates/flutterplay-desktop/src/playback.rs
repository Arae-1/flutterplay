//! `Playback`, the playback object of the QML pages (QML name `Player`). It is the Rust port of the C++ class `Playback`
//! (`src/ui/glue/playback.h`) for the members that QML uses. The rules are in `flutterplay_desktop_logic::playback`.
//!
//! The object makes its children: the playback controller and the play queue (both with the modes), as the C++ class does. It sends the
//! commands of the core: the list actions read the library first (the songs of the list, through `Core::songs`), then send the command of
//! the queue with the song ids. The core takes the ids from its library cache, so an id that the cache does not have is dropped.
//!
//! The commands of the children (the views) go through one channel and one thread that forwards them to the core. The commands of this
//! object go to the core at once, on the thread of the QML calls. The list actions run on one worker thread, so they keep their order.
//!
//! NAMES. The C++ class `Playback` is still in the program until the cutover ends, so this class is in the namespace `Flutterplay::Rust`.

use std::pin::Pin;
use std::sync::mpsc::{self, Sender};

use std::hash::{BuildHasher, Hasher};

use crate::play_queue_model::PlayQueueModel as PlayQueueModelRust;
use crate::playback_controller::PlaybackController as PlaybackControllerRust;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QMetaTypeType, QString, QVariant};
use flutterplay_core::{
    Command, CommandId, Core, CoreError, Notice, PageRequest, PlayerState, StreamQuality, Update,
};
use flutterplay_desktop_logic::backend::message_of;
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::playback::{
    FieldIn, MAX_CROSSFADE_SECONDS, MAX_LIST_SONGS, NoticeAction, PlayerMirror,
    QUEUE_WRITE_INTERVALS, STREAM_BIT_RATES, ShufflePlan, clamp_crossfade_seconds, error_detail,
    is_queue_write_interval, is_stream_bit_rate, list_window, notice_action, shuffle_plan,
    song_from_fields, song_list_window, start_index,
};
use flutterplay_desktop_logic::song_query::{ListKeys, SortValue, song_query_from_list};
use flutterplay_queue::ShuffleStyle;
use flutterplay_store::SortSpec;
use flutterplay_types::Song;
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::backend::{OfflineMode as OfflineModeRust, translate};
use crate::group_playback::GroupPlayback as GroupPlaybackRust;
use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::variant::VariantMap;
use crate::runtime;
use crate::search::block_on_core;
use ffi::{
    Equalizer, GroupPlayback, OfflineMode, PlayQueueModel, PlaybackController, QueueSchedule,
    QueueSharing, ReplayGain, SongLinks, cannot_play_text, make_equalizer, make_group_playback,
    make_play_queue_model, make_playback_controller, make_playback_modes, make_queue_schedule,
    make_queue_sharing, make_replay_gain, make_song_links, no_similar_songs_text,
    no_song_can_play_text, not_available_offline_text, offline_skipped_text,
    similar_songs_failed_text,
};

#[cxx_qt::bridge]
pub(crate) mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/core/qmap/qmap_QString_QVariant.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
        include!("cxx-qt-lib/core/qlist/qlist_i32.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        include!("cxx-qt-lib/core/qlist/qlist_QString.h");
        type QList_QString = cxx_qt_lib::QList<cxx_qt_lib::QString>;
        include!("cxx-qt-lib/core/qlist/qlist_QVariant.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
    }

    // The children and the group are C++ types of the other Rust objects (the group is not ported yet, S23).
    unsafe extern "C++" {
        include!("flutterplay_desktop/src/playback_controller.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type PlaybackController;
        include!("flutterplay_desktop/src/play_queue_model.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type PlayQueueModel;
        include!("flutterplay_desktop/src/playback_modes.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type PlaybackModes;
        include!("flutterplay_desktop/src/equalizer.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type Equalizer;
        include!("flutterplay_desktop/src/replay_gain.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type ReplayGain;
        include!("flutterplay_desktop/src/song_links.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type SongLinks;
        include!("flutterplay_desktop/src/queue_schedule.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type QueueSchedule;
        include!("flutterplay_desktop/src/queue_sharing.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type QueueSharing;
        include!("flutterplay_desktop/src/group_playback.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type GroupPlayback;
        /// True when this device hosts the group (the quit then needs a confirmation).
        #[cxx_name = "isHost"]
        fn is_host(self: &GroupPlayback) -> bool;
        include!("flutterplay_desktop/src/backend.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type OfflineMode;
    }

    // The functions of the C++ shim (ui/shim/playback.h): the makers of the children, the texts, and the song values.
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/playback.h");
        #[rust_name = "make_playback_controller"]
        unsafe fn makePlaybackController(parent: *mut Playback) -> *mut PlaybackController;
        #[rust_name = "make_play_queue_model"]
        unsafe fn makePlayQueueModel(
            parent: *mut Playback,
            modes: *mut PlaybackModes,
        ) -> *mut PlayQueueModel;
        #[rust_name = "make_playback_modes"]
        unsafe fn makePlaybackModes(parent: *mut Playback) -> *mut PlaybackModes;
        #[rust_name = "make_equalizer"]
        unsafe fn makeEqualizer(parent: *mut Playback) -> *mut Equalizer;
        #[rust_name = "make_queue_schedule"]
        unsafe fn makeQueueSchedule(parent: *mut Playback) -> *mut QueueSchedule;
        #[rust_name = "make_queue_sharing"]
        unsafe fn makeQueueSharing(parent: *mut Playback) -> *mut QueueSharing;
        #[rust_name = "make_replay_gain"]
        unsafe fn makeReplayGain(parent: *mut Playback) -> *mut ReplayGain;
        #[rust_name = "make_group_playback"]
        unsafe fn makeGroupPlayback(parent: *mut Playback) -> *mut GroupPlayback;
        #[rust_name = "make_song_links"]
        unsafe fn makeSongLinks(
            parent: *mut Playback,
            controller: *mut PlaybackController,
        ) -> *mut SongLinks;

        #[rust_name = "is_song"]
        fn isSong(value: &QVariant) -> bool;
        #[rust_name = "song_fields_of"]
        fn songFieldsOf(value: &QVariant, fields: &mut QMap_QString_QVariant);
        #[rust_name = "list_keys_of"]
        fn listKeysOf(list: &QMap_QString_QVariant, keys: &mut QMap_QString_QVariant);

        #[rust_name = "cannot_play_text"]
        fn cannotPlayText(detail: &QString) -> QString;
        #[rust_name = "offline_skipped_text"]
        fn offlineSkippedText(count: i32) -> QString;
        #[rust_name = "no_song_can_play_text"]
        fn noSongCanPlayText() -> QString;
        #[rust_name = "no_similar_songs_text"]
        fn noSimilarSongsText() -> QString;
        #[rust_name = "not_available_offline_text"]
        fn notAvailableOfflineText() -> QString;
        #[rust_name = "similar_songs_failed_text"]
        fn similarSongsFailedText(detail: &QString) -> QString;

        #[rust_name = "trace_bar_updated"]
        fn traceBarUpdated(bar: &QVariant);
        #[rust_name = "trace_cover_shown"]
        fn traceCoverShown();
        #[rust_name = "quit_application"]
        fn quitApplication();
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(*mut PlaybackController, controller, READ, CONSTANT)]
        #[qproperty(*mut PlayQueueModel, queue, READ, CONSTANT)]
        #[qproperty(*mut QueueSchedule, schedule, READ, CONSTANT)]
        #[qproperty(*mut QueueSharing, sharing, READ, CONSTANT)]
        #[qproperty(*mut Equalizer, equalizer, READ, CONSTANT)]
        #[qproperty(*mut ReplayGain, replay_gain, READ, CONSTANT)]
        #[qproperty(*mut SongLinks, current_links, READ, CONSTANT)]
        #[qproperty(*mut GroupPlayback, group, READ, CONSTANT)]
        #[qproperty(i32, max_stream_bit_rate, READ = max_stream_bit_rate_value, WRITE = set_max_stream_bit_rate, NOTIFY = max_stream_bit_rate_changed)]
        #[qproperty(QList_i32, stream_bit_rates, READ = stream_bit_rates_value, CONSTANT)]
        #[qproperty(bool, restore_queue, READ = restore_queue_value, WRITE = set_restore_queue, NOTIFY = restore_queue_changed)]
        #[qproperty(i32, queue_write_interval, READ = queue_write_interval_value, WRITE = set_queue_write_interval, NOTIFY = queue_write_interval_changed)]
        #[qproperty(QList_i32, queue_write_intervals, READ = queue_write_intervals_value, CONSTANT)]
        #[qproperty(i32, crossfade_seconds, READ = crossfade_seconds_value, WRITE = set_crossfade_seconds, NOTIFY = crossfade_seconds_changed)]
        #[qproperty(i32, max_crossfade_seconds, READ = max_crossfade_seconds_value, CONSTANT)]
        #[qproperty(QString, error_message, READ = error_message_value, NOTIFY = error_changed)]
        type Playback = super::PlaybackRust;

        #[qsignal]
        fn offline_notice(self: Pin<&mut Playback>, text: &QString);
        #[qsignal]
        fn message(self: Pin<&mut Playback>, text: &QString);
        #[qsignal]
        fn error_changed(self: Pin<&mut Playback>);
        /// Emitted when this device hosts a group and the user asks to quit: the group ends with the host, so the user confirms first.
        #[qsignal]
        fn quit_confirmation_requested(self: Pin<&mut Playback>);
        #[qsignal]
        fn max_stream_bit_rate_changed(self: Pin<&mut Playback>);
        #[qsignal]
        fn restore_queue_changed(self: Pin<&mut Playback>);
        #[qsignal]
        fn queue_write_interval_changed(self: Pin<&mut Playback>);
        #[qsignal]
        fn crossfade_seconds_changed(self: Pin<&mut Playback>);

        fn max_stream_bit_rate_value(self: &Playback) -> i32;
        fn stream_bit_rates_value(self: &Playback) -> QList_i32;
        fn restore_queue_value(self: &Playback) -> bool;
        fn queue_write_interval_value(self: &Playback) -> i32;
        fn queue_write_intervals_value(self: &Playback) -> QList_i32;
        fn crossfade_seconds_value(self: &Playback) -> i32;
        fn max_crossfade_seconds_value(self: &Playback) -> i32;
        fn error_message_value(self: &Playback) -> QString;

        fn set_max_stream_bit_rate(self: Pin<&mut Playback>, kbps: i32);
        fn set_restore_queue(self: Pin<&mut Playback>, restore: bool);
        fn set_queue_write_interval(self: Pin<&mut Playback>, seconds: i32);
        fn set_crossfade_seconds(self: Pin<&mut Playback>, seconds: i32);

        /// Link the offline mode of the backend. List actions read the offline state at once from it. Plain, not an invokable.
        /// The owner calls it once after both objects exist.
        ///
        /// # Safety
        /// `offline` must be null or point at a live `OfflineMode` until this object is destroyed.
        unsafe fn link_offline_mode(self: Pin<&mut Playback>, offline: *mut OfflineMode);

        /// Replace the queue with a list and play from its first song.
        #[qinvokable]
        #[cxx_name = "play"]
        fn play_list(self: Pin<&mut Playback>, list: &QMap_QString_QVariant);
        /// Replace the queue with a list and play from the song in `row`.
        #[qinvokable]
        #[cxx_name = "play"]
        fn play_list_at(self: Pin<&mut Playback>, list: &QMap_QString_QVariant, row: i32);
        #[qinvokable]
        fn shuffle_play(self: Pin<&mut Playback>, list: &QMap_QString_QVariant);
        #[qinvokable]
        fn play_next(self: Pin<&mut Playback>, list: &QMap_QString_QVariant);
        #[qinvokable]
        fn add_to_queue(self: Pin<&mut Playback>, list: &QMap_QString_QVariant);
        /// Replace the queue with songs (Song values) and play from the first one.
        #[qinvokable]
        #[cxx_name = "playSongList"]
        fn play_song_list(self: Pin<&mut Playback>, songs: &QList_QVariant);
        /// Replace the queue with songs (Song values) and play from the song in `row`.
        #[qinvokable]
        #[cxx_name = "playSongList"]
        fn play_song_list_at(self: Pin<&mut Playback>, songs: &QList_QVariant, row: i32);
        /// Play the songs that are like the song of `id`, with or without a seed song.
        #[qinvokable]
        #[cxx_name = "playSimilar"]
        fn play_similar(self: Pin<&mut Playback>, id: &QString);
        #[qinvokable]
        #[cxx_name = "playSimilar"]
        fn play_similar_seeded(self: Pin<&mut Playback>, id: &QString, seed: &QVariant);
        #[qinvokable]
        fn play_song(self: Pin<&mut Playback>, song: &QVariant);
        #[qinvokable]
        fn play_song_next(self: Pin<&mut Playback>, song: &QVariant);
        #[qinvokable]
        fn add_song_to_queue(self: Pin<&mut Playback>, song: &QVariant);
        #[qinvokable]
        fn play_songs_next(self: Pin<&mut Playback>, songs: &QList_QVariant);
        #[qinvokable]
        fn add_songs_to_queue(self: Pin<&mut Playback>, songs: &QList_QVariant);
        #[qinvokable]
        fn play_ids(self: Pin<&mut Playback>, kind: &QString, ids: &QList_QString);
        #[qinvokable]
        fn play_ids_next(self: Pin<&mut Playback>, kind: &QString, ids: &QList_QString);
        #[qinvokable]
        fn add_ids_to_queue(self: Pin<&mut Playback>, kind: &QString, ids: &QList_QString);
        #[qinvokable]
        fn dismiss_error(self: Pin<&mut Playback>);
        #[qinvokable]
        fn trace_bar_updated(self: Pin<&mut Playback>, bar: &QVariant);
        #[qinvokable]
        fn trace_cover_shown(self: Pin<&mut Playback>);
        #[qinvokable]
        fn request_quit(self: Pin<&mut Playback>);
    }

    impl cxx_qt::Initialize for Playback {}
    impl cxx_qt::Threading for Playback {}
}

pub use ffi::Playback;

/// The state of the object. The object owns the children, which are its Qt children.
pub struct PlaybackRust {
    controller: *mut PlaybackController,
    queue: *mut PlayQueueModel,
    /// The group of this device. The object is always there, also when the device is in no group.
    group: *mut GroupPlayback,
    /// The times of the queue and the sharing of the queue: children of the player.
    schedule: *mut QueueSchedule,
    sharing: *mut QueueSharing,
    /// The equalizer and the ReplayGain options of the player: children that the application shows on its settings page.
    equalizer: *mut Equalizer,
    replay_gain: *mut ReplayGain,
    /// The links of the current song (the artist and the album of the song for the links of the pages).
    current_links: *mut SongLinks,
    /// The offline mode of the backend. Null until it is linked.
    offline: *mut OfflineMode,
    /// The latest player state of the core. The list actions read the shuffle switch and the style from it.
    player: PlayerMirror,
    max_stream_bit_rate: i32,
    restore_queue: bool,
    queue_write_interval: i32,
    crossfade_seconds: i32,
    error_message: QString,
    /// The list actions run on this thread, in the order of the calls.
    lists: Option<Sender<ListJob>>,
    registration: Option<Registration>,
}

impl Default for PlaybackRust {
    fn default() -> Self {
        // The values start as the C++ class starts (playback.h): the queue is restored, the queue is written every 15 seconds,
        // the stream has no bit rate limit, and the crossfade is off.
        Self {
            controller: std::ptr::null_mut(),
            queue: std::ptr::null_mut(),
            group: std::ptr::null_mut(),
            schedule: std::ptr::null_mut(),
            sharing: std::ptr::null_mut(),
            equalizer: std::ptr::null_mut(),
            replay_gain: std::ptr::null_mut(),
            current_links: std::ptr::null_mut(),
            offline: std::ptr::null_mut(),
            player: PlayerMirror::default(),
            max_stream_bit_rate: 0,
            restore_queue: true,
            queue_write_interval: 15,
            crossfade_seconds: 0,
            error_message: QString::default(),
            lists: None,
            registration: None,
        }
    }
}

/// One job of the list worker: it reads the library and sends the command.
type ListJob = Box<dyn FnOnce() + Send>;

/// The actions of a list (C++ `Playback::Mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListMode {
    Play,
    ShufflePlay,
    PlayNext,
    Append,
}

/// The updates that this object takes. The deltas keep their order: each one is a feed.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackDelta(Vec<PlaybackFeed>);

#[derive(Debug, Clone, PartialEq)]
enum PlaybackFeed {
    /// The player state: the error of the player, the shuffle, and the style.
    Player(Box<PlayerState>),
    Notice(Notice),
    SimilarFailed(CoreError),
}

impl Delta for PlaybackDelta {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

fn playback_delta(update: &Update) -> Option<PlaybackDelta> {
    let feed = match update {
        Update::Player(state) => PlaybackFeed::Player(Box::new(state.clone())),
        Update::Notice(notice) => {
            notice_action(notice)?;
            PlaybackFeed::Notice(notice.clone())
        }
        Update::SimilarSongsFailed(error) => PlaybackFeed::SimilarFailed(error.clone()),
        _ => return None,
    };
    Some(PlaybackDelta(vec![feed]))
}

fn apply_feeds(mut object: Pin<&mut Playback>, delta: PlaybackDelta) {
    for feed in delta.0 {
        match feed {
            PlaybackFeed::Player(state) => {
                let text = match &state.error {
                    Some(error) => cannot_play_text(&QString::from(error_detail(error))),
                    None => QString::default(),
                };
                set_error_text(object.as_mut(), text);
                CxxQtType::rust_mut(object.as_mut())
                    .get_mut()
                    .player
                    .update(*state);
            }
            PlaybackFeed::Notice(notice) => match notice_action(&notice) {
                Some(NoticeAction::SongsSkipped(count)) => {
                    let text = offline_skipped_text(count);
                    object.as_mut().offline_notice(&text);
                }
                Some(NoticeAction::NoSongCanPlay) => {
                    let text = no_song_can_play_text();
                    object.as_mut().offline_notice(&text);
                }
                Some(NoticeAction::NoSimilarSongs) => {
                    let text = no_similar_songs_text();
                    object.as_mut().message(&text);
                }
                Some(NoticeAction::NotAvailableOffline) => {
                    let text = not_available_offline_text();
                    object.as_mut().message(&text);
                }
                None => {}
            },
            PlaybackFeed::SimilarFailed(error) => {
                let detail = message_of(&error);
                let text = similar_songs_failed_text(&translate(
                    detail.text,
                    &detail.detail,
                    detail.number,
                ));
                object.as_mut().message(&text);
            }
        }
    }
}

fn set_error_text(mut object: Pin<&mut Playback>, text: QString) {
    if object.rust().error_message == text {
        return;
    }
    CxxQtType::rust_mut(object.as_mut()).get_mut().error_message = text;
    object.as_mut().error_changed();
}

/// Send a command to the core. Returns its command id, or `None` before the core starts.
fn send(command: Command) -> Option<CommandId> {
    runtime::core().map(|core| core.send(command))
}

/// The sender of the commands of the views. The core gets a command at the time of the call, in the order of the calls, as the C++
/// class calls its core. A play or pause takes its time at the call.
#[derive(Clone)]
pub(crate) enum CommandSender {
    /// Send the commands to the core.
    Core,
    /// Keep the commands in a channel instead of the core. The tests read the commands this way.
    Recorder(Sender<Command>),
}

impl CommandSender {
    pub(crate) fn send(&self, command: Command) -> Option<CommandId> {
        match self {
            CommandSender::Core => send(command),
            CommandSender::Recorder(sender) => {
                // A closed receiver means that nobody reads the commands any more.
                let _ = sender.send(command);
                None
            }
        }
    }
}

/// The sender of the commands of the views to the core. The views get it when they are made (see `set_command_forwarder`).
pub(crate) fn core_command_sender() -> CommandSender {
    CommandSender::Core
}

/// The thread of the list actions. It runs one job after the other, so the commands of the lists keep the order of the calls.
fn spawn_list_worker() -> Sender<ListJob> {
    let (sender, receiver) = mpsc::channel::<ListJob>();
    std::thread::spawn(move || {
        while let Ok(job) = receiver.recv() {
            job();
        }
    });
    sender
}

fn text_of(map: &VariantMap, name: &str) -> String {
    map.get(&QString::from(name))
        .and_then(|value| value.value::<QString>())
        .map(|text| String::from(&text))
        .unwrap_or_default()
}

fn flag_of(map: &VariantMap, name: &str) -> bool {
    map.get(&QString::from(name))
        .and_then(|value| value.value::<bool>())
        .unwrap_or(false)
}

/// The keys of a list, as the library query takes them (C++ `songQueryFromList`). A shuffle play reads the songs in random order.
pub(crate) fn list_keys_of(list: &VariantMap, shuffle: bool) -> ListKeys {
    let mut keys = VariantMap::default();
    ffi::list_keys_of(list, &mut keys);
    let sort = if shuffle {
        SortValue::Spec(SortSpec::new("random", false))
    } else if flag_of(&keys, "sortIsSpec") {
        SortValue::Spec(SortSpec::new(
            text_of(&keys, "sortField"),
            flag_of(&keys, "sortDescending"),
        ))
    } else {
        SortValue::Text(text_of(&keys, "sortField"))
    };
    ListKeys {
        album_id: text_of(&keys, "albumId"),
        artist_id: text_of(&keys, "artistId"),
        genre: text_of(&keys, "genre"),
        playlist_id: text_of(&keys, "playlistId"),
        starred_only: flag_of(&keys, "starredOnly"),
        sort: Some(sort),
    }
}

/// The value of a field of a song gadget, with the type that the gadget gives it.
fn field_in(fields: &VariantMap, name: &str) -> Option<FieldIn> {
    let value = fields.get(&QString::from(name))?;
    match value.type_id() {
        QMetaTypeType::Bool => value.value::<bool>().map(FieldIn::Bool),
        QMetaTypeType::Int => value.value::<i32>().map(FieldIn::Int),
        QMetaTypeType::LongLong => value.value::<i64>().map(FieldIn::Long),
        QMetaTypeType::Double => value.value::<f64>().map(FieldIn::Real),
        QMetaTypeType::QString => value
            .value::<QString>()
            .map(|text| FieldIn::Text(String::from(&text))),
        _ => None,
    }
}

/// The song of a Song value (the gadget of the library). The caller checks it with `is_song` first.
pub(crate) fn song_of(value: &QVariant) -> Song {
    let mut fields = VariantMap::default();
    ffi::song_fields_of(value, &mut fields);
    song_from_fields(|name| field_in(&fields, name))
}

fn ids_of(songs: &[Song]) -> Vec<String> {
    songs.iter().map(|song| song.id.clone()).collect()
}

/// The count and the songs of a list: the count first (C++ `count`), then the songs from the first row of the window (C++ `fetch`).
/// Returns None when the core cannot read the library (no server, or an error).
fn read_list(core: &Core, keys: &ListKeys, offline: bool, row: i32) -> Option<(Vec<Song>, i32)> {
    let query = song_query_from_list(keys, offline);
    let counted = block_on_core(core.songs(
        query.clone(),
        PageRequest {
            offset: 0,
            limit: 1,
        },
    ))
    .ok()?;
    let (first, start) = list_window(counted.total_count, row);
    let page = block_on_core(core.songs(
        query,
        PageRequest {
            offset: first,
            limit: MAX_LIST_SONGS,
        },
    ))
    .ok()?;
    Some((page.items, start))
}

/// Send the command of a list action with the songs that the library gave (C++ `applySongs`).
fn deliver(songs: &[Song], start: i32, mode: ListMode, queue_shuffles: bool, style: ShuffleStyle) {
    if songs.is_empty() {
        return;
    }
    match mode {
        ListMode::Play => send(Command::Play {
            song_ids: ids_of(songs),
            start: start_index(start),
        }),
        ListMode::ShufflePlay => {
            let mut rng = shuffle_rng();
            match shuffle_plan(songs, queue_shuffles, style, &mut rng) {
                ShufflePlan::QueueShuffles { start } => send(Command::Play {
                    song_ids: ids_of(songs),
                    start,
                }),
                ShufflePlan::Reordered(order) => {
                    let shuffled: Vec<Song> =
                        order.iter().map(|&index| songs[index].clone()).collect();
                    send(Command::Play {
                        song_ids: ids_of(&shuffled),
                        start: 0,
                    })
                }
            }
        }
        ListMode::PlayNext => send(Command::QueuePlayNext {
            song_ids: ids_of(songs),
        }),
        ListMode::Append => send(Command::QueueAppend {
            song_ids: ids_of(songs),
        }),
    };
}

fn song_gadget_ids(values: &[QVariant]) -> Vec<bool> {
    values.iter().map(ffi::is_song).collect()
}

/// A generator of the shuffle, seeded from the hash state of the process (the queue seeds its generator the same way).
fn shuffle_rng() -> StdRng {
    StdRng::seed_from_u64(std::hash::RandomState::new().build_hasher().finish())
}

fn stream_bit_rates() -> QList<i32> {
    let mut list = QList::<i32>::default();
    for rate in STREAM_BIT_RATES {
        list.append(rate);
    }
    list
}

fn queue_write_intervals() -> QList<i32> {
    let mut list = QList::<i32>::default();
    for seconds in QUEUE_WRITE_INTERVALS {
        list.append(seconds);
    }
    list
}

impl Playback {
    fn max_stream_bit_rate_value(&self) -> i32 {
        self.rust().max_stream_bit_rate
    }

    fn stream_bit_rates_value(&self) -> QList<i32> {
        stream_bit_rates()
    }

    fn restore_queue_value(&self) -> bool {
        self.rust().restore_queue
    }

    fn queue_write_interval_value(&self) -> i32 {
        self.rust().queue_write_interval
    }

    fn queue_write_intervals_value(&self) -> QList<i32> {
        queue_write_intervals()
    }

    fn crossfade_seconds_value(&self) -> i32 {
        self.rust().crossfade_seconds
    }

    fn max_crossfade_seconds_value(&self) -> i32 {
        MAX_CROSSFADE_SECONDS
    }

    fn error_message_value(&self) -> QString {
        self.rust().error_message.clone()
    }

    pub(crate) fn equalizer_ptr(&self) -> *mut Equalizer {
        self.rust().equalizer
    }

    pub(crate) fn replay_gain_ptr(&self) -> *mut ReplayGain {
        self.rust().replay_gain
    }

    /// A value that is not in `streamBitRates` does nothing. The core applies the new limit to the next file.
    pub(crate) fn set_max_stream_bit_rate(mut self: Pin<&mut Self>, kbps: i32) {
        if kbps == self.rust().max_stream_bit_rate || !is_stream_bit_rate(kbps) {
            return;
        }
        CxxQtType::rust_mut(self.as_mut())
            .get_mut()
            .max_stream_bit_rate = kbps;
        send(Command::SetStreamQuality(StreamQuality::with_limit(kbps)));
        self.as_mut().max_stream_bit_rate_changed();
    }

    pub(crate) fn set_restore_queue(mut self: Pin<&mut Self>, restore: bool) {
        if restore == self.rust().restore_queue {
            return;
        }
        CxxQtType::rust_mut(self.as_mut()).get_mut().restore_queue = restore;
        send(Command::SetRestoreQueue(restore));
        self.as_mut().restore_queue_changed();
    }

    /// A value that is not in `queueWriteIntervals` does nothing.
    pub(crate) fn set_queue_write_interval(mut self: Pin<&mut Self>, seconds: i32) {
        if seconds == self.rust().queue_write_interval || !is_queue_write_interval(seconds) {
            return;
        }
        CxxQtType::rust_mut(self.as_mut())
            .get_mut()
            .queue_write_interval = seconds;
        send(Command::SetQueueWriteInterval(seconds));
        self.as_mut().queue_write_interval_changed();
    }

    pub(crate) fn set_crossfade_seconds(mut self: Pin<&mut Self>, seconds: i32) {
        let seconds = clamp_crossfade_seconds(seconds);
        if seconds == self.rust().crossfade_seconds {
            return;
        }
        CxxQtType::rust_mut(self.as_mut())
            .get_mut()
            .crossfade_seconds = seconds;
        send(Command::SetCrossfadeSeconds(seconds));
        self.as_mut().crossfade_seconds_changed();
    }

    /// Set the link to the offline mode of the backend.
    ///
    /// # Safety
    /// See the declaration in the bridge.
    unsafe fn link_offline_mode(mut self: Pin<&mut Self>, offline: *mut OfflineMode) {
        CxxQtType::rust_mut(self.as_mut()).get_mut().offline = offline;
    }

    /// True while the linked offline mode shows offline. False when unlinked.
    fn is_offline(&self) -> bool {
        let offline = self.rust().offline;
        if offline.is_null() {
            return false;
        }
        // SAFETY: the owner of the offline mode keeps it alive until this object is destroyed (see `link_offline_mode`).
        let offline = unsafe { &*(offline as *const OfflineModeRust) };
        offline.is_shown_offline()
    }

    /// True while the linked group is active. False when unlinked.
    fn in_group(&self) -> bool {
        let group = self.rust().group as *const GroupPlaybackRust;
        if group.is_null() {
            return false;
        }
        // SAFETY: `group` is the `GroupPlayback` child created in `initialize` and lives as long as `self`.
        unsafe { (&*group).in_group() }
    }

    /// True when the queue and the controller may change at once: outside a group, or in a group where this device may control.
    fn controls_at_once(&self) -> bool {
        let group = self.rust().group as *const GroupPlaybackRust;
        if group.is_null() {
            return true;
        }
        // SAFETY: `group` is the `GroupPlayback` child created in `initialize` and lives as long as `self`.
        unsafe { (&*group).controls_at_once() }
    }

    /// Start a list action. The list thread reads the count and the songs. The command follows them.
    fn start_list(&self, list: &VariantMap, row: i32, mode: ListMode) {
        let state = self.rust();
        let Some(lists) = state.lists.clone() else {
            return;
        };
        let shuffle = mode == ListMode::ShufflePlay;
        let keys = list_keys_of(list, shuffle);
        let offline = self.is_offline();
        // In a group the songs go through the group delegate rather than PlayQueue::replace, so shufflePlay must
        // reorder the list here even if the local PlayQueue has shuffle enabled.
        let (queue_shuffles, style) = (
            !self.in_group() && state.player.shuffle(),
            state.player.shuffle_style(),
        );
        let job: ListJob = Box::new(move || {
            let Some(core) = runtime::core() else {
                return;
            };
            if let Some((songs, start)) = read_list(&core, &keys, offline, row) {
                deliver(&songs, start, mode, queue_shuffles, style);
            }
        });
        let _ = lists.send(job);
    }

    fn play_list(self: Pin<&mut Self>, list: &VariantMap) {
        self.start_list(list, 0, ListMode::Play);
    }

    fn play_list_at(self: Pin<&mut Self>, list: &VariantMap, row: i32) {
        self.start_list(list, row, ListMode::Play);
    }

    fn shuffle_play(self: Pin<&mut Self>, list: &VariantMap) {
        self.start_list(list, 0, ListMode::ShufflePlay);
    }

    fn play_next(self: Pin<&mut Self>, list: &VariantMap) {
        self.start_list(list, 0, ListMode::PlayNext);
    }

    fn add_to_queue(self: Pin<&mut Self>, list: &VariantMap) {
        self.start_list(list, 0, ListMode::Append);
    }

    /// The songs of a list of Song values. A value that is not a song is not in the queue; the row counts the songs (C++ `playSongList`).
    fn play_song_list_at(self: Pin<&mut Self>, songs: &QList<QVariant>, row: i32) {
        let values: Vec<QVariant> = songs.iter().cloned().collect();
        let (indexes, start) = song_list_window(&song_gadget_ids(&values), row);
        let records: Vec<Song> = indexes
            .iter()
            .map(|&index| song_of(&values[index]))
            .collect();
        if records.is_empty() {
            return;
        }
        let song = records.get(start).cloned();
        let cmd_id = send(Command::PlaySongs {
            songs: records,
            start,
        });
        self.show_play(start, song, cmd_id);
    }

    /// Show the row and the song of a play at once, as the C++ playback does. The queue shows the row, and the controller shows the
    /// song. The core answers later. A member that cannot control the group waits for the group instead.
    fn show_play(&self, row: usize, song: Option<Song>, cmd_id: Option<CommandId>) {
        if !self.controls_at_once() {
            return;
        }
        // The pointers of this module name the C++ classes. The Rust types of the children have the methods.
        let queue = self.rust().queue as *mut PlayQueueModelRust;
        if !queue.is_null() {
            // SAFETY: the playback object owns the queue and the controller. They are not borrowed here.
            let queue = unsafe { Pin::new_unchecked(&mut *queue) };
            queue.show_current_index(row as i32, cmd_id);
        }
        let controller = self.rust().controller as *mut PlaybackControllerRust;
        if !controller.is_null() {
            // SAFETY: as above.
            let controller = unsafe { Pin::new_unchecked(&mut *controller) };
            controller.offer_current_song(song, cmd_id);
        }
    }

    fn play_song_list(self: Pin<&mut Self>, songs: &QList<QVariant>) {
        self.play_song_list_at(songs, 0);
    }

    fn play_song(self: Pin<&mut Self>, song: &QVariant) {
        if ffi::is_song(song) {
            let record = song_of(song);
            let cmd_id = send(Command::PlaySongs {
                songs: vec![record.clone()],
                start: 0,
            });
            self.show_play(0, Some(record), cmd_id);
        }
    }

    fn play_song_next(self: Pin<&mut Self>, song: &QVariant) {
        if ffi::is_song(song) {
            send(Command::QueuePlayNextSongs {
                songs: vec![song_of(song)],
            });
        }
    }

    fn add_song_to_queue(self: Pin<&mut Self>, song: &QVariant) {
        if ffi::is_song(song) {
            send(Command::QueueAppendSongs {
                songs: vec![song_of(song)],
            });
        }
    }

    fn play_songs_next(self: Pin<&mut Self>, songs: &QList<QVariant>) {
        let records: Vec<Song> = songs
            .iter()
            .filter(|value| ffi::is_song(value))
            .map(song_of)
            .collect();
        if !records.is_empty() {
            send(Command::QueuePlayNextSongs { songs: records });
        }
    }

    fn add_songs_to_queue(self: Pin<&mut Self>, songs: &QList<QVariant>) {
        let records: Vec<Song> = songs
            .iter()
            .filter(|value| ffi::is_song(value))
            .map(song_of)
            .collect();
        if !records.is_empty() {
            send(Command::QueueAppendSongs { songs: records });
        }
    }

    fn start_ids(&self, kind: &QString, ids: &QList<QString>, mode: ListMode) {
        let state = self.rust();
        let Some(lists) = state.lists.clone() else {
            return;
        };
        let kind = String::from(kind);
        let id_list: Vec<String> = ids.iter().map(String::from).filter(|s| !s.is_empty()).collect();
        if id_list.is_empty() {
            return;
        }
        let offline = self.is_offline();
        let (queue_shuffles, style) = (
            !self.in_group() && state.player.shuffle(),
            state.player.shuffle_style(),
        );
        let job: ListJob = Box::new(move || {
            let Some(core) = runtime::core() else {
                return;
            };
            let mut all_songs = Vec::new();
            for id in id_list {
                let keys = match kind.as_str() {
                    "album" => ListKeys {
                        album_id: id,
                        artist_id: String::new(),
                        genre: String::new(),
                        playlist_id: String::new(),
                        starred_only: false,
                        sort: None,
                    },
                    "artist" => ListKeys {
                        album_id: String::new(),
                        artist_id: id,
                        genre: String::new(),
                        playlist_id: String::new(),
                        starred_only: false,
                        sort: Some(SortValue::Text("album".to_owned())),
                    },
                    "playlist" => ListKeys {
                        album_id: String::new(),
                        artist_id: String::new(),
                        genre: String::new(),
                        playlist_id: id,
                        starred_only: false,
                        sort: None,
                    },
                    _ => return,
                };
                if let Some((songs, _)) = read_list(&core, &keys, offline, 0) {
                    all_songs.extend(songs);
                }
            }
            deliver(&all_songs, 0, mode, queue_shuffles, style);
        });
        let _ = lists.send(job);
    }

    fn play_ids(self: Pin<&mut Self>, kind: &QString, ids: &QList<QString>) {
        self.start_ids(kind, ids, ListMode::Play);
    }

    fn play_ids_next(self: Pin<&mut Self>, kind: &QString, ids: &QList<QString>) {
        self.start_ids(kind, ids, ListMode::PlayNext);
    }

    fn add_ids_to_queue(self: Pin<&mut Self>, kind: &QString, ids: &QList<QString>) {
        self.start_ids(kind, ids, ListMode::Append);
    }

    /// Play the songs that are like the song of `id`. A seed song comes first. The core decides: without a server it does nothing,
    /// and in offline mode it sends a notice that this object shows as a message (C++ `playSimilar`).
    fn similar(self: Pin<&mut Self>, id: &QString, seed: Option<&QVariant>) {
        let seed = seed
            .filter(|value| ffi::is_song(value))
            .map(|value| Box::new(song_of(value)));
        send(Command::PlaySimilar {
            id: String::from(id),
            seed,
        });
    }

    fn play_similar(self: Pin<&mut Self>, id: &QString) {
        self.similar(id, None);
    }

    fn play_similar_seeded(self: Pin<&mut Self>, id: &QString, seed: &QVariant) {
        self.similar(id, Some(seed));
    }

    /// Clear the error at once. The core clears its own error too (`DismissPlayerError`).
    fn dismiss_error(mut self: Pin<&mut Self>) {
        set_error_text(self.as_mut(), QString::default());
        send(Command::DismissPlayerError);
    }

    fn trace_bar_updated(self: Pin<&mut Self>, bar: &QVariant) {
        ffi::trace_bar_updated(bar);
    }

    fn trace_cover_shown(self: Pin<&mut Self>) {
        ffi::trace_cover_shown();
    }

    /// The quit. The host of a group asks for a confirmation first, because the group ends with the host (the signal
    /// `quitConfirmationRequested`). Any other device quits at once. The core writes its state when the application ends
    /// (`AppEntry::shutdown`).
    fn request_quit(mut self: Pin<&mut Self>) {
        let group = self.rust().group;
        // SAFETY: the group is a child of this object and lives as long as it. The pointer is null only before the constructor ends.
        let hosting = !group.is_null() && unsafe { (*group).is_host() };
        if hosting {
            self.as_mut().quit_confirmation_requested();
        } else {
            ffi::quit_application();
        }
    }
}

impl cxx_qt::Initialize for Playback {
    fn initialize(mut self: Pin<&mut Self>) {
        let this: *mut Playback = {
            // SAFETY: the pointer is only used as the parent of the children. The object does not move.
            unsafe { self.as_mut().get_unchecked_mut() as *mut Playback }
        };
        // SAFETY: `this` is the object in its constructor. The children are made as its children, as the C++ class makes its objects.
        // The modes first: the queue holds them. Each child sets its command forwarder and takes the updates of the core (C++ makers).
        let (controller, queue, schedule, sharing, equalizer, replay_gain, current_links, group) = unsafe {
            let modes = make_playback_modes(this);
            let controller = make_playback_controller(this);
            let queue = make_play_queue_model(this, modes);
            let group = make_group_playback(this);
            // The controller, the queue, and the group show each other's changes at once. All are new, and the playback object owns them.
            let controller_rust = controller as *mut PlaybackControllerRust;
            let queue_rust = queue as *mut PlayQueueModelRust;
            let group_rust = group as *mut GroupPlaybackRust;
            Pin::new_unchecked(&mut *controller_rust).set_queue(queue_rust);
            Pin::new_unchecked(&mut *controller_rust).set_group(group_rust);
            Pin::new_unchecked(&mut *queue_rust).set_controller(controller_rust);
            Pin::new_unchecked(&mut *queue_rust).set_group(group_rust);
            (
                controller,
                queue,
                make_queue_schedule(this),
                make_queue_sharing(this),
                make_equalizer(this),
                make_replay_gain(this),
                make_song_links(this, controller),
                group,
            )
        };
        let registration = subscribe(self.qt_thread(), playback_delta, apply_feeds);
        let lists = spawn_list_worker();
        let state = CxxQtType::rust_mut(self.as_mut()).get_mut();
        state.controller = controller;
        state.queue = queue;
        state.schedule = schedule;
        state.sharing = sharing;
        state.equalizer = equalizer;
        state.replay_gain = replay_gain;
        state.current_links = current_links;
        state.group = group;
        state.lists = Some(lists);
        state.registration = Some(registration);
    }
}
