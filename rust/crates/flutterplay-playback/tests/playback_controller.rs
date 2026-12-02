// SPDX-License-Identifier: GPL-3.0-or-later

mod common;

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use common::{FakeControllerRig, RecordingDelegate, make_songs};
use flutterplay_playback::{ControllerEvent, DeckPlayer, PlaybackController, PlaybackState};
use flutterplay_queue::RepeatMode;

fn set_offset_streams(rig: &mut FakeControllerRig, asked: Arc<Mutex<Vec<i32>>>, available: bool) {
    rig.controller
        .set_seek_url_provider(Some(Box::new(move |_song, offset_seconds| {
            asked.lock().expect("lock").push(offset_seconds);
            if available {
                format!("mem:///offset-{offset_seconds}.wav")
            } else {
                String::new()
            }
        })));
}

#[test]
fn starts_stopped() {
    let mut rig = FakeControllerRig::new(false);
    assert!(!rig.controller.is_playing());
    assert!(!rig.controller.has_song());
    assert!(!rig.controller.has_next());
    assert_eq!(rig.controller.position_ms(), 0);
    assert_eq!(rig.controller.volume(), 100);
    rig.controller.play();
    rig.pump();
    assert!(!rig.controller.is_playing());
}

#[test]
fn stream_info_belongs_to_the_song_that_plays() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long", "b"], 30_000)));
    assert!(rig.controller.stream_info().is_empty());

    rig.play_and_load();
    assert!(rig.controller.stream_info().bit_rate > 0);
    assert_eq!(rig.controller.stream_info().sample_rate, 8000);
    assert_eq!(rig.controller.stream_info().bit_rate_kbps(), 128);

    rig.events.clear();
    rig.controller.next();
    rig.pump();
    assert!(rig.controller.stream_info().is_empty());
    assert!(
        rig.events
            .iter()
            .any(|e| matches!(e, ControllerEvent::StreamInfoChanged(info) if info.is_empty()))
    );
    rig.finish_active_load();
    assert!(rig.controller.stream_info().bit_rate > 0);

    rig.controller.stop();
    rig.pump();
    assert!(rig.controller.stream_info().is_empty());
}

#[test]
fn plays_the_current_song() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 30_000)));
    rig.controller.play();
    rig.pump();
    assert!(rig.controller.is_playing());
    assert_eq!(
        rig.events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::PlayingChanged(true)))
            .count(),
        1
    );
    rig.finish_active_load();
    assert_eq!(rig.primary.playback_state(), PlaybackState::Playing);
    rig.emit_active_position(400);
    assert!(rig.controller.position_ms() > 300);
    assert!((rig.controller.duration_ms() - 30_000).abs() < 50);
    assert!(!rig.controller.is_loading());
}

#[test]
fn refresh_next_asks_for_the_address_of_the_next_song_again() {
    let mut rig = FakeControllerRig::new(false);
    let asked = Arc::new(Mutex::new(Vec::new()));
    let asked_ref = asked.clone();
    rig.controller
        .set_stream_url_provider(Some(Box::new(move |song| {
            asked_ref.lock().expect("lock").push(song.id.clone());
            format!("mem:///{}.wav", song.id)
        })));
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long", "a"], 30_000)));
    rig.play_and_load();
    assert_eq!(*asked.lock().expect("lock"), vec!["long", "a"]);

    rig.controller.refresh_next();
    assert_eq!(*asked.lock().expect("lock"), vec!["long", "a", "a"]);
}

#[test]
fn a_local_file_comes_before_the_address() {
    let mut rig = FakeControllerRig::new(false);
    let streams = Arc::new(Mutex::new(Vec::new()));
    let files = Arc::new(Mutex::new(Vec::new()));
    let streams_ref = streams.clone();
    let files_ref = files.clone();

    rig.controller
        .set_stream_url_provider(Some(Box::new(move |song| {
            streams_ref.lock().expect("lock").push(song.id.clone());
            String::new()
        })));
    rig.controller
        .set_local_file_provider(Some(Box::new(move |song| {
            files_ref.lock().expect("lock").push(song.id.clone());
            format!("/tmp/{}.wav", song.id)
        })));
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a", "b"], 1000)));

    rig.play_and_load();
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert!(rig.controller.is_playing());
    assert!(streams.lock().expect("lock").is_empty());
    let loaded_files = files.lock().expect("lock");
    assert!(loaded_files.contains(&"a".to_owned()));
    assert!(loaded_files.contains(&"b".to_owned()));
    drop(loaded_files);

    rig.finish_active_track();
    assert!(!rig.controller.is_playing());
}

#[test]
fn a_song_without_a_local_file_uses_the_address_and_the_next_song_can_be_local() {
    let mut rig = FakeControllerRig::new(false);
    let streams = Arc::new(Mutex::new(Vec::new()));
    let streams_ref = streams.clone();
    rig.controller
        .set_stream_url_provider(Some(Box::new(move |song| {
            streams_ref.lock().expect("lock").push(song.id.clone());
            format!("mem:///{}.wav", song.id)
        })));
    rig.controller
        .set_local_file_provider(Some(Box::new(|song| {
            if song.id == "b" {
                format!("/tmp/{}.wav", song.id)
            } else {
                String::new()
            }
        })));
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a", "b"], 1000)));

    rig.play_and_load();
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert_eq!(*streams.lock().expect("lock"), vec!["a"]);
    rig.finish_active_track();
    assert!(!rig.controller.is_playing());
}

#[test]
fn the_cache_key_goes_with_a_plain_stream_and_with_its_next_file_only() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .set_stream_url_provider(Some(Box::new(|song| format!("mem:///{}.wav", song.id))));
    rig.controller
        .set_cache_key_provider(Some(Box::new(|song| format!("p/{}/0-", song.id))));
    rig.controller
        .set_local_file_provider(Some(Box::new(|song| {
            if song.id == "b" {
                "/tmp/b.wav".to_owned()
            } else {
                String::new()
            }
        })));
    let asked = Arc::new(Mutex::new(Vec::new()));
    set_offset_streams(&mut rig, asked, true);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long", "a", "b"], 30_000)));

    rig.play_and_load();
    assert_eq!(rig.primary.loaded_cache_keys(), vec!["p/long/0-"]);
    assert_eq!(rig.primary.next_track().expect("next").cache_key, "p/a/0-");

    // A stream that starts at an offset holds other bytes. It has no key.
    rig.controller.seek(20_500);
    rig.pump();
    rig.finish_active_load();
    assert_eq!(rig.primary.loaded_cache_keys(), vec!["p/long/0-", ""]);

    // A local file has no key, whether it is the next file or the file that plays.
    rig.controller.play_index(1);
    rig.pump();
    rig.finish_active_load();
    assert_eq!(rig.primary.next_track().expect("next").cache_key, "");
    rig.controller.play_index(2);
    rig.pump();
    rig.finish_active_load();
    assert_eq!(rig.primary.loaded_cache_keys().last().expect("a load"), "");
}

#[test]
fn a_seek_in_a_local_file_seeks_in_the_file_and_asks_no_offset_stream() {
    let mut rig = FakeControllerRig::new(false);
    let asked = Arc::new(Mutex::new(Vec::new()));
    set_offset_streams(&mut rig, asked.clone(), true);
    rig.controller
        .set_local_file_provider(Some(Box::new(|song| format!("/tmp/{}.wav", song.id))));
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 30_000)));

    rig.play_and_load();
    rig.controller.seek(20_500);
    rig.pump();
    assert!(asked.lock().expect("lock").is_empty());
    assert!(rig.controller.position_ms() >= 20_400);
    assert_eq!(rig.primary.loaded_urls().len(), 1);
    assert!(rig.controller.is_playing());
}

#[test]
fn a_song_that_gets_a_local_file_while_playing_changes_to_the_file_at_the_seek() {
    let mut rig = FakeControllerRig::new(false);
    let has_file = Arc::new(Mutex::new(false));
    let has_file_ref = has_file.clone();
    rig.controller
        .set_local_file_provider(Some(Box::new(move |song| {
            if *has_file_ref.lock().expect("lock") {
                format!("/tmp/{}.wav", song.id)
            } else {
                String::new()
            }
        })));
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 30_000)));
    rig.play_and_load();
    assert_eq!(rig.primary.playback_state(), PlaybackState::Playing);

    *has_file.lock().expect("lock") = true;
    rig.controller.seek(20_500);
    rig.pump();
    rig.finish_active_load();
    assert_eq!(rig.primary.loaded_urls().len(), 2);
    assert!(rig.controller.position_ms() >= 20_400);

    rig.controller.seek(10_000);
    rig.pump();
    assert!(rig.controller.position_ms() >= 9900 && rig.controller.position_ms() < 12_000);
    assert_eq!(rig.primary.loaded_urls().len(), 2);
}

#[test]
fn the_external_sequencing_never_uses_a_local_file() {
    let mut rig = FakeControllerRig::new(false);
    let asked = Arc::new(Mutex::new(false));
    let asked_ref = asked.clone();
    rig.controller
        .set_local_file_provider(Some(Box::new(move |_| {
            *asked_ref.lock().expect("lock") = true;
            "/does/not/exist.wav".to_owned()
        })));
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a", "b"], 1000)));
    rig.controller.set_external_sequencing(true);
    let upcoming = rig.controller.queue().song_at(1).cloned();
    rig.controller.set_upcoming(upcoming);

    rig.play_and_load();
    rig.finish_active_track();
    assert!(!*asked.lock().expect("lock"));
    let finished: Vec<bool> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::SongFinished {
                player_continues, ..
            } => Some(*player_continues),
            _ => None,
        })
        .collect();
    assert_eq!(finished, vec![true]);
}

#[test]
fn the_length_of_the_server_comes_before_the_length_of_the_stream() {
    let mut rig = FakeControllerRig::new(false);
    rig.primary.set_track_duration_ms("mem:///a.wav", 1000);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a"], 20_000)));
    rig.play_and_load();
    assert_eq!(rig.primary.duration_ms(), Some(1000));
    assert_eq!(rig.controller.duration_ms(), 20_000);
}

#[test]
fn a_song_without_a_length_gets_the_length_of_the_stream() {
    let mut rig = FakeControllerRig::new(false);
    rig.primary.set_track_duration_ms("mem:///long.wav", 30_000);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 0)));
    rig.play_and_load();
    assert!((rig.controller.duration_ms() - 30_000).abs() < 50);
}

#[test]
fn pause_and_resume() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 30_000)));
    rig.play_and_load();
    rig.emit_active_position(400);

    rig.controller.toggle_play_pause();
    rig.pump();
    assert!(!rig.controller.is_playing());
    assert_eq!(rig.primary.playback_state(), PlaybackState::Paused);

    rig.controller.toggle_play_pause();
    rig.pump();
    assert!(rig.controller.is_playing());
    assert_eq!(rig.primary.playback_state(), PlaybackState::Playing);
}

#[test]
fn stop_resets_the_position() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 30_000)));
    rig.play_and_load();
    rig.emit_active_position(400);

    rig.controller.stop();
    rig.pump();
    assert!(!rig.controller.is_playing());
    assert_eq!(rig.controller.position_ms(), 0);
    assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);
    assert!(rig.controller.has_song());
}

#[test]
fn play_after_a_stop_starts_the_same_song_again() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a", "b"], 30_000)));
    rig.play_and_load();
    rig.emit_active_position(400);
    let current = rig.controller.queue().current_index();

    rig.controller.stop();
    rig.pump();
    assert_eq!(rig.controller.queue().count(), 2);
    assert_eq!(rig.controller.queue().current_index(), current);

    rig.play_and_load();
    assert!(rig.controller.is_playing());
    assert_eq!(rig.controller.position_ms(), 0);
    assert_eq!(rig.controller.queue().current_index(), current);
    assert_eq!(rig.primary.playback_state(), PlaybackState::Playing);
}

#[test]
fn seek_moves_the_position() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 30_000)));
    rig.play_and_load();
    rig.controller.seek(12_000);
    rig.pump();
    assert_eq!(rig.controller.position_ms(), 12_000);
    assert!(rig.primary.time_pos_ms().unwrap_or(0) > 11_500);
}

#[test]
fn seek_and_restart_give_the_seeked_signal() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.restore(make_songs(&["long"], 30_000), 0, 0);
    rig.pump();
    rig.events.clear();

    rig.controller.seek(12_000);
    rig.pump();
    rig.controller.previous();
    rig.pump();

    let seeked: Vec<i64> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::Seeked(pos) => Some(*pos),
            _ => None,
        })
        .collect();
    assert_eq!(seeked, vec![12_000, 0]);
}

#[test]
fn seek_before_the_song_has_loaded_happens_after_the_load() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 30_000)));
    rig.controller.seek(9000);
    rig.play_and_load();
    assert!(rig.primary.time_pos_ms().unwrap_or(0) > 8900);
}

#[test]
fn song_ends_and_the_next_song_plays() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a", "b"], 1000)));
    rig.play_and_load();
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert!(rig.controller.is_playing());

    rig.finish_active_track();
    assert!(!rig.controller.is_playing());
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert_eq!(rig.controller.position_ms(), 0);
    assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);
}

#[test]
fn a_play_begins_when_the_song_loads_and_ends_when_the_playback_stops() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long", "a"], 30_000)));
    rig.play_and_load();

    let began: Vec<String> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::PlayBegan(s) => Some(s.id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(began, vec!["long"]);

    rig.controller.pause();
    rig.controller.play();
    rig.controller.seek(5000);
    rig.pump();
    let began_count = rig
        .events
        .iter()
        .filter(|e| matches!(e, ControllerEvent::PlayBegan(_)))
        .count();
    let ended_count = rig
        .events
        .iter()
        .filter(|e| matches!(e, ControllerEvent::PlayEnded))
        .count();
    assert_eq!(began_count, 1);
    assert_eq!(ended_count, 0);

    rig.controller.stop();
    rig.pump();
    assert_eq!(
        rig.events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::PlayEnded))
            .count(),
        1
    );

    rig.controller.play();
    rig.pump();
    let began: Vec<String> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::PlayBegan(s) => Some(s.id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(began, vec!["long", "long"]);
}

#[test]
fn a_jump_is_a_new_play_and_the_end_of_the_queue_ends_the_play() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long", "a"], 30_000)));
    rig.play_and_load();
    rig.controller.next();
    rig.pump();
    rig.finish_active_load();

    let began: Vec<String> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::PlayBegan(s) => Some(s.id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(began, vec!["long", "a"]);

    rig.finish_active_track();
    assert_eq!(
        rig.events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::PlayEnded))
            .count(),
        1
    );
    assert!(!rig.controller.is_playing());
}

#[test]
fn clearing_the_queue_ends_the_play() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 30_000)));
    rig.play_and_load();
    rig.controller.mutate_queue(|q| q.clear());
    rig.pump();
    assert_eq!(
        rig.events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::PlayEnded))
            .count(),
        1
    );
}

#[test]
fn a_song_that_fails_to_load_is_a_play_that_ends() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["missing"], 30_000)));
    rig.controller.play();
    rig.pump();
    assert_eq!(
        rig.events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::PlayBegan(_)))
            .count(),
        1
    );
    rig.finish_active_load();
    assert_eq!(
        rig.events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::PlayEnded))
            .count(),
        1
    );
}

#[test]
fn a_repeat_that_is_not_gapless_is_a_new_play() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.set_repeat(RepeatMode::All);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a"], 1000)));
    rig.play_and_load();
    rig.finish_active_track();
    let began: Vec<String> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::PlayBegan(s) => Some(s.id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(began, vec!["a", "a"]);
}

#[test]
fn repeat_all_starts_again() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.set_repeat(RepeatMode::All);
    rig.controller.mutate_queue(|q| {
        q.append(make_songs(&["a", "b"], 1000));
        q.set_current_index(1);
    });
    rig.play_and_load();
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(0));
    assert!(rig.controller.is_playing());
}

#[test]
fn repeat_all_with_one_song_plays_it_again() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.set_repeat(RepeatMode::All);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a"], 1000)));
    rig.play_and_load();
    rig.finish_active_track();
    assert_eq!(rig.primary.loaded_urls().len(), 2);
    assert!(rig.controller.is_playing());
}

#[test]
fn repeat_one_keeps_the_song_for_the_repeat() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.set_repeat(RepeatMode::One);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a", "b"], 1000)));
    rig.play_and_load();
    rig.finish_active_track();
    assert_eq!(rig.primary.loaded_urls().len(), 2);
    assert_eq!(rig.controller.queue().current_index(), Some(0));
    rig.controller.next();
    rig.pump();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
}

#[test]
fn repeat_one_repeats_once_then_goes_on() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.set_repeat(RepeatMode::One);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a", "b"], 1000)));
    rig.play_and_load();
    rig.finish_active_track();
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert_eq!(rig.controller.queue().repeat(), RepeatMode::Off);
    assert_eq!(rig.primary.loaded_urls().len(), 3);
    assert!(rig.controller.is_playing());
}

#[test]
fn repeat_one_uses_the_count_of_the_modes() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| q.set_repeat_count(2));
    rig.controller.set_repeat(RepeatMode::One);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a", "b"], 1000)));
    rig.play_and_load();
    rig.finish_active_track();
    rig.finish_active_track();
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert_eq!(rig.primary.loaded_urls().len(), 4);
}

#[test]
fn repeat_one_with_zero_count_loops_indefinitely() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| q.set_repeat_count(0));
    rig.controller.set_repeat(RepeatMode::One);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a", "b"], 1000)));
    rig.play_and_load();
    for _ in 0..5 {
        rig.finish_active_track();
    }
    assert_eq!(rig.controller.queue().current_index(), Some(0));
    assert_eq!(rig.controller.queue().repeat(), RepeatMode::One);
    assert_eq!(rig.primary.loaded_urls().len(), 6);
    assert!(rig.controller.is_playing());
}

#[test]
fn stop_after_current_stops_at_the_next_song_and_clears_itself() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a", "b", "c"], 1000)));
    rig.controller
        .mutate_queue(|q| q.set_stop_after_current(true));
    rig.play_and_load();
    rig.finish_active_track();
    assert!(!rig.controller.is_playing());
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert!(!rig.controller.queue().modes().stop_after_current());
    assert_eq!(rig.controller.position_ms(), 0);

    rig.play_and_load();
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(2));
    assert!(rig.controller.is_playing());
}

#[test]
fn stop_after_current_waits_for_the_repeats() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.set_repeat(RepeatMode::One);
    rig.controller.mutate_queue(|q| {
        q.append(make_songs(&["a", "b"], 1000));
        q.set_stop_after_current(true);
    });
    rig.play_and_load();
    rig.finish_active_track();
    rig.finish_active_track();
    assert!(!rig.controller.is_playing());
    assert_eq!(rig.primary.loaded_urls().len(), 2);
    assert_eq!(rig.controller.queue().current_index(), Some(1));
}

#[test]
fn auto_continue_asks_for_songs_at_the_end_of_the_queue() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.append(make_songs(&["a"], 1000));
        q.set_auto_continue(true);
    });
    rig.play_and_load();
    rig.finish_active_track();
    let wanted: Vec<String> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::MoreSongsNeeded(song) => Some(song.id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(wanted, vec!["a"]);
    assert!(rig.controller.is_playing());

    rig.controller.continue_with(make_songs(&["b", "c"], 1000));
    rig.pump();
    assert_eq!(rig.controller.queue().count(), 3);
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert!(rig.controller.is_playing());

    rig.controller.continue_with(make_songs(&["d"], 1000));
    assert_eq!(rig.controller.queue().count(), 3);
}

#[test]
fn auto_continue_without_songs_stops() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.append(make_songs(&["a"], 1000));
        q.set_auto_continue(true);
    });
    rig.play_and_load();
    rig.finish_active_track();
    rig.controller.continue_with(Vec::new());
    rig.pump();
    assert!(!rig.controller.is_playing());
    assert_eq!(rig.controller.queue().count(), 1);
}

#[test]
fn auto_continue_wait_ends_when_the_user_picks_another_song() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.append(make_songs(&["a"], 1000));
        q.set_auto_continue(true);
    });
    rig.play_and_load();
    rig.finish_active_track();
    // The controller asks for songs once, at the end of the queue.
    let wanted = rig
        .events
        .iter()
        .filter(|e| matches!(e, ControllerEvent::MoreSongsNeeded(_)))
        .count();
    assert_eq!(wanted, 1);
    rig.controller.stop();
    rig.controller.continue_with(make_songs(&["b"], 1000));
    assert_eq!(rig.controller.queue().count(), 1);
    assert!(!rig.controller.is_playing());
}

#[test]
fn auto_continue_does_not_ask_while_songs_follow() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.append(make_songs(&["a", "b"], 1000));
        q.set_auto_continue(true);
    });
    rig.play_and_load();
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert!(
        !rig.events
            .iter()
            .any(|e| matches!(e, ControllerEvent::MoreSongsNeeded(_)))
    );
}

#[test]
fn next_and_previous_move_the_queue() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long", "a", "b"], 30_000)));
    assert!(rig.controller.has_next());
    rig.play_and_load();

    rig.controller.next();
    rig.pump();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert!(rig.controller.is_playing());

    rig.controller.next();
    rig.pump();
    assert_eq!(rig.controller.queue().current_index(), Some(2));
    assert!(!rig.controller.has_next());

    rig.controller.next();
    rig.pump();
    assert_eq!(rig.controller.queue().current_index(), Some(2));
}

#[test]
fn previous_restarts_a_long_played_song() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.append(make_songs(&["a", "long"], 30_000));
        q.set_current_index(1);
    });
    rig.play_and_load();
    assert_eq!(rig.primary.playback_state(), PlaybackState::Playing);
    rig.controller.seek(10_000);
    rig.pump();
    assert!(rig.controller.position_ms() >= 9900);

    rig.controller.previous();
    rig.pump();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert_eq!(rig.controller.position_ms(), 0);

    rig.controller.previous();
    rig.pump();
    assert_eq!(rig.controller.queue().current_index(), Some(0));
}

#[test]
fn seek_loads_a_stream_that_starts_at_the_offset() {
    let mut rig = FakeControllerRig::new(false);
    let asked = Arc::new(Mutex::new(Vec::new()));
    set_offset_streams(&mut rig, asked.clone(), true);
    rig.primary
        .set_track_duration_ms("mem:///offset-20.wav", 1000);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 30_000)));

    rig.play_and_load();
    rig.controller.seek(20_500);
    rig.pump();
    assert_eq!(*asked.lock().expect("lock"), vec![20]);
    assert_eq!(rig.controller.position_ms(), 20_500);
    rig.finish_active_load();
    rig.emit_active_position(300);
    assert!(rig.controller.position_ms() >= 20_200);
    assert!(rig.controller.position_ms() < 21_100);
    assert!(rig.controller.is_playing());
    assert!((rig.controller.duration_ms() - 30_000).abs() < 50);
    assert_eq!(
        rig.events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::PlayBegan(_)))
            .count(),
        1
    );
    assert_eq!(
        rig.events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::PlayEnded))
            .count(),
        0
    );
}

#[test]
fn a_second_seek_replaces_the_first_offset_stream() {
    let mut rig = FakeControllerRig::new(false);
    let asked = Arc::new(Mutex::new(Vec::new()));
    set_offset_streams(&mut rig, asked.clone(), true);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 30_000)));
    rig.play_and_load();

    rig.controller.seek(10_000);
    rig.pump();
    rig.finish_active_load();
    rig.controller.seek(25_000);
    rig.pump();
    rig.finish_active_load();
    assert_eq!(*asked.lock().expect("lock"), vec![10, 25]);
    assert!(rig.controller.position_ms() >= 25_000);
    assert!(rig.controller.position_ms() < 26_100);
}

#[test]
fn a_seek_stream_does_not_grow_the_length_of_a_song_without_a_server_length() {
    let mut rig = FakeControllerRig::new(false);
    let asked = Arc::new(Mutex::new(Vec::new()));
    set_offset_streams(&mut rig, asked.clone(), true);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 0)));
    rig.play_and_load();
    assert_eq!(rig.controller.duration_ms(), 30_000);

    // Each offset stream reports the length of the whole song.
    rig.controller.seek(10_000);
    rig.pump();
    rig.finish_active_load();
    assert_eq!(rig.controller.duration_ms(), 30_000);

    rig.controller.seek(25_000);
    rig.pump();
    rig.finish_active_load();
    assert_eq!(rig.controller.duration_ms(), 30_000);
}

#[test]
fn a_seek_to_the_start_after_an_offset_loads_the_whole_song() {
    let mut rig = FakeControllerRig::new(false);
    let asked = Arc::new(Mutex::new(Vec::new()));
    set_offset_streams(&mut rig, asked.clone(), true);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 30_000)));
    rig.play_and_load();

    rig.controller.seek(20_000);
    rig.pump();
    rig.finish_active_load();
    rig.controller.seek(0);
    rig.pump();
    rig.finish_active_load();

    assert_eq!(*asked.lock().expect("lock"), vec![20]);
    rig.emit_active_position(400);
    assert!(rig.controller.position_ms() > 300);
    assert!(rig.controller.position_ms() < 3000);

    rig.controller.seek(500);
    rig.pump();
    assert_eq!(rig.primary.loaded_urls().len(), 3);
}

#[test]
fn seek_without_an_offset_stream_seeks_in_the_stream() {
    let mut rig = FakeControllerRig::new(false);
    let asked = Arc::new(Mutex::new(Vec::new()));
    set_offset_streams(&mut rig, asked.clone(), false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 30_000)));
    rig.play_and_load();

    rig.controller.seek(10_000);
    rig.pump();
    assert!(rig.controller.position_ms() >= 9900);
    assert_eq!(rig.primary.loaded_urls().len(), 1);
    assert_eq!(*asked.lock().expect("lock"), vec![10]);
}

#[test]
fn restored_position_starts_the_offset_stream() {
    let mut rig = FakeControllerRig::new(false);
    let asked = Arc::new(Mutex::new(Vec::new()));
    set_offset_streams(&mut rig, asked.clone(), true);
    rig.controller
        .restore(make_songs(&["long"], 30_000), 0, 12_300);
    rig.pump();
    assert_eq!(rig.controller.position_ms(), 12_300);

    rig.play_and_load();
    assert_eq!(*asked.lock().expect("lock"), vec![12]);
    assert!(rig.controller.position_ms() >= 12_000);
    assert!(rig.controller.position_ms() < 13_300);
}

#[test]
fn the_next_song_still_follows_after_an_offset_reload() {
    let mut rig = FakeControllerRig::new(false);
    let asked = Arc::new(Mutex::new(Vec::new()));
    set_offset_streams(&mut rig, asked, true);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long", "b", "c"], 30_000)));
    rig.play_and_load();
    assert!(rig.primary.has_next());

    rig.primary.clear_histories();
    rig.controller.seek(29_000);
    rig.pump();
    rig.finish_active_load();
    assert!(rig.primary.has_next());

    rig.finish_active_track();
    assert!(rig.controller.queue().current_index().unwrap_or(0) >= 1);
    assert_eq!(rig.primary.continues_history(), vec![true]);
    assert!(
        rig.events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::PlayBegan(_)))
            .count()
            >= 2
    );
    assert!(rig.controller.position_ms() < 2100);
}

#[test]
fn reload_start_ms_and_audio_pts_behave_as_expected() {
    let mut rig = FakeControllerRig::new(false);
    let asked = Arc::new(Mutex::new(Vec::new()));
    set_offset_streams(&mut rig, asked.clone(), true);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 30_000)));
    rig.play_and_load();
    rig.emit_active_position(1500);
    assert_eq!(rig.controller.audio_pts(), Some(1.5));

    // When the deck can seek to the target, reload_start_ms is None.
    rig.primary.set_seekable_until_ms(Some(5000));
    assert!(rig.controller.can_seek_to(4000));
    assert_eq!(rig.controller.reload_start_ms(4000), None);

    // Beyond the seekable region, reload_start_ms rounds up to whole seconds.
    assert!(!rig.controller.can_seek_to(6200));
    assert_eq!(rig.controller.reload_start_ms(6200), Some(7000));

    // When seek_url returns empty, reload_start_ms is None.
    set_offset_streams(&mut rig, asked, false);
    assert_eq!(rig.controller.reload_start_ms(6200), None);
}

#[test]
fn play_index_starts_that_song() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long", "a", "b"], 30_000)));
    rig.controller.play_index(2);
    rig.pump();
    assert_eq!(rig.controller.queue().current_index(), Some(2));
    assert!(rig.controller.is_playing());
    rig.finish_active_load();
    assert_eq!(rig.primary.loaded_urls().len(), 1);

    rig.controller.play_index(2);
    rig.pump();
    rig.finish_active_load();
    assert_eq!(rig.primary.loaded_urls().len(), 2);
}

#[test]
fn play_songs_replaces_the_queue() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a"], 1000)));
    rig.controller
        .play_songs(make_songs(&["long", "b"], 30_000), 1);
    rig.pump();
    rig.finish_active_load();
    assert_eq!(rig.controller.queue().count(), 2);
    assert_eq!(rig.controller.current_song().expect("song").id, "b");
    assert!(rig.controller.is_playing());
    assert_eq!(rig.primary.playback_state(), PlaybackState::Playing);
}

#[test]
fn removing_the_playing_song_plays_the_next_song() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long", "a"], 30_000)));
    rig.play_and_load();
    rig.controller.mutate_queue(|q| q.remove_at(0));
    rig.pump();
    rig.finish_active_load();
    assert_eq!(rig.controller.current_song().expect("song").id, "a");
    assert_eq!(rig.primary.loaded_urls().len(), 2);
    assert!(rig.controller.is_playing());
}

#[test]
fn clearing_the_queue_stops() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 30_000)));
    rig.play_and_load();
    rig.controller.mutate_queue(|q| q.clear());
    rig.pump();
    assert!(!rig.controller.is_playing());
    assert!(!rig.controller.has_song());
    assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);
}

#[test]
fn changing_the_song_while_paused_keeps_the_pause() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long", "a"], 30_000)));
    rig.play_and_load();
    rig.controller.pause();
    rig.controller.next();
    rig.pump();
    rig.finish_active_load();
    assert_eq!(rig.primary.playback_state(), PlaybackState::Paused);
    assert!(!rig.controller.is_playing());
}

#[test]
fn unplayable_song_is_skipped() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["missing", "long"], 30_000)));
    rig.play_and_load();
    rig.finish_active_load();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert!(
        rig.events
            .iter()
            .any(|e| matches!(e, ControllerEvent::ErrorOccurred(_)))
    );
    assert_eq!(rig.primary.playback_state(), PlaybackState::Playing);
    assert!(rig.controller.is_playing());
}

#[test]
fn stops_when_no_song_plays() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.set_repeat(RepeatMode::All);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["missing1", "missing2"], 1000)));
    rig.play_and_load();
    rig.finish_active_load();
    assert!(!rig.controller.is_playing());
}

#[test]
fn without_a_stream_address_nothing_plays() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.set_stream_url_provider(None);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a"], 1000)));
    rig.controller.play();
    rig.pump();
    assert_eq!(
        rig.events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::NoPlayableStream))
            .count(),
        1
    );
    assert!(
        !rig.events
            .iter()
            .any(|e| matches!(e, ControllerEvent::ErrorOccurred(_)))
    );
    assert!(!rig.controller.is_playing());
}

#[test]
fn external_sequencing_reports_a_song_without_a_stream_address_as_failed() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .set_stream_url_provider(Some(Box::new(|_| String::new())));
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a", "b"], 1000)));
    rig.controller.set_external_sequencing(true);
    rig.controller.play();
    rig.pump();

    let failed: Vec<(String, String, bool)> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::SongFailed {
                song,
                reason,
                player_continues,
            } => Some((song.id.clone(), reason.clone(), *player_continues)),
            _ => None,
        })
        .collect();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].0, "a");
    assert!(!failed[0].1.is_empty());
    assert!(!failed[0].2);
    assert_eq!(rig.controller.queue().current_index(), Some(0));
    assert!(!rig.controller.is_playing());
}

#[test]
fn restore_holds_the_song_until_play() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .restore(make_songs(&["a", "long"], 30_000), 1, 8000);
    rig.pump();
    assert_eq!(rig.controller.current_song().expect("song").id, "long");
    assert_eq!(rig.controller.position_ms(), 8000);
    assert!(!rig.controller.is_playing());
    assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);

    rig.play_and_load();
    assert!(rig.primary.time_pos_ms().unwrap_or(0) > 7900);
    assert!(rig.controller.position_ms() >= 7900);
}

#[test]
fn restore_of_an_empty_queue_clears_the_queue() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a"], 1000)));
    rig.controller.restore(Vec::new(), 0, 5000);
    rig.pump();
    assert_eq!(rig.controller.queue().count(), 0);
    assert_eq!(rig.controller.position_ms(), 0);
}

#[test]
fn without_delegate_shuffle_and_repeat_reach_the_queue() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.set_shuffle(true);
    rig.controller.set_repeat(RepeatMode::All);
    assert!(rig.controller.queue().shuffle());
    assert_eq!(rig.controller.queue().repeat(), RepeatMode::All);
}

#[test]
fn delegate_takes_the_transport_commands() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a", "b"], 1000)));
    let delegate = Arc::new(RecordingDelegate::new());
    rig.controller
        .set_transport_delegate(Some(delegate.clone()));
    rig.controller.play();
    rig.controller.pause();
    rig.controller.toggle_play_pause();
    rig.controller.next();
    rig.controller.previous();
    rig.controller.seek(500);
    rig.controller.play_index(1);
    rig.controller.stop();
    rig.controller.play_songs(make_songs(&["c"], 1000), 0);
    rig.controller.set_shuffle(true);
    rig.controller.set_repeat(RepeatMode::One);

    assert_eq!(
        delegate.take_calls(),
        vec![
            "play",
            "pause",
            "play",
            "next",
            "previous",
            "seek 500",
            "playIndex 1",
            "stop",
            "playSongs 1 0",
            "shuffle 1",
            "repeat 2",
        ]
    );
    assert!(!rig.controller.is_playing());
    assert_eq!(rig.controller.queue().count(), 2);
    assert_eq!(rig.controller.queue().current_index(), Some(0));
    assert!(!rig.controller.queue().shuffle());
    assert_eq!(rig.controller.queue().repeat(), RepeatMode::Off);
}

#[test]
fn local_functions_act_with_a_delegate() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long", "b"], 30_000)));
    let delegate = Arc::new(RecordingDelegate::new());
    rig.controller
        .set_transport_delegate(Some(delegate.clone()));

    rig.controller.local_play();
    rig.pump();
    rig.finish_active_load();
    assert_eq!(rig.primary.playback_state(), PlaybackState::Playing);
    assert!(rig.controller.is_playing());
    rig.controller.local_next();
    rig.pump();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    rig.controller.local_stop();
    rig.pump();
    assert!(!rig.controller.is_playing());
    assert!(delegate.take_calls().is_empty());

    rig.controller.set_transport_delegate(None);
    rig.controller.play();
    assert!(rig.controller.is_playing());
}

#[test]
fn external_sequencing_does_not_advance_at_the_end_of_a_song() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a", "b"], 1000)));
    rig.controller.set_external_sequencing(true);
    rig.play_and_load();
    rig.finish_active_track();

    let finished: Vec<(String, bool)> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::SongFinished {
                song,
                player_continues,
            } => Some((song.id.clone(), *player_continues)),
            _ => None,
        })
        .collect();
    assert_eq!(finished, vec![("a".to_owned(), false)]);
    assert_eq!(rig.controller.queue().current_index(), Some(0));
    assert!(!rig.controller.is_playing());
    assert_eq!(
        rig.events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::PlayEnded))
            .count(),
        1
    );
}

#[test]
fn external_sequencing_plays_the_upcoming_song_without_a_gap() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a", "b"], 1000)));
    rig.controller.set_external_sequencing(true);
    let upcoming = rig.controller.queue().song_at(1).cloned();
    rig.controller.set_upcoming(upcoming);
    rig.play_and_load();
    assert!(rig.primary.has_next());

    rig.finish_active_track();
    let finished: Vec<(String, bool)> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::SongFinished {
                song,
                player_continues,
            } => Some((song.id.clone(), *player_continues)),
            _ => None,
        })
        .collect();
    assert_eq!(finished, vec![("a".to_owned(), true)]);
    let began: Vec<String> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::PlayBegan(s) => Some(s.id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(began, vec!["a", "b"]);
    assert!(rig.controller.is_playing());
    assert_eq!(rig.controller.queue().current_index(), Some(0));

    rig.controller.set_upcoming(None);
    rig.controller.mutate_queue(|q| q.set_current_index(1));
    assert_eq!(
        rig.events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::PlayBegan(_)))
            .count(),
        2
    );
    assert!(rig.controller.is_playing());

    rig.finish_active_track();
    let finished: Vec<(String, bool)> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::SongFinished {
                song,
                player_continues,
            } => Some((song.id.clone(), *player_continues)),
            _ => None,
        })
        .collect();
    assert_eq!(
        finished,
        vec![("a".to_owned(), true), ("b".to_owned(), false)]
    );
    assert!(!rig.controller.is_playing());
}

#[test]
fn external_sequencing_does_not_skip_a_failed_song() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["missing", "b"], 1000)));
    rig.controller.set_external_sequencing(true);
    rig.play_and_load();

    let failed: Vec<(String, String, bool)> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::SongFailed {
                song,
                reason,
                player_continues,
            } => Some((song.id.clone(), reason.clone(), *player_continues)),
            _ => None,
        })
        .collect();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].0, "missing");
    assert!(!failed[0].1.is_empty());
    assert!(!failed[0].2);
    assert!(
        !rig.events
            .iter()
            .any(|e| matches!(e, ControllerEvent::SongFinished { .. }))
    );
    assert_eq!(rig.controller.queue().current_index(), Some(0));
    assert!(!rig.controller.is_playing());
}

#[test]
fn clearing_the_upcoming_song_removes_the_prefetch() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long", "b"], 30_000)));
    rig.controller.set_external_sequencing(true);
    rig.play_and_load();
    assert_eq!(rig.primary.playback_state(), PlaybackState::Playing);
    assert!(!rig.primary.has_next());

    let upcoming = rig.controller.queue().song_at(1).cloned();
    rig.controller.set_upcoming(upcoming);
    assert!(rig.primary.has_next());

    rig.controller.set_upcoming(None);
    assert!(!rig.primary.has_next());

    rig.controller.set_external_sequencing(false);
    assert!(rig.primary.has_next());
}

#[test]
fn external_sequencing_seeks_in_the_stream_that_plays_when_the_song_has_no_offset_stream() {
    let mut rig = FakeControllerRig::new(false);
    let seek_calls = Arc::new(Mutex::new(0));
    let calls_ref = seek_calls.clone();
    rig.controller
        .set_seek_url_provider(Some(Box::new(move |_, _| {
            *calls_ref.lock().expect("lock") += 1;
            String::new()
        })));
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 30_000)));
    rig.controller.set_external_sequencing(true);
    rig.play_and_load();

    rig.controller.seek(5000);
    rig.pump();
    assert!(*seek_calls.lock().expect("lock") <= 1);
    assert!(rig.controller.position_ms() >= 5000);
}

#[test]
fn volume_stays_in_range() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.set_volume(40);
    assert_eq!(rig.controller.volume(), 40);
    rig.controller.set_volume(250);
    assert_eq!(rig.controller.volume(), 100);
    rig.controller.set_volume(-5);
    assert_eq!(rig.controller.volume(), 0);
    assert_eq!(
        rig.controller
            .take_events()
            .iter()
            .filter(|e| matches!(e, ControllerEvent::VolumeChanged(_)))
            .count(),
        3
    );
    rig.controller.set_volume(0);
    assert_eq!(
        rig.controller
            .take_events()
            .iter()
            .filter(|e| matches!(e, ControllerEvent::VolumeChanged(_)))
            .count(),
        0
    );
}

#[test]
fn speed_stays_in_range_and_goes_to_the_player() {
    let mut rig = FakeControllerRig::new(false);
    assert_eq!(rig.controller.speed(), 1.0);
    rig.controller.set_speed(1.25);
    assert_eq!(rig.controller.speed(), 1.25);
    assert_eq!(rig.primary.speed(), 1.25);

    rig.controller.set_speed(40.0);
    assert_eq!(rig.controller.speed(), 4.0);
    rig.controller.set_speed(0.01);
    assert_eq!(rig.controller.speed(), 0.25);
    rig.controller.set_speed(1.0 + 1e-9);
    assert_eq!(rig.controller.speed(), 1.0);
    assert_eq!(
        rig.controller
            .take_events()
            .iter()
            .filter(|e| matches!(e, ControllerEvent::SpeedChanged(_)))
            .count(),
        4
    );

    rig.controller.set_speed(1.0);
    assert_eq!(
        rig.controller
            .take_events()
            .iter()
            .filter(|e| matches!(e, ControllerEvent::SpeedChanged(_)))
            .count(),
        0
    );
    rig.controller.step_speed(3);
    assert_eq!(rig.controller.speed(), 1.15);
    rig.controller.step_speed(-4);
    assert_eq!(rig.controller.speed(), 0.95);
}

#[test]
fn pitch_correction_is_on_by_default_and_goes_to_the_player() {
    let mut rig = FakeControllerRig::new(false);
    assert!(rig.controller.pitch_correction());
    rig.controller.set_pitch_correction(false);
    assert!(!rig.primary.pitch_correction());
    rig.controller.set_pitch_correction(false);
    assert_eq!(
        rig.controller
            .take_events()
            .iter()
            .filter(|e| matches!(e, ControllerEvent::PitchCorrectionChanged(_)))
            .count(),
        1
    );
    rig.controller.set_pitch_correction(true);
    assert!(rig.primary.pitch_correction());
}

#[test]
fn the_speed_stays_after_another_song_starts() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["sa", "sb"], 5000)));
    rig.controller.set_speed(1.5);
    rig.controller.play_index(0);
    rig.pump();
    rig.finish_active_load();
    assert!(rig.controller.is_playing() && !rig.controller.is_loading());
    rig.controller.play_index(1);
    rig.pump();
    rig.finish_active_load();
    assert!(rig.controller.is_playing() && !rig.controller.is_loading());
    assert_eq!(rig.primary.speed(), 1.5);
    assert_eq!(rig.controller.speed(), 1.5);
}

#[test]
fn the_group_owns_the_speed_and_the_user_speed_returns() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.set_speed(2.0);
    rig.controller.set_pitch_correction(false);
    let _ = rig.controller.take_events();

    rig.controller.set_external_sequencing(true);
    assert!(rig.controller.speed_locked());
    assert_eq!(rig.controller.engine_speed(), 1.0);
    assert!(rig.primary.pitch_correction());

    rig.controller.set_speed(3.0);
    rig.controller.set_pitch_correction(true);
    assert_eq!(rig.controller.speed(), 2.0);
    assert!(!rig.controller.pitch_correction());

    rig.controller.set_sync_speed(0.99);
    assert_eq!(rig.primary.speed(), 0.99);
    assert_eq!(rig.controller.speed(), 2.0);

    rig.controller.set_external_sequencing(false);
    assert_eq!(rig.controller.engine_speed(), 2.0);
    assert_eq!(rig.primary.speed(), 2.0);
    assert!(!rig.primary.pitch_correction());

    let events = rig.controller.take_events();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::SpeedLockedChanged(_)))
            .count(),
        2
    );
    assert!(
        events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::EngineSpeedChanged(_)))
            .count()
            >= 3
    );
}

#[test]
fn a_song_that_cannot_play_is_skipped_when_the_song_before_it_ends() {
    let mut rig = FakeControllerRig::new(false);
    let blocked: HashSet<&str> = ["b"].into_iter().collect();
    rig.controller.mutate_queue(|q| {
        q.set_playable_filter(Some(Box::new(move |song| {
            !blocked.contains(song.id.as_str())
        })));
    });
    let asked = Arc::new(Mutex::new(Vec::new()));
    let asked_ref = asked.clone();
    rig.controller
        .set_stream_url_provider(Some(Box::new(move |song| {
            asked_ref.lock().expect("lock").push(song.id.clone());
            format!("mem:///{}.wav", song.id)
        })));
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["a", "b", "c"], 1000)));
    rig.play_and_load();
    rig.finish_active_track();

    assert_eq!(rig.controller.queue().current_index(), Some(2));
    let asked_list = asked.lock().expect("lock");
    assert!(!asked_list.contains(&"b".to_owned()));
    assert!(asked_list.contains(&"c".to_owned()));
    let skipped: Vec<usize> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::SongsSkipped(n) => Some(*n),
            _ => None,
        })
        .collect();
    assert_eq!(skipped, vec![1]);
}

#[test]
fn a_current_song_that_cannot_play_gives_one_signal_for_the_whole_run() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.set_playable_filter(Some(Box::new(|song| song.id == "c")));
        q.append(make_songs(&["a", "b", "c"], 30_000));
    });
    rig.play_and_load();

    assert_eq!(rig.controller.queue().current_index(), Some(2));
    assert!(rig.controller.is_playing());
    let skipped: Vec<usize> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::SongsSkipped(n) => Some(*n),
            _ => None,
        })
        .collect();
    assert_eq!(skipped, vec![2]);
    assert!(
        !rig.events
            .iter()
            .any(|e| matches!(e, ControllerEvent::NoSongCanPlay))
    );
}

#[test]
fn when_no_song_can_play_the_controller_stops_with_one_signal() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.set_playable_filter(Some(Box::new(|_| false)));
        q.append(make_songs(&["a", "b"], 1000));
    });
    rig.controller.play();
    rig.pump();
    assert_eq!(
        rig.events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::NoSongCanPlay))
            .count(),
        1
    );
    assert!(!rig.controller.is_playing());
    assert!(!rig.controller.is_active());
    assert!(
        !rig.events
            .iter()
            .any(|e| matches!(e, ControllerEvent::SongsSkipped(_)))
    );
    assert_eq!(rig.controller.queue().count(), 2);

    rig.controller.play_index(1);
    rig.pump();
    assert_eq!(
        rig.events
            .iter()
            .filter(|e| matches!(e, ControllerEvent::NoSongCanPlay))
            .count(),
        2
    );
    assert!(!rig.controller.is_playing());
}

#[test]
fn next_and_previous_skip_the_songs_that_cannot_play() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.set_playable_filter(Some(Box::new(|song| song.id == "a" || song.id == "d")));
        q.append(make_songs(&["a", "b", "c", "d"], 30_000));
    });
    assert!(rig.controller.has_next());

    rig.controller.next();
    rig.pump();
    assert_eq!(rig.controller.queue().current_index(), Some(3));
    assert!(!rig.controller.has_next());

    rig.controller.previous();
    rig.pump();
    assert_eq!(rig.controller.queue().current_index(), Some(0));

    let skipped: Vec<usize> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::SongsSkipped(n) => Some(*n),
            _ => None,
        })
        .collect();
    assert_eq!(skipped, vec![2, 2]);
}

#[test]
fn a_change_of_the_filter_changes_the_next_file_and_the_next_button() {
    let mut rig = FakeControllerRig::new(false);
    let b_can_play = Arc::new(Mutex::new(false));
    let b_ref = b_can_play.clone();
    rig.controller.mutate_queue(|q| {
        q.set_playable_filter(Some(Box::new(move |song| {
            song.id != "b" || *b_ref.lock().expect("lock")
        })));
        q.append(make_songs(&["a", "b"], 30_000));
    });
    assert!(!rig.controller.has_next());
    *b_can_play.lock().expect("lock") = true;
    rig.controller.mutate_queue(|q| q.refresh_playable());
    assert!(rig.controller.has_next());
}

#[test]
fn repeat_all_and_shuffle_only_choose_songs_that_can_play() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.set_playable_filter(Some(Box::new(|song| song.id != "b")));
        q.append(make_songs(&["a", "b", "c"], 30_000));
    });
    rig.controller.set_repeat(RepeatMode::All);
    rig.controller.next();
    rig.pump();
    assert_eq!(rig.controller.queue().current_index(), Some(2));
    rig.controller.next();
    rig.pump();
    assert_eq!(rig.controller.queue().current_index(), Some(0));

    rig.controller.mutate_queue(|q| q.seed_random(3));
    rig.controller.set_shuffle(true);
    for _ in 0..6 {
        rig.controller.next();
        rig.pump();
        assert_ne!(rig.controller.current_song().expect("song").id, "b");
    }
}

#[test]
fn plain_audio_player_adapter_drives_playback_controller() {
    use flutterplay_platform::{AudioPlayer, EngineState, LoadRequest, PlayerCaps, PositionSample};
    use flutterplay_playback::{DeckId, EngineEvent};
    use flutterplay_queue::PlayQueue;

    struct MinimalPlayer {
        loads: Arc<Mutex<Vec<LoadRequest>>>,
        volumes: Arc<Mutex<Vec<f32>>>,
    }

    impl AudioPlayer for MinimalPlayer {
        fn capabilities(&self) -> PlayerCaps {
            PlayerCaps::default()
        }
        fn load(&self, req: LoadRequest) {
            self.loads.lock().expect("lock").push(req);
        }
        fn set_paused(&self, _paused: bool) {}
        fn seek(&self, _position_ms: u64) {}
        fn set_speed(&self, _speed: f64) {}
        fn set_volume(&self, volume: f32) {
            self.volumes.lock().expect("lock").push(volume);
        }
        fn set_equalizer(&self, _eq: Option<flutterplay_platform::EqSettings>) {}
    }

    let loads = Arc::new(Mutex::new(Vec::new()));
    let volumes = Arc::new(Mutex::new(Vec::new()));
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs(&["s1", "s2"], 10_000));
    let mut controller = PlaybackController::from_audio_player(
        MinimalPlayer {
            loads: loads.clone(),
            volumes: volumes.clone(),
        },
        queue,
    );
    controller.set_stream_url_provider(Some(Box::new(|s| format!("mem:///{}.wav", s.id))));
    controller.play();

    {
        let recorded = loads.lock().expect("lock");
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].url, "mem:///s1.wav");
    }

    controller.on_engine_event(DeckId::Primary, EngineEvent::State(EngineState::Ready));
    controller.on_engine_event(
        DeckId::Primary,
        EngineEvent::Position(PositionSample {
            media_us: 2_500_000,
            clock_ns: 2_500_000_000,
        }),
    );
    assert_eq!(controller.position_ms(), 2500);
    assert!(controller.is_playing());
}

#[test]
fn stale_ended_and_track_changed_from_prior_load_are_ignored() {
    use flutterplay_platform::EngineState;
    use flutterplay_playback::{DeckId, EngineEvent};

    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["s1", "s2", "s3"], 10_000)));
    rig.play_and_load();
    let stale_next_token = rig.primary.next_track().expect("prefetched s2").token;

    // User jumps to s3: s3 is now loading (deck_awaiting_ready = true).
    rig.controller.play_index(2);
    rig.pump();
    assert_eq!(rig.controller.queue().current_index(), Some(2));
    assert!(rig.controller.is_playing());
    assert!(rig.controller.is_loading());

    // Inject stale events from s1 that crossed paths with play_index(2).
    rig.controller
        .on_engine_event(DeckId::Primary, EngineEvent::TrackChanged(stale_next_token));
    rig.controller
        .on_engine_event(DeckId::Primary, EngineEvent::State(EngineState::Ended));
    rig.controller
        .on_engine_event(DeckId::Primary, EngineEvent::State(EngineState::Idle));
    rig.pump();

    assert_eq!(rig.controller.queue().current_index(), Some(2));
    assert!(rig.controller.is_playing());
    assert!(rig.controller.is_loading());

    rig.finish_active_load();
    assert_eq!(rig.controller.queue().current_index(), Some(2));
    assert!(rig.controller.is_playing());
    assert!(!rig.controller.is_loading());
    assert_eq!(rig.primary.playback_state(), PlaybackState::Playing);
}

#[test]
fn consecutive_errors_reset_after_successful_gapless_song() {
    use flutterplay_platform::EngineState;
    use flutterplay_playback::{DeckId, EndReason, EngineEvent};

    let mut rig = FakeControllerRig::new(false);
    rig.controller.set_repeat(RepeatMode::All);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["s1", "s2"], 5_000)));
    rig.play_and_load();

    // s1 hits a mid-stream error while s2 is prefetched (continues = true, consecutive_errors = 1),
    // then s2 plays gaplessly and finishes cleanly (EndOfFile resets consecutive_errors to 0).
    rig.controller
        .on_file_ended(DeckId::Primary, EndReason::Error, true, "s2");
    rig.pump();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert!(rig.controller.is_playing());

    // s2 finishes cleanly (EndOfFile), resetting any prior error count; wrap to s1.
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(0));
    assert!(rig.controller.is_playing());

    // Now s1 fails at load (Error with continues = false). Since consecutive_errors was reset,
    // controller advances to s2 instead of halting!
    rig.controller.on_engine_event(
        DeckId::Primary,
        EngineEvent::State(EngineState::Error("read error".to_owned())),
    );
    rig.pump();
    assert!(rig.controller.is_playing());
    assert_eq!(rig.controller.queue().current_index(), Some(1));
}

#[test]
fn auto_continue_halts_when_appended_songs_are_unplayable() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.set_playable_filter(Some(Box::new(|song| song.id == "s1")));
        q.append(make_songs(&["s1"], 1000));
        q.set_auto_continue(true);
    });
    rig.play_and_load();
    rig.finish_active_track();
    assert!(
        rig.events
            .iter()
            .any(|e| matches!(e, ControllerEvent::MoreSongsNeeded(_)))
    );

    rig.controller
        .continue_with(make_songs(&["blocked1", "blocked2"], 1000));
    rig.pump();
    assert!(!rig.controller.is_playing());
    assert!(!rig.controller.is_active());
}

#[test]
fn a_stale_position_sample_does_not_move_back_a_seek_of_the_group_sync() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 180_000)));
    rig.play_and_load();
    rig.emit_active_position(10_000);
    // The group sync seeks the player without the view (see `ControllerSyncPlayer::seek`).
    rig.controller.local_seek(60_000);
    rig.pump();
    // The engine still reports the position from before the seek.
    rig.emit_active_position(10_100);
    assert!(
        rig.controller.position_ms() >= 60_000,
        "position moved back to {}",
        rig.controller.position_ms()
    );
}

#[test]
fn positions_follow_the_engine_again_after_a_seek_reaches_its_target() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long"], 180_000)));
    rig.play_and_load();
    rig.emit_active_position(10_000);
    rig.controller.local_seek(60_000);
    rig.pump();
    rig.emit_active_position(60_000);
    rig.emit_active_position(61_000);
    assert_eq!(rig.controller.position_ms(), 61_000);
    // After the seek is confirmed, a lower sample is a real backward move and is accepted.
    rig.emit_active_position(5_000);
    assert_eq!(rig.controller.position_ms(), 5_000);
}

#[test]
fn a_seek_pending_on_one_track_does_not_hold_positions_of_the_next_track() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["long", "next"], 180_000)));
    rig.play_and_load();
    rig.emit_active_position(10_000);
    rig.controller.local_seek(60_000);
    rig.pump();
    rig.controller.play_index(1);
    rig.pump();
    rig.finish_active_load();
    rig.emit_active_position(1_000);
    assert_eq!(rig.controller.position_ms(), 1_000);
}
