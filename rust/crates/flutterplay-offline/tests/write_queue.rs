// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_writequeue.cpp.

mod common;

use std::sync::{Arc, Mutex};

use common::{Fixture, wait_sync};
use flutterplay_offline::{
    LibraryHandle, OfflineMode, WriteKind, WriteQueue, WriteQueueEvent, WriteQueueStore, WriteRow,
};
use flutterplay_store::LibraryStore;
use flutterplay_types::{ApiResult, ItemKind};
use tempfile::TempDir;
use tokio::sync::oneshot;

const NOW: i64 = 1_800_000_000_000;
const SONG: &str = "s0-0-0";
const OTHER_SONG: &str = "s0-0-1";

fn all_rows_sync(store: &LibraryStore) -> Vec<WriteRow> {
    WriteQueueStore::new(store).rows_after(0, 100_000).unwrap()
}

struct Setup {
    f: Fixture,
    mode: Arc<OfflineMode>,
    queue: Arc<WriteQueue>,
    events: Arc<Mutex<Vec<WriteQueueEvent>>>,
}

impl Setup {
    async fn new() -> Self {
        let f = Fixture::new(3, 1).await;
        let mode = OfflineMode::new(Arc::clone(&f.transport), Arc::clone(&f.runtime) as _);
        mode.set_client(Some(Arc::clone(&f.client)));
        let queue = WriteQueue::new(
            Arc::clone(&f.library),
            Arc::clone(&f.client),
            Arc::clone(&mode),
            Arc::clone(&f.runtime) as _,
        );
        queue.set_timings(30, 1);
        let events = Arc::new(Mutex::new(Vec::new()));
        let events_ref = Arc::clone(&events);
        queue.add_listener(Arc::new(move |ev| {
            events_ref.lock().unwrap().push(ev);
        }));

        let songs = vec![f.song_of(SONG), f.song_of(OTHER_SONG)];
        f.library
            .run_blocking(move |lib| {
                lib.upsert_songs(&songs, 1).unwrap();
            })
            .unwrap();
        Self {
            f,
            mode,
            queue,
            events,
        }
    }

    fn rows(&self) -> i32 {
        self.f
            .library
            .run_blocking(|lib| WriteQueueStore::new(lib).counts().unwrap().total)
            .unwrap()
    }

    fn all_rows(&self) -> Vec<WriteRow> {
        self.f
            .library
            .run_blocking(|lib| all_rows_sync(lib))
            .unwrap()
    }

    async fn wait_for_rows(&self, count: i32) -> bool {
        wait_sync(|| self.queue.pending_count() == count && self.rows() == count).await
    }

    fn go_offline(&self) {
        self.mode.set_manual_offline(true);
    }

    async fn go_online_and_flush(&self) {
        self.mode.go_online();
        assert!(wait_sync(|| !self.mode.is_offline()).await);
        self.queue.flush();
    }

    fn count_events(&self, pred: impl Fn(&WriteQueueEvent) -> bool) -> usize {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| pred(e))
            .count()
    }
}

async fn call_scrobble(queue: &Arc<WriteQueue>, song: &str, ts: i64) -> ApiResult<()> {
    let (tx, rx) = oneshot::channel();
    queue.scrobble(song, ts, move |res| {
        let _ = tx.send(res);
    });
    rx.await.unwrap()
}

async fn call_save_play_queue(
    queue: &Arc<WriteQueue>,
    ids: Vec<String>,
    index: i32,
    pos: i64,
) -> ApiResult<()> {
    let (tx, rx) = oneshot::channel();
    queue.save_play_queue(ids, index, pos, move |res| {
        let _ = tx.send(res);
    });
    rx.await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_online_scrobble_goes_to_the_server_and_not_into_the_queue() {
    let s = Setup::new().await;
    let result = call_scrobble(&s.queue, SONG, 1_234_567).await;
    assert!(result.is_ok());
    let server = s.f.server.state.lock().unwrap();
    assert_eq!(server.scrobbles.len(), 1);
    assert_eq!(server.scrobbles[0].played_at_ms, 1_234_567);
    assert!(server.scrobbles[0].submission);
    drop(server);
    assert_eq!(s.rows(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn scrobbles_made_offline_keep_their_play_time_and_go_out_in_order() {
    let s = Setup::new().await;
    s.go_offline();
    call_scrobble(&s.queue, SONG, 1000).await.unwrap();
    call_scrobble(&s.queue, OTHER_SONG, 2000).await.unwrap();
    call_scrobble(&s.queue, SONG, 3000).await.unwrap();
    assert!(s.wait_for_rows(3).await);
    assert!(s.f.server.state.lock().unwrap().scrobbles.is_empty());
    assert_eq!(s.queue.pending_scrobble_count(), 3);

    s.go_online_and_flush().await;
    assert!(s.wait_for_rows(0).await);
    let server = s.f.server.state.lock().unwrap();
    assert_eq!(server.scrobbles.len(), 3);
    assert_eq!(server.scrobbles[0].played_at_ms, 1000);
    assert_eq!(server.scrobbles[1].song_id, OTHER_SONG);
    assert_eq!(server.scrobbles[1].played_at_ms, 2000);
    assert_eq!(server.scrobbles[2].played_at_ms, 3000);
    drop(server);
    assert_eq!(
        s.count_events(|e| matches!(e, WriteQueueEvent::ScrobbleSubmitted { .. })),
        3
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_failure_queues_an_online_scrobble_and_the_retry_timer_sends_it() {
    let s = Setup::new().await;
    s.f.server.stop();
    let res = call_scrobble(&s.queue, SONG, 4242).await;
    assert!(res.is_ok());
    assert!(s.wait_for_rows(1).await);
    s.f.server.start().await;
    assert!(s.wait_for_rows(0).await);
    let server = s.f.server.state.lock().unwrap();
    assert_eq!(server.scrobbles.len(), 1);
    assert_eq!(server.scrobbles[0].played_at_ms, 4242);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_failure_keeps_the_rows_and_stops_at_the_first() {
    let s = Setup::new().await;
    s.go_offline();
    for i in 0..3 {
        call_scrobble(&s.queue, SONG, 100 + i).await.unwrap();
    }
    assert!(s.wait_for_rows(3).await);
    s.mode.set_probe_interval_ms(60_000);
    s.queue.set_timings(60_000, 1);
    s.mode.set_manual_offline(false);
    assert!(wait_sync(|| !s.mode.is_offline()).await);
    s.f.server.stop();
    s.queue.flush();
    assert!(
        wait_sync(|| s.count_events(|e| matches!(e, WriteQueueEvent::FlushFinished)) == 1).await
    );
    assert_eq!(s.rows(), 3);
    let rows = s.all_rows();
    assert_eq!(rows[0].last_error, "network");
    assert_eq!(rows[0].attempts, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_server_says_that_the_song_is_not_there_and_the_row_goes() {
    let s = Setup::new().await;
    s.go_offline();
    call_scrobble(&s.queue, "gone", 1).await.unwrap();
    call_scrobble(&s.queue, SONG, 2).await.unwrap();
    s.go_online_and_flush().await;
    assert!(s.wait_for_rows(0).await);
    assert_eq!(
        s.count_events(|e| matches!(e, WriteQueueEvent::RowDropped { .. })),
        1
    );
    let server = s.f.server.state.lock().unwrap();
    assert_eq!(server.scrobbles.len(), 1);
    assert_eq!(server.scrobbles[0].song_id, SONG);
}

#[tokio::test(flavor = "multi_thread")]
async fn other_refusals_of_the_server_get_a_few_tries_and_then_the_row_goes() {
    let s = Setup::new().await;
    s.go_offline();
    call_scrobble(&s.queue, SONG, 7).await.unwrap();
    s.f.server.state.lock().unwrap().failing_endpoint = "scrobble".to_owned();
    s.go_online_and_flush().await;
    for attempt in 1..WriteQueue::MAX_ATTEMPTS {
        assert!(wait_sync(|| !s.queue.is_flushing()).await);
        assert_eq!(s.rows(), 1);
        assert_eq!(s.all_rows()[0].attempts, attempt);
        s.queue.flush();
    }
    assert!(s.wait_for_rows(0).await);
    assert!(s.f.server.state.lock().unwrap().scrobbles.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn stars_and_ratings_made_offline_change_the_cache_at_once_and_go_out_later() {
    let s = Setup::new().await;
    s.go_offline();
    let (star_tx, star_rx) = oneshot::channel();
    let (rate_tx, rate_rx) = oneshot::channel();
    s.queue.set_starred(
        ItemKind::Song,
        SONG,
        true,
        "2026-11-01T00:00:00Z",
        move |prev, res| {
            let _ = star_tx.send((prev, res));
        },
    );
    s.queue.set_rating(OTHER_SONG, 4, move |prev, res| {
        let _ = rate_tx.send((prev, res));
    });
    let (prev_star, star_res) = star_rx.await.unwrap();
    let (prev_rating, rate_res) = rate_rx.await.unwrap();
    assert!(star_res.is_ok());
    assert!(rate_res.is_ok());
    assert!(prev_star.is_empty());
    assert_eq!(prev_rating, 0);

    let cached_star =
        s.f.library
            .run_blocking(|lib| lib.starred_at(ItemKind::Song, SONG).unwrap())
            .unwrap();
    let cached_rating =
        s.f.library
            .run_blocking(|lib| lib.song_rating(OTHER_SONG).unwrap())
            .unwrap();
    assert_eq!(cached_star, "2026-11-01T00:00:00Z");
    assert_eq!(cached_rating, 4);
    assert!(s.wait_for_rows(2).await);

    s.f.server.state.lock().unwrap().starred_ids.remove(SONG);
    s.go_online_and_flush().await;
    assert!(s.wait_for_rows(0).await);
    let server = s.f.server.state.lock().unwrap();
    assert!(server.starred_ids.contains(SONG));
    assert_eq!(server.ratings.get(OTHER_SONG).copied(), Some(4));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_star_gives_the_earlier_value_back_to_the_caller() {
    let s = Setup::new().await;
    s.f.server.state.lock().unwrap().failing_endpoint = "star".to_owned();
    let (tx, rx) = oneshot::channel();
    s.queue
        .set_starred(ItemKind::Song, SONG, true, "x", move |prev, res| {
            let _ = tx.send((prev, res));
        });
    let (prev, res) = rx.await.unwrap();
    assert!(res.is_err());
    assert!(prev.is_empty());
    assert_eq!(s.rows(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn rapid_ratings_of_one_song_send_the_first_and_the_last_value_only() {
    let s = Setup::new().await;
    s.f.server.state.lock().unwrap().latency_ms = 100;
    let answers = Arc::new(Mutex::new(Vec::new()));
    for rating in 1..=4 {
        let answers_ref = Arc::clone(&answers);
        s.queue.set_rating(SONG, rating, move |_, res| {
            answers_ref.lock().unwrap().push(i32::from(res.is_ok()));
        });
    }
    assert!(wait_sync(|| answers.lock().unwrap().len() == 4).await);
    assert_eq!(*answers.lock().unwrap(), vec![1, 1, 1, 1]);
    let server = s.f.server.state.lock().unwrap();
    assert_eq!(
        server.annotation_calls,
        vec![format!("setRating {SONG} 1"), format!("setRating {SONG} 4")]
    );
    assert_eq!(server.ratings.get(SONG).copied(), Some(4));
    drop(server);
    assert_eq!(s.rows(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_failure_keeps_only_the_newest_change_in_the_queue() {
    let s = Setup::new().await;
    s.f.server.stop();
    let answers = Arc::new(Mutex::new(Vec::new()));
    for rating in 1..=3 {
        let answers_ref = Arc::clone(&answers);
        s.queue.set_rating(SONG, rating, move |_, res| {
            answers_ref.lock().unwrap().push(i32::from(res.is_ok()));
        });
    }
    assert!(wait_sync(|| answers.lock().unwrap().len() == 3).await);
    assert!(s.wait_for_rows(1).await);
    let rows = s.all_rows();
    assert_eq!(
        rows[0].payload.get("rating").and_then(|v| v.as_i64()),
        Some(3)
    );

    s.f.server.start().await;
    assert!(
        wait_sync(|| {
            s.mode.go_online();
            s.queue.flush();
            s.queue.pending_count() == 0 && s.rows() == 0
        })
        .await
    );
    let server = s.f.server.state.lock().unwrap();
    assert_eq!(server.ratings.get(SONG).copied(), Some(3));
    assert_eq!(server.annotation_calls, vec![format!("setRating {SONG} 3")]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scrobble_that_was_in_flight_at_an_earlier_run_is_not_sent_again() {
    let s = Setup::new().await;
    s.go_offline();
    call_scrobble(&s.queue, SONG, 1000).await.unwrap();
    call_scrobble(&s.queue, OTHER_SONG, 2000).await.unwrap();
    assert!(s.wait_for_rows(2).await);

    let first_id = s.all_rows()[0].id;
    s.f.library
        .run_blocking(move |lib| {
            WriteQueueStore::new(lib)
                .mark_sending(first_id, NOW)
                .unwrap()
        })
        .unwrap();

    let next = WriteQueue::new(
        Arc::clone(&s.f.library),
        Arc::clone(&s.f.client),
        Arc::clone(&s.mode),
        Arc::clone(&s.f.runtime) as _,
    );
    next.set_timings(30, 1);
    let dropped_events = Arc::new(Mutex::new(Vec::new()));
    let dropped_ref = Arc::clone(&dropped_events);
    next.add_listener(Arc::new(move |ev| {
        if let WriteQueueEvent::ScrobblesDropped(n) = ev {
            dropped_ref.lock().unwrap().push(n);
        }
    }));

    s.mode.go_online();
    assert!(wait_sync(|| !s.mode.is_offline()).await);
    next.flush();
    assert!(wait_sync(|| next.pending_count() == 0 && s.rows() == 0).await);
    assert_eq!(*dropped_events.lock().unwrap(), vec![1]);

    let server = s.f.server.state.lock().unwrap();
    assert_eq!(server.scrobbles.len(), 1);
    assert_eq!(server.scrobbles[0].song_id, OTHER_SONG);
    assert_eq!(server.scrobbles[0].played_at_ms, 2000);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scrobble_that_got_an_answer_of_failure_is_sent_again() {
    let s = Setup::new().await;
    s.go_offline();
    call_scrobble(&s.queue, SONG, 1000).await.unwrap();
    assert!(s.wait_for_rows(1).await);
    let id = s.all_rows()[0].id;
    s.f.library
        .run_blocking(move |lib| {
            let store = WriteQueueStore::new(lib);
            store.mark_sending(id, NOW).unwrap();
            store.record_failure(id, "network", false).unwrap();
        })
        .unwrap();

    let next = WriteQueue::new(
        Arc::clone(&s.f.library),
        Arc::clone(&s.f.client),
        Arc::clone(&s.mode),
        Arc::clone(&s.f.runtime) as _,
    );
    s.mode.go_online();
    assert!(wait_sync(|| !s.mode.is_offline()).await);
    next.flush();
    assert!(wait_sync(|| next.pending_count() == 0 && s.rows() == 0).await);
    let server = s.f.server.state.lock().unwrap();
    assert_eq!(server.scrobbles.len(), 1);
    assert_eq!(server.scrobbles[0].played_at_ms, 1000);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scrobble_row_has_the_mark_while_the_call_is_in_flight() {
    let s = Setup::new().await;
    s.go_offline();
    call_scrobble(&s.queue, SONG, 1000).await.unwrap();
    assert!(s.wait_for_rows(1).await);
    s.f.server.state.lock().unwrap().latency_ms = 300;
    s.mode.go_online();
    assert!(wait_sync(|| !s.mode.is_offline()).await);
    s.queue.flush();
    assert!(wait_sync(|| s.queue.scrobbles_in_flight() == 1).await);
    assert!(
        wait_sync(|| {
            let rows = s.all_rows();
            !rows.is_empty() && rows[0].sending_since > 0
        })
        .await
    );
    assert!(wait_sync(|| s.queue.scrobbles_in_flight() == 0 && s.rows() == 0).await);
    assert_eq!(s.f.server.state.lock().unwrap().scrobbles.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_last_play_queue_is_the_only_one_that_is_kept() {
    let s = Setup::new().await;
    s.go_offline();
    call_save_play_queue(&s.queue, vec![SONG.to_owned()], 0, 10)
        .await
        .unwrap();
    call_save_play_queue(
        &s.queue,
        vec![SONG.to_owned(), OTHER_SONG.to_owned()],
        1,
        2500,
    )
    .await
    .unwrap();
    assert!(s.wait_for_rows(1).await);

    s.go_online_and_flush().await;
    assert!(s.wait_for_rows(0).await);
    let server = s.f.server.state.lock().unwrap();
    assert_eq!(server.play_queue_saves, 1);
    assert_eq!(
        server.play_queue.ids,
        vec![SONG.to_owned(), OTHER_SONG.to_owned()]
    );
    assert_eq!(server.play_queue.current, 1);
    assert_eq!(server.play_queue.position, 2500);
}

#[test]
fn the_rules_of_the_collapse() {
    let mut library = LibraryStore::new();
    library.open_in_memory().unwrap();
    let store = WriteQueueStore::new(&library);

    store.add_star(ItemKind::Song, SONG, true, NOW).unwrap();
    store
        .add_star(ItemKind::Song, SONG, false, NOW + 1)
        .unwrap();
    store
        .add_star(ItemKind::Album, SONG, true, NOW + 2)
        .unwrap();
    let rows = all_rows_sync(&library);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].kind, WriteKind::Unstar);
    assert_eq!(rows[1].kind, WriteKind::Star);

    store.add_rating(SONG, 2, NOW).unwrap();
    store.add_rating(OTHER_SONG, 5, NOW).unwrap();
    store.add_rating(SONG, 3, NOW).unwrap();
    let mut rating_rows = 0;
    for row in all_rows_sync(&library) {
        if row.kind == WriteKind::Rating {
            rating_rows += 1;
            if row.payload.get("song").and_then(|v| v.as_str()) == Some(SONG) {
                assert_eq!(row.payload.get("rating").and_then(|v| v.as_i64()), Some(3));
            }
        }
    }
    assert_eq!(rating_rows, 2);

    store.add_scrobble(SONG, 100, NOW).unwrap();
    store.add_scrobble(SONG, 100, NOW).unwrap();
    store.add_scrobble(SONG, 200, NOW).unwrap();
    assert_eq!(store.counts().unwrap().scrobbles, 2);

    store.add_play_queue(&[SONG.to_owned()], 0, 1, NOW).unwrap();
    store
        .add_play_queue(&[OTHER_SONG.to_owned()], 0, 2, NOW)
        .unwrap();
    let mut queue_rows = 0;
    for row in all_rows_sync(&library) {
        if row.kind == WriteKind::PlayQueue {
            queue_rows += 1;
            assert_eq!(
                row.payload.get("position").and_then(|v| v.as_i64()),
                Some(2)
            );
        }
    }
    assert_eq!(queue_rows, 1);
}

#[test]
fn the_limits_drop_old_rows_and_the_oldest_scrobbles_first() {
    let mut library = LibraryStore::new();
    library.open_in_memory().unwrap();
    let store = WriteQueueStore::new(&library);
    store.add_star(ItemKind::Song, SONG, true, NOW).unwrap();
    for i in 0..10 {
        store.add_scrobble(SONG, i, NOW).unwrap();
    }
    assert_eq!(store.prune(NOW, WriteQueueStore::MAX_AGE_MS, 4).unwrap(), 7);
    let rows = all_rows_sync(&library);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0].kind, WriteKind::Star);
    assert_eq!(
        rows[1].payload.get("time").and_then(|v| v.as_i64()),
        Some(7)
    );

    assert_eq!(
        store
            .prune(
                NOW + WriteQueueStore::MAX_AGE_MS + 1,
                WriteQueueStore::MAX_AGE_MS,
                WriteQueueStore::MAX_ROWS
            )
            .unwrap(),
        4
    );
    assert_eq!(store.counts().unwrap().total, 0);
}

#[test]
fn the_rows_survive_a_restart() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("library.sqlite");
    {
        let mut library = LibraryStore::new();
        library.open(&path).unwrap();
        let store = WriteQueueStore::new(&library);
        store.add_scrobble(SONG, 55, NOW).unwrap();
        store
            .add_star(ItemKind::Song, OTHER_SONG, true, NOW)
            .unwrap();
        store.record_failure(1, "network", false).unwrap();
    }
    let handle = LibraryHandle::open(&path).unwrap();
    let rows = handle.run_blocking(|lib| all_rows_sync(lib)).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[0].payload.get("time").and_then(|v| v.as_i64()),
        Some(55)
    );
    assert_eq!(rows[0].last_error, "network");
    assert_eq!(rows[1].kind, WriteKind::Star);
}

#[test]
fn a_write_in_a_change_that_fails_leaves_nothing_behind() {
    let mut library = LibraryStore::new();
    library.open_in_memory().unwrap();
    let store = WriteQueueStore::new(&library);
    let res: flutterplay_store::StoreResult<()> = WriteQueueStore::atomically(&library, || {
        store.add_scrobble(SONG, 1, NOW)?;
        Err(flutterplay_store::StoreError::NotOpen)
    });
    assert!(res.is_err());
    assert_eq!(store.counts().unwrap().total, 0);
}
