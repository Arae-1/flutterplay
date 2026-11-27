// SPDX-License-Identifier: GPL-3.0-or-later

mod common;

use common::FakeControllerRig;
use flutterplay_playback::{
    ControllerEvent, SleepTimer, SleepTimerMode, SleepTimerOutput, SleepTimerStatus,
};
use flutterplay_types::Song;

struct SleepHarness {
    rig: FakeControllerRig,
    timer: SleepTimer,
    now_ms: i64,
    volumes: Vec<f64>,
    volume_sink: bool,
    timer_outputs: Vec<SleepTimerOutput>,
}

impl SleepHarness {
    fn new(volume_sink: bool) -> Self {
        Self {
            rig: FakeControllerRig::new(false),
            timer: SleepTimer::new(),
            now_ms: 10_000,
            volumes: Vec::new(),
            volume_sink,
            timer_outputs: Vec::new(),
        }
    }

    fn apply_timer_outputs(&mut self) {
        loop {
            let outputs = self.timer.take_outputs();
            if outputs.is_empty() {
                break;
            }
            for out in outputs {
                self.timer_outputs.push(out.clone());
                match out {
                    SleepTimerOutput::SetVolumeScale(scale) => {
                        if self.volume_sink {
                            self.volumes
                                .push(f64::from(self.rig.controller.volume()) * scale);
                        } else {
                            self.rig.controller.set_volume_scale(scale);
                            self.rig.pump();
                        }
                    }
                    SleepTimerOutput::PausePlayback => {
                        self.rig.controller.pause();
                        self.rig.pump();
                        self.timer
                            .on_playing_changed(self.rig.controller.is_playing());
                    }
                    SleepTimerOutput::SetStopAfterCurrent(stop) => {
                        self.rig.controller.mutate_queue(|q| {
                            q.set_stop_after_current(stop);
                        });
                        self.rig.pump();
                    }
                    _ => {}
                }
            }
        }
    }

    fn sync_controller_to_timer(&mut self) {
        let events = std::mem::take(&mut self.rig.events);
        for ev in events {
            match ev {
                ControllerEvent::PlayingChanged(playing) => {
                    self.timer.on_playing_changed(playing);
                }
                ControllerEvent::CurrentSongChanged => {
                    self.timer.on_queue_changed(self.rig.controller.queue());
                }
                _ => {}
            }
        }
        self.apply_timer_outputs();
    }

    fn start_minutes(&mut self, minutes: i32) {
        self.timer
            .start_minutes(minutes, self.now_ms, self.rig.controller.is_playing());
        self.apply_timer_outputs();
    }

    fn start_ms(&mut self, length_ms: i64) {
        self.timer
            .start_ms(length_ms, self.now_ms, self.rig.controller.is_playing());
        self.apply_timer_outputs();
    }

    fn start_at_end(&mut self, mode: SleepTimerMode) {
        self.timer.start_at_end(mode, self.rig.controller.queue());
        self.apply_timer_outputs();
    }

    fn cancel(&mut self) {
        self.timer.cancel();
        self.apply_timer_outputs();
    }

    fn toggle(&mut self) {
        self.timer
            .toggle(self.now_ms, self.rig.controller.is_playing());
        self.apply_timer_outputs();
    }

    fn advance_ms(&mut self, ms: i64) {
        self.now_ms += ms;
        self.timer
            .tick(self.now_ms, self.rig.controller.is_playing());
        self.apply_timer_outputs();
    }

    fn trigger_restore(&mut self) {
        self.timer.on_restore_timeout();
        self.apply_timer_outputs();
    }
}

fn album_song(id: &str, album_id: &str) -> Song {
    Song {
        id: id.to_owned(),
        title: id.to_owned(),
        album_id: album_id.to_owned(),
        duration_ms: 1000,
        ..Song::default()
    }
}

#[test]
fn initial_state_and_text_formatting() {
    let mut h = SleepHarness::new(false);
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
    assert!(!h.timer.is_active());
    assert_eq!(h.timer.remaining_seconds(), 0);
    assert!(h.timer.remaining_text().is_empty());
    assert!(h.timer.badge_text().is_empty());
    assert!(h.timer.status().is_none());
    assert!(!h.timer.is_fading());
    assert!(h.timer.time_available());
    assert!(h.timer.end_available());
    assert_eq!(h.timer.last_minutes(), SleepTimer::DEFAULT_MINUTES);

    h.start_ms(3_900_000);
    assert_eq!(h.timer.mode(), SleepTimerMode::Time);
    assert!(h.timer.is_active());
    assert!(h.timer.remaining_seconds() >= 3898 && h.timer.remaining_seconds() <= 3900);
    assert_eq!(h.timer.badge_text(), "1h05");
    assert!(h.timer.remaining_text().starts_with("1:04:") || h.timer.remaining_text() == "1:05:00");
    assert_eq!(
        h.timer.status(),
        Some(SleepTimerStatus::TimeRemaining(h.timer.remaining_text()))
    );

    h.start_ms(90_000);
    assert_eq!(h.timer.badge_text(), "2m");
    assert!(h.timer.remaining_text().starts_with("1:"));

    h.start_ms(45_000);
    assert_eq!(h.timer.badge_text(), "45s");
    assert!(h.timer.remaining_text().starts_with("0:"));

    h.cancel();
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
    assert!(!h.timer.is_active());
    assert_eq!(h.timer.remaining_seconds(), 0);
    assert!(h.timer.remaining_text().is_empty());
    assert!(h.timer.badge_text().is_empty());
    assert!(h.timer.status().is_none());
}

#[test]
fn time_mode_fades_pauses_and_restores_volume() {
    let mut h = SleepHarness::new(true);
    h.timer.set_fade_duration_ms(350);
    h.rig.controller.set_volume(80);
    h.rig
        .controller
        .play_songs(vec![album_song("s1", "al0")], 0);
    h.rig.finish_active_load();
    h.sync_controller_to_timer();
    assert!(h.rig.controller.is_playing());

    h.start_ms(650);
    assert_eq!(h.timer.mode(), SleepTimerMode::Time);
    assert!(!h.timer.is_fading());
    assert!(h.volumes.is_empty());

    h.advance_ms(350);
    assert!(h.timer.is_fading());
    assert_eq!(h.rig.controller.volume(), 80);

    h.advance_ms(100);
    h.advance_ms(200);
    assert!(h.timer_outputs.contains(&SleepTimerOutput::Finished));
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
    assert!(!h.timer.is_active());
    assert!(!h.timer.is_fading());
    assert!(!h.rig.controller.is_playing());
    assert_eq!(h.rig.controller.volume(), 80);
    assert!(h.volumes.len() >= 2);
    assert!(h.volumes[0] < 80.0);
    assert!(*h.volumes.last().expect("volume") < h.volumes[0]);

    h.trigger_restore();
    assert_eq!(*h.volumes.last().expect("volume"), 80.0);
    let fading_count = h
        .timer_outputs
        .iter()
        .filter(|o| matches!(o, SleepTimerOutput::FadingChanged(_)))
        .count();
    assert!(fading_count >= 2);
}

#[test]
fn time_mode_when_paused_does_not_fade_or_start_playback() {
    let mut h = SleepHarness::new(true);
    h.timer.set_fade_duration_ms(150);
    h.start_ms(250);
    h.advance_ms(250);
    assert!(h.timer_outputs.contains(&SleepTimerOutput::Finished));
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
    assert!(!h.timer.is_fading());
    assert!(!h.rig.controller.is_playing());
    assert!(h.volumes.is_empty());
}

#[test]
fn play_during_restore_delay_restores_volume_immediately() {
    let mut h = SleepHarness::new(true);
    h.timer.set_fade_duration_ms(200);
    h.rig.controller.set_volume(60);
    h.rig
        .controller
        .play_songs(vec![album_song("s1", "al0")], 0);
    h.rig.finish_active_load();
    h.sync_controller_to_timer();

    h.start_ms(350);
    h.advance_ms(200);
    assert!(h.timer.is_fading());
    h.advance_ms(150);
    assert!(h.timer_outputs.contains(&SleepTimerOutput::Finished));
    assert!(!h.rig.controller.is_playing());
    assert!(*h.volumes.last().expect("volume") < 60.0);

    h.rig.controller.play();
    h.rig.pump();
    h.sync_controller_to_timer();
    assert!(h.rig.controller.is_playing());
    assert_eq!(*h.volumes.last().expect("volume"), 60.0);
}

#[test]
fn user_stop_during_fade_finishes_and_restores_volume() {
    let mut h = SleepHarness::new(true);
    h.timer.set_fade_duration_ms(500);
    h.rig.controller.set_volume(70);
    h.rig
        .controller
        .play_songs(vec![album_song("s1", "al0")], 0);
    h.rig.finish_active_load();
    h.sync_controller_to_timer();

    h.start_ms(650);
    h.advance_ms(200);
    assert!(h.timer.is_fading());
    assert!(*h.volumes.last().expect("volume") < 70.0);

    h.rig.controller.pause();
    h.rig.pump();
    h.sync_controller_to_timer();
    assert!(h.timer_outputs.contains(&SleepTimerOutput::Finished));
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
    assert!(!h.timer.is_fading());
    assert_eq!(*h.volumes.last().expect("volume"), 70.0);
}

#[test]
fn cancel_restores_volume_and_keeps_playback() {
    let mut h = SleepHarness::new(true);
    h.timer.set_fade_duration_ms(500);
    h.rig.controller.set_volume(90);
    h.rig
        .controller
        .play_songs(vec![album_song("s1", "al0")], 0);
    h.rig.finish_active_load();
    h.sync_controller_to_timer();

    h.start_ms(650);
    h.advance_ms(200);
    assert!(h.timer.is_fading());

    h.cancel();
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
    assert!(!h.timer.is_active());
    assert!(!h.timer.is_fading());
    assert_eq!(h.timer.remaining_seconds(), 0);
    assert_eq!(*h.volumes.last().expect("volume"), 90.0);
    assert!(h.rig.controller.is_playing());
    h.advance_ms(500);
    assert!(!h.timer_outputs.contains(&SleepTimerOutput::Finished));
    assert!(h.rig.controller.is_playing());
}

#[test]
fn toggle_and_last_minutes() {
    let mut h = SleepHarness::new(false);
    h.toggle();
    assert_eq!(h.timer.mode(), SleepTimerMode::Time);
    assert!(h.timer.remaining_seconds() > 1790 && h.timer.remaining_seconds() <= 1800);
    assert!(
        !h.timer_outputs
            .iter()
            .any(|o| matches!(o, SleepTimerOutput::LastMinutesChanged(_)))
    );

    h.toggle();
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);

    h.start_minutes(0);
    assert_eq!(h.timer.last_minutes(), SleepTimer::MIN_MINUTES);
    h.start_minutes(9999);
    assert_eq!(h.timer.last_minutes(), SleepTimer::MAX_MINUTES);

    h.start_minutes(15);
    assert_eq!(h.timer.last_minutes(), 15);
    h.cancel();
    h.toggle();
    assert_eq!(h.timer.mode(), SleepTimerMode::Time);
    assert!(h.timer.remaining_seconds() > 890 && h.timer.remaining_seconds() <= 900);
}

#[test]
fn end_of_song_stops_after_current_song_and_clears() {
    let mut h = SleepHarness::new(false);
    h.rig
        .controller
        .play_songs(vec![album_song("s1", "al0"), album_song("s2", "al0")], 0);
    h.rig.finish_active_load();
    h.sync_controller_to_timer();

    h.start_at_end(SleepTimerMode::EndOfSong);
    assert_eq!(h.timer.mode(), SleepTimerMode::EndOfSong);
    assert!(h.timer.is_active());
    assert!(h.timer.remaining_text().is_empty());
    assert!(h.timer.badge_text().is_empty());
    assert_eq!(h.timer.status(), Some(SleepTimerStatus::EndOfSong));
    assert!(h.rig.controller.queue().modes().stop_after_current());

    h.rig.finish_active_track();
    h.timer.on_stop_after_current_changed(
        h.rig.controller.queue().modes().stop_after_current(),
        h.rig.controller.is_playing(),
    );
    h.apply_timer_outputs();
    assert!(h.timer_outputs.contains(&SleepTimerOutput::Finished));
    assert!(!h.rig.controller.is_playing());
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
    assert_eq!(h.rig.controller.queue().current_index(), Some(1));
    assert!(!h.rig.controller.queue().modes().stop_after_current());
}

#[test]
fn end_of_album_stops_at_last_song_of_album() {
    let mut h = SleepHarness::new(false);
    h.rig.controller.play_songs(
        vec![
            album_song("a1", "albA"),
            album_song("a2", "albA"),
            album_song("b1", "albB"),
        ],
        0,
    );
    h.rig.finish_active_load();
    h.sync_controller_to_timer();

    h.start_at_end(SleepTimerMode::EndOfAlbum);
    assert_eq!(h.timer.mode(), SleepTimerMode::EndOfAlbum);
    assert!(!h.rig.controller.queue().modes().stop_after_current());

    // Move to a2 (last song of albA).
    h.rig.finish_active_track();
    h.sync_controller_to_timer();
    assert_eq!(h.rig.controller.queue().current_index(), Some(1));
    assert!(h.rig.controller.queue().modes().stop_after_current());

    // a2 ends: controller halts at b1 and clears stop_after_current.
    h.rig.finish_active_track();
    h.timer.on_stop_after_current_changed(
        h.rig.controller.queue().modes().stop_after_current(),
        h.rig.controller.is_playing(),
    );
    h.apply_timer_outputs();
    assert!(h.timer_outputs.contains(&SleepTimerOutput::Finished));
    assert!(!h.rig.controller.is_playing());
    assert_eq!(h.rig.controller.queue().current_index(), Some(2));
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
}

#[test]
fn end_of_queue_stops_at_end_of_queue_even_with_repeat_all() {
    let mut h = SleepHarness::new(false);
    h.rig
        .controller
        .set_repeat(flutterplay_queue::RepeatMode::All);
    h.rig
        .controller
        .play_songs(vec![album_song("a1", "albA"), album_song("b1", "albB")], 0);
    h.rig.finish_active_load();
    h.sync_controller_to_timer();

    h.start_at_end(SleepTimerMode::EndOfQueue);
    assert_eq!(h.timer.mode(), SleepTimerMode::EndOfQueue);
    assert!(!h.rig.controller.queue().modes().stop_after_current());

    h.rig.finish_active_track();
    h.sync_controller_to_timer();
    assert_eq!(h.rig.controller.queue().current_index(), Some(1));
    assert!(h.rig.controller.queue().modes().stop_after_current());

    h.rig.finish_active_track();
    h.timer.on_stop_after_current_changed(
        h.rig.controller.queue().modes().stop_after_current(),
        h.rig.controller.is_playing(),
    );
    h.apply_timer_outputs();
    assert!(h.timer_outputs.contains(&SleepTimerOutput::Finished));
    assert!(!h.rig.controller.is_playing());
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
}

#[test]
fn stop_after_current_interaction_and_queue_rearm() {
    let mut h = SleepHarness::new(false);
    let s1 = album_song("s1", "albA");
    let s2 = album_song("s2", "albA");
    let s3 = album_song("s3", "albB");

    h.rig.controller.mutate_queue(|q| {
        q.append(vec![s1.clone(), s2.clone()]);
        q.set_current_index(0);
        q.set_stop_after_current(true);
    });
    h.start_at_end(SleepTimerMode::EndOfQueue);
    assert!(h.rig.controller.queue().modes().stop_after_current());

    h.rig
        .controller
        .mutate_queue(|q| q.set_stop_after_current(false));
    h.timer
        .on_stop_after_current_changed(false, h.rig.controller.is_playing());
    h.apply_timer_outputs();
    assert_eq!(h.timer.mode(), SleepTimerMode::EndOfQueue);

    h.rig.controller.mutate_queue(|q| q.set_current_index(1));
    h.timer.on_queue_changed(h.rig.controller.queue());
    h.apply_timer_outputs();
    assert!(h.rig.controller.queue().modes().stop_after_current());

    h.rig.controller.mutate_queue(|q| q.append(vec![s3]));
    h.timer.on_queue_changed(h.rig.controller.queue());
    h.apply_timer_outputs();
    assert!(!h.rig.controller.queue().modes().stop_after_current());
    assert_eq!(h.timer.mode(), SleepTimerMode::EndOfQueue);

    assert!(h.rig.controller.mutate_queue(|q| q.remove_at(2)));
    h.timer.on_queue_changed(h.rig.controller.queue());
    h.apply_timer_outputs();
    assert!(h.rig.controller.queue().modes().stop_after_current());

    h.cancel();
    assert!(!h.rig.controller.queue().modes().stop_after_current());

    h.timer_outputs.clear();
    h.start_at_end(SleepTimerMode::EndOfSong);
    assert!(h.rig.controller.queue().modes().stop_after_current());
    h.rig
        .controller
        .mutate_queue(|q| q.set_stop_after_current(false));
    h.timer
        .on_stop_after_current_changed(false, h.rig.controller.is_playing());
    h.apply_timer_outputs();
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
    assert!(h.timer_outputs.contains(&SleepTimerOutput::Finished));

    h.rig.controller.mutate_queue(|q| {
        q.clear();
        q.append(vec![s1]);
        q.set_current_index(0);
    });
    h.start_at_end(SleepTimerMode::EndOfAlbum);
    assert!(h.rig.controller.queue().modes().stop_after_current());
    h.rig.controller.mutate_queue(|q| q.append(vec![s2]));
    h.timer.on_queue_changed(h.rig.controller.queue());
    h.apply_timer_outputs();
    assert!(!h.rig.controller.queue().modes().stop_after_current());
    assert_eq!(h.timer.mode(), SleepTimerMode::EndOfAlbum);
}

#[test]
fn group_availability_respects_in_group_and_can_control() {
    let mut h = SleepHarness::new(false);
    h.rig
        .controller
        .mutate_queue(|q| q.append(vec![album_song("s1", "a")]));
    h.start_at_end(SleepTimerMode::EndOfSong);
    assert_eq!(h.timer.mode(), SleepTimerMode::EndOfSong);

    h.timer.on_group_changed(true, true);
    h.apply_timer_outputs();
    assert!(h.timer.time_available());
    assert!(!h.timer.end_available());
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
    assert!(
        h.timer_outputs
            .contains(&SleepTimerOutput::AvailabilityChanged)
    );

    h.start_at_end(SleepTimerMode::EndOfQueue);
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
    h.start_minutes(5);
    assert_eq!(h.timer.mode(), SleepTimerMode::Time);

    h.timer.on_group_changed(false, false);
    h.start_minutes(10);
    assert_eq!(h.timer.mode(), SleepTimerMode::Time);

    h.timer_outputs.clear();
    h.timer.on_group_changed(true, false);
    h.apply_timer_outputs();
    assert!(!h.timer.time_available());
    assert!(!h.timer.end_available());
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
    assert!(
        h.timer_outputs
            .contains(&SleepTimerOutput::AvailabilityChanged)
    );

    h.start_minutes(15);
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
    assert_eq!(h.timer.last_minutes(), 10);
    h.toggle();
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
    h.start_at_end(SleepTimerMode::EndOfSong);
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);

    h.timer.on_group_changed(true, true);
    h.apply_timer_outputs();
    assert!(h.timer.time_available());
    assert!(!h.timer.end_available());
    h.start_minutes(5);
    assert_eq!(h.timer.mode(), SleepTimerMode::Time);

    h.timer.on_group_changed(true, false);
    h.apply_timer_outputs();
    assert!(!h.timer.time_available());
    assert_eq!(h.timer.mode(), SleepTimerMode::Off);
}

#[test]
fn volume_scale_fades_and_restores_active_deck_without_volume_sink() {
    let mut h = SleepHarness::new(false);
    h.timer.set_fade_duration_ms(350);
    h.rig.controller.set_volume(80);
    h.rig
        .controller
        .play_songs(vec![album_song("s1", "al0")], 0);
    h.rig.finish_active_load();
    h.sync_controller_to_timer();

    h.start_ms(650);
    h.advance_ms(350);
    assert!(h.timer.is_fading());
    assert!(h.rig.controller.volume_scale() < 1.0);
    assert!(h.rig.primary.volume_percent() < 80.0);

    h.advance_ms(300);
    assert!(h.timer_outputs.contains(&SleepTimerOutput::Finished));
    h.trigger_restore();
    assert_eq!(h.rig.controller.volume_scale(), 1.0);
    assert!((h.rig.primary.volume_percent() - 80.0).abs() < 0.5);
}
