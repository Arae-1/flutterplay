// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_offlinemanager.cpp.

mod common;

use std::fs::{self, File};
use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{FakeLyrics, Fixture, USER, wait_sync};
use flutterplay_api::ConfirmedOrigins;
use flutterplay_offline::{
    FileState, FinishedFile, LyricsFetchOutcome, LyricsFetcher, LyricsRequest, OfflineManager,
    OfflineManagerEvent, OfflinePin, OfflineSettings, OfflineStorage, OfflineStore,
    OfflineSyncOutcome, OfflineSyncReport, PinError, PinKind, RemoteState, ReqwestDownloader,
    ServerFileInfo, StopReason, StorageMoveError, TransferState,
};
use flutterplay_store::{LibraryEntity, LibraryQuery};
use flutterplay_types::{Album, Playlist};

const PLENTY_OF_SPACE: i64 = 100 * 1024 * 1024 * 1024;

fn content_of(path: &str) -> Vec<u8> {
    fs::read(path).unwrap_or_default()
}

fn collect_files(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if entry.file_type().is_ok_and(|ft| ft.is_dir()) {
            collect_files(&p, out);
        } else {
            out.push(p.to_string_lossy().into_owned());
        }
    }
}

fn files_under(dir: &str) -> Vec<String> {
    let mut out = Vec::new();
    collect_files(Path::new(dir), &mut out);
    out
}

fn media_files_under(root: &str) -> Vec<String> {
    files_under(root)
        .into_iter()
        .filter(|f| f.contains("/media/"))
        .collect()
}

struct Setup {
    f: Fixture,
    manager: Arc<OfflineManager>,
    events: Arc<Mutex<Vec<OfflineManagerEvent>>>,
}

impl Setup {
    async fn new(chosen: bool, songs: i32, albums: i32) -> Self {
        let f = Fixture::new(songs, albums).await;
        let handle = tokio::runtime::Handle::current();
        let reqwest_dl =
            Arc::new(ReqwestDownloader::new(handle, ConfirmedOrigins::default()).unwrap());
        let manager = OfflineManager::with_reqwest_downloader(
            Arc::clone(&f.transport),
            reqwest_dl,
            Arc::clone(&f.paths) as _,
            Arc::clone(&f.runtime) as _,
        );
        let events = Arc::new(Mutex::new(Vec::new()));
        let events_ref = Arc::clone(&events);
        manager.add_listener(Arc::new(move |ev| {
            events_ref.lock().unwrap().push(ev);
        }));
        manager.set_server(
            Some(Arc::clone(&f.library)),
            Some(Arc::clone(&f.client)),
            Some(Arc::clone(&f.lyrics) as _),
            Fixture::profile_id(),
        );
        manager.set_settings(OfflineSettings::from_stored(&f.root(), "original", chosen));
        manager
            .downloader()
            .set_free_space_function(Arc::new(|_| PLENTY_OF_SPACE));
        manager.downloader().set_retry_delays(vec![0, 0, 0]);
        manager.start();
        Self { f, manager, events }
    }

    async fn pin(&self, kind: PinKind, id: &str) -> Result<(), PinError> {
        let start = self.events.lock().unwrap().len();
        self.manager.pin(kind, id);
        assert!(
            wait_sync(|| {
                self.events.lock().unwrap()[start..]
                    .iter()
                    .any(|e| matches!(e, OfflineManagerEvent::PinFinished { .. }))
            })
            .await
        );
        let guard = self.events.lock().unwrap();
        let err = guard[start..]
            .iter()
            .find_map(|e| match e {
                OfflineManagerEvent::PinFinished { error, .. } => Some(*error),
                _ => None,
            })
            .unwrap();
        if err == PinError::None {
            Ok(())
        } else {
            Err(err)
        }
    }

    async fn wait_idle(&self) -> bool {
        wait_sync(|| self.manager.downloader().is_idle()).await
    }

    async fn sync(&self) -> OfflineSyncReport {
        let start = self.events.lock().unwrap().len();
        self.manager.sync();
        assert!(
            wait_sync(|| {
                self.events.lock().unwrap()[start..]
                    .iter()
                    .any(|e| matches!(e, OfflineManagerEvent::SyncFinished(_)))
            })
            .await
        );
        if self.manager.is_allowed() {
            self.wait_idle().await;
        }
        let guard = self.events.lock().unwrap();
        guard[start..]
            .iter()
            .find_map(|e| match e {
                OfflineManagerEvent::SyncFinished(r) => Some(r.clone()),
                _ => None,
            })
            .unwrap()
    }

    async fn unpin(&self, kind: PinKind, id: &str) -> bool {
        let start = self.events.lock().unwrap().len();
        self.manager.unpin(kind, id);
        wait_sync(|| {
            self.events.lock().unwrap()[start..]
                .iter()
                .any(|e| matches!(e, OfflineManagerEvent::UnpinFinished { .. }))
        })
        .await
            && self.wait_idle().await
    }

    fn playable(&self) -> Vec<String> {
        self.f.offline(|store| store.playable_song_ids().unwrap())
    }

    fn members(&self, kind: PinKind, id: &str) -> Vec<String> {
        let id = id.to_owned();
        self.f
            .offline(move |store| store.member_song_ids(kind, &id).unwrap())
    }

    fn absolute(&self, relative: &str) -> String {
        OfflineStorage::new(&self.manager.storage_root(), Fixture::profile_id())
            .absolute_path(relative)
    }

    fn count_events(&self, pred: impl Fn(&OfflineManagerEvent) -> bool) -> usize {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| pred(e))
            .count()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn pinning_an_album_stores_the_rows_the_files_the_covers_and_the_lyrics() {
    let s = Setup::new(true, 4, 2).await;
    s.f.server.state.lock().unwrap().lyrics.insert(
        "s0-0-2".to_owned(),
        FakeLyrics {
            synced: false,
            offset_ms: 0,
            lines: vec![(0, "la la".to_owned())],
        },
    );
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    assert!(s.wait_idle().await);

    assert_eq!(s.members(PinKind::Album, "al0-0"), Fixture::song_ids(4));
    assert_eq!(s.playable(), Fixture::song_ids(4));
    for id in Fixture::song_ids(4) {
        let file = s.f.file(&id).unwrap();
        assert_eq!(file.state, FileState::Ready);
        assert_eq!(content_of(&s.absolute(&file.path)), s.f.server.file_of(&id));
    }

    let counts =
        s.f.library
            .run_blocking(|lib| {
                let songs = LibraryQuery {
                    entity: LibraryEntity::Song,
                    ..LibraryQuery::default()
                };
                let albums = LibraryQuery {
                    entity: LibraryEntity::Album,
                    ..LibraryQuery::default()
                };
                let artists = LibraryQuery {
                    entity: LibraryEntity::Artist,
                    ..LibraryQuery::default()
                };
                vec![
                    lib.count(&songs).unwrap(),
                    lib.count(&albums).unwrap(),
                    lib.count(&artists).unwrap(),
                ]
            })
            .unwrap();
    assert_eq!(counts, vec![4, 1, 1]);

    let song =
        s.f.library
            .run_blocking(|lib| lib.songs_by_ids(&["s0-0-1".to_owned()]).unwrap())
            .unwrap()
            .remove(0);
    assert_eq!(song.album_id, "al0-0");
    assert_eq!(song.title, "Song 0000-0-01");
    assert!(song.updated_at.is_empty());
    assert_eq!(song.cover_art_id, "al-al0-0");
    assert!(Path::new(&s.absolute(&OfflineStorage::relative_cover_path("al-al0-0"))).exists());

    let lyrics =
        s.f.offline(|store| store.lyrics("s0-0-2").unwrap())
            .unwrap();
    assert!(lyrics.found);
    assert!(
        s.f.offline(|store| store.songs_without_lyrics().unwrap())
            .is_empty()
    );

    let summary = s
        .manager
        .pin_by_id_async(PinKind::Album, "al0-0")
        .await
        .unwrap();
    assert_eq!(summary.name, "Album 0000-0");
    assert_eq!(summary.song_count, 4);
    assert_eq!(summary.playable_count, 4);
    assert_eq!(summary.pending_count, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn pinning_a_playlist_and_a_song_stores_their_rows() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Playlist, "p1").await.unwrap();
    s.pin(PinKind::Song, "s0-1-3").await.unwrap();
    assert!(s.wait_idle().await);

    assert_eq!(
        s.members(PinKind::Playlist, "p1"),
        vec!["s0-0-1".to_owned(), "s0-0-0".to_owned()]
    );
    assert_eq!(
        s.members(PinKind::Song, "s0-1-3"),
        vec!["s0-1-3".to_owned()]
    );
    assert_eq!(s.playable().len(), 3);

    let playlist_songs =
        s.f.library
            .run_blocking(|lib| lib.playlist_song_ids("p1").unwrap())
            .unwrap();
    assert_eq!(
        playlist_songs,
        vec!["s0-0-1".to_owned(), "s0-0-0".to_owned()]
    );
    let playlist: Option<Playlist> =
        s.f.library
            .run_blocking(|lib| lib.playlist_by_id("p1").unwrap())
            .unwrap();
    assert_eq!(playlist.unwrap().name, "Favourites mix");
}

#[tokio::test(flavor = "multi_thread")]
async fn pinning_something_that_the_server_does_not_have_fails() {
    let s = Setup::new(true, 4, 2).await;
    assert_eq!(
        s.pin(PinKind::Album, "nope").await.unwrap_err(),
        PinError::NotFound
    );
    assert!(s.members(PinKind::Album, "nope").is_empty());
    s.f.server.stop();
    assert_eq!(
        s.pin(PinKind::Album, "al0-0").await.unwrap_err(),
        PinError::Unreachable
    );
    assert!(s.f.offline(|store| store.pins().unwrap()).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_server_pins_give_codes_and_nothing_crashes() {
    let s = Setup::new(true, 4, 2).await;
    s.manager.set_server(None, None, None, "");
    assert_eq!(
        s.pin(PinKind::Album, "al0-0").await.unwrap_err(),
        PinError::NoServer
    );
    s.manager.unpin(PinKind::Album, "al0-0");
    s.manager.redownload_all();
    assert!(s.manager.pins_async().await.is_empty());
    assert!(
        s.manager
            .pin_by_id_async(PinKind::Album, "al0-0")
            .await
            .is_none()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn two_pins_share_a_song_and_unpinning_one_keeps_it() {
    for album_first in [true, false] {
        let s = Setup::new(true, 4, 2).await;
        s.pin(PinKind::Album, "al0-0").await.unwrap();
        s.pin(PinKind::Playlist, "p1").await.unwrap();
        assert!(s.wait_idle().await);
        assert_eq!(s.playable(), Fixture::song_ids(4));
        assert_eq!(s.f.server.stream_calls().len(), 4);

        if album_first {
            assert!(s.unpin(PinKind::Album, "al0-0").await);
            assert_eq!(s.playable(), vec!["s0-0-0".to_owned(), "s0-0-1".to_owned()]);
            assert_eq!(media_files_under(&s.f.root()).len(), 2);
            assert!(s.unpin(PinKind::Playlist, "p1").await);
        } else {
            assert!(s.unpin(PinKind::Playlist, "p1").await);
            assert_eq!(s.playable(), Fixture::song_ids(4));
            assert_eq!(media_files_under(&s.f.root()).len(), 4);
            assert!(s.unpin(PinKind::Album, "al0-0").await);
        }

        assert!(s.playable().is_empty());
        assert!(media_files_under(&s.f.root()).is_empty());
        assert!(files_under(&s.f.root()).is_empty());
        assert!(
            s.f.offline(|store| store.needed_song_ids().unwrap())
                .is_empty()
        );
        assert!(s.f.file("s0-0-0").is_none());
        assert!(
            s.f.offline(|store| store.lyrics("s0-0-0").unwrap())
                .is_none()
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_song_that_the_user_pinned_alone_stays_when_the_album_is_unpinned() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    s.pin(PinKind::Song, "s0-0-2").await.unwrap();
    assert!(s.wait_idle().await);
    assert!(s.unpin(PinKind::Album, "al0-0").await);
    assert_eq!(s.playable(), vec!["s0-0-2".to_owned()]);
    assert_eq!(media_files_under(&s.f.root()).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sync_adds_new_songs_and_downloads_them() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    assert!(s.wait_idle().await);
    s.f.server.set_album_song_count(0, 0, 6);
    let report = s.sync().await;
    assert_eq!(report.outcome, OfflineSyncOutcome::Done);
    assert_eq!(report.pins_checked, 1);
    assert_eq!(report.songs_added, 2);
    assert_eq!(
        report.songs_removed + report.songs_changed + report.songs_missing + report.pins_failed,
        0
    );
    assert_eq!(s.members(PinKind::Album, "al0-0"), Fixture::song_ids(6));
    assert_eq!(s.playable(), Fixture::song_ids(6));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_song_that_the_server_changed_is_downloaded_again_and_stays_playable_until_then() {
    for change_of_size in [true, false] {
        let s = Setup::new(true, 4, 2).await;
        s.f.server.state.lock().unwrap().latency_ms = 150;
        s.pin(PinKind::Album, "al0-0").await.unwrap();
        assert!(s.wait_idle().await);
        let id = "s0-0-2";
        let before = s.f.file(id).unwrap();
        let new_content = vec![b'z'; 4000];
        s.f.server
            .state
            .lock()
            .unwrap()
            .song_files
            .insert(id.to_owned(), new_content.clone());
        if change_of_size {
            s.f.server
                .state
                .lock()
                .unwrap()
                .song_sizes
                .insert(id.to_owned(), 12345);
        } else {
            let new_time = "2026-12-01T00:00:00Z".to_owned();
            s.f.server
                .state
                .lock()
                .unwrap()
                .song_updated_at
                .insert(id.to_owned(), new_time.clone());
            s.f.library
                .run_blocking(move |lib| {
                    let mut song = lib.songs_by_ids(&[id.to_owned()]).unwrap().remove(0);
                    song.updated_at = new_time;
                    lib.upsert_songs(&[song], 1).unwrap();
                    let finished = FinishedFile {
                        song_id: id.to_owned(),
                        path: before.path,
                        size: before.size,
                        suffix: before.suffix,
                        content_type: before.content_type,
                        quality: before.quality,
                        server: ServerFileInfo {
                            size: before.server.size,
                            suffix: before.server.suffix,
                            marker: "2026-10-01T08:00:00Z".to_owned(),
                        },
                    };
                    OfflineStore::new(lib).record_finished(&finished).unwrap();
                })
                .unwrap();
        }

        let start = s.events.lock().unwrap().len();
        s.manager.sync();
        assert!(
            wait_sync(|| {
                s.events.lock().unwrap()[start..]
                    .iter()
                    .any(|e| matches!(e, OfflineManagerEvent::SyncFinished(_)))
            })
            .await
        );
        let report = s.events.lock().unwrap()[start..]
            .iter()
            .find_map(|e| match e {
                OfflineManagerEvent::SyncFinished(r) => Some(r.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(report.songs_changed, 1);

        let marked = s.f.file(id).unwrap();
        assert_eq!(marked.remote, RemoteState::Changed);
        assert!(marked.has_file());
        assert!(Path::new(&s.absolute(&marked.path)).exists());
        assert!(
            s.f.offline(|store| store.playable_file(id).unwrap())
                .is_some()
        );

        assert!(s.wait_idle().await);
        let after = s.f.file(id).unwrap();
        assert_eq!(after.remote, RemoteState::Current);
        assert_eq!(after.state, FileState::Ready);
        assert_eq!(content_of(&s.absolute(&after.path)), new_content);
        assert_eq!(
            after.server.size,
            if change_of_size { 12345 } else { 30_000_000 }
        );
        assert_eq!(s.f.file("s0-0-1").unwrap().remote, RemoteState::Current);
        assert_eq!(s.f.server.stream_calls().len(), 5);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_song_that_the_server_deleted_stays_as_missing_and_comes_back() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    assert!(s.wait_idle().await);
    let id = "s0-0-1";
    let path = s.absolute(&s.f.file(id).unwrap().path);

    s.f.server
        .state
        .lock()
        .unwrap()
        .removed_songs
        .insert(id.to_owned());
    let mut report = s.sync().await;
    assert_eq!(report.songs_missing, 1);
    assert_eq!(report.pins_failed, 0);
    let file = s.f.file(id).unwrap();
    assert_eq!(file.remote, RemoteState::Missing);
    assert_eq!(file.state, FileState::Ready);
    assert!(Path::new(&path).exists());
    assert_eq!(s.members(PinKind::Album, "al0-0").len(), 4);
    assert!(s.playable().contains(&id.to_owned()));

    let calls = s.f.server.stream_calls().len();
    report = s.sync().await;
    assert_eq!(report.songs_missing, 0);
    assert_eq!(s.f.server.stream_calls().len(), calls);

    s.f.server.state.lock().unwrap().removed_songs.remove(id);
    report = s.sync().await;
    assert_eq!(s.f.file(id).unwrap().remote, RemoteState::Current);
    assert_eq!(report.songs_changed, 0);
    assert_eq!(s.f.server.stream_calls().len(), calls);

    s.f.server
        .state
        .lock()
        .unwrap()
        .removed_songs
        .insert(id.to_owned());
    s.sync().await;
    assert_eq!(s.f.file(id).unwrap().remote, RemoteState::Missing);
    assert!(s.unpin(PinKind::Album, "al0-0").await);
    assert!(!Path::new(&path).exists());
    assert!(s.f.file(id).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_song_that_leaves_a_playlist_goes_when_no_pin_needs_it_and_the_other_songs_stay() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Playlist, "p1").await.unwrap();
    s.pin(PinKind::Song, "s0-0-0").await.unwrap();
    assert!(s.wait_idle().await);
    let leaving = "s0-0-1";
    let leaving_path = s.absolute(&s.f.file(leaving).unwrap().path);

    s.f.server
        .add_playlist("p1", "Favourites mix", USER, false, &["s0-1-0"]);
    let report = s.sync().await;
    assert_eq!(report.songs_added, 1);
    assert_eq!(report.songs_removed, 2);
    assert_eq!(report.songs_missing, 0);
    assert_eq!(
        s.members(PinKind::Playlist, "p1"),
        vec!["s0-1-0".to_owned()]
    );
    assert!(!Path::new(&leaving_path).exists());
    assert!(s.f.file(leaving).is_none());
    assert_eq!(s.f.file("s0-0-0").unwrap().state, FileState::Ready);
    assert_eq!(s.playable(), vec!["s0-0-0".to_owned(), "s0-1-0".to_owned()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_playlist_that_the_server_deleted_keeps_its_pin_and_its_songs() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Playlist, "p1").await.unwrap();
    assert!(s.wait_idle().await);
    s.f.server.remove_playlist("p1");
    let report = s.sync().await;
    assert_eq!(report.outcome, OfflineSyncOutcome::Done);
    assert_eq!(report.pins_failed, 0);
    assert_eq!(
        report.songs_removed + report.songs_missing + report.songs_changed,
        0
    );
    assert_eq!(s.members(PinKind::Playlist, "p1").len(), 2);
    assert_eq!(s.playable().len(), 2);
    for id in s.playable() {
        assert_eq!(s.f.file(&id).unwrap().remote, RemoteState::Current);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_album_that_the_server_deleted_makes_its_songs_missing() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Album, "al0-1").await.unwrap();
    s.pin(PinKind::Song, "s0-0-3").await.unwrap();
    assert!(s.wait_idle().await);
    s.f.server
        .state
        .lock()
        .unwrap()
        .removed_songs
        .insert("s0-0-3".to_owned());
    let report = s.sync().await;
    assert_eq!(report.songs_missing, 1);
    assert_eq!(s.f.file("s0-0-3").unwrap().remote, RemoteState::Missing);
    assert_eq!(s.f.file("s0-0-3").unwrap().state, FileState::Ready);
    assert_eq!(s.playable().len(), 5);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unreachable_server_leaves_everything_as_it_is() {
    for stopped in [true, false] {
        let s = Setup::new(true, 4, 2).await;
        s.pin(PinKind::Album, "al0-0").await.unwrap();
        s.pin(PinKind::Playlist, "p1").await.unwrap();
        assert!(s.wait_idle().await);
        let before = s.playable();

        s.f.server.set_album_song_count(0, 0, 2);
        s.f.server
            .state
            .lock()
            .unwrap()
            .removed_songs
            .insert("s0-0-3".to_owned());
        if stopped {
            s.f.server.stop();
        } else {
            s.f.server.state.lock().unwrap().offline = true;
        }
        let report = s.sync().await;
        assert_eq!(report.outcome, OfflineSyncOutcome::Unreachable);
        assert!(!report.error.is_empty());
        assert_eq!(report.pins_failed, 0);
        assert_eq!(
            report.songs_removed + report.songs_added + report.songs_missing + report.songs_changed,
            0
        );
        assert!(!s.manager.is_syncing());
        assert_eq!(s.playable(), before);
        assert_eq!(s.members(PinKind::Album, "al0-0"), Fixture::song_ids(4));
        for id in &before {
            assert_eq!(s.f.file(id).unwrap().remote, RemoteState::Current);
            assert_eq!(s.f.file(id).unwrap().state, FileState::Ready);
        }
        assert_eq!(media_files_under(&s.f.root()).len(), 4);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_failure_of_one_pin_does_not_stop_the_others() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    s.pin(PinKind::Playlist, "p1").await.unwrap();
    assert!(s.wait_idle().await);
    s.f.server.state.lock().unwrap().failing_endpoint = "getAlbum".to_owned();
    s.f.server.add_playlist(
        "p1",
        "Favourites mix",
        USER,
        false,
        &["s0-0-1", "s0-0-0", "s0-1-1"],
    );
    let report = s.sync().await;
    assert_eq!(report.outcome, OfflineSyncOutcome::Done);
    assert_eq!(report.pins_checked, 2);
    assert_eq!(report.pins_failed, 1);
    assert!(!report.error.is_empty());
    assert_eq!(report.songs_added, 1);
    assert!(s.playable().contains(&"s0-1-1".to_owned()));
    assert_eq!(s.members(PinKind::Album, "al0-0"), Fixture::song_ids(4));
}

#[tokio::test(flavor = "multi_thread")]
async fn no_sync_and_no_download_run_in_offline_mode() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    assert!(s.wait_idle().await);
    s.manager.set_allowed(false);
    assert!(!s.manager.is_allowed());
    let hits = s.f.server.hits("/rest/getAlbum");
    let report = s.sync().await;
    assert_eq!(report.outcome, OfflineSyncOutcome::NotAllowed);
    assert_eq!(s.f.server.hits("/rest/getAlbum"), hits);
    assert!(!s.manager.is_syncing());
    assert_eq!(s.playable(), Fixture::song_ids(4));
    s.manager.set_allowed(true);
    assert_eq!(s.sync().await.outcome, OfflineSyncOutcome::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_folder_the_pin_is_stored_and_nothing_is_downloaded() {
    let s = Setup::new(false, 4, 2).await;
    assert!(!s.manager.storage_chosen());
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    assert_eq!(
        s.count_events(|e| matches!(e, OfflineManagerEvent::StorageNotChosen)),
        1
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(s.f.server.stream_calls().len(), 0);
    assert_eq!(s.f.server.hits("/rest/getCoverArt"), 0);
    assert_eq!(s.manager.downloader().stop_reason(), StopReason::NoStorage);
    assert!(s.playable().is_empty());
    assert_eq!(s.members(PinKind::Album, "al0-0").len(), 4);
    assert!(files_under(&s.f.root()).is_empty());

    s.manager
        .set_settings(OfflineSettings::from_stored(&s.f.root(), "original", true));
    assert!(s.wait_idle().await);
    assert_eq!(s.playable().len(), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn changing_the_folder_moves_the_files_and_keeps_them_playable() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    assert!(s.wait_idle().await);
    let old_root = s.f.root();
    let new_root = s.f.dir.path().join("moved").to_string_lossy().into_owned();
    let before = s.f.file("s0-0-2").unwrap();

    let start = s.events.lock().unwrap().len();
    s.manager.change_storage_directory(&new_root);
    assert!(s.manager.is_moving_storage());
    assert!(
        wait_sync(|| {
            s.events.lock().unwrap()[start..]
                .iter()
                .any(|e| matches!(e, OfflineManagerEvent::StorageMoveFinished { .. }))
        })
        .await
    );
    {
        let guard = s.events.lock().unwrap();
        let slice = &guard[start..];
        let finished = slice
            .iter()
            .find_map(|e| match e {
                OfflineManagerEvent::StorageMoveFinished {
                    ok,
                    cancelled: _,
                    error,
                } => Some((*ok, *error)),
                _ => None,
            })
            .unwrap();
        assert!(finished.0);
        assert_eq!(finished.1, StorageMoveError::None);
        assert_eq!(
            slice
                .iter()
                .filter(|e| matches!(e, OfflineManagerEvent::SettingsChanged(_)))
                .count(),
            1
        );
        let settings_dir = slice
            .iter()
            .find_map(|e| match e {
                OfflineManagerEvent::SettingsChanged(st) => Some(st.storage_directory.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(settings_dir, new_root);
        assert!(
            slice
                .iter()
                .any(|e| matches!(e, OfflineManagerEvent::StorageMoveProgress(_)))
        );
    }
    assert!(!s.manager.is_moving_storage());
    assert_eq!(s.manager.storage_root(), new_root);
    assert_eq!(s.f.file("s0-0-2").unwrap().path, before.path);
    assert_eq!(
        content_of(&s.absolute(&before.path)),
        s.f.server.file_of("s0-0-2")
    );
    assert!(s.absolute(&before.path).starts_with(&new_root));
    assert!(files_under(&old_root).is_empty());
    assert_eq!(s.playable(), Fixture::song_ids(4));

    s.pin(PinKind::Album, "al0-1").await.unwrap();
    assert!(s.wait_idle().await);
    assert_eq!(media_files_under(&new_root).len(), 8);
    assert!(files_under(&old_root).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_that_cannot_be_used_leaves_the_old_folder_in_use() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    assert!(s.wait_idle().await);
    let before = s.f.file("s0-0-0").unwrap();

    let a_file = s.f.dir.path().join("a-file");
    File::create(&a_file).unwrap();
    let a_file_s = a_file.to_string_lossy().into_owned();
    let inside = format!("{}/inside", s.f.root());
    let parent_dir = s.f.dir.path().to_string_lossy().into_owned();
    let bad = [
        ("", StorageMoveError::NotAbsolute),
        ("relative/path", StorageMoveError::NotAbsolute),
        (a_file_s.as_str(), StorageMoveError::NotUsable),
        (&s.f.root(), StorageMoveError::SameFolder),
        (inside.as_str(), StorageMoveError::Nested),
        (parent_dir.as_str(), StorageMoveError::Nested),
    ];

    for (directory, expected) in bad {
        let start = s.events.lock().unwrap().len();
        s.manager.change_storage_directory(directory);
        assert!(
            wait_sync(|| {
                s.events.lock().unwrap()[start..]
                    .iter()
                    .any(|e| matches!(e, OfflineManagerEvent::StorageMoveFinished { .. }))
            })
            .await,
            "directory={directory:?}"
        );
        let guard = s.events.lock().unwrap();
        let (ok, err) = guard[start..]
            .iter()
            .find_map(|e| match e {
                OfflineManagerEvent::StorageMoveFinished { ok, error, .. } => Some((*ok, *error)),
                _ => None,
            })
            .unwrap();
        assert!(!ok, "directory={directory:?}");
        assert_eq!(err, expected, "directory={directory:?}");
        assert!(!s.manager.is_moving_storage());
        assert_eq!(s.manager.storage_root(), s.f.root());
    }
    assert_eq!(
        content_of(&s.absolute(&before.path)),
        s.f.server.file_of("s0-0-0")
    );
    assert_eq!(s.playable(), Fixture::song_ids(4));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_move_leaves_the_files_where_they_were() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    assert!(s.wait_idle().await);
    let new_root = s.f.dir.path().join("moved").to_string_lossy().into_owned();

    let start = s.events.lock().unwrap().len();
    s.manager.change_storage_directory(&new_root);
    s.manager.cancel_storage_move();
    assert!(
        wait_sync(|| {
            s.events.lock().unwrap()[start..]
                .iter()
                .any(|e| matches!(e, OfflineManagerEvent::StorageMoveFinished { .. }))
        })
        .await
    );
    let (ok, cancelled, settings_count) = {
        let guard = s.events.lock().unwrap();
        let slice = &guard[start..];
        let (ok, cancelled) = slice
            .iter()
            .find_map(|e| match e {
                OfflineManagerEvent::StorageMoveFinished { ok, cancelled, .. } => {
                    Some((*ok, *cancelled))
                }
                _ => None,
            })
            .unwrap();
        let settings_count = slice
            .iter()
            .filter(|e| matches!(e, OfflineManagerEvent::SettingsChanged(_)))
            .count();
        (ok, cancelled, settings_count)
    };
    if ok {
        assert!(!cancelled);
        assert_eq!(s.manager.storage_root(), new_root);
        assert!(files_under(&s.f.root()).is_empty());
    } else {
        assert!(cancelled);
        assert_eq!(settings_count, 0);
        assert_eq!(s.manager.storage_root(), s.f.root());
        assert!(files_under(&new_root).is_empty());
    }
    assert_eq!(s.playable(), Fixture::song_ids(4));
    for id in s.playable() {
        assert!(Path::new(&s.absolute(&s.f.file(&id).unwrap().path)).exists());
    }
    s.pin(PinKind::Album, "al0-1").await.unwrap();
    assert!(s.wait_idle().await);
    assert_eq!(s.playable().len(), 8);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_quality_downloads_again_and_the_old_files_stay_playable_until_then() {
    let s = Setup::new(true, 4, 2).await;
    s.f.server.state.lock().unwrap().latency_ms = 250;
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    assert!(s.wait_idle().await);
    assert!(s.f.file("s0-0-0").unwrap().path.ends_with(".flac"));
    let old_path = s.absolute(&s.f.file("s0-0-0").unwrap().path);

    let settings = OfflineSettings::from_stored(&s.f.root(), "mp3@64", true);
    s.manager.set_settings(settings);
    assert!(s.wait_idle().await);
    assert_eq!(s.f.file("s0-0-0").unwrap().quality, "original");
    assert_eq!(s.f.server.stream_calls().len(), 4);

    let start = s.events.lock().unwrap().len();
    s.manager.redownload_all();
    assert!(
        wait_sync(|| {
            s.events.lock().unwrap()[start..]
                .iter()
                .any(|e| matches!(e, OfflineManagerEvent::RedownloadQueued(_)))
        })
        .await
    );
    let queued = s.events.lock().unwrap()[start..]
        .iter()
        .find_map(|e| match e {
            OfflineManagerEvent::RedownloadQueued(n) => Some(*n),
            _ => None,
        })
        .unwrap();
    assert_eq!(queued, 4);
    assert!(
        s.f.offline(|store| store.playable_file("s0-0-0").unwrap())
            .is_some()
    );
    assert!(Path::new(&old_path).exists());

    assert!(s.wait_idle().await);
    for id in Fixture::song_ids(4) {
        let file = s.f.file(&id).unwrap();
        assert_eq!(file.state, FileState::Ready);
        assert_eq!(file.quality, "mp3@64");
        assert!(file.path.ends_with(".mp3"));
        assert_eq!(
            content_of(&s.absolute(&file.path)),
            common::transcode_of(&s.f.server.file_of(&id), 64)
        );
    }
    assert!(!Path::new(&old_path).exists());
    assert_eq!(media_files_under(&s.f.root()).len(), 4);

    let start2 = s.events.lock().unwrap().len();
    s.manager.redownload_all();
    assert!(
        wait_sync(|| {
            s.events.lock().unwrap()[start2..]
                .iter()
                .any(|e| matches!(e, OfflineManagerEvent::RedownloadQueued(_)))
        })
        .await
    );
    let again = s.events.lock().unwrap()[start2..]
        .iter()
        .find_map(|e| match e {
            OfflineManagerEvent::RedownloadQueued(n) => Some(*n),
            _ => None,
        })
        .unwrap();
    assert_eq!(again, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pinned_playlist_gives_the_album_and_artist_rows_of_its_songs_and_they_stay_after_a_prune()
 {
    let s = Setup::new(true, 4, 2).await;
    s.f.server
        .add_playlist("p2", "Mix", USER, false, &["s0-0-0", "s0-1-2"]);
    s.pin(PinKind::Playlist, "p2").await.unwrap();
    assert!(s.wait_idle().await);

    let rows = || {
        s.f.library
            .run_blocking(|lib| {
                let mut ids = Vec::new();
                for id in lib.album_ids().unwrap() {
                    ids.push(format!("album:{id}"));
                }
                let q = LibraryQuery {
                    entity: LibraryEntity::Artist,
                    ..LibraryQuery::default()
                };
                for artist in lib.fetch_artists(&q, 0, 100).unwrap() {
                    ids.push(format!("artist:{}", artist.id));
                }
                ids.sort();
                ids
            })
            .unwrap()
    };
    let expected = vec![
        "album:al0-0".to_owned(),
        "album:al0-1".to_owned(),
        "artist:ar0".to_owned(),
    ];
    assert!(wait_sync(|| rows() == expected).await);
    let song_count =
        s.f.library
            .run_blocking(|lib| {
                lib.count(&LibraryQuery {
                    entity: LibraryEntity::Song,
                    ..LibraryQuery::default()
                })
                .unwrap()
            })
            .unwrap();
    assert_eq!(song_count, 2);

    s.f.library
        .run_blocking(|lib| {
            let stray = Album {
                id: "stray".to_owned(),
                name: "Stray".to_owned(),
                ..Album::default()
            };
            lib.upsert_albums(&[stray], 1).unwrap();
            lib.prune(1_000_000).unwrap();
        })
        .unwrap();
    assert_eq!(rows(), expected);
    let song_count2 =
        s.f.library
            .run_blocking(|lib| {
                lib.count(&LibraryQuery {
                    entity: LibraryEntity::Song,
                    ..LibraryQuery::default()
                })
                .unwrap()
            })
            .unwrap();
    assert_eq!(song_count2, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_song_pin_gives_its_album_row_and_a_second_sync_asks_no_again() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Song, "s0-1-3").await.unwrap();
    assert!(s.wait_idle().await);
    assert!(
        wait_sync(|| {
            s.f.library
                .run_blocking(|lib| lib.album_ids().unwrap())
                .unwrap()
                == vec!["al0-1".to_owned()]
        })
        .await
    );
    s.f.server.clear_hits();
    assert_eq!(s.sync().await.outcome, OfflineSyncOutcome::Done);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(s.f.server.hits("/rest/getAlbum"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_that_runs_during_a_move_starts_again_in_the_new_folder_without_a_part_file() {
    let s = Setup::new(true, 1, 1).await;
    let id = "s0-0-0";
    let now = Arc::new(AtomicI64::new(1_000_000));
    let now_ref = Arc::clone(&now);
    s.manager
        .downloader()
        .set_clock(Arc::new(move || now_ref.load(Ordering::SeqCst)));
    s.manager
        .downloader()
        .set_retry_delays(vec![60_000, 60_000, 60_000]);
    s.f.server.state.lock().unwrap().stream_cuts.insert(
        id.to_owned(),
        common::StreamCut {
            bytes: 3000,
            once: true,
        },
    );
    s.pin(PinKind::Song, id).await.unwrap();
    assert!(
        wait_sync(|| {
            s.manager
                .downloader()
                .progress_of(id)
                .is_some_and(|p| p.state == TransferState::WaitingForRetry)
        })
        .await
    );
    // The cover pass writes the cover of the song at the same time. Wait until that write ends. Then only the song part file is left.
    assert!(
        wait_sync(|| {
            files_under(&s.f.root())
                .iter()
                .any(|f| f.contains("/covers/") && !f.ends_with(".part"))
        })
        .await
    );
    let part_files = |root: &str| -> Vec<String> {
        files_under(root)
            .into_iter()
            .filter(|f| f.ends_with(".part"))
            .collect()
    };
    assert_eq!(part_files(&s.f.root()).len(), 1);

    let new_root = s.f.dir.path().join("moved").to_string_lossy().into_owned();
    let start = s.events.lock().unwrap().len();
    s.manager.change_storage_directory(&new_root);
    assert!(
        wait_sync(|| {
            s.events.lock().unwrap()[start..]
                .iter()
                .any(|e| matches!(e, OfflineManagerEvent::StorageMoveFinished { .. }))
        })
        .await
    );
    let ok = s.events.lock().unwrap()[start..]
        .iter()
        .find_map(|e| match e {
            OfflineManagerEvent::StorageMoveFinished { ok, .. } => Some(*ok),
            _ => None,
        })
        .unwrap();
    assert!(ok);
    assert!(part_files(&new_root).is_empty());
    assert!(files_under(&s.f.root()).is_empty());

    let calls_before = s.f.server.stream_calls().len();
    now.fetch_add(60_000, Ordering::SeqCst);
    s.manager.downloader().process_retries();
    assert!(s.wait_idle().await);
    assert_eq!(s.f.file(id).unwrap().state, FileState::Ready);
    let calls = s.f.server.stream_calls();
    assert_eq!(calls.len(), calls_before + 1);
    assert!(calls.last().unwrap().range.is_empty());
    assert_eq!(
        content_of(&s.absolute(&s.f.file(id).unwrap().path)),
        s.f.server.file_of(id)
    );
    assert!(
        s.absolute(&s.f.file(id).unwrap().path)
            .starts_with(&new_root)
    );
    assert!(part_files(&new_root).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_index_of_local_files_follows_ready_removed_moved_and_replaced_files() {
    let s = Setup::new(true, 4, 2).await;
    let index = s.manager.local_files();
    let paths_match = |ids: &[String]| -> bool {
        for id in ids {
            let Some(file) = s.f.file(id) else {
                return false;
            };
            if index.song_path(id) != s.absolute(&file.path) {
                return false;
            }
        }
        true
    };
    assert_eq!(index.count(), 0);

    s.pin(PinKind::Album, "al0-0").await.unwrap();
    assert!(s.wait_idle().await);
    assert!(wait_sync(|| index.count() == 4 && paths_match(&Fixture::song_ids(4))).await);
    let before = index.song_path("s0-0-0");
    assert!(Path::new(&before).exists());

    let new_root =
        s.f.dir
            .path()
            .join("folder with spaces and ä")
            .to_string_lossy()
            .into_owned();
    let start = s.events.lock().unwrap().len();
    s.manager.change_storage_directory(&new_root);
    assert!(
        wait_sync(|| {
            s.events.lock().unwrap()[start..]
                .iter()
                .any(|e| matches!(e, OfflineManagerEvent::StorageMoveFinished { .. }))
        })
        .await
    );
    assert!(index.song_path("s0-0-0").starts_with(&new_root));
    assert!(Path::new(&index.song_path("s0-0-0")).exists());
    assert_eq!(index.count(), 4);

    s.manager
        .set_settings(OfflineSettings::from_stored(&new_root, "mp3@64", true));
    s.manager.redownload_all();
    assert!(
        wait_sync(|| {
            s.manager.downloader().is_idle() && index.song_path("s0-0-0").ends_with(".mp3")
        })
        .await
    );
    assert!(wait_sync(|| paths_match(&Fixture::song_ids(4))).await);
    assert!(Path::new(&index.song_path("s0-0-3")).exists());

    assert!(s.unpin(PinKind::Album, "al0-0").await);
    assert!(wait_sync(|| index.count() == 0).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_file_leaves_the_index_and_the_downloader_makes_it_again() {
    let s = Setup::new(true, 4, 2).await;
    let id = "s0-0-1";
    s.pin(PinKind::Song, id).await.unwrap();
    assert!(s.wait_idle().await);
    let index = s.manager.local_files();
    assert!(wait_sync(|| index.has_song(id)).await);
    let path = index.song_path(id);
    fs::remove_file(&path).unwrap();

    s.manager.report_lost_file(id);
    assert!(!index.has_song(id));
    assert!(
        wait_sync(|| {
            s.f.file(id).is_some_and(|f| f.state == FileState::Ready) && Path::new(&path).exists()
        })
        .await
    );
    assert!(s.wait_idle().await);
    assert_eq!(content_of(&path), s.f.server.file_of(id));
    assert!(wait_sync(|| index.song_path(id) == path).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_server_replaces_the_library_and_the_index() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    assert!(s.wait_idle().await);
    let index = s.manager.local_files();
    assert!(wait_sync(|| index.count() == 4).await);

    s.manager.set_server(None, None, None, "");
    assert_eq!(index.count(), 0);
    assert_eq!(s.manager.downloader().stop_reason(), StopReason::NoServer);

    s.manager.set_server(
        Some(Arc::clone(&s.f.library)),
        Some(Arc::clone(&s.f.client)),
        Some(Arc::clone(&s.f.lyrics) as _),
        Fixture::profile_id(),
    );
    assert!(wait_sync(|| index.count() == 4).await);
    assert!(wait_sync(|| s.manager.downloader().is_idle()).await);

    s.pin(PinKind::Album, "al0-1").await.unwrap();
    assert!(s.wait_idle().await);
    assert!(wait_sync(|| index.count() == 8).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn stored_lyrics_answer_with_the_server_stopped() {
    let s = Setup::new(true, 4, 2).await;
    s.f.server.state.lock().unwrap().lyrics.insert(
        "s0-0-2".to_owned(),
        FakeLyrics {
            synced: true,
            offset_ms: 0,
            lines: vec![(0, "la la".to_owned()), (2000, "li li".to_owned())],
        },
    );
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    assert!(s.wait_idle().await);
    s.f.server.stop();
    s.f.server.clear_hits();

    let fetch = |song_id: &str| {
        let mgr = Arc::clone(&s.manager);
        let lyrics_fetcher = Arc::clone(&s.f.lyrics);
        let song_id = song_id.to_owned();
        async move {
            if let Some(local) = mgr.look_up_lyrics(&song_id).await {
                return local;
            }
            lyrics_fetcher
                .fetch(LyricsRequest {
                    song_id,
                    artist: "Artist".to_owned(),
                    title: "Title".to_owned(),
                    album: "Album".to_owned(),
                    duration_ms: 200_000,
                })
                .await
        }
    };

    let mut found = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while tokio::time::Instant::now() < deadline {
        if let Some(LyricsFetchOutcome::Found { lyrics, source }) =
            s.manager.look_up_lyrics("s0-0-2").await
        {
            found = Some((lyrics, source));
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let (lyrics, source) = found.expect("cached lyrics found");
    assert!(lyrics.synced);
    assert_eq!(lyrics.lines.len(), 2);
    assert_eq!(lyrics.lines[1].text, "li li");
    assert_eq!(source, "server");

    assert_eq!(fetch("s0-0-0").await, LyricsFetchOutcome::NotFound);
    assert_eq!(fetch("s0-1-0").await, LyricsFetchOutcome::Failed);
    assert_eq!(s.f.server.hits("/rest/getLyricsBySongId"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pins_list_and_the_signals_follow_the_pins() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Album, "al0-1").await.unwrap();
    s.pin(PinKind::Playlist, "p1").await.unwrap();
    assert!(s.wait_idle().await);
    assert!(s.count_events(|e| matches!(e, OfflineManagerEvent::PinsChanged)) >= 2);
    let pins: Vec<OfflinePin> = s.manager.pins_async().await;
    assert_eq!(pins.len(), 2);
    assert_eq!(pins[0].name, "Album 0000-1");
    assert_eq!(pins[0].playable_count, 4);
    assert_eq!(pins[1].kind, PinKind::Playlist);
    assert_eq!(pins[1].song_count, 2);
}

/// The songs of the fake server say that they have 30 MB each. An album of four songs says 120 MB.
const SONG_BYTES: i64 = 30_000_000;

#[tokio::test(flavor = "multi_thread")]
async fn a_pin_that_goes_over_the_download_limit_is_refused_and_leaves_nothing() {
    let s = Setup::new(true, 4, 2).await;
    s.manager.set_limit_bytes(3 * SONG_BYTES);
    assert_eq!(
        s.pin(PinKind::Album, "al0-0").await.unwrap_err(),
        PinError::OverLimit
    );
    assert!(s.f.offline(|store| store.pins().unwrap()).is_empty());
    assert!(
        s.f.offline(|store| store.needed_song_ids().unwrap())
            .is_empty()
    );
    assert_eq!(s.f.server.stream_calls().len(), 0);

    // A limit that holds the album lets the pin through. A limit of 0 means no limit.
    s.manager.set_limit_bytes(4 * SONG_BYTES);
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    assert!(s.wait_idle().await);
    s.manager.set_limit_bytes(0);
    s.pin(PinKind::Album, "al0-1").await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_download_limit_counts_a_song_that_two_pins_share_only_once() {
    let s = Setup::new(true, 4, 2).await;
    s.manager.set_limit_bytes(4 * SONG_BYTES + SONG_BYTES / 2);
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    // The playlist p1 holds songs of the album only. They are needed already, so they add nothing.
    s.pin(PinKind::Playlist, "p1").await.unwrap();
    assert_eq!(s.f.offline(|store| store.pins().unwrap()).len(), 2);
    // A second album adds four songs that no pin needs, and goes over the limit.
    assert_eq!(
        s.pin(PinKind::Album, "al0-1").await.unwrap_err(),
        PinError::OverLimit
    );
    assert_eq!(s.f.offline(|store| store.pins().unwrap()).len(), 2);
    assert!(s.wait_idle().await);
    assert_eq!(s.playable(), Fixture::song_ids(4));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_download_limit_never_removes_files_that_exist() {
    let s = Setup::new(true, 4, 2).await;
    s.pin(PinKind::Album, "al0-0").await.unwrap();
    assert!(s.wait_idle().await);
    s.manager.set_limit_bytes(1);
    assert_eq!(s.playable(), Fixture::song_ids(4));
    assert_eq!(media_files_under(&s.f.root()).len(), 4);
    assert_eq!(
        s.pin(PinKind::Album, "al0-1").await.unwrap_err(),
        PinError::OverLimit
    );
}
