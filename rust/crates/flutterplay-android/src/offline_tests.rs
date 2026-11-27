// SPDX-License-Identifier: GPL-3.0-or-later
//! The tests of the offline commands of the handle, with the configuration of the Android crate and the fake server.

use std::path::{Path, PathBuf};

use flutterplay_testserver::FakeServerOptions;

use crate::library::ListFilter;
use crate::notices::NoticeView;
use crate::offline::{
    OfflineKindView, PinFailReason, PinKindView, SongOfflineState, StopReasonView,
};
use crate::test_support::{Fixture, block_on, plain_filter, until_plain, wait_for};

/// The files below `folder` that are not partial downloads, in any order.
fn finished_files(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(directory) = open.pop() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                open.push(path);
            } else if path.extension().is_some_and(|suffix| suffix != "part") {
                found.push(path);
            }
        }
    }
    found
}

/// The files of songs below `folder`: the covers are no songs.
fn song_files(folder: &Path) -> usize {
    finished_files(folder)
        .iter()
        .filter(|path| path.components().any(|part| part.as_os_str() == "media"))
        .filter(|path| path.metadata().is_ok_and(|meta| meta.len() > 0))
        .count()
}

impl Fixture {
    /// The folder of the downloads (finding F3).
    fn offline_folder(&self) -> PathBuf {
        self.directory.path().join("data").join("offline")
    }

    /// Wait until the pin of the album has all its songs on the disk.
    pub(crate) fn wait_for_album(&self, album_id: &str, song_count: usize) {
        until_plain("the files of the album", || async {
            self.handle.pins().await.iter().any(|pin| {
                pin.kind == PinKindView::Album
                    && pin.id == album_id
                    && pin.playable_count as usize == song_count
            })
        });
    }
}

/// The core has a downloader on Android. A pinned album downloads into the folder of the app, and the core
/// gives the path of the file to the player (milestone O0 of OFFLINE_DESIGN.md, finding F19).
#[test]
fn a_pinned_album_downloads_and_the_core_plays_it_from_the_file() {
    let fixture = Fixture::start(FakeServerOptions {
        stream_seconds: 2,
        ..FakeServerOptions::default()
    });
    let album = fixture.albums(1).remove(0);
    let song_ids = fixture.song_ids(&album.id);
    assert!(!song_ids.is_empty());
    fixture.handle.pin(PinKindView::Album, album.id);

    let offline = fixture.offline_folder();
    until_plain("the files of the album", || async {
        song_files(&offline) >= song_ids.len()
    });

    fixture.handle.play_songs(vec![song_ids[0].clone()], 0);
    wait_for("the load of the song", || {
        !fixture.player.loads().is_empty()
    });
    let url = fixture.player.loads().remove(0).url;
    assert!(
        url.starts_with(&offline.display().to_string()),
        "the player got an address instead of a path"
    );
    assert!(Path::new(&url).is_file());
}

/// The commands pin and unpin reach the core. The rows of the pin, the states of the songs, the update of the downloads,
/// the free space, and the offline cover come out (O3, section 12 of OFFLINE_DESIGN.md).
#[test]
fn a_pin_gives_its_row_the_states_of_its_songs_and_the_updates_of_the_downloads() {
    let fixture = Fixture::start(FakeServerOptions {
        stream_seconds: 2,
        ..FakeServerOptions::default()
    });
    assert_eq!(
        fixture.collector.last_offline().map(|view| view.kind),
        Some(OfflineKindView::Online)
    );

    let album = fixture.albums(1).remove(0);
    let song_ids = fixture.song_ids(&album.id);
    assert!(block_on(fixture.handle.pins()).is_empty(), "no pin yet");
    fixture.handle.pin(PinKindView::Album, album.id.clone());
    fixture.wait_for_album(&album.id, song_ids.len());

    let pins = block_on(fixture.handle.pins());
    assert_eq!(pins.len(), 1);
    let pin = &pins[0];
    assert_eq!(
        (pin.kind, pin.id.as_str()),
        (PinKindView::Album, album.id.as_str())
    );
    assert_eq!(pin.name, album.name);
    assert_eq!(pin.song_count as usize, song_ids.len());
    assert_eq!(
        (pin.pending_count, pin.failed_count, pin.missing_count),
        (0, 0, 0)
    );
    assert!(pin.bytes > 0);

    let mut asked = song_ids.clone();
    asked.push("a-song-that-no-pin-needs".to_owned());
    let states = block_on(fixture.handle.song_states(asked));
    assert_eq!(states.len(), song_ids.len(), "a song of no pin has no row");
    assert!(
        states
            .iter()
            .all(|row| row.state == SongOfflineState::Ready)
    );
    let mut all = block_on(fixture.handle.all_song_states());
    all.sort_by(|a, b| a.song_id.cmp(&b.song_id));
    let mut expected: Vec<_> = states.clone();
    expected.sort_by(|a, b| a.song_id.cmp(&b.song_id));
    assert_eq!(all, expected, "all_song_states lists the songs of the pins");

    wait_for("the update of the downloads", || {
        fixture
            .collector
            .last_downloads()
            .is_some_and(|view| view.ready as usize == song_ids.len() && view.pending_bytes == 0)
    });
    let downloads = fixture.collector.last_downloads().expect("downloads");
    assert_eq!(downloads.stop_reason, StopReasonView::None);
    assert!(downloads.ready_bytes > 0);
    assert!(downloads.revision > 0);

    // The statvfs call of the core (OFFLINE_DESIGN.md section 9.4). The emulator test checks the same call on Android.
    assert!(block_on(fixture.handle.offline_free_bytes()) > 0);
    // The downloader loads the cover of the pin.
    until_plain("the offline cover", || async {
        fixture
            .handle
            .cover_offline_file(album.cover_art_id.clone())
            .await
            .is_some_and(|path| Path::new(&path).is_file())
    });

    fixture.handle.unpin(PinKindView::Album, album.id);
    until_plain("the end of the pin", || async {
        fixture.handle.pins().await.is_empty()
    });
    wait_for("the files of the pin are deleted", || {
        song_files(&fixture.offline_folder()) == 0
    });
}

/// A pin of an item that the server does not have gives the message `PinFailed` with the kind and the id.
#[test]
fn a_pin_that_fails_gives_a_message_with_the_reason() {
    let fixture = Fixture::start(FakeServerOptions::default());
    fixture.albums(1);
    fixture
        .handle
        .pin(PinKindView::Album, "no-such-album".to_owned());
    wait_for("the message of the failed pin", || {
        fixture
            .collector
            .notices()
            .iter()
            .any(|notice| matches!(notice, NoticeView::PinFailed { .. }))
    });
    let notice = fixture
        .collector
        .notices()
        .into_iter()
        .find(|notice| matches!(notice, NoticeView::PinFailed { .. }))
        .expect("a notice");
    assert_eq!(
        notice,
        NoticeView::PinFailed {
            kind: PinKindView::Album,
            id: "no-such-album".to_owned(),
            reason: PinFailReason::NotFound,
        }
    );
    assert!(block_on(fixture.handle.pins()).is_empty());
}

/// The manual offline mode refuses a pin and reports itself. The downloads stop with the reason `NotAllowed`.
/// Pause and resume reach the downloader.
#[test]
fn the_offline_mode_refuses_a_pin_and_the_downloads_pause_and_resume() {
    let fixture = Fixture::start(FakeServerOptions {
        stream_seconds: 2,
        ..FakeServerOptions::default()
    });
    let album = fixture.albums(1).remove(0);

    fixture.handle.set_offline_mode(true);
    wait_for("the manual offline mode", || {
        fixture.collector.last_offline().map(|view| view.kind) == Some(OfflineKindView::Manual)
    });
    fixture.handle.pin(PinKindView::Album, album.id.clone());
    wait_for("the message of the pin in offline mode", || {
        fixture
            .collector
            .notices()
            .contains(&NoticeView::OfflineNotPossible)
    });
    assert!(block_on(fixture.handle.pins()).is_empty());

    fixture.handle.set_offline_mode(false);
    wait_for("the online mode", || {
        fixture.collector.last_offline().map(|view| view.kind) == Some(OfflineKindView::Online)
    });
    fixture.handle.pause_downloads();
    fixture.handle.pin(PinKindView::Album, album.id.clone());
    wait_for("the pause of the downloads", || {
        fixture
            .collector
            .last_downloads()
            .is_some_and(|view| view.paused && view.stop_reason == StopReasonView::UserPaused)
    });
    until_plain("the pin", || async {
        !fixture.handle.pins().await.is_empty()
    });
    assert_eq!(song_files(&fixture.offline_folder()), 0, "paused");
    fixture.handle.resume_downloads();
    let song_count = fixture.song_ids(&album.id).len();
    fixture.wait_for_album(&album.id, song_count);
}

/// A list with `playable_only` shows the items that have a song on the device, and "play" queues only those songs.
#[test]
fn a_list_with_playable_only_shows_the_pinned_songs_only() {
    let fixture = Fixture::start(FakeServerOptions {
        stream_seconds: 2,
        ..FakeServerOptions::default()
    });
    let albums = fixture.albums(2);
    let album = albums[0].clone();
    let song_ids = fixture.song_ids(&album.id);
    fixture.handle.pin(PinKindView::Album, album.id.clone());
    fixture.wait_for_album(&album.id, song_ids.len());

    let playable = ListFilter {
        playable_only: true,
        ..plain_filter(false)
    };
    let page = block_on(fixture.handle.albums(playable.clone(), 0, 50)).expect("albums");
    assert_eq!(page.total, 1);
    assert_eq!(page.rows[0].id, album.id);
    let all = block_on(fixture.handle.albums(plain_filter(false), 0, 50)).expect("albums");
    assert!(all.total > page.total);

    let songs = block_on(fixture.handle.songs(playable.clone(), 0, 50)).expect("songs");
    assert_eq!(songs.total as usize, song_ids.len());
    // The shuffle, play, and queue calls read the ids with the same filter.
    let (ids, start) = block_on(fixture.handle.list_song_ids(playable, 0)).expect("ids");
    assert_eq!(start, 0);
    let mut expected = song_ids;
    expected.sort();
    let mut got = ids;
    got.sort();
    assert_eq!(got, expected);
}

/// The app sends the folder before the sign in. The core keeps it over a sign out, so the choice of a folder never comes
/// (`FolderChoiceNeeded` has no message). A sign out deletes the downloaded files of the profile (OFFLINE_DESIGN.md section 14).
#[test]
fn the_folder_stays_over_a_sign_out_and_the_sign_out_deletes_the_files() {
    let fixture = Fixture::start(FakeServerOptions {
        stream_seconds: 2,
        ..FakeServerOptions::default()
    });
    let album = fixture.albums(1).remove(0);
    let song_ids = fixture.song_ids(&album.id);
    fixture.handle.pin(PinKindView::Album, album.id.clone());
    fixture.wait_for_album(&album.id, song_ids.len());
    assert!(song_files(&fixture.offline_folder()) >= song_ids.len());

    fixture.handle.forget_server();
    wait_for("the files of the profile are deleted", || {
        finished_files(&fixture.offline_folder()).is_empty()
    });

    fixture.sign_in();
    let album = fixture.albums(1).remove(0);
    let song_ids = fixture.song_ids(&album.id);
    fixture.handle.pin(PinKindView::Album, album.id.clone());
    fixture.wait_for_album(&album.id, song_ids.len());
    assert!(song_files(&fixture.offline_folder()) >= song_ids.len());
}

/// The network rule holds the downloads (stop reason `Metered`). A pin that does not fit the download limit gives the message
/// `PinFailed` with the reason `OverLimit`, and the pin goes on when the limit is off (offline O4).
#[test]
fn the_network_rule_holds_the_downloads_and_the_limit_refuses_a_pin() {
    let fixture = Fixture::start(FakeServerOptions {
        stream_seconds: 2,
        ..FakeServerOptions::default()
    });
    let album = fixture.albums(1).remove(0);
    let song_ids = fixture.song_ids(&album.id);

    fixture.handle.set_download_limit(1);
    fixture.handle.pin(PinKindView::Album, album.id.clone());
    wait_for("the message of the pin over the limit", || {
        fixture
            .collector
            .notices()
            .contains(&NoticeView::PinFailed {
                kind: PinKindView::Album,
                id: album.id.clone(),
                reason: PinFailReason::OverLimit,
            })
    });
    assert!(block_on(fixture.handle.pins()).is_empty());

    fixture.handle.set_download_limit(0);
    fixture.handle.set_download_network_allowed(false);
    fixture.handle.pin(PinKindView::Album, album.id.clone());
    wait_for("the hold of the network rule", || {
        fixture
            .collector
            .last_downloads()
            .is_some_and(|view| view.stop_reason == StopReasonView::Metered)
    });
    until_plain("the pin", || async {
        !fixture.handle.pins().await.is_empty()
    });
    assert_eq!(song_files(&fixture.offline_folder()), 0, "held");

    fixture.handle.set_download_network_allowed(true);
    fixture.wait_for_album(&album.id, song_ids.len());
    assert_eq!(
        fixture
            .collector
            .last_downloads()
            .map(|view| view.stop_reason),
        Some(StopReasonView::None)
    );
}

/// The load of a stream carries the key of the audio cache: the profile, the song, the limit, and the format. The address holds a new
/// login salt on each request, so it cannot be the key. A song with a file on the device has no key (OFFLINE_DESIGN.md section 13.2, offline O8).
#[test]
fn the_load_of_a_stream_has_the_key_of_the_audio_cache_and_a_local_file_has_none() {
    let fixture = Fixture::start(FakeServerOptions {
        stream_seconds: 2,
        ..FakeServerOptions::default()
    });
    let album = fixture.albums(1).remove(0);
    let song_ids = fixture.song_ids(&album.id);
    let (first, second) = (song_ids[0].clone(), song_ids[1].clone());

    fixture.handle.play_songs(vec![first.clone()], 0);
    wait_for("the load of the stream", || {
        !fixture.player.loads().is_empty()
    });
    let load = fixture.player.loads().remove(0);
    assert!(load.url.starts_with("http"), "a stream");
    assert!(
        load.cache_key.ends_with(&format!("/{first}/0-")),
        "the key {:?}",
        load.cache_key
    );
    assert!(!load.cache_key.starts_with('/'), "a profile id comes first");
    assert!(!load.cache_key.contains("t="), "no login token in the key");

    // The key follows the quality that the next stream request uses.
    fixture
        .handle
        .set_stream_quality(128, crate::playback::StreamFormatView::Mp3);
    fixture.handle.play_songs(vec![second.clone()], 0);
    wait_for("the second load", || fixture.player.loads().len() == 2);
    let key = fixture.player.loads().remove(1).cache_key;
    assert!(
        key.ends_with(&format!("/{second}/128-mp3")),
        "the key {key:?}"
    );

    // A song with a file on the device plays from the file with no key.
    fixture.handle.pin(PinKindView::Album, album.id.clone());
    fixture.wait_for_album(&album.id, song_ids.len());
    fixture.handle.play_songs(vec![first], 0);
    wait_for("the third load", || fixture.player.loads().len() == 3);
    let load = fixture.player.loads().remove(2);
    assert!(Path::new(&load.url).is_file(), "a file");
    assert_eq!(load.cache_key, "");
}

/// Reporting network loss switches immediately to automatic offline mode, and `set_offline_mode(false)` probes back online.
#[test]
fn network_loss_switches_immediately_to_automatic_offline_mode() {
    let fixture = Fixture::start(FakeServerOptions::default());
    fixture.handle.set_offline_probe_interval(5_000);

    fixture.handle.report_network_lost();
    wait_for("automatic offline mode", || {
        fixture.collector.last_offline().map(|view| view.kind) == Some(OfflineKindView::Automatic)
    });

    fixture.handle.set_offline_mode(false);
    wait_for("back online", || {
        fixture.collector.last_offline().map(|view| view.kind) == Some(OfflineKindView::Online)
    });
}

/// Changing the storage directory moves offline files to the new folder.
#[test]
fn changing_storage_directory_moves_downloaded_files() {
    let fixture = Fixture::start(FakeServerOptions {
        stream_seconds: 2,
        ..FakeServerOptions::default()
    });
    let album = fixture.albums(1).remove(0);
    let song_ids = fixture.song_ids(&album.id);
    fixture.handle.pin(PinKindView::Album, album.id.clone());
    fixture.wait_for_album(&album.id, song_ids.len());

    let new_dir = fixture.offline_folder().parent().unwrap().join("offline_moved");
    std::fs::create_dir_all(&new_dir).expect("create target dir");
    fixture
        .handle
        .change_storage_directory(new_dir.to_string_lossy().into_owned());
    wait_for("files moved to new directory", || {
        song_files(&new_dir) >= song_ids.len()
    });
}
