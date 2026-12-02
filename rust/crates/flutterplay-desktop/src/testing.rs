//! The platform for the C++ tests of the Rust objects (`tst_backend`). The product does not use it, and it never touches the desktop
//! wallet or the real directories: the test gives the directories, and the wallet is in memory.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use cxx_qt_lib::QVariant;
#[cfg(feature = "test-hooks")]
use flutterplay_core::{OfflineHooks, WriteTimings};
use flutterplay_core::{
    Command, Core, CoreConfig, GroupEvent, GroupMode, GroupPlatform, GroupState, ListDiff,
    PageRequest, Platform, PlayerFactory, PlayerState, SessionPhase, TrackerClock,
    TrackerClockHandle, Update, system_tracker_clock,
};
use flutterplay_offline::{OfflineStorage, OfflineStore};
use flutterplay_platform::{BoxFuture, Paths, SecretError, SecretStore};
use flutterplay_queue::{PlayOrderEntry, QueueCode, QueueEntry, RepeatMode, ShuffleStyle};
use flutterplay_store::{
    HomeListStore, LibraryEntity, LibraryQuery, LibraryStore, PlayHistoryStore, PlayQueueCopyStore,
    SortSpec, sort_field,
};
use flutterplay_types::{Album, ItemKind, Playlist, Song};
use std::path::PathBuf;
use std::sync::Condvar;
use std::time::{Duration, Instant};

use crate::play_history_core::song_variant_of;
use crate::qt_support::dispatcher::global;
use crate::runtime;
use crate::scripted_player;
use crate::silent_player::SilentPlayer;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
    }

    #[namespace = "Flutterplay::Testing"]
    extern "Rust" {
        /// A wallet in memory, as `MemoryCredentialStore` of the C++ tests.
        type TestWallet;

        fn new_test_wallet() -> Box<TestWallet>;
        /// The number of saved passwords.
        fn password_count(self: &TestWallet) -> usize;
        /// The password of the only key, or an empty text.
        fn first_password(self: &TestWallet) -> String;
        /// Save a password under a key, as the application does.
        fn set_password(self: &TestWallet, key: &str, password: &str);
        /// The key of the only saved password, or an empty text.
        fn first_key(self: &TestWallet) -> String;
        fn clear(self: &TestWallet);
        /// Every call fails with this text. An empty text ends the failure.
        fn set_failure(self: &TestWallet, text: &str);
        /// A silent wallet never answers, like a wallet that waits for the user to unlock it.
        fn set_silent(self: &TestWallet, silent: bool);

        /// Keep the platform of a test application: the directories, the wallet, and a silent player.
        /// `Backend::start` starts the core with it.
        fn prepare_test_app(data_dir: &str, cache_dir: &str, wallet: &TestWallet);
        /// Like `prepare_test_app`, with the scripted audio player instead of the silent one. The test plays the part of the engine with
        /// the functions `scripted_*`.
        fn prepare_test_app_scripted(data_dir: &str, cache_dir: &str, wallet: &TestWallet);
        /// Like `prepare_test_app`, with the mpv players of the application and the null audio output. The stream is decoded, and no
        /// sound leaves the test. The user interface tests use it.
        fn prepare_test_app_null_audio(data_dir: &str, cache_dir: &str, wallet: &TestWallet);
        /// True when the secondary player (the crossfade deck) got these equalizer settings last.
        fn secondary_equalizer_is(enabled: bool, preamp_db: f64, gains_db: &[f64]) -> bool;
        /// The engine finishes the song that plays. With a next file set, the next file starts (gapless).
        fn scripted_finish_song();
        /// The engine fails the song that plays, with a text.
        fn scripted_fail_song(text: &str);
        /// The engine reports the position of the song that plays, in milliseconds.
        fn scripted_set_position(position_ms: i64);
        /// The engine reports the duration of the song that plays, in milliseconds.
        fn scripted_set_duration(duration_ms: i64);
        /// The URL of the file that plays now. Empty when nothing plays.
        fn scripted_current_url() -> String;
        /// The URLs that the primary player got since the last clear or the start of the application, in order: the URL of each load
        /// and of each next file. The player never opens a URL, so a check of the stream reads this log.
        fn scripted_url_log() -> Vec<String>;
        /// Clear the log of the URLs.
        fn scripted_url_log_clear();
        /// True while the core has the measurement filter on in the primary player.
        fn scripted_analysis_enabled() -> bool;
        /// True while the core has the measurement filter on in the secondary player (the second deck of the crossfade).
        fn scripted_secondary_analysis_enabled() -> bool;
        /// True while the core has the measurement of the levels on (the last command SetAnalysisEnabled). Works with every player.
        fn core_analysis_enabled() -> bool;
        /// The number of requests for levels that the primary player got.
        fn scripted_analysis_requests() -> usize;
        /// The player gives the levels of one measurement: one band, and the extreme samples. The other bands are silent.
        fn scripted_push_levels(band: usize, db: f32, minimum: f32, maximum: f32);
        /// Stop the core of the test application and wait for it. The Qt event loop of the calling thread runs meanwhile, so a test
        /// server on this thread can answer the last requests of the core.
        fn stop_test_app();
        /// The number of songs in the library cache of the test application. -1 when the cache cannot be read.
        fn test_song_count() -> i32;
        /// Remove every row of the library cache (a sync that never sees the rows again). For the test of an empty library.
        fn library_prune() -> bool;
        /// Write `count` songs, from the number `first`, of the album `album_id`. Song number n has the id "s%04d" (C++ makeSong).
        fn library_seed_songs(first: i32, count: i32, album_id: &str, starred: bool) -> bool;
        /// Write one song (number n, the id "s%04d") with its album, its star, and its rating.
        fn library_seed_song(number: i32, album_id: &str, starred: bool, rating: i32) -> bool;
        /// Write one custom song into the library cache with explicit fields.
        fn library_seed_custom_song(
            id: &str,
            title: &str,
            artist: &str,
            album: &str,
            cover_art_id: &str,
        ) -> bool;
        /// Set the bit rate (kilobits per second) of the cached song `song_id`. The other values of the song stay.
        fn library_seed_song_bit_rate(song_id: &str, bit_rate: i32) -> bool;
        /// Write the album "a1" named "Blue".
        fn library_seed_album_blue() -> bool;
        /// Write the playlists "p1" (owner "ann") and "p2" (owner "bob").
        fn library_seed_playlists() -> bool;
        /// Send `Update::LibraryChanged` the way a sync does: the test calls it after it changed the library file.
        fn library_notify() -> bool;
        /// Send the command ClearPlays: the core deletes all plays, then raises LibraryChanged.
        fn library_clear_plays() -> bool;
        /// Write the cached album list of `kind` again with the time `fetched_at_ms`: the list looks old or current to the model.
        fn home_list_age(kind: &str, fetched_at_ms: i64) -> bool;
        /// The number of albums that the cache holds for `kind`. -1 when the cache cannot be read.
        fn home_list_count(kind: &str) -> i32;
        /// Set the time of the cached information about an artist. The information stays the same.
        fn artist_info_age(artist_id: &str, fetched_at_ms: i64) -> bool;

        /// Send a replace of the queue to the views, as the core does. `spec` is a list of song ids, comma-separated ("a,b,c").
        fn play_queue_feed_reset(spec: &str);
        /// The play order of the queue, as the rows of the queue in order (separated by commas).
        fn play_queue_feed_order(rows: &str);
        /// The full play order of the queue, as row indices (prefix `!` for unplayable, for example `"2,0,!3,1"`).
        fn play_queue_feed_play_order(rows: &str);
        /// Send an insert of songs at a row.
        fn play_queue_feed_insert(at: i32, spec: &str);
        /// Send the removal of rows.
        fn play_queue_feed_remove(at: i32, count: i32);
        /// Send a move of rows. The rule is the one of `ListDiff::Move`.
        fn play_queue_feed_move(from: i32, to: i32, count: i32);
        /// Send a change of the entry at a row: the rating and the starred time of its song.
        fn play_queue_feed_change(at: i32, rating: i32, starred_at: &str);
        /// Send the player state: the current row (-1 for none), the shuffle switch, and the repeat mode (0 off, 1 all, 2 one).
        fn play_queue_feed_player(index: i32, shuffle: bool, repeat: i32);
        /// Send the player state of the playback: playing, the song id (empty for no song), the position and the length in milliseconds,
        /// the volume, the speed, and whether a next song follows.
        #[allow(clippy::too_many_arguments)]
        fn playback_feed_state(
            playing: bool,
            song_id: &str,
            position_ms: i64,
            duration_ms: i64,
            volume: i32,
            speed: f64,
            has_next: bool,
            speed_locked: bool,
            pitch_correction: bool,
        );
        /// The commands that the controller sent since the last call, in order, as their Debug text ("SetVolume(100)"), joined by " | ".
        fn playback_commands() -> String;
        /// Send the play modes of the player state: the stop after the current song, the shuffle style (0 random, 1 by album, 2 weighted),
        /// the auto-continue switch, and the repeat count.
        fn playback_feed_modes(
            stop_after_current: bool,
            shuffle_style: i32,
            auto_continue: bool,
            repeat_count: i32,
        );
        /// Send the stream information of the file that plays.
        fn playback_feed_stream(codec: &str, bit_rate: i32, sample_rate: i32, channels: i32);
        /// Send a player update with full song fields for the Discord tests.
        #[allow(clippy::too_many_arguments)]
        fn discord_feed_song(
            id: &str,
            title: &str,
            artist: &str,
            album: &str,
            genre: &str,
            year: i32,
            track_number: i32,
            duration_ms: i64,
            speed: f64,
            playing: bool,
            position_ms: i64,
        );
        /// Send a discrete playback event (`PlayBegan`, `PlayEnded`, `Seeked`, or `EngineSpeedChanged`) for the Discord tests.
        fn discord_feed_event(kind: &str, value: f64);
        /// Use this time (milliseconds since 1 January 1970) for the period of the listening statistics. A negative value clears it.
        /// Use the fake clock of the test platform (it starts at 1000 ms, and at 1700000000000 ms of the wall clock), or the
        /// real clock again. The play tracker and the sleep timer read this clock. The fake clock moves only with
        /// `scrobble_clock_advance`.
        fn scrobble_clock_fake(on: bool);
        /// Move the fake clock by `ms`. Both the monotonic time and the wall-clock time move.
        fn scrobble_clock_advance(ms: i64);
        /// The output volume of the player in percent, after each change since `volume_log_clear`. The sleep timer lowers it.
        fn volume_log() -> Vec<f64>;
        /// Clear the output volume log.
        fn volume_log_clear();
        /// The timings of the write queue of the server for the next start of the test application: the retry delay after a
        /// connection failure, and the pause between two writes, in milliseconds. A value of 0 or less keeps the product value.
        fn write_queue_timings(retry_delay_ms: i64, gap_ms: i64);
        /// The address of lrclib.net for the next start of the test application (a local test server with plain http). An empty text
        /// keeps the closed port: a test never reaches the real service.
        fn lyrics_lrclib_address(address: &str);

        /// The offline hooks of the next test application: fast retries (0 ms) and the probe interval (0 keeps the product value).
        fn offline_test_hooks(fast_retry: bool, probe_interval_ms: i64);
        /// The free space of the folder for the next downloads. A negative value is the real free space.
        fn offline_test_free_bytes(bytes: i64);
        /// The time between two probes of the running application in offline mode, in milliseconds. A test changes it after the start.
        fn offline_set_probe_interval(ms: i64);
        /// The number of syncs that started since the test application started.
        fn offline_sync_starts() -> i32;
        /// The number of pinned songs whose file is on the disk. -1 when the library cannot be read.
        fn offline_ready_files() -> i32;
        /// The path of the offline file of a song, as the index of the offline cache lists it. `root` is the folder of the offline
        /// cache. Empty when the index has no complete file for the song.
        fn offline_song_path(root: &str, song_id: &str) -> String;
        /// The local copy of the play queue in the library cache: the index of the current song, then "|", then the song ids
        /// separated by commas ("1|a,b,c"). Empty when the copy is empty. "unreadable" when the cache cannot be read.
        fn queue_copy() -> String;
        /// Remove the time of the last sync from the library cache (a profile whose library never synced).
        fn library_forget_sync() -> bool;
        /// The path of the cache file of a cover for a size (where a cover of the cache is written). Empty without a server.
        fn cover_cache_path(cover_art_id: &str, size: i32) -> String;
        /// The plays of the history, the oldest first. Each row is "songId|playedAtMs|title|artistName|albumName|durationMs".
        fn history_rows() -> Vec<String>;
        /// The play count of a song of the library cache. -1 when the cache has no such song.
        fn song_play_count(song_id: &str) -> i64;
        fn listening_clock_set(now_ms: i64);
        /// Write one play of a song into the history of the library file (the second connection). Returns false when the write fails.
        #[allow(clippy::too_many_arguments)]
        fn history_add_play(
            song_id: &str,
            title: &str,
            artist_id: &str,
            artist_name: &str,
            album_id: &str,
            album_name: &str,
            duration_ms: i64,
            played_at_ms: i64,
        ) -> bool;
        /// Send the command Refresh to the core, which reads the library again and raises LibraryChanged when the rows change.
        fn library_refresh() -> bool;
        /// Star a song through the core command Star. The core writes the star and raises LibraryChanged.
        fn library_star_song(song_id: &str) -> bool;
        /// The song of the library cache as a Song value. Invalid when the library has no such song.
        fn library_song(song_id: &str) -> QVariant;
        /// True when the last state that the core sent for the equalizer has these values.
        fn equalizer_core_is(
            enabled: bool,
            auto_headroom: bool,
            preamp_db: f64,
            gains_db: &[f64],
        ) -> bool;
        /// True when the last state that the core sent for ReplayGain has these values (the mode number 0 to 3).
        fn replay_gain_core_is(
            mode: i32,
            preamp_db: f64,
            fallback_db: f64,
            prevent_clipping: bool,
        ) -> bool;
        /// The star text of an item of the library cache (0 song, 1 album, 2 artist). Empty when it is not starred.
        fn library_starred_at(kind: i32, id: &str) -> String;
        /// The rating of a song in the library cache. 0 when there is none.
        fn library_rating(song_id: &str) -> i32;
        /// Send `DeleteBookmark` to the core. In offline mode the core sends `OfflineNotPossible`, which the playback object must not show.
        fn delete_bookmark_for_test(song_id: &str) -> bool;
        /// The ids of the songs of a playlist in the library cache, in order, separated by new lines.
        fn library_playlist_songs(playlist_id: &str) -> String;

        /// A group on the network appears for the browser of the test platform (the discovery of the test platform is a fake). The row
        /// is "key|name|hostName|address|port|memberCount|locked" (locked: 0 or 1), and an optional eighth field gives the record version.
        /// A key that is there already gives a new value.
        fn group_browser_find(row: &str) -> bool;
        /// The group with the key leaves the network.
        fn group_browser_remove(key: &str);
        /// The number of times that the core started the search of the test platform since the last call of `group_browser_starts`.
        fn group_browser_starts() -> i32;
        /// Whether the search of the test platform runs. It starts with the start of the browser and ends with its stop.
        fn group_browser_running() -> bool;
        /// Send the list of the groups on the network, as the core does. Each row is
        /// "key|name|hostName|address;address|port|memberCount|status|version" (status: 0 joinable, 1 version mismatch, 2 locked).
        fn group_feed_found(rows: Vec<String>);
        /// Send the state of the group, as the core does: the role (0 none, 1 host, 2 member), whether the device is in a group, and the
        /// mode (1 everyone controls, 2 the host controls).
        fn group_feed_state(role: i32, in_group: bool, mode: i32);
        /// Send the state of the group with the values of the flags and the texts of the properties of `GroupPlayback`. `repeat` is 0 off,
        /// 1 all, 2 one. The group is in a group with the role "member".
        #[allow(clippy::too_many_arguments)]
        fn group_feed_flags(
            joining: bool,
            reconnecting: bool,
            available: bool,
            can_control: bool,
            muted: bool,
            latency_offset_ms: i32,
            other_server_suspected: bool,
            shuffle: bool,
            repeat: i32,
            group_name: &str,
            join_key: &str,
        );
        /// Send the state of the group with its lists, as the core does. `members` has the rows "memberId|name", `queue` has the rows
        /// "itemId|songId|title|artist|album|addedBy|durationMs", and `suggestions` has the rows "suggestionId|memberId|memberName|songId|
        /// title|artist|album". `self_id`, `current`, and `upcoming` are the member id of this device, the current item, and the upcoming item.
        fn group_feed_lists(
            self_id: u32,
            current: u64,
            upcoming: u64,
            members: Vec<String>,
            queue: Vec<String>,
            suggestions: Vec<String>,
        );
        /// Send an event of the group, as the core does. `kind` names the event. `first` and `second` are the texts, `number` is the
        /// number of the enum or the count. The kinds: "memberJoined" (first: name), "memberLeft" (first), "suggestionAdded" (first: member,
        /// second: title), "suggestionResolved" (first: member, second: title, number: 1 accepted, 2 rejected, 3 withdrawn), "notice"
        /// (first: member, number: action 1 to 6), "songSkipped" (first: id, second: title), "commandRefused" (first: winner name, number:
        /// result), "unavailable", "suggested" (number: count), "reconnected", "sessionEnded" (number: reason), "joinFailed" (number: reason).
        /// Returns false for an unknown kind.
        fn group_feed_event(kind: &str, first: &str, second: &str, number: i32) -> bool;

        /// Queue code helpers for tests (`flutterplay_queue::QueueCode`).
        fn queue_code_encode(ids: Vec<String>) -> String;
        fn queue_code_decode_ok(text: &str) -> bool;
        fn queue_code_decode_name(text: &str) -> String;
        fn queue_code_decode_ids(text: &str) -> Vec<String>;
        fn queue_code_crc32(bytes: &[u8]) -> u32;
        fn queue_code_max_file_bytes() -> usize;

        /// Theme colour helpers for tests (`flutterplay_theme`).
        fn theme_contrast_ratio(first: u32, second: u32) -> f64;
        fn theme_hct_hue(rgb: u32) -> f64;
        fn theme_hct_chroma(rgb: u32) -> f64;
        fn theme_palette_light_colours(source: u32) -> Vec<u32>;
        fn theme_palette_dark_colours(source: u32) -> Vec<u32>;
        fn theme_palette_disabled_fade(source: u32, dark: bool) -> f64;

        /// An independent Rust core instance for group peer tests.
        type TestGroupPeer;

        fn new_test_group_peer(data_dir: &str, cache_dir: &str) -> Box<TestGroupPeer>;
        fn connect_to_server(self: &TestGroupPeer, url: &str, user: &str, password: &str);
        fn is_ready(self: &TestGroupPeer) -> bool;
        fn host(
            self: &TestGroupPeer,
            group_name: &str,
            display_name: &str,
            mode: i32,
            port: u16,
        ) -> bool;
        fn join(self: &TestGroupPeer, address: &str, port: u16, key: &str, name: &str);
        fn leave(self: &TestGroupPeer);
        fn set_mode(self: &TestGroupPeer, mode: i32);
        fn kick(self: &TestGroupPeer, member_id: u32);
        fn add_song(
            self: &TestGroupPeer,
            id: &str,
            title: &str,
            artist: &str,
            album: &str,
            cover_art_id: &str,
            duration_ms: i64,
        );
        fn suggest_song(
            self: &TestGroupPeer,
            id: &str,
            title: &str,
            artist: &str,
            album: &str,
            duration_ms: i64,
        );
        fn play_item(self: &TestGroupPeer, item_id: u64);
        fn play_album(self: &TestGroupPeer, album_id: &str, start: usize);
        fn in_group(self: &TestGroupPeer) -> bool;
        fn port(self: &TestGroupPeer) -> u16;
        fn join_key(self: &TestGroupPeer) -> String;
        fn group_name(self: &TestGroupPeer) -> String;
        fn mode(self: &TestGroupPeer) -> i32;
        fn member_count(self: &TestGroupPeer) -> usize;
        fn member_id_at(self: &TestGroupPeer, row: usize) -> u32;
        fn member_name_at(self: &TestGroupPeer, row: usize) -> String;
        fn queue_count(self: &TestGroupPeer) -> usize;
        fn queue_item_id_at(self: &TestGroupPeer, row: usize) -> u64;
        fn suggestion_count(self: &TestGroupPeer) -> usize;
        fn current_song_id(self: &TestGroupPeer) -> String;
        fn current_song_title(self: &TestGroupPeer) -> String;
        fn current_song_artist(self: &TestGroupPeer) -> String;
        fn current_song_album(self: &TestGroupPeer) -> String;
        fn shuffle(self: &TestGroupPeer) -> bool;
        fn repeat(self: &TestGroupPeer) -> i32;
        fn playing(self: &TestGroupPeer) -> bool;
        fn volume(self: &TestGroupPeer) -> i32;
        fn queue_song_id_at(self: &TestGroupPeer, row: usize) -> String;
        fn take_ended_errors(self: &TestGroupPeer) -> Vec<i32>;
        fn take_rotated_keys(self: &TestGroupPeer) -> Vec<String>;
    }
}

fn group_song_of(
    song_id: &str,
    title: &str,
    artist: &str,
    album: &str,
    duration: &str,
) -> flutterplay_core::GroupSong {
    flutterplay_core::GroupSong {
        song_id: song_id.to_owned(),
        title: title.to_owned(),
        artist: artist.to_owned(),
        album: album.to_owned(),
        duration_ms: duration.parse().unwrap_or(0),
    }
}

fn group_feed_lists(
    self_id: u32,
    current: u64,
    upcoming: u64,
    members: Vec<String>,
    queue: Vec<String>,
    suggestions: Vec<String>,
) {
    let fields = |row: &String| row.split('|').map(str::to_owned).collect::<Vec<_>>();
    let members = members
        .iter()
        .filter_map(|row| {
            let parts = fields(row);
            let [id, name] = parts.as_slice() else {
                return None;
            };
            Some(flutterplay_core::GroupMember {
                member_id: id.parse().ok()?,
                name: name.clone(),
            })
        })
        .collect();
    let queue = queue
        .iter()
        .filter_map(|row| {
            let parts = fields(row);
            let [id, song, title, artist, album, added_by, duration] = parts.as_slice() else {
                return None;
            };
            Some(flutterplay_core::GroupQueueItem {
                item_id: id.parse().ok()?,
                song: group_song_of(song, title, artist, album, duration),
                added_by: added_by.clone(),
            })
        })
        .collect();
    let suggestions = suggestions
        .iter()
        .filter_map(|row| {
            let parts = fields(row);
            let [id, member_id, member_name, song, title, artist, album] = parts.as_slice() else {
                return None;
            };
            Some(flutterplay_core::GroupSuggestion {
                suggestion_id: id.parse().ok()?,
                member_id: member_id.parse().ok()?,
                member_name: member_name.clone(),
                song: group_song_of(song, title, artist, album, "0"),
            })
        })
        .collect();
    global().dispatch(&Update::Group(flutterplay_core::GroupState {
        self_id,
        current_item_id: current,
        upcoming_item_id: upcoming,
        members,
        queue,
        suggestions,
        ..flutterplay_core::GroupState::default()
    }));
}

fn group_role_of(number: i32) -> flutterplay_core::GroupRole {
    match number {
        1 => flutterplay_core::GroupRole::Host,
        2 => flutterplay_core::GroupRole::Member,
        _ => flutterplay_core::GroupRole::None,
    }
}

fn group_mode_of(number: i32) -> flutterplay_core::GroupMode {
    flutterplay_core::GroupMode::from_u8(u8::try_from(number).unwrap_or(0)).unwrap_or_default()
}

fn group_error_of(number: i32) -> flutterplay_core::GroupError {
    use flutterplay_core::GroupError as E;
    [
        E::None,
        E::WrongKey,
        E::HostFull,
        E::Kicked,
        E::SessionEnded,
        E::ConnectionLost,
        E::HandshakeTimeout,
        E::VersionMismatch,
        E::HostBusy,
        E::JoinClosed,
        E::HandshakeFailed,
        E::HostUnreachable,
    ]
    .get(usize::try_from(number).unwrap_or(usize::MAX))
    .copied()
    .unwrap_or(E::None)
}

#[allow(clippy::too_many_arguments)]
fn group_feed_flags(
    joining: bool,
    reconnecting: bool,
    available: bool,
    can_control: bool,
    muted: bool,
    latency_offset_ms: i32,
    other_server_suspected: bool,
    shuffle: bool,
    repeat: i32,
    group_name: &str,
    join_key: &str,
) {
    global().dispatch(&Update::Group(flutterplay_core::GroupState {
        role: flutterplay_core::GroupRole::Member,
        in_group: true,
        joining,
        reconnecting,
        available,
        can_control,
        muted,
        latency_offset_ms,
        other_server_suspected,
        shuffle,
        repeat: match repeat {
            1 => RepeatMode::All,
            2 => RepeatMode::One,
            _ => RepeatMode::Off,
        },
        group_name: group_name.to_owned(),
        join_key: join_key.to_owned(),
        ..flutterplay_core::GroupState::default()
    }));
}

fn group_feed_state(role: i32, in_group: bool, mode: i32) {
    global().dispatch(&Update::Group(flutterplay_core::GroupState {
        role: group_role_of(role),
        in_group,
        mode: group_mode_of(mode),
        ..flutterplay_core::GroupState::default()
    }));
}

fn group_feed_event(kind: &str, first: &str, second: &str, number: i32) -> bool {
    use flutterplay_core::{
        GroupCommandResult, GroupEvent, GroupMemberAction, GroupSong, GroupSuggestion,
        SuggestionEnd,
    };
    let suggestion = || GroupSuggestion {
        suggestion_id: 1,
        member_id: 1,
        member_name: first.to_owned(),
        song: GroupSong {
            song_id: "s1".to_owned(),
            title: second.to_owned(),
            ..GroupSong::default()
        },
    };
    let event = match kind {
        "memberJoined" => GroupEvent::MemberJoined(first.to_owned()),
        "memberLeft" => GroupEvent::MemberLeft(first.to_owned()),
        "suggestionAdded" => GroupEvent::SuggestionAdded(suggestion()),
        "suggestionResolved" => GroupEvent::SuggestionResolved {
            suggestion: suggestion(),
            end: match number {
                1 => SuggestionEnd::Accepted,
                3 => SuggestionEnd::Withdrawn,
                _ => SuggestionEnd::Rejected,
            },
        },
        "notice" => GroupEvent::MemberAction {
            member_name: first.to_owned(),
            action: GroupMemberAction::from_u8(u8::try_from(number).unwrap_or(0))
                .unwrap_or_default(),
        },
        "songSkipped" => GroupEvent::SongSkippedLocally {
            song_id: first.to_owned(),
            title: second.to_owned(),
            reason: String::new(),
        },
        "commandRefused" => GroupEvent::CommandRefused {
            reason: GroupCommandResult::from_u8(u8::try_from(number).unwrap_or(0))
                .unwrap_or_default(),
            winner_name: first.to_owned(),
        },
        "unavailable" => GroupEvent::Unavailable,
        "suggested" => GroupEvent::Suggested(usize::try_from(number).unwrap_or(0)),
        "reconnected" => GroupEvent::Reconnected,
        "sessionEnded" => GroupEvent::SessionEnded(group_error_of(number)),
        "joinFailed" => GroupEvent::JoinFailed(group_error_of(number)),
        _ => return false,
    };
    global().dispatch(&Update::GroupEvent(event));
    true
}

/// The groups of the rows of `group_feed_found`. The function drops a row that is not complete.
fn found_groups_of(rows: &[String]) -> Vec<flutterplay_core::FoundGroup> {
    rows.iter()
        .filter_map(|row| {
            let part: Vec<&str> = row.split('|').collect();
            let [
                key,
                name,
                host_name,
                addresses,
                port,
                count,
                status,
                version,
            ] = part[..]
            else {
                return None;
            };
            Some(flutterplay_core::FoundGroup {
                key: key.to_owned(),
                name: name.to_owned(),
                host_name: host_name.to_owned(),
                addresses: addresses
                    .split(';')
                    .filter_map(|address| address.parse().ok())
                    .collect(),
                port: port.parse().ok()?,
                member_count: count.parse().ok()?,
                status: match status {
                    "1" => flutterplay_core::FoundGroupStatus::VersionMismatch,
                    "2" => flutterplay_core::FoundGroupStatus::Locked,
                    _ => flutterplay_core::FoundGroupStatus::Joinable,
                },
                protocol_version: version.parse().ok()?,
            })
        })
        .collect()
}

fn group_feed_found(rows: Vec<String>) {
    global().dispatch(&Update::GroupsFound(found_groups_of(&rows)));
}

/// The queue as the views know it, kept here so that the test hooks can give the right entry ids to the player state.
static QUEUE_MIRROR: Mutex<Vec<QueueEntry>> = Mutex::new(Vec::new());
static NEXT_ENTRY_ID: AtomicU64 = AtomicU64::new(1);

/// The entries of a spec: a list of song ids separated by commas. An id may have a length after a colon ("s1:200000"), in milliseconds.
fn entries_of(spec: &str) -> Vec<QueueEntry> {
    spec.split(',')
        .filter(|item| !item.is_empty())
        .map(|item| {
            let (id, duration_ms) = match item.split_once(':') {
                Some((id, ms)) => (id, ms.parse().unwrap_or(0)),
                None => (item, 0),
            };
            QueueEntry {
                id: NEXT_ENTRY_ID.fetch_add(1, Ordering::Relaxed),
                song: Song {
                    id: id.to_owned(),
                    title: format!("Title {id}"),
                    duration_ms,
                    ..Song::default()
                },
            }
        })
        .collect()
}

/// Send a diff to the views, and keep the mirror of the queue in step with it.
fn send_queue_diff(diff: ListDiff<QueueEntry>) {
    let mut mirror = lock(&QUEUE_MIRROR);
    diff.clone().apply(&mut mirror);
    drop(mirror);
    global().dispatch(&Update::Queue(diff));
}

fn play_queue_feed_reset(spec: &str) {
    send_queue_diff(ListDiff::Reset(entries_of(spec)));
}

fn play_queue_feed_insert(at: i32, spec: &str) {
    let items = entries_of(spec);
    if at >= 0 && !items.is_empty() {
        send_queue_diff(ListDiff::Insert {
            at: at as usize,
            items,
        });
    }
}

fn play_queue_feed_remove(at: i32, count: i32) {
    if at >= 0 && count > 0 {
        send_queue_diff(ListDiff::Remove {
            at: at as usize,
            count: count as usize,
        });
    }
}

fn play_queue_feed_move(from: i32, to: i32, count: i32) {
    if from >= 0 && to >= 0 && count > 0 {
        send_queue_diff(ListDiff::Move {
            from: from as usize,
            to: to as usize,
            count: count as usize,
        });
    }
}

/// The play order of the queue: the rows of the spec, in order, as the entry ids of the queue (see `Update::QueueOrder`).
fn play_queue_feed_order(rows: &str) {
    let ids: Vec<u64> = {
        let mirror = lock(&QUEUE_MIRROR);
        rows.split(',')
            .filter_map(|row| row.parse::<usize>().ok())
            .filter_map(|row| mirror.get(row).map(|entry| entry.id))
            .collect()
    };
    global().dispatch(&Update::QueueOrder(ids));
}

/// The full play order of the queue, as row indices (prefix `!` for unplayable, for example `"2,0,!3,1"`).
fn play_queue_feed_play_order(rows: &str) {
    let order: Vec<PlayOrderEntry> = {
        let mirror = lock(&QUEUE_MIRROR);
        rows.split(',')
            .filter(|token| !token.is_empty())
            .filter_map(|token| {
                let (row_str, playable) = match token.strip_prefix('!') {
                    Some(rest) => (rest, false),
                    None => (token, true),
                };
                let row = row_str.parse::<usize>().ok()?;
                let entry = mirror.get(row)?;
                Some(PlayOrderEntry {
                    id: entry.id,
                    playable,
                })
            })
            .collect()
    };
    global().dispatch(&Update::PlayOrder(order));
}

fn play_queue_feed_change(at: i32, rating: i32, starred_at: &str) {
    let current = lock(&QUEUE_MIRROR).get(at.max(0) as usize).cloned();
    let Some(mut entry) = current.filter(|_| at >= 0) else {
        return;
    };
    entry.song.rating = rating;
    entry.song.starred_at = starred_at.to_owned();
    send_queue_diff(ListDiff::Change {
        at: at as usize,
        item: entry,
    });
}

#[allow(clippy::too_many_arguments)]
fn playback_feed_state(
    playing: bool,
    song_id: &str,
    position_ms: i64,
    duration_ms: i64,
    volume: i32,
    speed: f64,
    has_next: bool,
    speed_locked: bool,
    pitch_correction: bool,
) {
    let song = (!song_id.is_empty()).then(|| Song {
        id: song_id.to_owned(),
        title: format!("Title {song_id}"),
        ..Song::default()
    });
    global().dispatch(&Update::Player(PlayerState {
        playing,
        song,
        position_ms,
        duration_ms,
        volume,
        speed,
        has_next,
        speed_locked,
        pitch_correction,
        ..PlayerState::default()
    }));
}

/// The receiver of the commands of a test controller (see `PlaybackController::record_commands`).
pub(crate) fn recorded_commands_receiver()
-> &'static Mutex<Option<std::sync::mpsc::Receiver<flutterplay_core::Command>>> {
    static RECEIVER: Mutex<Option<std::sync::mpsc::Receiver<flutterplay_core::Command>>> =
        Mutex::new(None);
    &RECEIVER
}

fn playback_commands() -> String {
    let guard = lock(recorded_commands_receiver());
    let Some(receiver) = guard.as_ref() else {
        return String::new();
    };
    receiver
        .try_iter()
        .map(|command| format!("{command:?}"))
        .collect::<Vec<_>>()
        .join(" | ")
}

fn playback_feed_modes(
    stop_after_current: bool,
    shuffle_style: i32,
    auto_continue: bool,
    repeat_count: i32,
) {
    let shuffle_style = match shuffle_style {
        1 => ShuffleStyle::ByAlbum,
        2 => ShuffleStyle::Weighted,
        _ => ShuffleStyle::Random,
    };
    global().dispatch(&Update::Player(PlayerState {
        stop_after_current,
        shuffle_style,
        auto_continue,
        repeat_count,
        ..PlayerState::default()
    }));
}

fn playback_feed_stream(codec: &str, bit_rate: i32, sample_rate: i32, channels: i32) {
    global().dispatch(&Update::StreamInfo(flutterplay_platform::StreamInfo {
        codec: codec.to_owned(),
        bit_rate,
        sample_rate,
        channels,
    }));
}

#[allow(clippy::too_many_arguments)]
fn discord_feed_song(
    id: &str,
    title: &str,
    artist: &str,
    album: &str,
    genre: &str,
    year: i32,
    track_number: i32,
    duration_ms: i64,
    speed: f64,
    playing: bool,
    position_ms: i64,
) {
    let song = (!id.is_empty()).then(|| Song {
        id: id.to_owned(),
        title: title.to_owned(),
        artist_name: artist.to_owned(),
        album_name: album.to_owned(),
        genre: genre.to_owned(),
        year,
        track_number,
        duration_ms,
        ..Song::default()
    });
    global().dispatch(&Update::Player(PlayerState {
        song,
        current_entry_id: u64::from(!id.is_empty()),
        duration_ms,
        speed,
        playing,
        position_ms,
        ..PlayerState::default()
    }));
}

fn discord_feed_event(kind: &str, value: f64) {
    match kind {
        "playBegan" => global().dispatch(&Update::PlayBegan(Song::default())),
        "playEnded" => global().dispatch(&Update::PlayEnded),
        "seeked" => global().dispatch(&Update::Seeked(value as i64)),
        "engineSpeedChanged" => global().dispatch(&Update::EngineSpeedChanged(value)),
        _ => {}
    }
}

fn play_queue_feed_player(index: i32, shuffle: bool, repeat: i32) {
    let mirror = lock(&QUEUE_MIRROR);
    let queue_index = usize::try_from(index)
        .ok()
        .filter(|row| *row < mirror.len());
    let current_entry_id = queue_index.map_or(0, |row| mirror[row].id);
    let repeat = match repeat {
        1 => RepeatMode::All,
        2 => RepeatMode::One,
        _ => RepeatMode::Off,
    };
    drop(mirror);
    global().dispatch(&Update::Player(PlayerState {
        queue_index,
        current_entry_id,
        shuffle,
        repeat,
        ..PlayerState::default()
    }));
}

#[derive(Default)]
struct WalletState {
    passwords: Mutex<BTreeMap<String, String>>,
    failure: Mutex<String>,
    silent: AtomicBool,
}

/// The wallet of a test. The core holds a clone of the inner state: the test reads the passwords after the core wrote them.
#[derive(Default)]
pub struct TestWallet {
    state: Arc<WalletState>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn new_test_wallet() -> Box<TestWallet> {
    Box::default()
}

impl TestWallet {
    fn password_count(&self) -> usize {
        lock(&self.state.passwords).len()
    }

    fn first_password(&self) -> String {
        lock(&self.state.passwords)
            .values()
            .next()
            .cloned()
            .unwrap_or_default()
    }

    fn first_key(&self) -> String {
        lock(&self.state.passwords)
            .keys()
            .next()
            .cloned()
            .unwrap_or_default()
    }

    fn set_password(&self, key: &str, password: &str) {
        lock(&self.state.passwords).insert(key.to_owned(), password.to_owned());
    }

    fn clear(&self) {
        lock(&self.state.passwords).clear();
    }

    fn set_failure(&self, text: &str) {
        *lock(&self.state.failure) = text.to_owned();
    }

    fn set_silent(&self, silent: bool) {
        self.state.silent.store(silent, Ordering::SeqCst);
    }
}

struct WalletStore(Arc<WalletState>);

impl WalletStore {
    /// The answer of a call. A silent wallet never answers. A failure wins over the content.
    fn answer<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut BTreeMap<String, String>) -> T + Send + 'static,
    ) -> BoxFuture<Result<T, SecretError>> {
        let state = Arc::clone(&self.0);
        Box::pin(async move {
            if state.silent.load(Ordering::SeqCst) {
                std::future::pending::<()>().await;
            }
            let failure = lock(&state.failure).clone();
            if !failure.is_empty() {
                return Err(SecretError::new(failure));
            }
            Ok(work(&mut lock(&state.passwords)))
        })
    }
}

impl SecretStore for WalletStore {
    fn get(&self, key: &str) -> BoxFuture<Result<Option<String>, SecretError>> {
        let key = key.to_owned();
        self.answer(move |passwords| passwords.get(&key).cloned())
    }

    fn put(&self, key: &str, secret: &str) -> BoxFuture<Result<(), SecretError>> {
        let (key, secret) = (key.to_owned(), secret.to_owned());
        self.answer(move |passwords| {
            passwords.insert(key, secret);
        })
    }

    fn delete(&self, key: &str) -> BoxFuture<Result<(), SecretError>> {
        let key = key.to_owned();
        self.answer(move |passwords| {
            passwords.remove(&key);
        })
    }
}

/// The directories of a test. The test owns them and removes them.
struct TestPaths {
    data: String,
    cache: String,
}

impl Paths for TestPaths {
    fn data_dir(&self) -> String {
        self.data.clone()
    }

    fn cache_dir(&self) -> String {
        self.cache.clone()
    }

    fn config_dir(&self) -> String {
        format!("{}/config", self.cache)
    }

    fn download_dir(&self) -> String {
        format!("{}/downloads", self.cache)
    }
}

fn prepare_test_app(data_dir: &str, cache_dir: &str, wallet: &TestWallet) {
    prepare_with_player(
        data_dir,
        cache_dir,
        wallet,
        Box::new(|_events| Arc::new(SilentPlayer)),
        None,
    );
}

fn prepare_test_app_null_audio(data_dir: &str, cache_dir: &str, wallet: &TestWallet) {
    prepare_with_player(
        data_dir,
        cache_dir,
        wallet,
        null_audio_factory(),
        Some(null_audio_factory()),
    );
}

/// The player of the application with the null audio output. A player that cannot start is replaced by a silent player.
fn null_audio_factory() -> PlayerFactory {
    Box::new(
        |events| match flutterplay_mpv::MpvAudioPlayer::new(&null_audio_options(), events) {
            Ok(player) => Arc::new(player),
            Err(error) => {
                eprintln!("The audio player cannot start: {error}");
                Arc::new(SilentPlayer)
            }
        },
    )
}

fn null_audio_options() -> flutterplay_mpv::Options {
    flutterplay_mpv::Options {
        audio_output: "null".to_owned(),
        ..flutterplay_mpv::Options::default()
    }
}

fn prepare_test_app_scripted(data_dir: &str, cache_dir: &str, wallet: &TestWallet) {
    prepare_with_player(
        data_dir,
        cache_dir,
        wallet,
        scripted_player::factory(),
        Some(scripted_player::secondary_factory()),
    );
}

fn scripted_finish_song() {
    scripted_player::finish_song();
}

fn scripted_fail_song(text: &str) {
    scripted_player::fail_song(text);
}

fn scripted_set_position(position_ms: i64) {
    scripted_player::set_position(position_ms.max(0) as u64);
}

fn scripted_set_duration(duration_ms: i64) {
    scripted_player::set_duration(duration_ms);
}

fn scripted_current_url() -> String {
    scripted_player::current_url()
}

fn scripted_url_log() -> Vec<String> {
    scripted_player::url_log()
}

fn scripted_url_log_clear() {
    scripted_player::url_log_clear();
}

type BrowserListener = Arc<dyn Fn(flutterplay_platform::DiscoveryEvent) + Send + Sync>;

/// The discovery of the test platform. It finds only the groups that the test gives it (`group_browser_find`), and it announces nothing.
#[derive(Default)]
struct TestBrowser {
    listener: Mutex<Option<BrowserListener>>,
    starts: std::sync::atomic::AtomicI32,
    running: AtomicBool,
}

impl flutterplay_platform::DiscoveryBrowser for TestBrowser {
    fn start(&self) -> bool {
        self.starts.fetch_add(1, Ordering::SeqCst);
        self.running.store(true, Ordering::SeqCst);
        true
    }

    fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }

    fn set_listener(&self, listener: Option<BrowserListener>) {
        *lock(&self.listener) = listener;
    }
}

struct TestPublisher;

impl flutterplay_platform::DiscoveryPublisher for TestPublisher {
    fn publish(&self, _: &str, _: u16, _: &BTreeMap<String, Vec<u8>>) {}
    fn set_text(&self, _: &BTreeMap<String, Vec<u8>>) {}
    fn stop(&self) {}
    fn set_listener(&self, _: Option<Arc<dyn Fn(bool) + Send + Sync>>) {}
}

static TEST_BROWSER: Mutex<Option<Arc<TestBrowser>>> = Mutex::new(None);

/// The group of the test platform: the real clock and the transport on localhost (the core runs it), and a fake discovery.
fn test_group_platform() -> flutterplay_core::GroupPlatform {
    let browser = Arc::new(TestBrowser::default());
    *lock(&TEST_BROWSER) = Some(Arc::clone(&browser));
    flutterplay_core::GroupPlatform {
        clock: Arc::new(flutterplay_platform_linux::discovery::MonotonicRawClock),
        publisher: Some(Arc::new(TestPublisher)),
        browser: Some(browser),
    }
}

fn group_browser_send(event: flutterplay_platform::DiscoveryEvent) -> bool {
    let browser = lock(&TEST_BROWSER).clone();
    let listener = browser.and_then(|browser| lock(&browser.listener).clone());
    listener.map(|listener| listener(event)).is_some()
}

fn group_browser_find(row: &str) -> bool {
    let part: Vec<&str> = row.split('|').collect();
    let version = match part.len() {
        7 => flutterplay_group_discovery::RECORD_VERSION,
        8 => match part[7].parse() {
            Ok(version) => version,
            Err(_) => return false,
        },
        _ => return false,
    };
    let [key, name, host_name, address, port, members, locked, ..] = part[..] else {
        return false;
    };
    let record = flutterplay_group_discovery::GroupRecord {
        version,
        name: name.to_owned(),
        group_id: key.as_bytes().to_vec(),
        member_count: members.parse().unwrap_or(1),
        locked: locked == "1",
    };
    let (Some(txt), Ok(address), Ok(port)) = (
        flutterplay_group_discovery::to_txt(&record),
        address.parse(),
        port.parse(),
    ) else {
        return false;
    };
    group_browser_send(flutterplay_platform::DiscoveryEvent::ServiceResolved(
        flutterplay_platform::DiscoveredService {
            key: key.to_owned(),
            host_name: host_name.to_owned(),
            addresses: vec![address],
            port,
            txt,
        },
    ))
}

fn group_browser_remove(key: &str) {
    group_browser_send(flutterplay_platform::DiscoveryEvent::ServiceRemoved(
        key.to_owned(),
    ));
}

fn group_browser_running() -> bool {
    lock(&TEST_BROWSER)
        .as_ref()
        .is_some_and(|browser| browser.running.load(Ordering::SeqCst))
}

fn group_browser_starts() -> i32 {
    lock(&TEST_BROWSER)
        .as_ref()
        .map_or(0, |browser| browser.starts.swap(0, Ordering::SeqCst))
}

fn scripted_analysis_enabled() -> bool {
    scripted_player::analysis_enabled()
}

fn scripted_secondary_analysis_enabled() -> bool {
    scripted_player::secondary_analysis_enabled()
}

fn scripted_analysis_requests() -> usize {
    scripted_player::analysis_requests()
}

/// The measurement of the core. False without a running core.
fn core_analysis_enabled() -> bool {
    runtime::core().is_some_and(|core| core.analysis_enabled())
}

fn scripted_push_levels(band: usize, db: f32, minimum: f32, maximum: f32) {
    scripted_player::push_levels(band, db, minimum, maximum);
}

fn prepare_with_player(
    data_dir: &str,
    cache_dir: &str,
    wallet: &TestWallet,
    player: PlayerFactory,
    secondary: Option<PlayerFactory>,
) {
    crate::equalizer::forget_last_core();
    crate::replay_gain::forget_last_core();
    *lock(&DATA_DIR) = Some(PathBuf::from(data_dir));
    runtime::prepare(
        CoreConfig {
            #[cfg(feature = "test-hooks")]
            write_timings: write_timings_for_test(),
            #[cfg(feature = "test-hooks")]
            lrclib_address: lrclib_address_for_test(),
            #[cfg(feature = "test-hooks")]
            offline_hooks: offline_hooks_for_test(),
            ..CoreConfig::default()
        },
        Platform {
            tracker_clock: scrobble_test_clock(),
            sleep_clock: scrobble_test_clock(),
            paths: Arc::new(TestPaths {
                data: data_dir.to_owned(),
                cache: cache_dir.to_owned(),
            }),
            secrets: Arc::new(WalletStore(Arc::clone(&wallet.state))),
            player,
            secondary_player: secondary,
            transport: None,
            group: Some(test_group_platform()),
        },
    );
}

/// The data folder of the test application. The core writes the library of the profile in `<data>/<profile id>/library.sqlite`.
static DATA_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The library file of the connected profile: the only folder under the data folder that has a library file.
fn library_file() -> Option<PathBuf> {
    let data = lock(&DATA_DIR).clone()?;
    std::fs::read_dir(data)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path().join("library.sqlite"))
        .find(|path| path.is_file())
}

/// A second connection to the library file of the profile. SQLite in WAL mode lets it write while the core reads.
fn open_library() -> Option<LibraryStore> {
    let mut store = LibraryStore::new();
    store.open(library_file()?).ok()?;
    Some(store)
}

/// The song of the number, as the C++ tests make it (`makeSong`).
fn test_song(number: i32, album_id: &str, starred: bool, rating: i32) -> Song {
    Song {
        id: format!("s{number:04}"),
        title: format!("Title {number:04}"),
        album_id: album_id.to_owned(),
        album_name: "Album".to_owned(),
        artist_name: "Artist".to_owned(),
        track_number: number,
        duration_ms: 1000 * i64::from(number),
        starred_at: if starred {
            "T".to_owned()
        } else {
            String::new()
        },
        rating,
        ..Song::default()
    }
}

fn library_prune() -> bool {
    let Some(mut store) = open_library() else {
        return false;
    };
    store
        .next_generation()
        .and_then(|generation| store.prune(generation))
        .is_ok()
}

fn library_seed_songs(first: i32, count: i32, album_id: &str, starred: bool) -> bool {
    let Some(mut store) = open_library() else {
        return false;
    };
    let songs: Vec<Song> = (first..first + count)
        .map(|number| test_song(number, album_id, starred, 0))
        .collect();
    store
        .next_generation()
        .and_then(|generation| store.upsert_songs(&songs, generation))
        .is_ok()
}

fn library_seed_song(number: i32, album_id: &str, starred: bool, rating: i32) -> bool {
    let Some(mut store) = open_library() else {
        return false;
    };
    let songs = [test_song(number, album_id, starred, rating)];
    store
        .next_generation()
        .and_then(|generation| store.upsert_songs(&songs, generation))
        .is_ok()
}

fn library_seed_custom_song(
    id: &str,
    title: &str,
    artist: &str,
    album: &str,
    cover_art_id: &str,
) -> bool {
    let Some(mut store) = open_library() else {
        return false;
    };
    let songs = [Song {
        id: id.to_owned(),
        title: title.to_owned(),
        artist_name: artist.to_owned(),
        album_name: album.to_owned(),
        cover_art_id: cover_art_id.to_owned(),
        duration_ms: 20_000,
        ..Song::default()
    }];
    store
        .next_generation()
        .and_then(|generation| store.upsert_songs(&songs, generation))
        .is_ok()
}

fn library_seed_song_bit_rate(song_id: &str, bit_rate: i32) -> bool {
    let Some(mut store) = open_library() else {
        return false;
    };
    let Ok(mut songs) = store.songs_by_ids(&[song_id.to_owned()]) else {
        return false;
    };
    let Some(mut song) = songs.pop() else {
        return false;
    };
    song.bit_rate = bit_rate;
    store
        .next_generation()
        .and_then(|generation| store.upsert_songs(&[song], generation))
        .is_ok()
}

fn library_seed_album_blue() -> bool {
    let Some(mut store) = open_library() else {
        return false;
    };
    let albums = [Album {
        id: "a1".to_owned(),
        name: "Blue".to_owned(),
        ..Album::default()
    }];
    store
        .next_generation()
        .and_then(|generation| store.upsert_albums(&albums, generation))
        .is_ok()
}

fn library_seed_playlists() -> bool {
    let Some(mut store) = open_library() else {
        return false;
    };
    let playlists = [
        Playlist {
            id: "p1".to_owned(),
            name: "Own".to_owned(),
            owner: "ann".to_owned(),
            ..Playlist::default()
        },
        Playlist {
            id: "p2".to_owned(),
            name: "Shared".to_owned(),
            owner: "bob".to_owned(),
            ..Playlist::default()
        },
    ];
    store.replace_playlists(&playlists).is_ok()
}

fn library_notify() -> bool {
    let Some(core) = runtime::core() else {
        return false;
    };
    core.send(Command::NotifyLibraryChanged);
    true
}

fn library_clear_plays() -> bool {
    let Some(core) = runtime::core() else {
        return false;
    };
    core.send(Command::ClearPlays);
    true
}

fn stop_test_app() {
    let (finished, done) = std::sync::mpsc::channel::<()>();
    let handle = std::thread::spawn(move || {
        runtime::shutdown();
        let _ = finished.send(());
    });
    while matches!(done.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)) {
        crate::scrobbler::run_event_loop_briefly();
    }
    let _ = handle.join();
}

fn test_song_count() -> i32 {
    let Some(core) = runtime::core() else {
        return -1;
    };
    let Ok(waiter) = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    else {
        return -1;
    };
    let page = waiter.block_on(core.songs(
        LibraryQuery::default(),
        PageRequest {
            offset: 0,
            limit: 1,
        },
    ));
    page.map_or(-1, |page| page.total_count)
}

/// Write the album list of `kind` in the cache again, with the time `fetched_at_ms`. The albums stay the same.
fn home_list_age(kind: &str, fetched_at_ms: i64) -> bool {
    let Some(store) = open_library() else {
        return false;
    };
    let Ok(list) = HomeListStore::new(&store).load(kind) else {
        return false;
    };
    HomeListStore::new(&store)
        .save(kind, &list.albums, fetched_at_ms)
        .is_ok()
}

fn home_list_count(kind: &str) -> i32 {
    let Some(store) = open_library() else {
        return -1;
    };
    HomeListStore::new(&store)
        .load(kind)
        .map_or(-1, |list| list.albums.len() as i32)
}

/// Set the time of the cached information about an artist. Only the time changes: the row keeps its text and its similar artists.
fn artist_info_age(artist_id: &str, fetched_at_ms: i64) -> bool {
    let Some(store) = open_library() else {
        return false;
    };
    let Ok(connection) = store.connection() else {
        return false;
    };
    connection
        .execute(
            "UPDATE artist_info SET fetched_at = ?1 WHERE artist_id = ?2",
            (fetched_at_ms, artist_id),
        )
        .is_ok()
}

fn listening_clock_set(now_ms: i64) {
    crate::listening_stats::set_test_clock(if now_ms < 0 { None } else { Some(now_ms) });
}

#[allow(clippy::too_many_arguments)]
fn history_add_play(
    song_id: &str,
    title: &str,
    artist_id: &str,
    artist_name: &str,
    album_id: &str,
    album_name: &str,
    duration_ms: i64,
    played_at_ms: i64,
) -> bool {
    let Some(store) = open_library() else {
        return false;
    };
    let song = Song {
        id: song_id.to_string(),
        title: title.to_string(),
        artist_id: artist_id.to_string(),
        artist_name: artist_name.to_string(),
        album_id: album_id.to_string(),
        album_name: album_name.to_string(),
        duration_ms,
        ..Song::default()
    };
    PlayHistoryStore::new(&store)
        .add(&song, played_at_ms)
        .is_ok()
}

fn library_refresh() -> bool {
    let Some(core) = runtime::core() else {
        return false;
    };
    core.send(Command::Refresh { force: false });
    true
}

/// The song of the library cache, as the glue makes a Song value (with the ReplayGain values).
fn library_song(song_id: &str) -> QVariant {
    let Some(store) = open_library() else {
        return QVariant::default();
    };
    store
        .songs_by_ids(&[song_id.to_string()])
        .ok()
        .and_then(|songs| songs.into_iter().next())
        .map_or_else(QVariant::default, |song| song_variant_of(&song))
}

/// The star text of an item of the library cache. Empty when the cache cannot be read or the item is not starred.
fn library_starred_at(kind: i32, id: &str) -> String {
    let kind = match kind {
        1 => flutterplay_types::ItemKind::Album,
        2 => flutterplay_types::ItemKind::Artist,
        _ => flutterplay_types::ItemKind::Song,
    };
    open_library()
        .and_then(|store| store.starred_at(kind, id).ok())
        .unwrap_or_default()
}

/// The ids of the songs of a playlist in the library cache, in order, separated by new lines. Empty when there are none.
fn library_playlist_songs(playlist_id: &str) -> String {
    open_library()
        .and_then(|store| store.playlist_song_ids(playlist_id).ok())
        .unwrap_or_default()
        .join("\n")
}

/// Send `DeleteBookmark` to the core. Returns false without a running core.
fn delete_bookmark_for_test(song_id: &str) -> bool {
    let Some(core) = runtime::core() else {
        return false;
    };
    core.send(Command::DeleteBookmark {
        song_id: song_id.to_owned(),
    });
    true
}

/// The rating of a song of the library cache. 0 when the cache cannot be read.
fn library_rating(song_id: &str) -> i32 {
    open_library()
        .and_then(|store| store.song_rating(song_id).ok())
        .unwrap_or(0)
}

/// Star a song through the core command Star. The core writes the star and raises LibraryChanged.
fn library_star_song(song_id: &str) -> bool {
    let Some(core) = runtime::core() else {
        return false;
    };
    core.send(Command::Star {
        kind: ItemKind::Song,
        id: song_id.to_string(),
    });
    true
}

fn equalizer_core_is(enabled: bool, auto_headroom: bool, preamp_db: f64, gains_db: &[f64]) -> bool {
    let Some(settings) = crate::equalizer::last_core_settings() else {
        return false;
    };
    settings.enabled == enabled
        && settings.auto_headroom == auto_headroom
        && settings.preamp_db == preamp_db
        && settings.gains_db.len() == gains_db.len()
        && settings.gains_db.iter().zip(gains_db).all(|(a, b)| a == b)
}

fn replay_gain_core_is(
    mode: i32,
    preamp_db: f64,
    fallback_db: f64,
    prevent_clipping: bool,
) -> bool {
    let Some(settings) = crate::replay_gain::last_core_settings() else {
        return false;
    };
    flutterplay_desktop_logic::replay_gain::mode_number(settings.mode) == mode
        && settings.preamp_db == preamp_db
        && settings.fallback_db == fallback_db
        && settings.prevent_clipping == prevent_clipping
}

fn secondary_equalizer_is(enabled: bool, preamp_db: f64, gains_db: &[f64]) -> bool {
    crate::scripted_player::secondary_equalizer_is(enabled, preamp_db, gains_db)
}

/// The clock of the scrobbling tests. It is the real clock until a test turns the fake clock on. The fake clock stands still until a
/// test moves it.
struct ScrobbleTestClock {
    real: TrackerClockHandle,
}

static FAKE_CLOCK_ON: AtomicBool = AtomicBool::new(false);
static FAKE_MONOTONIC_MS: AtomicI64 = AtomicI64::new(0);
static FAKE_EPOCH_MS: AtomicI64 = AtomicI64::new(0);
const FAKE_START_MONOTONIC_MS: i64 = 1000;
const FAKE_START_EPOCH_MS: i64 = 1_700_000_000_000;

impl TrackerClock for ScrobbleTestClock {
    fn monotonic_ms(&self) -> i64 {
        if FAKE_CLOCK_ON.load(Ordering::SeqCst) {
            FAKE_MONOTONIC_MS.load(Ordering::SeqCst)
        } else {
            self.real.monotonic_ms()
        }
    }

    fn epoch_ms(&self) -> i64 {
        if FAKE_CLOCK_ON.load(Ordering::SeqCst) {
            FAKE_EPOCH_MS.load(Ordering::SeqCst)
        } else {
            self.real.epoch_ms()
        }
    }
}

fn scrobble_test_clock() -> TrackerClockHandle {
    Arc::new(ScrobbleTestClock {
        real: flutterplay_core::system_tracker_clock(),
    })
}

fn scrobble_clock_fake(on: bool) {
    if on {
        FAKE_MONOTONIC_MS.store(FAKE_START_MONOTONIC_MS, Ordering::SeqCst);
        FAKE_EPOCH_MS.store(FAKE_START_EPOCH_MS, Ordering::SeqCst);
    }
    FAKE_CLOCK_ON.store(on, Ordering::SeqCst);
}

/// The write queue timings that the next start uses. None keeps the product values.
#[cfg(feature = "test-hooks")]
static WRITE_TIMINGS: Mutex<Option<WriteTimings>> = Mutex::new(None);

/// Set the write queue timings of the next start. A value of 0 or less keeps the product value.
#[cfg(feature = "test-hooks")]
fn write_queue_timings(retry_delay_ms: i64, gap_ms: i64) {
    let defaults = WriteTimings::default();
    let positive = |value: i64| u64::try_from(value).ok().filter(|value| *value > 0);
    *lock(&WRITE_TIMINGS) = Some(WriteTimings {
        retry_delay_ms: positive(retry_delay_ms).unwrap_or(defaults.retry_delay_ms),
        gap_ms: positive(gap_ms).unwrap_or(defaults.gap_ms),
    });
}

#[cfg(not(feature = "test-hooks"))]
fn write_queue_timings(_retry_delay_ms: i64, _gap_ms: i64) {}

/// The path of the cache file of a cover for a size. Empty when no server is set up.
fn cover_cache_path(cover_art_id: &str, size: i32) -> String {
    runtime::core()
        .and_then(|core| core.cover_cache_path(cover_art_id, size))
        .unwrap_or_default()
}

/// The address of lrclib.net for the next start. None keeps the closed port (see `lrclib_address_for_test`).
static LRCLIB_ADDRESS: Mutex<Option<String>> = Mutex::new(None);

/// Set the address of lrclib.net for the next start of the test application. An empty text keeps the closed port.
fn lyrics_lrclib_address(address: &str) {
    *lock(&LRCLIB_ADDRESS) = (!address.is_empty()).then(|| address.to_owned());
}

/// The address of lrclib.net for the test application. The closed port has no service, so a lookup of a test fails and never
/// reaches the internet.
#[cfg(feature = "test-hooks")]
fn lrclib_address_for_test() -> Option<String> {
    Some(
        lock(&LRCLIB_ADDRESS)
            .clone()
            .unwrap_or_else(|| "http://127.0.0.1:9".to_owned()),
    )
}

#[cfg(feature = "test-hooks")]
fn write_timings_for_test() -> WriteTimings {
    lock(&WRITE_TIMINGS).unwrap_or_default()
}

static OFFLINE_FAST_RETRY: AtomicBool = AtomicBool::new(false);
static OFFLINE_PROBE_MS: AtomicU64 = AtomicU64::new(0);
static OFFLINE_FREE_BYTES: AtomicI64 = AtomicI64::new(-1);
static OFFLINE_SYNC_STARTS: Mutex<Option<Arc<AtomicUsize>>> = Mutex::new(None);

fn offline_test_hooks(fast_retry: bool, probe_interval_ms: i64) {
    OFFLINE_FAST_RETRY.store(fast_retry, Ordering::SeqCst);
    OFFLINE_PROBE_MS.store(probe_interval_ms.max(0) as u64, Ordering::SeqCst);
}

fn offline_test_free_bytes(bytes: i64) {
    OFFLINE_FREE_BYTES.store(bytes, Ordering::SeqCst);
}

fn offline_set_probe_interval(ms: i64) {
    if let Some(core) = runtime::core() {
        core.send(Command::SetOfflineProbeInterval(ms.max(0) as u64));
    }
}

fn offline_sync_starts() -> i32 {
    lock(&OFFLINE_SYNC_STARTS)
        .as_ref()
        .map_or(0, |counter| counter.load(Ordering::SeqCst) as i32)
}

fn offline_ready_files() -> i32 {
    let Some(library) = open_library() else {
        return -1;
    };
    OfflineStore::new(&library)
        .needed_songs()
        .map_or(-1, |songs| {
            songs.values().filter(|song| song.has_file).count() as i32
        })
}

fn offline_song_path(root: &str, song_id: &str) -> String {
    let Some(file) = library_file() else {
        return String::new();
    };
    let profile = file
        .parent()
        .and_then(|folder| folder.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let Some(library) = open_library() else {
        return String::new();
    };
    let Ok(Some(record)) = OfflineStore::new(&library).playable_file(song_id) else {
        return String::new();
    };
    OfflineStorage::new(root, &profile).absolute_path(&record.path)
}

fn queue_copy() -> String {
    let Some(library) = open_library() else {
        return "unreadable".to_owned();
    };
    let Ok(copy) = PlayQueueCopyStore::new(&library).load() else {
        return "unreadable".to_owned();
    };
    if copy.song_ids.is_empty() {
        return String::new();
    }
    format!("{}|{}", copy.current_index, copy.song_ids.join(","))
}

fn library_forget_sync() -> bool {
    let Some(mut library) = open_library() else {
        return false;
    };
    library.set_sync_state("synced_at", "").is_ok()
}

/// The offline hooks of one test application. Each application gets a new counter of the syncs.
#[cfg(feature = "test-hooks")]
fn offline_hooks_for_test() -> OfflineHooks {
    let counter = Arc::new(AtomicUsize::new(0));
    *lock(&OFFLINE_SYNC_STARTS) = Some(Arc::clone(&counter));
    let probe = OFFLINE_PROBE_MS.load(Ordering::SeqCst);
    OfflineHooks {
        retry_delays_ms: OFFLINE_FAST_RETRY
            .load(Ordering::SeqCst)
            .then(|| vec![0, 0, 0]),
        probe_interval_ms: (probe > 0).then_some(probe),
        free_bytes: Some(Arc::new(|root: &str| {
            let bytes = OFFLINE_FREE_BYTES.load(Ordering::SeqCst);
            if bytes >= 0 {
                bytes
            } else {
                OfflineStorage::free_bytes(root)
            }
        })),
        sync_starts: Some(counter),
    }
}

fn volume_log() -> Vec<f64> {
    scripted_player::volume_log()
}

fn volume_log_clear() {
    scripted_player::volume_log_clear();
}

fn scrobble_clock_advance(ms: i64) {
    FAKE_MONOTONIC_MS.fetch_add(ms, Ordering::SeqCst);
    FAKE_EPOCH_MS.fetch_add(ms, Ordering::SeqCst);
}

fn history_rows() -> Vec<String> {
    let Some(store) = open_library() else {
        return Vec::new();
    };
    let sort = SortSpec {
        field: sort_field::TIME.to_owned(),
        descending: false,
    };
    let Ok(entries) = PlayHistoryStore::new(&store).entries(&sort) else {
        return Vec::new();
    };
    entries
        .into_iter()
        .map(|entry| {
            format!(
                "{}|{}|{}|{}|{}|{}",
                entry.song.id,
                entry.played_at_ms,
                entry.song.title,
                entry.song.artist_name,
                entry.song.album_name,
                entry.song.duration_ms
            )
        })
        .collect()
}

fn song_play_count(song_id: &str) -> i64 {
    let Some(store) = open_library() else {
        return -1;
    };
    store
        .songs_by_ids(&[song_id.to_owned()])
        .ok()
        .and_then(|songs| songs.first().map(|song| song.play_count))
        .unwrap_or(-1)
}

fn queue_code_encode(ids: Vec<String>) -> String {
    QueueCode::encode(&ids).unwrap_or_default()
}

fn queue_code_decode_ok(text: &str) -> bool {
    QueueCode::decode(text).is_ok()
}

fn queue_code_decode_name(text: &str) -> String {
    QueueCode::decode(text)
        .map(|decoded| decoded.name)
        .unwrap_or_default()
}

fn queue_code_decode_ids(text: &str) -> Vec<String> {
    QueueCode::decode(text)
        .map(|decoded| decoded.ids)
        .unwrap_or_default()
}

fn queue_code_crc32(bytes: &[u8]) -> u32 {
    QueueCode::crc32(bytes)
}

fn queue_code_max_file_bytes() -> usize {
    QueueCode::MAX_FILE_BYTES
}

fn theme_contrast_ratio(first: u32, second: u32) -> f64 {
    flutterplay_theme::contrast_ratio(first, second)
}

fn theme_hct_hue(rgb: u32) -> f64 {
    flutterplay_theme::hct_from_rgb(rgb).hue
}

fn theme_hct_chroma(rgb: u32) -> f64 {
    flutterplay_theme::hct_from_rgb(rgb).chroma
}

fn flat_scheme(scheme: &flutterplay_theme::Scheme) -> Vec<u32> {
    [
        &scheme.window,
        &scheme.view,
        &scheme.button,
        &scheme.header,
        &scheme.selection,
        &scheme.tooltip,
    ]
    .into_iter()
    .flat_map(|set| {
        [
            set.background,
            set.alternate_background,
            set.text,
            set.secondary_text,
            set.link,
            set.visited_link,
            set.negative_text,
            set.neutral_text,
            set.positive_text,
            set.accent,
        ]
    })
    .collect()
}

fn theme_palette_light_colours(source: u32) -> Vec<u32> {
    flutterplay_theme::palette_from_source(source)
        .map(|palette| flat_scheme(&palette.light))
        .unwrap_or_default()
}

fn theme_palette_dark_colours(source: u32) -> Vec<u32> {
    flutterplay_theme::palette_from_source(source)
        .map(|palette| flat_scheme(&palette.dark))
        .unwrap_or_default()
}

fn theme_palette_disabled_fade(source: u32, dark: bool) -> f64 {
    flutterplay_theme::palette_from_source(source).map_or(0.0, |palette| {
        if dark {
            palette.dark.disabled_fade
        } else {
            palette.light.disabled_fade
        }
    })
}

#[derive(Default)]
struct PeerSnapshot {
    ready: bool,
    syncing: bool,
    group: GroupState,
    current_song: Option<Song>,
    playing: bool,
    volume: i32,
    ended_errors: Vec<i32>,
    rotated_keys: Vec<String>,
    host_failed: bool,
}

struct TestGroupPeer {
    core: Option<Core>,
    state: Arc<(Mutex<PeerSnapshot>, Condvar)>,
    listener: Option<std::thread::JoinHandle<()>>,
}

impl Drop for TestGroupPeer {
    fn drop(&mut self) {
        self.core.take();
        if let Some(handle) = self.listener.take() {
            let _ = handle.join();
        }
    }
}

fn new_test_group_peer(data_dir: &str, cache_dir: &str) -> Box<TestGroupPeer> {
    let clock = system_tracker_clock();
    let sleep_clock = Arc::clone(&clock);
    let paths = Arc::new(TestPaths {
        data: data_dir.to_owned(),
        cache: cache_dir.to_owned(),
    });
    let secrets = Arc::new(WalletStore(Arc::new(WalletState::default())));
    let group = GroupPlatform {
        clock: Arc::new(flutterplay_platform_linux::discovery::MonotonicRawClock),
        publisher: Some(Arc::new(TestPublisher)),
        browser: Some(Arc::new(TestBrowser::default())),
    };
    let (core, mut updates) = Core::start(
        CoreConfig::default(),
        Platform {
            paths,
            secrets,
            player: null_audio_factory(),
            secondary_player: None,
            transport: None,
            group: Some(group),
            tracker_clock: clock,
            sleep_clock,
        },
    );
    let state = Arc::new((Mutex::new(PeerSnapshot::default()), Condvar::new()));
    let shared = Arc::clone(&state);
    let listener = std::thread::spawn(move || {
        while let Some(update) = updates.blocking_recv() {
            let mut guard = lock(&shared.0);
            match update {
                Update::Session(session) => {
                    guard.ready = session.phase == SessionPhase::Ready;
                    guard.syncing = session.syncing;
                }
                Update::Player(player) => {
                    guard.current_song = player.song;
                    guard.playing = player.playing;
                    guard.volume = player.volume;
                }
                Update::Group(group) => {
                    guard.group = group;
                }
                Update::GroupEvent(event) => match event {
                    GroupEvent::SessionEnded(error) => {
                        guard.ended_errors.push(
                            flutterplay_desktop_logic::group_notifier::error_number(error),
                        );
                    }
                    GroupEvent::JoinKeyRotated(key) => {
                        guard.rotated_keys.push(key);
                    }
                    GroupEvent::HostFailed | GroupEvent::Unavailable => {
                        guard.host_failed = true;
                    }
                    _ => {}
                },
                _ => {}
            }
            shared.1.notify_all();
        }
    });
    Box::new(TestGroupPeer {
        core: Some(core),
        state,
        listener: Some(listener),
    })
}

impl TestGroupPeer {
    fn connect_to_server(&self, url: &str, user: &str, password: &str) {
        if let Some(core) = &self.core {
            core.send(Command::Connect {
                name: String::new(),
                url: url.to_owned(),
                user_name: user.to_owned(),
                password: password.to_owned(),
            });
            core.send(Command::ConfirmPlainHttp);
        }
    }

    fn is_ready(&self) -> bool {
        let guard = lock(&self.state.0);
        guard.ready && !guard.syncing
    }

    fn host(&self, group_name: &str, display_name: &str, mode: i32, port: u16) -> bool {
        let Some(core) = &self.core else {
            return false;
        };
        lock(&self.state.0).host_failed = false;
        core.send(Command::GroupHost {
            group_name: group_name.to_owned(),
            display_name: display_name.to_owned(),
            mode: group_mode_of(mode),
            port,
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut guard = lock(&self.state.0);
        while !(guard.group.in_group && guard.group.port > 0 && !guard.group.join_key.is_empty())
            && !guard.host_failed
        {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            let (next, timeout) = self
                .state
                .1
                .wait_timeout(guard, remaining)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard = next;
            if timeout.timed_out() {
                break;
            }
        }
        guard.group.in_group && guard.group.port > 0
    }

    fn join(&self, address: &str, port: u16, key: &str, name: &str) {
        if let Some(core) = &self.core {
            core.send(Command::GroupJoin {
                address: address.to_owned(),
                port,
                key: key.to_owned(),
                name: name.to_owned(),
            });
        }
    }

    fn leave(&self) {
        let Some(core) = &self.core else {
            return;
        };
        core.send(Command::GroupLeave);
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut guard = lock(&self.state.0);
        while guard.group.in_group {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            let (next, timeout) = self
                .state
                .1
                .wait_timeout(guard, remaining)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard = next;
            if timeout.timed_out() {
                break;
            }
        }
    }

    fn set_mode(&self, mode: i32) {
        if let Some(core) = &self.core {
            core.send(Command::GroupSetMode(group_mode_of(mode)));
        }
    }

    fn kick(&self, member_id: u32) {
        if let Some(core) = &self.core {
            core.send(Command::GroupKick { member_id });
        }
    }

    fn add_song(
        &self,
        id: &str,
        title: &str,
        artist: &str,
        album: &str,
        cover_art_id: &str,
        duration_ms: i64,
    ) {
        if let Some(core) = &self.core {
            core.send(Command::QueueAppendSongs {
                songs: vec![Song {
                    id: id.to_owned(),
                    title: title.to_owned(),
                    artist_name: artist.to_owned(),
                    album_name: album.to_owned(),
                    cover_art_id: cover_art_id.to_owned(),
                    duration_ms,
                    ..Song::default()
                }],
            });
        }
    }

    fn suggest_song(&self, id: &str, title: &str, artist: &str, album: &str, duration_ms: i64) {
        if let Some(core) = &self.core {
            core.send(Command::GroupSuggest {
                song: Box::new(Song {
                    id: id.to_owned(),
                    title: title.to_owned(),
                    artist_name: artist.to_owned(),
                    album_name: album.to_owned(),
                    duration_ms,
                    ..Song::default()
                }),
            });
        }
    }

    fn play_item(&self, item_id: u64) {
        if let Some(core) = &self.core {
            core.send(Command::GroupPlayItem { item_id });
        }
    }

    fn play_album(&self, album_id: &str, start: usize) {
        let Some(core) = &self.core else {
            return;
        };
        let query = LibraryQuery {
            entity: LibraryEntity::Song,
            album_id: album_id.to_owned(),
            ..LibraryQuery::default()
        };
        if let Ok(page) = crate::search::block_on_core(core.songs(
            query,
            PageRequest {
                offset: 0,
                limit: 1000,
            },
        )) {
            let song_ids = page.items.into_iter().map(|song| song.id).collect();
            core.send(Command::Play { song_ids, start });
        }
    }

    fn in_group(&self) -> bool {
        lock(&self.state.0).group.in_group
    }

    fn port(&self) -> u16 {
        lock(&self.state.0).group.port
    }

    fn join_key(&self) -> String {
        lock(&self.state.0).group.join_key.clone()
    }

    fn group_name(&self) -> String {
        lock(&self.state.0).group.group_name.clone()
    }

    fn mode(&self) -> i32 {
        match lock(&self.state.0).group.mode {
            GroupMode::Equal => 1,
            GroupMode::HostControl => 2,
        }
    }

    fn member_count(&self) -> usize {
        lock(&self.state.0).group.members.len()
    }

    fn member_id_at(&self, row: usize) -> u32 {
        lock(&self.state.0)
            .group
            .members
            .get(row)
            .map_or(0, |member| member.member_id)
    }

    fn member_name_at(&self, row: usize) -> String {
        lock(&self.state.0)
            .group
            .members
            .get(row)
            .map(|member| member.name.clone())
            .unwrap_or_default()
    }

    fn queue_count(&self) -> usize {
        lock(&self.state.0).group.queue.len()
    }

    fn queue_item_id_at(&self, row: usize) -> u64 {
        lock(&self.state.0)
            .group
            .queue
            .get(row)
            .map_or(0, |item| item.item_id)
    }

    fn suggestion_count(&self) -> usize {
        lock(&self.state.0).group.suggestions.len()
    }

    fn current_song_id(&self) -> String {
        lock(&self.state.0)
            .current_song
            .as_ref()
            .map(|song| song.id.clone())
            .unwrap_or_default()
    }

    fn current_song_title(&self) -> String {
        lock(&self.state.0)
            .current_song
            .as_ref()
            .map(|song| song.title.clone())
            .unwrap_or_default()
    }

    fn current_song_artist(&self) -> String {
        lock(&self.state.0)
            .current_song
            .as_ref()
            .map(|song| song.artist_name.clone())
            .unwrap_or_default()
    }

    fn current_song_album(&self) -> String {
        lock(&self.state.0)
            .current_song
            .as_ref()
            .map(|song| song.album_name.clone())
            .unwrap_or_default()
    }

    fn shuffle(&self) -> bool {
        lock(&self.state.0).group.shuffle
    }

    fn repeat(&self) -> i32 {
        match lock(&self.state.0).group.repeat {
            flutterplay_queue::RepeatMode::Off => 0,
            flutterplay_queue::RepeatMode::All => 1,
            flutterplay_queue::RepeatMode::One => 2,
        }
    }

    fn playing(&self) -> bool {
        lock(&self.state.0).group.playing
    }

    fn volume(&self) -> i32 {
        lock(&self.state.0).volume
    }

    fn queue_song_id_at(&self, row: usize) -> String {
        lock(&self.state.0)
            .group
            .queue
            .get(row)
            .map(|item| item.song.song_id.clone())
            .unwrap_or_default()
    }

    fn take_ended_errors(&self) -> Vec<i32> {
        std::mem::take(&mut lock(&self.state.0).ended_errors)
    }

    fn take_rotated_keys(&self) -> Vec<String> {
        std::mem::take(&mut lock(&self.state.0).rotated_keys)
    }
}
