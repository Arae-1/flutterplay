// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_offlinedownloader.cpp.

mod common;

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{
    DEFAULT_LAST_MODIFIED, DEFAULT_UPDATED_AT, FakeLyrics, Fixture, ONE_PIXEL_PNG, transcode_of,
    wait_sync,
};
use flutterplay_api::ConfirmedOrigins;
use flutterplay_offline::{
    FileState, OfflineDownloader, OfflineDownloaderEvent, OfflineError, OfflineErrorCode,
    OfflineQuality, OfflineStorage, OfflineStore, PinKind, RemoteState, ReqwestDownloader,
    StopReason, TransferState,
};
use flutterplay_platform::Downloader;

const PLENTY_OF_SPACE: i64 = 100 * 1024 * 1024 * 1024;

fn content_of(path: &str) -> Vec<u8> {
    fs::read(path).unwrap_or_default()
}

fn collect_parts(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if entry.file_type().is_ok_and(|ft| ft.is_dir()) {
            collect_parts(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("part") {
            out.push(p.to_string_lossy().into_owned());
        }
    }
}

fn part_files_in(dir: &str) -> Vec<String> {
    let mut out = Vec::new();
    collect_parts(Path::new(dir), &mut out);
    out
}

fn count_files(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut n = 0;
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|ft| ft.is_dir()) {
            n += count_files(&entry.path());
        } else {
            n += 1;
        }
    }
    n
}

struct Setup {
    f: Fixture,
    downloader: Arc<OfflineDownloader>,
    events: Arc<Mutex<Vec<OfflineDownloaderEvent>>>,
}

impl Setup {
    async fn new(songs: i32, albums: i32) -> Self {
        let f = Fixture::new(songs, albums).await;
        let handle = tokio::runtime::Handle::current();
        let reqwest_dl =
            Arc::new(ReqwestDownloader::new(handle, ConfirmedOrigins::default()).unwrap());
        let dl_trait: Arc<dyn Downloader> = reqwest_dl.clone();
        let downloader = OfflineDownloader::new(
            Arc::clone(&f.transport),
            dl_trait,
            Arc::clone(&f.runtime) as _,
        );
        let weak_dl = Arc::downgrade(&downloader);
        reqwest_dl.set_metadata_listener(Some(Arc::new(move |id, meta| {
            if let Some(d) = weak_dl.upgrade() {
                d.on_transfer_metadata(id, meta);
            }
        })));
        downloader.set_library(Some(Arc::clone(&f.library)));
        downloader.set_client(Some(Arc::clone(&f.client)));
        downloader.set_lyrics_fetcher(Some(Arc::clone(&f.lyrics) as _));
        downloader.set_storage(&f.root(), Fixture::profile_id());
        downloader.set_free_space_function(Arc::new(|_| PLENTY_OF_SPACE));
        downloader.set_retry_delays(vec![0, 0, 0]);
        let events = Arc::new(Mutex::new(Vec::new()));
        let events_ref = Arc::clone(&events);
        downloader.add_listener(Arc::new(move |ev| {
            events_ref.lock().unwrap().push(ev);
        }));
        Self {
            f,
            downloader,
            events,
        }
    }

    async fn run_until_idle(&self) -> bool {
        self.downloader.start();
        wait_sync(|| self.downloader.is_idle()).await
    }

    fn absolute(&self, relative: &str) -> String {
        OfflineStorage::new(&self.f.root(), Fixture::profile_id()).absolute_path(relative)
    }

    fn count_events(&self, pred: impl Fn(&OfflineDownloaderEvent) -> bool) -> usize {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| pred(e))
            .count()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_album_is_downloaded_with_its_covers_and_lyrics() {
    let s = Setup::new(3, 1).await;
    s.f.server.state.lock().unwrap().lyrics.insert(
        "s0-0-1".to_owned(),
        FakeLyrics {
            synced: true,
            offset_ms: 0,
            lines: vec![(0, "first".to_owned()), (1000, "second".to_owned())],
        },
    );
    s.f.pin_album(&Fixture::song_ids(3));
    assert!(s.run_until_idle().await);

    for id in Fixture::song_ids(3) {
        let file = s.f.file(&id).unwrap();
        assert_eq!(file.state, FileState::Ready);
        assert_eq!(file.remote, RemoteState::Current);
        assert_eq!(file.quality, "original");
        assert_eq!(file.suffix, "flac");
        assert_eq!(file.server.size, 30_000_000);
        assert_eq!(file.server.marker, DEFAULT_UPDATED_AT);
        assert_eq!(file.content_type, "audio/flac");
        let expected = s.f.server.file_of(&id);
        assert_eq!(file.size, expected.len() as i64);
        assert_eq!(content_of(&s.absolute(&file.path)), expected);
    }
    assert!(part_files_in(&s.f.root()).is_empty());

    let calls = s.f.server.stream_calls();
    assert_eq!(calls.len(), 3);
    for call in &calls {
        assert_eq!(call.format, "raw");
        assert_eq!(call.max_bit_rate, 0);
        assert!(call.range.is_empty());
        assert_eq!(call.status, 200);
    }

    let cover_ids = s.f.offline(|store| store.needed_cover_art_ids().unwrap());
    assert_eq!(cover_ids.len(), 4);
    for id in cover_ids {
        let cover = content_of(&s.absolute(&OfflineStorage::relative_cover_path(&id)));
        assert_eq!(cover, ONE_PIXEL_PNG);
    }

    let lyrics =
        s.f.offline(|store| store.lyrics("s0-0-1").unwrap())
            .unwrap();
    assert!(lyrics.found);
    assert_eq!(lyrics.source, "server");
    assert_eq!(lyrics.lyrics.lines.len(), 2);
    let none =
        s.f.offline(|store| store.lyrics("s0-0-0").unwrap())
            .unwrap();
    assert!(!none.found);
    assert!(
        s.f.offline(|store| store.songs_without_lyrics().unwrap())
            .is_empty()
    );

    let overview = s.downloader.overview();
    assert_eq!(overview.ready, 3);
    assert_eq!(overview.queued + overview.downloading + overview.failed, 0);
    assert!(overview.ready_bytes > 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_transcode_is_stored_with_the_bytes_that_arrived() {
    let s = Setup::new(1, 1).await;
    s.downloader
        .set_quality(OfflineQuality::transcoded(64, "opus").unwrap());
    s.f.pin_album(&Fixture::song_ids(1));
    assert!(s.run_until_idle().await);

    let file = s.f.file("s0-0-0").unwrap();
    assert_eq!(file.state, FileState::Ready);
    assert_eq!(file.quality, "opus@64");
    assert_eq!(file.suffix, "opus");
    assert!(file.path.ends_with(".opus"));
    let expected = transcode_of(&s.f.server.file_of("s0-0-0"), 64);
    assert_eq!(content_of(&s.absolute(&file.path)), expected);
    assert_eq!(file.size, expected.len() as i64);

    let calls = s.f.server.stream_calls();
    assert_eq!(calls[0].max_bit_rate, 64);
    assert_eq!(calls[0].format, "opus");
    assert!(!calls[0].estimate_content_length);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_raw_transfer_that_stopped_goes_on_with_the_range_after_the_stop() {
    let s = Setup::new(1, 1).await;
    let id = "s0-0-0";
    s.f.server.state.lock().unwrap().stream_cuts.insert(
        id.to_owned(),
        common::StreamCut {
            bytes: 2500,
            once: true,
        },
    );
    s.f.pin_album(&Fixture::song_ids(1));
    assert!(s.run_until_idle().await);

    let file = s.f.file(id).unwrap();
    assert_eq!(file.state, FileState::Ready);
    assert_eq!(content_of(&s.absolute(&file.path)), s.f.server.file_of(id));
    let calls = s.f.server.stream_calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].status, 200);
    assert!(calls[0].range.is_empty());
    assert!(calls[1].range.starts_with("bytes="));
    assert_eq!(calls[1].if_range, DEFAULT_LAST_MODIFIED);
    assert_eq!(calls[1].status, 206);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_part_file_of_a_stop_goes_on_at_the_next_start() {
    let s = Setup::new(1, 1).await;
    let id = "s0-0-0";
    s.f.pin_album(&Fixture::song_ids(1));
    let whole = s.f.server.file_of(id);
    let half = whole.len() / 2;
    let relative = OfflineStorage::relative_song_path(id, "flac");
    let part = OfflineStorage::part_path(&s.absolute(&relative));
    fs::create_dir_all(Path::new(&part).parent().unwrap()).unwrap();
    fs::write(&part, &whole[..half]).unwrap();
    s.f.offline(|store| {
        store.mark_downloading(id).unwrap();
        store.set_part_validator(id, DEFAULT_LAST_MODIFIED).unwrap();
    });

    assert!(s.run_until_idle().await);
    assert_eq!(content_of(&s.absolute(&s.f.file(id).unwrap().path)), whole);
    let calls = s.f.server.stream_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].range, format!("bytes={half}-"));
    assert_eq!(calls[0].status, 206);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_part_file_of_an_other_version_starts_again() {
    for server_file_changed in [true, false] {
        let s = Setup::new(1, 1).await;
        let id = "s0-0-0";
        s.f.pin_album(&Fixture::song_ids(1));
        let whole = s.f.server.file_of(id);
        let relative = OfflineStorage::relative_song_path(id, "flac");
        let part = OfflineStorage::part_path(&s.absolute(&relative));
        fs::create_dir_all(Path::new(&part).parent().unwrap()).unwrap();
        let bad = if server_file_changed {
            vec![b'x'; whole.len() / 2]
        } else {
            vec![b'x'; whole.len() + 10]
        };
        fs::write(&part, &bad).unwrap();
        let validator = if server_file_changed {
            "Wed, 01 Jan 2025 00:00:00 GMT"
        } else {
            DEFAULT_LAST_MODIFIED
        };
        s.f.offline(|store| {
            store.mark_downloading(id).unwrap();
            store.set_part_validator(id, validator).unwrap();
        });

        assert!(s.run_until_idle().await);
        assert_eq!(content_of(&s.absolute(&s.f.file(id).unwrap().path)), whole);
        let calls = s.f.server.stream_calls();
        if server_file_changed {
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].status, 200);
        } else {
            assert_eq!(calls.len(), 2);
            assert_eq!(calls[0].status, 416);
            assert!(calls[1].range.is_empty());
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_transcode_that_stopped_starts_again_at_zero() {
    let s = Setup::new(1, 1).await;
    let id = "s0-0-0";
    s.downloader
        .set_quality(OfflineQuality::transcoded(128, "mp3").unwrap());
    s.f.server.state.lock().unwrap().stream_cuts.insert(
        id.to_owned(),
        common::StreamCut {
            bytes: 1500,
            once: true,
        },
    );
    s.f.pin_album(&Fixture::song_ids(1));
    assert!(s.run_until_idle().await);

    let file = s.f.file(id).unwrap();
    assert_eq!(file.state, FileState::Ready);
    assert_eq!(
        content_of(&s.absolute(&file.path)),
        transcode_of(&s.f.server.file_of(id), 128)
    );
    let calls = s.f.server.stream_calls();
    assert_eq!(calls.len(), 2);
    for call in &calls {
        assert!(call.range.is_empty());
        assert!(call.if_range.is_empty());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_truncated_transcode_is_never_ready() {
    for unsized_mode in [true, false] {
        let s = Setup::new(1, 1).await;
        let id = "s0-0-0";
        s.downloader
            .set_quality(OfflineQuality::transcoded(128, "mp3").unwrap());
        {
            let mut st = s.f.server.state.lock().unwrap();
            st.transcode_seekable = !unsized_mode;
            st.stream_cuts.insert(
                id.to_owned(),
                common::StreamCut {
                    bytes: 1500,
                    once: false,
                },
            );
        }
        s.f.pin_album(&Fixture::song_ids(1));
        assert!(s.run_until_idle().await);

        let file = s.f.file(id).unwrap();
        assert_eq!(file.state, FileState::Failed);
        assert!(!file.has_file());
        assert_eq!(file.error.code(), OfflineErrorCode::Network);
        assert_eq!(
            s.f.server.stream_calls().len(),
            OfflineDownloader::MAX_ATTEMPTS as usize
        );
        assert!(part_files_in(&s.f.root()).is_empty());
        assert!(
            s.f.offline(|store| store.playable_song_ids().unwrap())
                .is_empty()
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_error_body_is_not_stored() {
    let s = Setup::new(2, 1).await;
    s.f.server
        .state
        .lock()
        .unwrap()
        .error_body_songs
        .insert("s0-0-0".to_owned());
    s.f.pin_album(&Fixture::song_ids(2));
    assert!(s.run_until_idle().await);

    let bad = s.f.file("s0-0-0").unwrap();
    assert_eq!(bad.state, FileState::Failed);
    assert_eq!(bad.error.code(), OfflineErrorCode::ServerError);
    assert!(!bad.has_file());
    assert_eq!(s.f.file("s0-0-1").unwrap().state, FileState::Ready);
    let media_dir = Path::new(&s.f.root()).join("profile-1/media");
    assert_eq!(count_files(&media_dir), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_empty_file_is_refused_while_a_small_nonempty_file_succeeds() {
    let s = Setup::new(2, 1).await;
    let empty_id = "s0-0-0";
    let small_id = "s0-0-1";
    {
        let mut state = s.f.server.state.lock().unwrap();
        state.song_files.insert(empty_id.to_owned(), Vec::new());
        state.song_files.insert(small_id.to_owned(), vec![b'a'; 100]);
    }
    s.f.pin_album(&Fixture::song_ids(2));
    assert!(s.run_until_idle().await);

    let empty = s.f.file(empty_id).unwrap();
    assert_eq!(empty.state, FileState::Failed);
    assert_eq!(empty.error.code(), OfflineErrorCode::TooSmall);
    assert!(!empty.has_file());

    let small = s.f.file(small_id).unwrap();
    assert_eq!(small.state, FileState::Ready);
    assert!(small.has_file());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_error_gets_new_tries_and_then_succeeds() {
    let s = Setup::new(1, 1).await;
    let id = "s0-0-0";
    s.f.server.state.lock().unwrap().fail_next_streams = 2;
    s.f.pin_album(&Fixture::song_ids(1));
    assert!(s.run_until_idle().await);
    assert_eq!(s.f.file(id).unwrap().state, FileState::Ready);
    let calls = s.f.server.stream_calls();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[0].status, 500);
    assert_eq!(calls[2].status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_waits_before_new_tries_follow_the_clock() {
    let s = Setup::new(1, 1).await;
    let id = "s0-0-0";
    let now = Arc::new(AtomicI64::new(1_000_000));
    let now_ref = Arc::clone(&now);
    s.downloader
        .set_clock(Arc::new(move || now_ref.load(Ordering::SeqCst)));
    s.downloader.set_retry_delays(vec![5000, 15000, 60000]);
    s.f.server
        .state
        .lock()
        .unwrap()
        .failing_songs
        .insert(id.to_owned());
    s.f.pin_album(&Fixture::song_ids(1));
    s.downloader.start();

    let waits_for = |calls: usize, retry_at: i64| {
        let s = &s;
        async move {
            assert!(
                wait_sync(|| {
                    let progress = s.downloader.progress_of(id);
                    s.f.server.stream_calls().len() == calls
                        && progress
                            .as_ref()
                            .is_some_and(|p| p.state == TransferState::WaitingForRetry)
                })
                .await
            );
            let p = s.downloader.progress_of(id).unwrap();
            assert_eq!(p.retry_at, retry_at);
            assert_eq!(p.attempt, (calls + 1) as i32);
            assert_eq!(p.error, OfflineError::new(OfflineErrorCode::HttpError, 500));
            assert_eq!(s.f.file(id).unwrap().state, FileState::Queued);
        }
    };

    waits_for(1, now.load(Ordering::SeqCst) + 5000).await;

    s.downloader.process_retries();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(s.f.server.stream_calls().len(), 1);

    now.fetch_add(4999, Ordering::SeqCst);
    s.downloader.process_retries();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(s.f.server.stream_calls().len(), 1);

    now.fetch_add(1, Ordering::SeqCst);
    s.downloader.process_retries();
    waits_for(2, now.load(Ordering::SeqCst) + 15000).await;

    now.fetch_add(15000, Ordering::SeqCst);
    s.downloader.process_retries();
    waits_for(3, now.load(Ordering::SeqCst) + 60000).await;

    now.fetch_add(60000, Ordering::SeqCst);
    s.downloader.process_retries();

    assert!(wait_sync(|| s.f.file(id).unwrap().state == FileState::Failed).await);
    assert_eq!(s.f.server.stream_calls().len(), 4);
    assert_eq!(
        s.f.file(id).unwrap().error,
        OfflineError::new(OfflineErrorCode::HttpError, 500)
    );
    assert!(s.downloader.progress_of(id).is_none());

    s.f.server.state.lock().unwrap().failing_songs.clear();
    s.downloader.retry_failed();
    assert!(wait_sync(|| s.f.file(id).unwrap().state == FileState::Ready).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_stored_error_is_a_code_without_address_and_token() {
    let s = Setup::new(1, 1).await;
    let id = "s0-0-0";
    s.f.server
        .state
        .lock()
        .unwrap()
        .failing_songs
        .insert(id.to_owned());
    s.f.pin_album(&Fixture::song_ids(1));
    assert!(s.run_until_idle().await);
    let stored = s.f.file(id).unwrap().error.key();
    assert_eq!(stored, "http-error:500");
    assert!(!stored.contains("127.0.0.1"));
    assert!(!stored.contains(common::PASSWORD));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_disk_stops_all_downloads_until_the_user_resumes() {
    let s = Setup::new(3, 1).await;
    let free = Arc::new(AtomicI64::new(10 * 1024 * 1024));
    let free_ref = Arc::clone(&free);
    s.downloader
        .set_free_space_function(Arc::new(move |_| free_ref.load(Ordering::SeqCst)));
    s.f.pin_album(&Fixture::song_ids(3));
    s.downloader.start();

    assert!(wait_sync(|| s.downloader.stop_reason() == StopReason::DiskFull).await);
    assert!(
        wait_sync(|| {
            s.count_events(|e| {
                matches!(
                    e,
                    OfflineDownloaderEvent::StorageProblem {
                        reason: StopReason::DiskFull,
                        ..
                    }
                )
            }) == 1
        })
        .await
    );
    assert_eq!(
        s.count_events(|e| matches!(
            e,
            OfflineDownloaderEvent::StorageProblem {
                reason: StopReason::DiskFull,
                ..
            }
        )),
        1
    );
    assert!(!s.downloader.is_running());
    assert!(wait_sync(|| s.downloader.active_files().is_empty()).await);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(s.f.server.stream_calls().len(), 0);
    for id in Fixture::song_ids(3) {
        assert_eq!(s.f.file(&id).unwrap().state, FileState::Queued);
    }

    free.store(PLENTY_OF_SPACE, Ordering::SeqCst);
    s.downloader.resume();
    assert!(wait_sync(|| s.downloader.is_idle()).await);
    assert_eq!(s.downloader.overview().ready, 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_number_of_parallel_downloads_has_a_limit() {
    {
        let s = Setup::new(1, 1).await;
        assert_eq!(
            s.downloader.parallel_downloads(),
            OfflineDownloader::DEFAULT_PARALLEL_DOWNLOADS
        );
        s.downloader.set_parallel_downloads(10);
        assert_eq!(
            s.downloader.parallel_downloads(),
            OfflineDownloader::MAX_PARALLEL_DOWNLOADS
        );
        s.downloader.set_parallel_downloads(0);
        assert_eq!(s.downloader.parallel_downloads(), 1);
    }
    for limit in [2, 3] {
        let s = Setup::new(8, 1).await;
        s.f.server.state.lock().unwrap().latency_ms = 40;
        s.f.pin_album(&Fixture::song_ids(8));
        s.downloader.set_parallel_downloads(limit);
        let highest = Arc::new(AtomicI64::new(0));
        let highest_ref = Arc::clone(&highest);
        let dl_weak = Arc::downgrade(&s.downloader);
        s.downloader.add_listener(Arc::new(move |ev| {
            if matches!(
                ev,
                OfflineDownloaderEvent::FileStateChanged(_)
                    | OfflineDownloaderEvent::ProgressChanged(_)
            ) && let Some(dl) = dl_weak.upgrade()
            {
                let active = dl
                    .active_files()
                    .into_iter()
                    .filter(|p| p.state != TransferState::WaitingForRetry)
                    .count() as i64;
                highest_ref.fetch_max(active, Ordering::SeqCst);
            }
        }));
        assert!(s.run_until_idle().await);
        let h = highest.load(Ordering::SeqCst);
        assert!(h <= limit as i64);
        assert!(h >= 1);
        assert_eq!(s.downloader.overview().ready, 8);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn pausing_and_an_offline_mode_stop_the_network_and_keep_the_queue() {
    for offline_mode in [false, true] {
        let s = Setup::new(6, 1).await;
        s.f.server.state.lock().unwrap().latency_ms = 60;
        s.f.pin_album(&Fixture::song_ids(6));
        s.downloader.start();
        assert!(wait_sync(|| !s.downloader.active_files().is_empty()).await);

        if offline_mode {
            s.downloader.set_allowed(false);
            assert_eq!(s.downloader.stop_reason(), StopReason::NotAllowed);
        } else {
            s.downloader.pause();
            assert_eq!(s.downloader.stop_reason(), StopReason::UserPaused);
        }
        assert!(s.downloader.active_files().is_empty());
        assert!(!s.downloader.is_running());
        tokio::time::sleep(Duration::from_millis(300)).await;
        let calls = s.f.server.stream_calls().len();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(s.f.server.stream_calls().len(), calls);
        assert!(
            wait_sync(|| s
                .f
                .offline(|store| store.file_counts().unwrap())
                .downloading
                == 0)
            .await
        );

        if offline_mode {
            s.downloader.set_allowed(true);
        } else {
            s.downloader.resume();
        }
        assert!(wait_sync(|| s.downloader.is_idle()).await);
        assert_eq!(s.downloader.overview().ready, 6);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_is_cancelled_has_the_state_failed() {
    let s = Setup::new(1, 1).await;
    let id = "s0-0-0";
    s.downloader.set_retry_delays(vec![60000, 60000, 60000]);
    s.f.server
        .state
        .lock()
        .unwrap()
        .failing_songs
        .insert(id.to_owned());
    s.f.pin_album(&Fixture::song_ids(1));
    s.downloader.start();
    assert!(
        wait_sync(|| {
            s.downloader
                .progress_of(id)
                .is_some_and(|p| p.state == TransferState::WaitingForRetry)
        })
        .await
    );
    assert!(!s.downloader.cancel("unknown"));
    assert!(s.downloader.cancel(id));
    assert!(wait_sync(|| s.f.file(id).unwrap().state == FileState::Failed).await);
    assert_eq!(
        s.f.file(id).unwrap().error.code(),
        OfflineErrorCode::Cancelled
    );
    assert!(s.downloader.progress_of(id).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn files_of_songs_that_no_pin_needs_are_removed_with_their_covers() {
    let s = Setup::new(3, 1).await;
    s.f.pin_album(&Fixture::song_ids(3));
    assert!(s.run_until_idle().await);
    let kept = "s0-0-0";
    let removed = "s0-0-1";
    let removed_path = s.absolute(&s.f.file(removed).unwrap().path);
    let removed_cover = s.absolute(&OfflineStorage::relative_cover_path(&format!(
        "mf-{removed}"
    )));
    assert!(Path::new(&removed_path).exists());
    assert!(Path::new(&removed_cover).exists());

    s.f.offline(|store| {
        store
            .set_members(
                PinKind::Album,
                "al0-0",
                &[kept.to_owned(), "s0-0-2".to_owned()],
            )
            .unwrap();
    });
    s.downloader.collect_garbage();
    assert!(wait_sync(|| s.downloader.is_idle() && !Path::new(&removed_cover).exists()).await);
    assert!(!Path::new(&removed_path).exists());
    assert!(s.f.file(removed).is_none());
    assert!(Path::new(&s.absolute(&s.f.file(kept).unwrap().path)).exists());
    assert!(
        Path::new(&s.absolute(&OfflineStorage::relative_cover_path(&format!("mf-{kept}"))))
            .exists()
    );
    assert_eq!(s.downloader.overview().ready, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_start_removes_files_that_no_record_names_and_keeps_the_useful_part() {
    let s = Setup::new(2, 1).await;
    s.f.pin_album(&Fixture::song_ids(2));
    let stray_media = s.absolute(&OfflineStorage::relative_song_path("stray", "mp3"));
    let stray_part =
        OfflineStorage::part_path(&s.absolute(&OfflineStorage::relative_song_path("stray", "mp3")));
    for path in [&stray_media, &stray_part] {
        fs::create_dir_all(Path::new(path).parent().unwrap()).unwrap();
        fs::write(path, b"abc").unwrap();
    }
    assert!(s.run_until_idle().await);
    assert!(!Path::new(&stray_media).exists());
    assert!(!Path::new(&stray_part).exists());
    assert_eq!(s.downloader.overview().ready, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_song_is_replaced_and_the_old_file_goes() {
    let s = Setup::new(1, 1).await;
    let id = "s0-0-0";
    s.f.pin_album(&Fixture::song_ids(1));
    assert!(s.run_until_idle().await);
    let before = s.f.file(id).unwrap();
    let old_path = s.absolute(&before.path);
    assert!(before.path.ends_with(".flac"));

    {
        let mut st = s.f.server.state.lock().unwrap();
        st.song_suffixes.insert(id.to_owned(), "mp3".to_owned());
        st.song_files.insert(id.to_owned(), vec![b'n'; 5000]);
        st.song_updated_at
            .insert(id.to_owned(), "2026-11-01T00:00:00Z".to_owned());
    }
    let changed = s.f.song_of(id);
    s.f.library
        .run_blocking(move |lib| {
            lib.upsert_songs(&[changed], 2).unwrap();
            OfflineStore::new(lib).mark_changed(id).unwrap();
        })
        .unwrap();
    assert_eq!(s.f.file(id).unwrap().remote, RemoteState::Changed);
    assert!(Path::new(&old_path).exists());
    assert!(
        s.f.offline(|store| store.playable_file(id).unwrap())
            .is_some()
    );

    s.downloader.kick();
    assert!(
        wait_sync(|| s.downloader.is_idle() && s.f.file(id).unwrap().state == FileState::Ready)
            .await
    );
    let after = s.f.file(id).unwrap();
    assert_eq!(after.remote, RemoteState::Current);
    assert!(after.path.ends_with(".mp3"));
    assert_eq!(content_of(&s.absolute(&after.path)), vec![b'n'; 5000]);
    assert_eq!(after.server.suffix, "mp3");
    assert_eq!(after.server.marker, "2026-11-01T00:00:00Z");
    assert!(!Path::new(&old_path).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cover_that_the_server_refuses_is_not_stored() {
    let s = Setup::new(1, 1).await;
    let mut song = s.f.song_of("s0-0-0");
    song.cover_art_id = "none-1".to_owned();
    s.f.library
        .run_blocking(move |lib| {
            lib.upsert_songs(&[song], 1).unwrap();
            OfflineStore::new(lib)
                .pin(PinKind::Song, "s0-0-0", "One", "", &["s0-0-0".to_owned()])
                .unwrap();
        })
        .unwrap();
    assert!(s.run_until_idle().await);
    assert_eq!(s.f.file("s0-0-0").unwrap().state, FileState::Ready);
    assert!(!Path::new(&s.absolute(&OfflineStorage::relative_cover_path("none-1"))).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_folder_nothing_is_downloaded() {
    let s = Setup::new(1, 1).await;
    s.downloader.set_storage("", Fixture::profile_id());
    s.f.pin_album(&Fixture::song_ids(1));
    s.downloader.start();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(s.downloader.stop_reason(), StopReason::NoStorage);
    assert_eq!(s.f.server.stream_calls().len(), 0);
    assert_eq!(s.f.server.hits("/rest/getCoverArt"), 0);

    s.downloader.set_storage(&s.f.root(), Fixture::profile_id());
    assert!(wait_sync(|| s.downloader.is_idle()).await);
    assert_eq!(s.downloader.overview().ready, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_overview_and_the_signals_follow_the_work() {
    let s = Setup::new(2, 1).await;
    s.f.pin_album(&Fixture::song_ids(2));
    assert!(s.run_until_idle().await);
    assert!(s.count_events(|e| matches!(e, OfflineDownloaderEvent::OverviewChanged)) >= 1);
    assert!(s.count_events(|e| matches!(e, OfflineDownloaderEvent::FileStateChanged(_))) >= 4);
    assert!(s.count_events(|e| matches!(e, OfflineDownloaderEvent::Idle)) >= 1);
    assert_eq!(s.downloader.overview().ready, 2);
    assert_eq!(s.downloader.overview().active_bytes_done, 0);
    assert!(s.downloader.active_files().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_network_gate_and_the_offline_gate_hold_the_downloads_in_all_four_combinations() {
    // (offline mode allows, network rule allows, the reason that shows). The offline mode wins over the network rule.
    let cases = [
        (true, true, StopReason::None),
        (false, true, StopReason::NotAllowed),
        (true, false, StopReason::Metered),
        (false, false, StopReason::NotAllowed),
    ];
    for (allowed, network_allowed, reason) in cases {
        let s = Setup::new(2, 1).await;
        s.downloader.set_allowed(allowed);
        s.downloader.set_network_allowed(network_allowed);
        s.f.pin_album(&Fixture::song_ids(2));
        s.downloader.start();
        assert_eq!(s.downloader.stop_reason(), reason);
        assert_eq!(s.downloader.is_running(), reason == StopReason::None);
        if reason == StopReason::None {
            assert!(wait_sync(|| s.downloader.is_idle()).await);
            assert_eq!(s.downloader.overview().ready, 2);
        } else {
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert_eq!(s.f.server.stream_calls().len(), 0, "{reason:?}");
            // Opening one gate is not enough when the other is closed.
            s.downloader.set_allowed(true);
            s.downloader.set_network_allowed(true);
            assert!(wait_sync(|| s.downloader.is_idle()).await);
            assert_eq!(s.downloader.overview().ready, 2);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pause_of_the_user_wins_over_the_network_gate_and_the_gate_stays_closed_after_the_resume()
{
    let s = Setup::new(2, 1).await;
    s.downloader.set_network_allowed(false);
    s.downloader.pause();
    assert_eq!(s.downloader.stop_reason(), StopReason::UserPaused);
    s.downloader.resume();
    assert_eq!(s.downloader.stop_reason(), StopReason::Metered);
    assert!(!s.downloader.is_network_allowed());
    s.downloader.set_network_allowed(true);
    assert_eq!(s.downloader.stop_reason(), StopReason::None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_in_transfer_when_the_network_gate_closes_stops_and_the_next_files_wait() {
    let s = Setup::new(6, 1).await;
    s.f.server.state.lock().unwrap().latency_ms = 60;
    s.f.pin_album(&Fixture::song_ids(6));
    s.downloader.start();
    assert!(wait_sync(|| !s.downloader.active_files().is_empty()).await);

    s.downloader.set_network_allowed(false);
    assert_eq!(s.downloader.stop_reason(), StopReason::Metered);
    assert!(s.downloader.active_files().is_empty());
    assert!(
        wait_sync(|| s
            .f
            .offline(|store| store.file_counts().unwrap())
            .downloading
            == 0)
        .await
    );
    // The stopped files are queued again. None of them failed.
    assert_eq!(s.f.offline(|store| store.file_counts().unwrap()).failed, 0);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let calls = s.f.server.stream_calls().len();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(s.f.server.stream_calls().len(), calls, "no new request");

    s.downloader.set_network_allowed(true);
    assert!(wait_sync(|| s.downloader.is_idle()).await);
    assert_eq!(s.downloader.overview().ready, 6);
}
