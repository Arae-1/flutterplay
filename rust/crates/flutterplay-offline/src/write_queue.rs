// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline write queue managing scrobbles, stars, ratings, and saved play queues.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flutterplay_api::SubsonicClient;
use flutterplay_store::{LibraryStore, StoreResult};
use flutterplay_types::{ApiError, ApiResult, ErrorKind, ItemKind};
use serde_json::Value;

use crate::offline_mode::OfflineMode;
use crate::runtime::{AsyncRuntime, BoxFuture, LibraryHandle, system_now_ms};
use crate::write_queue_store::{WriteCounts, WriteKind, WriteQueueStore, WriteRow};

/// One scrobble play record. It is adopted from legacy stores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Play {
    pub song_id: String,
    pub played_at_ms: i64,
}

/// Events emitted by [`WriteQueue`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteQueueEvent {
    PendingChanged,
    ScrobbleSubmitted { song_id: String, played_at_ms: i64 },
    ScrobblesSettled,
    ScrobblesDropped(i32),
    FlushFinished,
    RowDropped { kind: WriteKind, error: ApiError },
    StorageFailed(String),
}

type Listener = Arc<dyn Fn(WriteQueueEvent) + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
enum MarkValue {
    Star(String),
    Rating(i32),
}

type ReadFn = Box<dyn Fn(&LibraryStore) -> MarkValue + Send + Sync>;
type WriteFn = Box<dyn Fn(&mut LibraryStore) -> StoreResult<()> + Send + Sync>;
type AddRowFn = Box<dyn Fn(&WriteQueueStore<'_>) -> StoreResult<()> + Send + Sync>;
type FinishFn = Box<dyn FnOnce(MarkValue, ApiResult<()>) + Send>;

struct Mark {
    seq: u64,
    key: String,
    value: MarkValue,
    read: ReadFn,
    write: WriteFn,
    add_row: AddRowFn,
    send: Box<dyn Fn() -> BoxFuture<ApiResult<()>> + Send + Sync>,
    finish: Mutex<Option<FinishFn>>,
    started: Mutex<bool>,
}

struct Slot {
    latest: u64,
    confirmed: MarkValue,
    held: Option<Arc<Mark>>,
    row_stored: bool,
}

struct MarkChange {
    previous: MarkValue,
    ok: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fate {
    Remove,
    KeepAndGoOn,
    KeepAndStop,
}

struct Inner {
    counts: WriteCounts,
    slots: HashMap<String, Slot>,
    mark_seq: u64,
    flushing: bool,
    closing: bool,
    scrobbles_in_flight: i32,
    retry_delay_ms: u64,
    gap_ms: u64,
    retry_timer_generation: u64,
    next_listener_id: u64,
    listeners: Vec<(u64, Listener)>,
}

/// Queues and flushes user writes (scrobbles, stars, ratings, play queue) against the server.
pub struct WriteQueue {
    library: Arc<LibraryHandle>,
    client: Arc<SubsonicClient>,
    mode: Arc<OfflineMode>,
    runtime: Arc<dyn AsyncRuntime>,
    inner: Mutex<Inner>,
}

impl WriteQueue {
    /// Server API refusals after which a queued row is dropped.
    pub const MAX_ATTEMPTS: i32 = 3;
    /// Default retry wait after a connection failure while online.
    pub const RETRY_DELAY_MS: u64 = 60_000;
    /// Default pause between consecutive flushed requests.
    pub const GAP_MS: u64 = 100;
    /// OpenSubsonic "data not found" error code.
    pub const NOT_FOUND_CODE: i32 = 70;

    /// Create a write queue bound to `library`, `client`, `mode`, and `runtime`.
    pub fn new(
        library: Arc<LibraryHandle>,
        client: Arc<SubsonicClient>,
        mode: Arc<OfflineMode>,
        runtime: Arc<dyn AsyncRuntime>,
    ) -> Arc<Self> {
        let queue = Arc::new(Self {
            library,
            client,
            mode,
            runtime,
            inner: Mutex::new(Inner {
                counts: WriteCounts::default(),
                slots: HashMap::new(),
                mark_seq: 0,
                flushing: false,
                closing: false,
                scrobbles_in_flight: 0,
                retry_delay_ms: Self::RETRY_DELAY_MS,
                gap_ms: Self::GAP_MS,
                retry_timer_generation: 0,
                next_listener_id: 0,
                listeners: Vec::new(),
            }),
        });
        queue.drop_unanswered();
        queue.refresh_counts();
        queue
    }

    /// Register an event listener and return its subscription id.
    pub fn add_listener(&self, listener: Listener) -> u64 {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.next_listener_id += 1;
        let id = inner.next_listener_id;
        inner.listeners.push((id, listener));
        id
    }

    /// Remove a previously registered listener.
    pub fn remove_listener(&self, id: u64) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.listeners.retain(|(entry_id, _)| *entry_id != id);
    }

    fn emit(&self, event: WriteQueueEvent) {
        let listeners: Vec<Listener> = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner
                .listeners
                .iter()
                .map(|(_, cb)| Arc::clone(cb))
                .collect()
        };
        for cb in listeners {
            cb(event.clone());
        }
    }

    /// Set retry delay and inter-request flush gap in milliseconds.
    pub fn set_timings(&self, retry_delay_ms: u64, gap_ms: u64) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.retry_delay_ms = retry_delay_ms;
        inner.gap_ms = gap_ms;
    }

    /// Return total pending writes.
    pub fn pending_count(&self) -> i32 {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .counts
            .total
    }

    /// Return pending scrobble count.
    pub fn pending_scrobble_count(&self) -> i32 {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .counts
            .scrobbles
    }

    /// Return `true` while a flush is active.
    pub fn is_flushing(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .flushing
    }

    /// Return the count of in-flight scrobble calls whose DB state is not yet settled.
    pub fn scrobbles_in_flight(&self) -> i32 {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .scrobbles_in_flight
    }

    /// Stop retry timers and prevent starting new rows during shutdown.
    pub fn close_for_quit(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.closing = true;
        inner.retry_timer_generation += 1;
    }

    fn queue_now(&self) -> bool {
        self.mode.is_offline()
    }

    fn scrobble_call_began(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.scrobbles_in_flight += 1;
    }

    fn scrobble_call_ended(&self) {
        let settled = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.scrobbles_in_flight -= 1;
            inner.scrobbles_in_flight == 0
        };
        if settled {
            self.emit(WriteQueueEvent::ScrobblesSettled);
        }
    }

    fn code_of(error: &ApiError) -> String {
        match error.kind {
            ErrorKind::Network => "network".to_owned(),
            ErrorKind::Offline => "offline".to_owned(),
            ErrorKind::Auth => "auth".to_owned(),
            ErrorKind::Http => format!("http:{}", error.code),
            ErrorKind::Server => format!("server:{}", error.code),
            ErrorKind::Parse => "parse".to_owned(),
            _ => "other".to_owned(),
        }
    }

    fn drop_unanswered(self: &Arc<Self>) {
        let rx = self.library.run(|store| {
            WriteQueueStore::new(store)
                .remove_unanswered_scrobbles()
                .unwrap_or(-1)
        });
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let Some(dropped) = rx.await else {
                return;
            };
            let Some(queue) = weak.upgrade() else {
                return;
            };
            if dropped != 0 {
                queue.refresh_counts();
            }
            if dropped > 0 {
                queue.emit(WriteQueueEvent::ScrobblesDropped(dropped));
            }
        }));
    }

    fn refresh_counts(self: &Arc<Self>) {
        let rx = self
            .library
            .run(|store| WriteQueueStore::new(store).counts().unwrap_or_default());
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let Some(counts) = rx.await else {
                return;
            };
            let Some(queue) = weak.upgrade() else {
                return;
            };
            let changed = {
                let mut inner = queue.inner.lock().unwrap_or_else(|e| e.into_inner());
                if counts != inner.counts {
                    inner.counts = counts;
                    true
                } else {
                    false
                }
            };
            if changed {
                queue.emit(WriteQueueEvent::PendingChanged);
            }
        }));
    }

    fn run_store(
        self: &Arc<Self>,
        job: impl FnOnce(&mut LibraryStore) -> bool + Send + 'static,
        done: impl FnOnce(bool) + Send + 'static,
    ) {
        let rx = self.library.run(job);
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let ok = rx.await.unwrap_or(false);
            if let Some(queue) = weak.upgrade() {
                if !ok {
                    queue.emit(WriteQueueEvent::StorageFailed(
                        "The queue of writes cannot be stored.".to_owned(),
                    ));
                }
                queue.refresh_counts();
            }
            done(ok);
        }));
    }

    fn add_row(
        self: &Arc<Self>,
        add: impl FnOnce(&WriteQueueStore<'_>) -> bool + Send + 'static,
        done: impl FnOnce(ApiResult<()>) + Send + 'static,
    ) {
        self.run_store(
            move |store| {
                let queue = WriteQueueStore::new(store);
                add(&queue)
            },
            move |ok| {
                done(if ok {
                    Ok(())
                } else {
                    Err(ApiError::new(
                        ErrorKind::Storage,
                        "The queue of writes cannot be stored.",
                        0,
                    ))
                });
            },
        );
    }

    fn schedule_retry(self: &Arc<Self>) {
        let (timer_gen, delay_ms) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if self.mode.is_offline() || inner.closing {
                return;
            }
            inner.retry_timer_generation += 1;
            (inner.retry_timer_generation, inner.retry_delay_ms)
        };
        let weak = Arc::downgrade(self);
        let runtime = Arc::clone(&self.runtime);
        self.runtime.spawn(Box::pin(async move {
            runtime.sleep(Duration::from_millis(delay_ms)).await;
            let Some(queue) = weak.upgrade() else {
                return;
            };
            let fire = {
                let inner = queue.inner.lock().unwrap_or_else(|e| e.into_inner());
                inner.retry_timer_generation == timer_gen && !inner.closing
            };
            if fire {
                queue.flush();
            }
        }));
    }

    /// Submit a scrobble or queue it when offline or unreachable.
    pub fn scrobble(
        self: &Arc<Self>,
        song_id: impl Into<String>,
        played_at_ms: i64,
        done: impl FnOnce(ApiResult<()>) + Send + 'static,
    ) {
        let song_id = song_id.into();
        if self.queue_now() {
            let sid = song_id.clone();
            self.add_row(
                move |queue| {
                    queue
                        .add_scrobble(&sid, played_at_ms, system_now_ms())
                        .is_ok()
                },
                done,
            );
            return;
        }
        self.scrobble_call_began();
        let fut = self.client.scrobble(&song_id, played_at_ms, true);
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let result = fut.await;
            let Some(queue) = weak.upgrade() else {
                done(result);
                return;
            };
            if result.is_ok() {
                queue.scrobble_call_ended();
                queue.emit(WriteQueueEvent::ScrobbleSubmitted {
                    song_id,
                    played_at_ms,
                });
                done(Ok(()));
                return;
            }
            if let Err(err) = &result
                && err.kind == ErrorKind::Server
            {
                queue.scrobble_call_ended();
                done(result);
                return;
            }
            let queue_ref = Arc::clone(&queue);
            queue.add_row(
                move |store| {
                    store
                        .add_scrobble(&song_id, played_at_ms, system_now_ms())
                        .is_ok()
                },
                move |stored| {
                    if stored.is_ok() {
                        queue_ref.schedule_retry();
                    }
                    queue_ref.scrobble_call_ended();
                    done(stored);
                },
            );
        }));
    }

    /// Update a star state in the library cache and queue or send it to the server.
    pub fn set_starred(
        self: &Arc<Self>,
        kind: ItemKind,
        item_id: impl Into<String>,
        starred: bool,
        starred_at: impl Into<String>,
        done: impl FnOnce(String, ApiResult<()>) + Send + 'static,
    ) {
        let item_id = item_id.into();
        let starred_at = starred_at.into();
        let seq = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.mark_seq += 1;
            inner.mark_seq
        };
        let key = format!(
            "star:{}:{item_id}",
            match kind {
                ItemKind::Song => 0,
                ItemKind::Album => 1,
                ItemKind::Artist => 2,
            }
        );
        let read_id = item_id.clone();
        let write_id = item_id.clone();
        let write_at = starred_at.clone();
        let row_id = item_id.clone();
        let send_id = item_id.clone();
        let client = Arc::clone(&self.client);

        let mark = Arc::new(Mark {
            seq,
            key,
            value: MarkValue::Star(starred_at),
            read: Box::new(move |store| {
                MarkValue::Star(store.starred_at(kind, &read_id).unwrap_or_default())
            }),
            write: Box::new(move |store| store.set_starred_at(kind, &write_id, &write_at)),
            add_row: Box::new(move |queue| queue.add_star(kind, &row_id, starred, system_now_ms())),
            send: Box::new(move || Box::pin(client.set_starred(kind, &send_id, starred))),
            finish: Mutex::new(Some(Box::new(move |confirmed, result| {
                let text = match confirmed {
                    MarkValue::Star(s) => s,
                    MarkValue::Rating(_) => String::new(),
                };
                done(text, result);
            }))),
            started: Mutex::new(false),
        });
        self.change_mark(mark);
    }

    /// Update a song rating in the library cache and queue or send it to the server.
    pub fn set_rating(
        self: &Arc<Self>,
        song_id: impl Into<String>,
        rating: i32,
        done: impl FnOnce(i32, ApiResult<()>) + Send + 'static,
    ) {
        let song_id = song_id.into();
        let seq = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.mark_seq += 1;
            inner.mark_seq
        };
        let key = format!("rating:{song_id}");
        let read_id = song_id.clone();
        let write_id = song_id.clone();
        let row_id = song_id.clone();
        let send_id = song_id.clone();
        let client = Arc::clone(&self.client);

        let mark = Arc::new(Mark {
            seq,
            key,
            value: MarkValue::Rating(rating),
            read: Box::new(move |store| {
                MarkValue::Rating(store.song_rating(&read_id).unwrap_or(0))
            }),
            write: Box::new(move |store| store.set_song_rating(&write_id, rating)),
            add_row: Box::new(move |queue| queue.add_rating(&row_id, rating, system_now_ms())),
            send: Box::new(move || Box::pin(client.set_rating(&send_id, rating))),
            finish: Mutex::new(Some(Box::new(move |confirmed, result| {
                let value = match confirmed {
                    MarkValue::Rating(r) => r,
                    MarkValue::Star(_) => 0,
                };
                done(value, result);
            }))),
            started: Mutex::new(false),
        });
        self.change_mark(mark);
    }

    fn change_mark(self: &Arc<Self>, mark: Arc<Mark>) {
        let queued = self.queue_now();
        let (replaced, replaced_confirmed, takes_the_slot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let mut takes = false;
            let mut replaced = None;
            let mut confirmed = MarkValue::Star(String::new());
            if let Some(slot) = inner.slots.get_mut(&mark.key) {
                slot.latest = mark.seq;
                replaced = slot.held.take();
                confirmed = slot.confirmed.clone();
                if !queued {
                    slot.held = Some(Arc::clone(&mark));
                }
            } else if !queued {
                inner.slots.insert(
                    mark.key.clone(),
                    Slot {
                        latest: mark.seq,
                        confirmed: match &mark.value {
                            MarkValue::Star(_) => MarkValue::Star(String::new()),
                            MarkValue::Rating(_) => MarkValue::Rating(0),
                        },
                        held: None,
                        row_stored: false,
                    },
                );
                takes = true;
            }
            (replaced, confirmed, takes)
        };
        if let Some(replaced) = replaced {
            Self::finish_mark(&replaced, replaced_confirmed, Ok(()));
        }

        let mark_job = Arc::clone(&mark);
        let rx = self.library.run(move |store| {
            let previous = (mark_job.read)(store);
            let ok = WriteQueueStore::atomically_mut(store, |store| {
                (mark_job.write)(store)?;
                if queued {
                    let q = WriteQueueStore::new(store);
                    (mark_job.add_row)(&q)?;
                }
                Ok(())
            })
            .is_ok();
            MarkChange { previous, ok }
        });
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let Some(change) = rx.await else {
                return;
            };
            if let Some(queue) = weak.upgrade() {
                queue.mark_written(mark, queued, takes_the_slot, change);
            }
        }));
    }

    fn mark_written(
        self: &Arc<Self>,
        mark: Arc<Mark>,
        queued: bool,
        takes_the_slot: bool,
        change: MarkChange,
    ) {
        self.library.notify_changed();
        if !change.ok {
            if *mark.started.lock().unwrap_or_else(|e| e.into_inner()) {
                return;
            }
            let confirmed = {
                let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(slot) = inner.slots.get_mut(&mark.key) {
                    if slot.held.as_ref().is_some_and(|h| Arc::ptr_eq(h, &mark)) {
                        slot.held = None;
                    }
                    slot.confirmed.clone()
                } else {
                    change.previous
                }
            };
            Self::finish_mark(
                &mark,
                confirmed,
                Err(ApiError::new(
                    ErrorKind::Storage,
                    "The library cache cannot be written.",
                    0,
                )),
            );
            if takes_the_slot {
                self.release_slot(&mark.key);
            }
            return;
        }
        if queued {
            *mark.started.lock().unwrap_or_else(|e| e.into_inner()) = true;
            self.refresh_counts();
            Self::finish_mark(&mark, change.previous, Ok(()));
            return;
        }
        if takes_the_slot {
            {
                let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(slot) = inner.slots.get_mut(&mark.key) {
                    slot.confirmed = change.previous;
                }
            }
            self.send_mark(mark);
        }
    }

    fn send_mark(self: &Arc<Self>, mark: Arc<Mark>) {
        *mark.started.lock().unwrap_or_else(|e| e.into_inner()) = true;
        let fut = (mark.send)();
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let result = fut.await;
            if let Some(queue) = weak.upgrade() {
                queue.mark_answered(&mark, result);
            }
        }));
    }

    fn mark_answered(self: &Arc<Self>, mark: &Arc<Mark>, result: ApiResult<()>) {
        let key = mark.key.clone();
        let (newer, confirmed) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let slot = inner.slots.get_mut(&key).expect("slot exists");
            let newer = slot.latest != mark.seq;
            if result.is_ok() {
                slot.confirmed = mark.value.clone();
            }
            (newer, slot.confirmed.clone())
        };
        let keep_for_later = match &result {
            Err(err) => err.is_connection_failure() || err.kind == ErrorKind::Offline,
            Ok(()) => false,
        };
        if !keep_for_later || newer {
            let out_result = if newer && result.is_err() {
                Ok(())
            } else {
                result
            };
            Self::finish_mark(mark, confirmed, out_result);
            self.release_slot(&key);
            return;
        }
        let mark_add = Arc::clone(mark);
        let mark_row = Arc::clone(mark);
        let queue_ref = Arc::clone(self);
        self.add_row(
            move |store| (mark_add.add_row)(store).is_ok(),
            move |stored| {
                if stored.is_ok() {
                    {
                        let mut inner = queue_ref.inner.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(slot) = inner.slots.get_mut(&key) {
                            slot.row_stored = true;
                        }
                    }
                    queue_ref.schedule_retry();
                }
                Self::finish_mark(&mark_row, confirmed, stored);
                queue_ref.release_slot(&key);
            },
        );
    }

    fn release_slot(self: &Arc<Self>, key: &str) {
        let action = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(slot) = inner.slots.get_mut(key) else {
                return;
            };
            let Some(next) = slot.held.take() else {
                inner.slots.remove(key);
                return;
            };
            let queue_or_stored = self.queue_now() || slot.row_stored;
            let confirmed = slot.confirmed.clone();
            (next, queue_or_stored, confirmed)
        };
        let (next, queue_or_stored, confirmed) = action;
        if queue_or_stored {
            *next.started.lock().unwrap_or_else(|e| e.into_inner()) = true;
            let next_add = Arc::clone(&next);
            let next_row = Arc::clone(&next);
            let queue_ref = Arc::clone(self);
            let key_owned = key.to_owned();
            self.add_row(
                move |store| (next_add.add_row)(store).is_ok(),
                move |stored| {
                    if stored.is_ok() {
                        queue_ref.schedule_retry();
                    }
                    Self::finish_mark(&next_row, confirmed, stored);
                    queue_ref.release_slot(&key_owned);
                },
            );
            return;
        }
        self.send_mark(next);
    }

    fn finish_mark(mark: &Mark, confirmed: MarkValue, result: ApiResult<()>) {
        if let Some(cb) = mark.finish.lock().unwrap_or_else(|e| e.into_inner()).take() {
            cb(confirmed, result);
        }
    }

    /// Save the play queue to the server, or queue it when offline or unreachable.
    pub fn save_play_queue(
        self: &Arc<Self>,
        song_ids: Vec<String>,
        current_index: i32,
        position_ms: i64,
        done: impl FnOnce(ApiResult<()>) + Send + 'static,
    ) {
        if self.queue_now() {
            self.add_row(
                move |queue| {
                    queue
                        .add_play_queue(&song_ids, current_index, position_ms, system_now_ms())
                        .is_ok()
                },
                done,
            );
            return;
        }
        let fut = self
            .client
            .save_play_queue(&song_ids, current_index, position_ms);
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let result = fut.await;
            let Some(queue) = weak.upgrade() else {
                done(result);
                return;
            };
            let retry_store = match &result {
                Err(err) => err.is_connection_failure(),
                Ok(()) => false,
            };
            if !retry_store {
                done(result);
                return;
            }
            let queue_ref = Arc::clone(&queue);
            queue.add_row(
                move |store| {
                    store
                        .add_play_queue(&song_ids, current_index, position_ms, system_now_ms())
                        .is_ok()
                },
                move |stored| {
                    if stored.is_ok() {
                        queue_ref.schedule_retry();
                    }
                    done(stored);
                },
            );
        }));
    }

    /// Adopt plays from an older store into `write_queue`.
    pub fn adopt_scrobbles(
        self: &Arc<Self>,
        plays: Vec<Play>,
        done: impl FnOnce(bool) + Send + 'static,
    ) {
        self.run_store(
            move |store| {
                let queue = WriteQueueStore::new(store);
                for play in plays {
                    if queue
                        .add_scrobble(&play.song_id, play.played_at_ms, system_now_ms())
                        .is_err()
                    {
                        return false;
                    }
                }
                true
            },
            done,
        );
    }

    /// Send queued rows in order while online and not already flushing.
    pub fn flush(self: &Arc<Self>) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.flushing || self.mode.is_offline() {
                return;
            }
            inner.retry_timer_generation += 1;
            inner.flushing = true;
        }
        self.flush_from(0);
    }

    fn finish_flush(self: &Arc<Self>) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.flushing = false;
        }
        self.refresh_counts();
        self.emit(WriteQueueEvent::FlushFinished);
    }

    fn flush_from(self: &Arc<Self>, after_id: i64) {
        let closing = self.inner.lock().unwrap_or_else(|e| e.into_inner()).closing;
        if self.mode.is_offline() || closing {
            self.finish_flush();
            return;
        }
        let rx = self.library.run(move |store| {
            let queue = WriteQueueStore::new(store);
            let _ = queue.prune(
                system_now_ms(),
                WriteQueueStore::MAX_AGE_MS,
                WriteQueueStore::MAX_ROWS,
            );
            queue.rows_after(after_id, 1).unwrap_or_default()
        });
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let Some(rows) = rx.await else {
                return;
            };
            let Some(queue) = weak.upgrade() else {
                return;
            };
            let Some(row) = rows.into_iter().next() else {
                queue.finish_flush();
                return;
            };
            if row.kind != WriteKind::Scrobble {
                queue.send_row(row);
                return;
            }
            queue.scrobble_call_began();
            let row_id = row.id;
            let mark_rx = queue.library.run(move |store| {
                WriteQueueStore::new(store)
                    .mark_sending(row_id, system_now_ms())
                    .is_ok()
            });
            let Some(marked) = mark_rx.await else {
                queue.scrobble_call_ended();
                return;
            };
            if !marked {
                queue.scrobble_call_ended();
                queue.emit(WriteQueueEvent::StorageFailed(
                    "The queue of writes cannot be stored.".to_owned(),
                ));
                queue.finish_flush();
                return;
            }
            queue.send_row(row);
        }));
    }

    fn send_row(self: &Arc<Self>, row: WriteRow) {
        let fut: BoxFuture<ApiResult<()>> = match row.kind {
            WriteKind::Scrobble => {
                let song = row
                    .payload
                    .get("song")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let time = row.payload.get("time").and_then(Value::as_i64).unwrap_or(0);
                let client = Arc::clone(&self.client);
                Box::pin(async move { client.scrobble(&song, time, true).await })
            }
            WriteKind::Star | WriteKind::Unstar => {
                let item_kind = match row
                    .payload
                    .get("itemKind")
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
                {
                    1 => ItemKind::Album,
                    2 => ItemKind::Artist,
                    _ => ItemKind::Song,
                };
                let item = row
                    .payload
                    .get("item")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let starred = row.kind == WriteKind::Star;
                let client = Arc::clone(&self.client);
                Box::pin(async move { client.set_starred(item_kind, &item, starred).await })
            }
            WriteKind::Rating => {
                let song = row
                    .payload
                    .get("song")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let rating = row
                    .payload
                    .get("rating")
                    .and_then(Value::as_i64)
                    .unwrap_or(0) as i32;
                let client = Arc::clone(&self.client);
                Box::pin(async move { client.set_rating(&song, rating).await })
            }
            WriteKind::PlayQueue => {
                let songs: Vec<String> = row
                    .payload
                    .get("songs")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                let index = row
                    .payload
                    .get("index")
                    .and_then(Value::as_i64)
                    .unwrap_or(0) as i32;
                let position = row
                    .payload
                    .get("position")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let client = Arc::clone(&self.client);
                Box::pin(async move { client.save_play_queue(&songs, index, position).await })
            }
        };
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let result = fut.await;
            if let Some(queue) = weak.upgrade() {
                queue.handle_row_result(row, result);
            }
        }));
    }

    fn handle_row_result(self: &Arc<Self>, row: WriteRow, result: ApiResult<()>) {
        let mut fate = Fate::Remove;
        let mut code = String::new();
        let mut refused = false;
        if let Err(err) = &result {
            code = Self::code_of(err);
            if err.kind == ErrorKind::Server {
                refused = true;
                fate = if err.code == Self::NOT_FOUND_CODE || row.attempts + 1 >= Self::MAX_ATTEMPTS
                {
                    Fate::Remove
                } else {
                    Fate::KeepAndGoOn
                };
                if fate == Fate::Remove {
                    self.emit(WriteQueueEvent::RowDropped {
                        kind: row.kind,
                        error: err.clone(),
                    });
                }
            } else {
                fate = Fate::KeepAndStop;
            }
        }
        let row_id = row.id;
        let row_kind = row.kind;
        let song_id = row
            .payload
            .get("song")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let played_at_ms = row.payload.get("time").and_then(Value::as_i64).unwrap_or(0);
        let queue_ref = Arc::clone(self);
        self.run_store(
            move |store| {
                let queue = WriteQueueStore::new(store);
                if fate == Fate::Remove {
                    queue.remove(row_id).is_ok()
                } else {
                    queue.record_failure(row_id, &code, refused).is_ok()
                }
            },
            move |stored| {
                if row_kind == WriteKind::Scrobble {
                    queue_ref.scrobble_call_ended();
                }
                if result.is_ok() && row_kind == WriteKind::Scrobble {
                    queue_ref.emit(WriteQueueEvent::ScrobbleSubmitted {
                        song_id,
                        played_at_ms,
                    });
                }
                if fate == Fate::KeepAndStop || !stored {
                    queue_ref.finish_flush();
                    let is_offline_err = matches!(&result, Err(e) if e.kind == ErrorKind::Offline);
                    if fate == Fate::KeepAndStop && !is_offline_err {
                        queue_ref.schedule_retry();
                    }
                    return;
                }
                let gap_ms = queue_ref
                    .inner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .gap_ms;
                let weak = Arc::downgrade(&queue_ref);
                let runtime = Arc::clone(&queue_ref.runtime);
                queue_ref.runtime.spawn(Box::pin(async move {
                    runtime.sleep(Duration::from_millis(gap_ms)).await;
                    if let Some(queue) = weak.upgrade() {
                        queue.flush_from(row_id);
                    }
                }));
            },
        );
    }
}
