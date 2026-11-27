// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of `tst_playqueuesync.cpp` as deterministic sans-IO state-machine tests.

use flutterplay_queue::{
    DEFAULT_POSITION_INTERVAL_MS, DEFAULT_SAVE_DELAY_MS, PlayQueue, PlayQueueSync,
    PlayQueueSyncTiming, SavePayload, SyncOutput, SyncTimer, TimerCommand,
};
use flutterplay_types::{ApiError, ErrorKind, ServerPlayQueue, Song};

fn make_songs(song_ids: &[&str]) -> Vec<Song> {
    song_ids
        .iter()
        .map(|&id| Song {
            id: id.to_owned(),
            title: id.to_owned(),
            ..Song::default()
        })
        .collect()
}

fn fast_timing() -> PlayQueueSyncTiming {
    PlayQueueSyncTiming {
        save_delay_ms: 80,
        position_interval_ms: 250,
    }
}

fn k_ids() -> Vec<String> {
    vec![
        String::from("s0-0-0"),
        String::from("s0-0-1"),
        String::from("s0-0-2"),
    ]
}

fn str_ids(list: &[String]) -> Vec<&str> {
    list.iter().map(String::as_str).collect()
}

#[derive(Default)]
struct FakeServer {
    stored: ServerPlayQueue,
    saves: usize,
    restore_calls: usize,
    fail_restore: bool,
    fail_save: bool,
    defer_responses: bool,
    pending_restore: bool,
    pending_save: Option<SavePayload>,
}

struct SyncHarness {
    now_ms: u64,
    queue: PlayQueue,
    sync: PlayQueueSync,
    server: FakeServer,
    local_copies: Vec<SavePayload>,
    save_deadline_ms: Option<u64>,
    position_deadline_ms: Option<u64>,
    position_interval_ms: u64,
    restored_events: Vec<ServerPlayQueue>,
    restore_failed_events: Vec<ApiError>,
    save_failed_events: Vec<ApiError>,
    save_finished_count: usize,
}

impl SyncHarness {
    fn new(timing: PlayQueueSyncTiming) -> Self {
        Self {
            now_ms: 0,
            queue: PlayQueue::with_seed(1),
            sync: PlayQueueSync::new(timing),
            server: FakeServer::default(),
            local_copies: Vec::new(),
            save_deadline_ms: None,
            position_deadline_ms: None,
            position_interval_ms: u64::try_from(timing.position_interval_ms).unwrap_or(0),
            restored_events: Vec::new(),
            restore_failed_events: Vec::new(),
            save_failed_events: Vec::new(),
            save_finished_count: 0,
        }
    }

    fn pump(&mut self) {
        loop {
            let outputs = self.sync.take_output();
            if outputs.is_empty() {
                break;
            }
            for output in outputs {
                match output {
                    SyncOutput::Timer(TimerCommand::Start {
                        timer: SyncTimer::Save,
                        interval_ms,
                        ..
                    }) => {
                        self.save_deadline_ms = Some(self.now_ms + interval_ms);
                    }
                    SyncOutput::Timer(TimerCommand::Stop(SyncTimer::Save)) => {
                        self.save_deadline_ms = None;
                    }
                    SyncOutput::Timer(TimerCommand::Start {
                        timer: SyncTimer::Position,
                        interval_ms,
                        ..
                    }) => {
                        self.position_interval_ms = interval_ms;
                        self.position_deadline_ms = Some(self.now_ms + interval_ms);
                    }
                    SyncOutput::Timer(TimerCommand::Stop(SyncTimer::Position)) => {
                        self.position_deadline_ms = None;
                    }
                    SyncOutput::RestoreQueue => {
                        self.server.restore_calls += 1;
                        if self.server.defer_responses {
                            self.server.pending_restore = true;
                        } else {
                            self.deliver_restore();
                        }
                    }
                    SyncOutput::Restored(stored) => {
                        let start = usize::try_from(stored.current_index).unwrap_or(0);
                        self.queue.replace(stored.songs.clone(), start);
                        // Do not feed restore-applied events back into sync.
                        let _ = self.queue.take_events();
                        self.restored_events.push(stored);
                    }
                    SyncOutput::RestoreFailed(err) => {
                        self.restore_failed_events.push(err);
                    }
                    SyncOutput::SaveLocal(payload) => {
                        self.local_copies.push(payload);
                    }
                    SyncOutput::SaveRemote(payload) => {
                        if self.server.defer_responses {
                            self.server.pending_save = Some(payload);
                        } else {
                            self.deliver_save(payload);
                        }
                    }
                    SyncOutput::SaveFailed(err) => {
                        self.save_failed_events.push(err);
                    }
                    SyncOutput::SaveFinished => {
                        self.save_finished_count += 1;
                    }
                }
            }
        }
    }

    fn deliver_restore(&mut self) {
        self.server.pending_restore = false;
        let result = if self.server.fail_restore {
            Err(ApiError::new(ErrorKind::Network, "restore failed", 0))
        } else {
            Ok(self.server.stored.clone())
        };
        self.sync.on_restore_result(result);
    }

    fn deliver_save(&mut self, payload: SavePayload) {
        self.server.pending_save = None;
        let result = if self.server.fail_save {
            Err(ApiError::new(ErrorKind::Network, "save failed", 0))
        } else {
            self.server.saves += 1;
            self.server.stored.songs = make_songs(&str_ids(&payload.song_ids));
            self.server.stored.current_index = payload.current_index;
            self.server.stored.position_ms = payload.position_ms;
            self.server.stored.changed_by = String::from("flutterplay");
            Ok(())
        };
        self.sync.on_save_finished(result, &self.queue);
    }

    fn flush_pending_server(&mut self) {
        if self.server.pending_restore {
            self.deliver_restore();
            self.pump();
        }
        if let Some(payload) = self.server.pending_save.take() {
            self.deliver_save(payload);
            self.pump();
        }
    }

    fn forward_queue_events(&mut self) {
        let events = self.queue.take_events();
        self.sync.handle_queue_events(&events);
        self.pump();
    }

    fn advance_ms(&mut self, duration_ms: u64) {
        let target = self.now_ms + duration_ms;
        loop {
            let next_save = self.save_deadline_ms.filter(|&d| d <= target);
            let next_pos = self.position_deadline_ms.filter(|&d| d <= target);
            let next_timer = match (next_save, next_pos) {
                (Some(s), Some(p)) => {
                    if s <= p {
                        Some((s, SyncTimer::Save))
                    } else {
                        Some((p, SyncTimer::Position))
                    }
                }
                (Some(s), None) => Some((s, SyncTimer::Save)),
                (None, Some(p)) => Some((p, SyncTimer::Position)),
                (None, None) => None,
            };
            let Some((deadline, timer)) = next_timer else {
                break;
            };
            self.now_ms = deadline;
            match timer {
                SyncTimer::Save => {
                    self.save_deadline_ms = None;
                }
                SyncTimer::Position => {
                    self.position_deadline_ms = Some(self.now_ms + self.position_interval_ms);
                }
            }
            self.sync.on_timer(timer, &self.queue);
            self.pump();
        }
        self.now_ms = target;
    }

    fn restore(&mut self) {
        self.sync.restore();
        self.pump();
    }

    fn set_playing(&mut self, playing: bool) {
        self.sync.set_playing(playing, &self.queue);
        self.pump();
    }

    fn flush(&mut self) {
        self.sync.flush(&self.queue);
        self.pump();
    }
}

#[test]
fn default_timing_follows_the_design() {
    let timing = PlayQueueSyncTiming::default();
    assert_eq!(timing.save_delay_ms, DEFAULT_SAVE_DELAY_MS);
    assert_eq!(timing.position_interval_ms, DEFAULT_POSITION_INTERVAL_MS);
    assert_eq!(timing.save_delay_ms, 2000);
    assert_eq!(timing.position_interval_ms, 15000);
}

#[test]
fn restore_gives_the_stored_queue() {
    let mut h = SyncHarness::new(fast_timing());
    let mut song1 = Song {
        id: String::from("s0-0-1"),
        replay_gain_track_gain: -3.5,
        replay_gain_album_peak: 0.95,
        replay_gain_base_gain: 0.0,
        replay_gain_fallback_gain: -6.0,
        ..Song::default()
    };
    let song0 = Song {
        id: String::from("s0-0-0"),
        ..Song::default()
    };
    let song2 = Song {
        id: String::from("s0-0-2"),
        ..Song::default()
    };
    h.server.stored = ServerPlayQueue {
        songs: vec![song0, song1.clone(), song2],
        current_index: 1,
        position_ms: 42000,
        changed: String::from("2026-11-05T00:00:00Z"),
        changed_by: String::from("other app"),
    };

    h.restore();
    assert_eq!(h.restored_events.len(), 1);
    let stored = &h.restored_events[0];
    assert_eq!(stored.songs.len(), 3);
    assert_eq!(stored.songs[1].id, "s0-0-1");
    song1.replay_gain_track_gain = stored.songs[1].replay_gain_track_gain;
    assert_eq!(stored.songs[1].replay_gain_track_gain, -3.5);
    assert_eq!(stored.songs[1].replay_gain_album_peak, 0.95);
    assert_eq!(stored.songs[1].replay_gain_base_gain, 0.0);
    assert_eq!(stored.songs[1].replay_gain_fallback_gain, -6.0);
    assert_eq!(stored.current_index, 1);
    assert_eq!(stored.position_ms, 42000);
    assert_eq!(stored.changed_by, "other app");
    assert_eq!(h.server.restore_calls, 1);
    assert_eq!(h.server.saves, 0);
}

#[test]
fn applying_the_restored_queue_does_not_write_it_back() {
    let mut h = SyncHarness::new(fast_timing());
    h.server.stored = ServerPlayQueue {
        songs: make_songs(&str_ids(&k_ids())),
        current_index: 2,
        position_ms: 1000,
        ..ServerPlayQueue::default()
    };
    h.restore();
    assert_eq!(h.queue.count(), 3);
    assert_eq!(h.queue.current_index(), Some(2));
    h.advance_ms(400);
    assert_eq!(h.server.saves, 0);
}

#[test]
fn a_queue_change_is_written_once_after_the_delay() {
    let mut h = SyncHarness::new(fast_timing());
    h.restore();
    let ids = k_ids();
    h.queue.append(make_songs(&[ids[0].as_str()]));
    h.forward_queue_events();
    h.queue.append(make_songs(&[ids[1].as_str()]));
    h.forward_queue_events();
    h.queue.append(make_songs(&[ids[2].as_str()]));
    h.forward_queue_events();
    assert_eq!(h.server.saves, 0);

    h.advance_ms(80);
    assert_eq!(h.server.saves, 1);
    h.advance_ms(300);
    assert_eq!(h.server.saves, 1);
    let saved_ids: Vec<String> = h.server.stored.songs.iter().map(|s| s.id.clone()).collect();
    assert_eq!(saved_ids, ids);
    assert_eq!(h.server.stored.current_index, 0);
    assert_eq!(h.server.stored.changed_by, "flutterplay");
}

#[test]
fn a_suspended_sync_writes_nothing_and_resumes_with_the_next_change() {
    let mut h = SyncHarness::new(fast_timing());
    h.restore();
    let ids = k_ids();

    h.sync.set_suspended(true);
    h.pump();
    assert!(h.sync.is_suspended());
    h.queue.append(make_songs(&[ids[0].as_str()]));
    h.forward_queue_events();
    h.set_playing(false);
    h.advance_ms(600);
    assert_eq!(h.server.saves, 0);

    // A pending write ends with the suspend.
    h.sync.set_suspended(false);
    h.pump();
    h.advance_ms(600);
    assert_eq!(h.server.saves, 0);

    // Only a change after the resume starts a write.
    h.queue.append(make_songs(&[ids[1].as_str()]));
    h.forward_queue_events();
    h.advance_ms(300);
    assert_eq!(h.server.saves, 1);
    let saved_ids: Vec<String> = h.server.stored.songs.iter().map(|s| s.id.clone()).collect();
    assert_eq!(saved_ids, vec![ids[0].clone(), ids[1].clone()]);
}

#[test]
fn a_change_of_the_current_song_is_written() {
    let mut h = SyncHarness::new(fast_timing());
    h.server.stored = ServerPlayQueue {
        songs: make_songs(&str_ids(&k_ids())),
        current_index: 0,
        ..ServerPlayQueue::default()
    };
    h.restore();

    h.sync.set_position_ms(9000);
    assert!(h.queue.set_current_index(2));
    h.forward_queue_events();
    h.advance_ms(80);
    assert_eq!(h.server.saves, 1);
    assert_eq!(h.server.stored.current_index, 2);
    // A new current song starts at the beginning.
    assert_eq!(h.server.stored.position_ms, 0);
}

#[test]
fn pause_writes_the_position_at_once() {
    let mut h = SyncHarness::new(PlayQueueSyncTiming {
        save_delay_ms: 60000,
        position_interval_ms: 60000,
    });
    h.server.stored = ServerPlayQueue {
        songs: make_songs(&str_ids(&k_ids())),
        current_index: 1,
        ..ServerPlayQueue::default()
    };
    h.restore();

    h.set_playing(true);
    h.sync.set_position_ms(12345);
    assert_eq!(h.server.saves, 0);
    h.set_playing(false);
    assert_eq!(h.server.saves, 1);
    assert_eq!(h.server.stored.position_ms, 12345);
    assert_eq!(h.server.stored.current_index, 1);
}

#[test]
fn playback_writes_the_position_at_an_interval() {
    let mut h = SyncHarness::new(PlayQueueSyncTiming {
        save_delay_ms: 60000,
        position_interval_ms: 150,
    });
    h.server.stored = ServerPlayQueue {
        songs: make_songs(&str_ids(&k_ids())),
        current_index: 0,
        ..ServerPlayQueue::default()
    };
    h.restore();

    h.set_playing(true);
    h.sync.set_position_ms(5000);
    h.advance_ms(300);
    assert!(h.server.saves >= 2);
    assert_eq!(h.server.stored.position_ms, 5000);

    // After playback stops, the interval writes end.
    h.set_playing(false);
    assert!(!h.sync.is_saving());
    let saves = h.server.saves;
    h.advance_ms(500);
    assert_eq!(h.server.saves, saves);
}

#[test]
fn without_restore_the_first_change_is_written() {
    let mut h = SyncHarness::new(fast_timing());
    h.server.stored = ServerPlayQueue {
        songs: make_songs(&str_ids(&k_ids())),
        current_index: 0,
        ..ServerPlayQueue::default()
    };
    h.sync.skip_restore();
    h.pump();
    h.advance_ms(300);
    assert_eq!(h.server.saves, 0);
    assert_eq!(h.server.restore_calls, 0);
    assert!(h.restored_events.is_empty());

    h.queue.replace(make_songs(&["s0-0-2"]), 0);
    h.forward_queue_events();
    h.advance_ms(80);
    assert_eq!(h.server.saves, 1);
    assert_eq!(h.server.stored.songs[0].id, "s0-0-2");
}

#[test]
fn a_new_interval_changes_the_writes_while_a_song_plays() {
    let mut h = SyncHarness::new(PlayQueueSyncTiming {
        save_delay_ms: 60000,
        position_interval_ms: 60000,
    });
    h.server.stored = ServerPlayQueue {
        songs: make_songs(&str_ids(&k_ids())),
        current_index: 0,
        ..ServerPlayQueue::default()
    };
    h.restore();

    h.set_playing(true);
    h.advance_ms(400);
    assert_eq!(h.server.saves, 0);
    h.sync.set_position_interval_ms(150);
    h.pump();
    h.advance_ms(300);
    assert!(h.server.saves >= 2);
}

#[test]
fn clearing_the_queue_clears_the_stored_queue() {
    let mut h = SyncHarness::new(fast_timing());
    h.server.stored = ServerPlayQueue {
        songs: make_songs(&str_ids(&k_ids())),
        current_index: 0,
        ..ServerPlayQueue::default()
    };
    h.restore();

    h.queue.clear();
    h.forward_queue_events();
    h.advance_ms(80);
    assert_eq!(h.server.saves, 1);
    assert!(h.server.stored.songs.is_empty());
}

#[test]
fn nothing_is_written_before_the_restore_has_worked() {
    let mut h = SyncHarness::new(fast_timing());
    h.server.stored = ServerPlayQueue {
        songs: make_songs(&str_ids(&k_ids())),
        current_index: 0,
        ..ServerPlayQueue::default()
    };
    h.server.fail_restore = true;

    h.restore();
    assert_eq!(h.restore_failed_events.len(), 1);
    assert!(!h.sync.is_enabled());

    h.queue.append(make_songs(&["s0-0-0"]));
    h.forward_queue_events();
    h.set_playing(true);
    h.set_playing(false);
    h.advance_ms(400);
    assert_eq!(h.server.saves, 0);
    assert_eq!(h.server.stored.songs.len(), 3);
}

#[test]
fn the_local_copy_follows_the_restored_queue_and_each_server_write() {
    let mut h = SyncHarness::new(fast_timing());
    h.server.stored = ServerPlayQueue {
        songs: make_songs(&str_ids(&k_ids())),
        current_index: 0,
        ..ServerPlayQueue::default()
    };
    h.restore();
    h.advance_ms(300);
    assert_eq!(h.local_copies.len(), 1);
    assert_eq!(h.local_copies[0].song_ids, k_ids());
    assert_eq!(h.server.saves, 0);

    h.queue.append(make_songs(&["s0-0-2"]));
    h.forward_queue_events();
    h.advance_ms(80);
    assert_eq!(h.server.saves, 1);
    assert_eq!(h.local_copies.len(), 2);
    let saved_ids: Vec<String> = h.server.stored.songs.iter().map(|s| s.id.clone()).collect();
    assert_eq!(h.local_copies[1].song_ids, saved_ids);
}

#[test]
fn a_suspended_sync_writes_no_local_copy() {
    let mut h = SyncHarness::new(fast_timing());
    h.sync.skip_restore();
    h.sync.set_suspended(true);
    h.pump();
    h.queue.append(make_songs(&["s0-0-1"]));
    h.forward_queue_events();
    h.set_playing(true);
    h.set_playing(false);
    h.advance_ms(400);
    assert_eq!(h.local_copies.len(), 0);
    assert_eq!(h.server.saves, 0);
}

#[test]
fn the_local_copy_fills_the_queue_when_the_server_cannot_be_read() {
    let mut h = SyncHarness::new(fast_timing());
    h.server.stored = ServerPlayQueue {
        songs: make_songs(&str_ids(&k_ids())),
        current_index: 0,
        changed_by: String::from("other app"),
        ..ServerPlayQueue::default()
    };
    h.server.fail_restore = true;
    h.restore();
    assert_eq!(h.restore_failed_events.len(), 1);

    h.sync.use_local_copy(ServerPlayQueue {
        songs: make_songs(&["c1", "c2"]),
        current_index: 1,
        position_ms: 500,
        ..ServerPlayQueue::default()
    });
    h.pump();
    assert_eq!(h.restored_events.len(), 1);
    assert_eq!(h.queue.current_index(), Some(1));
    assert!(!h.sync.is_enabled());
    h.advance_ms(300);
    assert!(h.local_copies.is_empty());
    assert_eq!(h.server.saves, 0);

    // A user change goes to the local copy only.
    h.queue.append(make_songs(&["c3"]));
    h.forward_queue_events();
    h.advance_ms(80);
    assert_eq!(h.local_copies.len(), 1);
    assert_eq!(h.local_copies[0].song_ids, vec!["c1", "c2", "c3"]);
    assert_eq!(h.server.saves, 0);
}

#[test]
fn the_server_queue_replaces_an_untouched_local_copy_when_the_server_is_back() {
    let mut h = SyncHarness::new(fast_timing());
    h.server.stored = ServerPlayQueue {
        songs: make_songs(&str_ids(&k_ids())),
        current_index: 2,
        changed_by: String::from("other app"),
        ..ServerPlayQueue::default()
    };
    h.server.fail_restore = true;
    h.restore();
    assert_eq!(h.restore_failed_events.len(), 1);

    h.sync.use_local_copy(ServerPlayQueue {
        songs: make_songs(&["c1"]),
        current_index: 0,
        ..ServerPlayQueue::default()
    });
    h.pump();
    assert_eq!(h.queue.count(), 1);

    h.server.fail_restore = false;
    h.restore();
    assert_eq!(h.restored_events.len(), 2);
    assert!(h.sync.is_enabled());
    assert_eq!(h.queue.count(), 3);
    assert_eq!(h.queue.current_index(), Some(2));
}

#[test]
fn a_change_of_the_user_beats_the_local_copy_and_the_server_queue() {
    let mut h = SyncHarness::new(fast_timing());
    h.server.stored = ServerPlayQueue {
        songs: make_songs(&str_ids(&k_ids())),
        current_index: 0,
        changed_by: String::from("other app"),
        ..ServerPlayQueue::default()
    };
    h.server.fail_restore = true;
    h.restore();
    assert_eq!(h.restore_failed_events.len(), 1);

    // The user changes the queue while the copy is read.
    h.queue.append(make_songs(&["u1"]));
    h.forward_queue_events();
    assert_eq!(h.local_copies.len(), 0);

    h.sync.use_local_copy(ServerPlayQueue {
        songs: make_songs(&["c1"]),
        current_index: 0,
        ..ServerPlayQueue::default()
    });
    h.pump();
    assert_eq!(h.restored_events.len(), 0);
    h.advance_ms(80);
    assert_eq!(h.local_copies.len(), 1);
    assert_eq!(h.local_copies[0].song_ids, vec!["u1"]);

    // When the server is back, the change of the user is written to it.
    h.server.fail_restore = false;
    h.restore();
    h.advance_ms(80);
    assert_eq!(h.server.saves, 1);
    assert_eq!(h.server.stored.songs.len(), 1);
    assert_eq!(h.server.stored.songs[0].id, "u1");
    assert_eq!(h.restored_events.len(), 0);
}

#[test]
fn an_empty_local_copy_starts_the_local_writes() {
    let mut h = SyncHarness::new(fast_timing());
    h.server.fail_restore = true;
    h.restore();
    assert_eq!(h.restore_failed_events.len(), 1);

    h.sync.use_local_copy(ServerPlayQueue::default());
    h.pump();
    assert_eq!(h.restored_events.len(), 0);
    h.queue.append(make_songs(&["u1"]));
    h.forward_queue_events();
    h.advance_ms(80);
    assert_eq!(h.local_copies.len(), 1);
}

#[test]
fn a_local_change_before_the_answer_wins() {
    let mut h = SyncHarness::new(fast_timing());
    h.server.stored = ServerPlayQueue {
        songs: make_songs(&str_ids(&k_ids())),
        current_index: 0,
        ..ServerPlayQueue::default()
    };
    h.server.defer_responses = true;

    h.restore();
    h.queue.append(make_songs(&["s0-0-2"]));
    h.forward_queue_events();

    h.server.defer_responses = false;
    h.flush_pending_server();
    h.advance_ms(80);
    assert_eq!(h.server.saves, 1);
    assert_eq!(h.restored_events.len(), 0);
    assert_eq!(h.server.stored.songs.len(), 1);
    assert_eq!(h.server.stored.songs[0].id, "s0-0-2");
}

#[test]
fn an_empty_stored_queue_gives_no_signal_and_allows_writes() {
    let mut h = SyncHarness::new(fast_timing());
    h.restore();
    assert_eq!(h.server.restore_calls, 1);
    h.advance_ms(100);
    h.queue.append(make_songs(&["s0-0-1"]));
    h.forward_queue_events();
    h.advance_ms(80);
    assert_eq!(h.server.saves, 1);
    assert_eq!(h.restored_events.len(), 0);
}

#[test]
fn a_failed_write_is_sent_again_at_the_next_change() {
    let mut h = SyncHarness::new(fast_timing());
    h.restore();

    h.server.fail_save = true;
    h.queue.append(make_songs(&["s0-0-0"]));
    h.forward_queue_events();
    h.advance_ms(80);
    assert_eq!(h.save_failed_events.len(), 1);
    assert_eq!(h.server.saves, 0);

    h.server.fail_save = false;
    h.queue.append(make_songs(&["s0-0-1"]));
    h.forward_queue_events();
    h.advance_ms(80);
    assert_eq!(h.server.saves, 1);
    assert_eq!(h.server.stored.songs.len(), 2);
}

#[test]
fn flush_writes_a_waiting_change_at_once() {
    let mut h = SyncHarness::new(PlayQueueSyncTiming {
        save_delay_ms: 60000,
        position_interval_ms: 60000,
    });
    h.restore();

    h.queue.append(make_songs(&["s0-0-1"]));
    h.forward_queue_events();
    assert_eq!(h.server.saves, 0);
    h.flush();
    assert_eq!(h.server.saves, 1);
}

#[test]
fn changes_during_a_write_give_one_more_write() {
    let mut h = SyncHarness::new(PlayQueueSyncTiming {
        save_delay_ms: 60000,
        position_interval_ms: 60000,
    });
    h.restore();

    h.server.defer_responses = true;
    h.queue.append(make_songs(&["s0-0-0"]));
    h.forward_queue_events();
    h.flush();
    assert!(h.sync.is_saving());

    h.queue.append(make_songs(&["s0-0-1"]));
    h.forward_queue_events();
    h.flush(); // The first write is still running.
    assert_eq!(h.server.saves, 0);

    h.server.defer_responses = false;
    h.flush_pending_server();
    assert_eq!(h.server.saves, 2);
    assert_eq!(h.server.stored.songs.len(), 2);
}

#[test]
fn radio_items_are_not_sent_to_save_play_queue() {
    let mut h = SyncHarness::new(fast_timing());
    h.sync.skip_restore();
    h.pump();

    let radio = Song {
        id: String::from("radio-1"),
        title: String::from("Jazz FM"),
        stream_url: String::from("https://jazz.example/live"),
        ..Song::default()
    };

    // A queue with only radio items sends nothing to save.
    h.queue.replace(vec![radio.clone()], 0);
    h.forward_queue_events();
    h.flush();
    h.advance_ms(250);
    assert_eq!(h.server.saves, 0);

    // A mixed queue drops radio items and maps current_index to kept songs.
    let mut mixed = make_songs(&["s0-0-0", "s0-0-2"]);
    mixed.insert(1, radio);
    h.queue.replace(mixed, 2);
    h.forward_queue_events();
    h.flush();
    assert_eq!(h.server.saves, 1);
    let saved_ids: Vec<String> = h.server.stored.songs.iter().map(|s| s.id.clone()).collect();
    assert_eq!(saved_ids, vec!["s0-0-0", "s0-0-2"]);
    assert_eq!(h.server.stored.current_index, 1);
}
