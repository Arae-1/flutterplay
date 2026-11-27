// SPDX-License-Identifier: GPL-3.0-or-later

mod common;

use common::{FakeControllerRig, make_songs};
use flutterplay_playback::{
    ControllerEvent, DeckId, DeckPlayer, PlaybackController, PlaybackState, ReplayGainMode,
    ReplayGainSettings,
};
use flutterplay_queue::RepeatMode;
use flutterplay_types::Song;

const LONG_SONG_MS: i64 = 6000;
const SHORT_SONG_MS: i64 = 2000;

fn rg_song(id: &str, duration_ms: i64, track_gain_db: f64) -> Song {
    Song {
        id: id.to_owned(),
        title: id.to_owned(),
        duration_ms,
        replay_gain_track_gain: track_gain_db,
        ..Song::default()
    }
}

#[test]
fn clamps_crossfade_seconds() {
    let mut rig = FakeControllerRig::new(true);
    assert_eq!(rig.controller.crossfade_seconds(), 0);

    rig.controller.set_crossfade_seconds(-4);
    rig.pump();
    assert_eq!(rig.controller.crossfade_seconds(), 0);
    assert!(
        !rig.events
            .iter()
            .any(|e| matches!(e, ControllerEvent::CrossfadeSecondsChanged(_)))
    );

    rig.controller.set_crossfade_seconds(5);
    rig.pump();
    assert_eq!(rig.controller.crossfade_seconds(), 5);

    rig.controller.set_crossfade_seconds(99);
    rig.pump();
    assert_eq!(
        rig.controller.crossfade_seconds(),
        PlaybackController::MAX_CROSSFADE_SECONDS
    );

    rig.events.clear();
    rig.controller.set_crossfade_seconds(12);
    rig.pump();
    assert!(
        !rig.events
            .iter()
            .any(|e| matches!(e, ControllerEvent::CrossfadeSecondsChanged(_)))
    );
}

#[test]
fn off_uses_gapless_and_keeps_primary_active() {
    let mut rig = FakeControllerRig::new(true);
    rig.controller.set_crossfade_seconds(0);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["s1", "s2"], SHORT_SONG_MS)));
    rig.play_and_load();
    assert!(rig.primary.has_next());
    assert_eq!(rig.controller.active_deck_id(), DeckId::Primary);

    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert_eq!(rig.controller.active_deck_id(), DeckId::Primary);
    assert_eq!(rig.secondary.playback_state(), PlaybackState::Stopped);
}

#[test]
fn swaps_decks_ramps_volumes_and_preserves_settings() {
    let mut rig = FakeControllerRig::new(true);
    rig.controller.set_replay_gain(ReplayGainSettings {
        mode: ReplayGainMode::Track,
        prevent_clipping: false,
        ..ReplayGainSettings::default()
    });
    rig.controller.set_crossfade_seconds(2);
    rig.controller.set_volume(80);
    rig.controller.set_speed(1.25);
    rig.controller.set_pitch_correction(false);

    rig.controller.mutate_queue(|q| {
        q.append(vec![
            rg_song("l1", LONG_SONG_MS, -3.0),
            rg_song("l2", LONG_SONG_MS, 2.5),
            rg_song("l3", LONG_SONG_MS, -1.0),
        ]);
    });

    rig.play_and_load();
    assert_eq!(rig.controller.active_deck_id(), DeckId::Primary);
    assert_eq!(rig.primary.playback_state(), PlaybackState::Playing);
    assert!(!rig.primary.has_next());

    // Enter crossfade window: 4500ms of 6000ms at speed 1.25 -> remaining 1500ms / 1.25 = 1200ms <= 2000ms.
    rig.emit_active_position(4500);
    assert_eq!(rig.controller.active_deck_id(), DeckId::Secondary);
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert!(rig.controller.is_playing());
    assert!(!rig.secondary.has_next());

    let play_flow: Vec<String> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::PlayBegan(s) => Some(format!("began:{}", s.id)),
            ControllerEvent::PlayEnded => Some("ended".to_owned()),
            _ => None,
        })
        .collect();
    assert_eq!(play_flow, vec!["began:l1", "ended", "began:l2"]);

    rig.finish_active_load();
    assert_eq!(rig.secondary.playback_state(), PlaybackState::Playing);
    assert!((rig.secondary.speed() - 1.25).abs() < 0.02);
    assert!(!rig.secondary.pitch_correction());
    assert!(!rig.secondary.muted());
    assert!((rig.secondary.gain() - 2.5).abs() < 0.1);

    // Complete the 1200ms crossfade ramp.
    rig.advance_crossfade(600);
    assert!(rig.primary.volume_percent() > 0.0 && rig.primary.volume_percent() < 80.0);
    assert!(rig.secondary.volume_percent() > 0.0 && rig.secondary.volume_percent() < 80.0);
    rig.advance_crossfade(700);
    assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);
    assert!(rig.primary.volume_percent() <= 0.1);
    assert!((rig.secondary.volume_percent() - 80.0).abs() < 0.5);

    // Second crossfade swaps back from secondary to primary.
    rig.emit_active_position(4500);
    assert_eq!(rig.controller.active_deck_id(), DeckId::Primary);
    assert_eq!(rig.controller.queue().current_index(), Some(2));
    rig.finish_active_load();
    rig.advance_crossfade(1300);
    assert_eq!(rig.secondary.playback_state(), PlaybackState::Stopped);
    assert!((rig.primary.volume_percent() - 80.0).abs() < 0.5);
}

#[test]
fn the_measurement_follows_the_active_deck() {
    let mut rig = FakeControllerRig::new(true);
    rig.controller.set_crossfade_seconds(2);
    rig.controller.mutate_queue(|q| {
        q.append(vec![
            rg_song("l1", LONG_SONG_MS, 0.0),
            rg_song("l2", LONG_SONG_MS, 0.0),
            rg_song("l3", LONG_SONG_MS, 0.0),
        ]);
    });
    rig.play_and_load();
    rig.controller.set_analysis_enabled(true);
    assert!(rig.primary.analysis_enabled());
    assert!(!rig.secondary.analysis_enabled());

    // The crossfade makes the secondary deck the active deck. The measurement moves with it.
    rig.emit_active_position(4500);
    assert_eq!(rig.controller.active_deck_id(), DeckId::Secondary);
    assert!(!rig.primary.analysis_enabled());
    assert!(rig.secondary.analysis_enabled());

    // The next crossfade swaps back.
    rig.finish_active_load();
    rig.advance_crossfade(2000);
    rig.emit_active_position(4500);
    assert_eq!(rig.controller.active_deck_id(), DeckId::Primary);
    assert!(rig.primary.analysis_enabled());
    assert!(!rig.secondary.analysis_enabled());

    // A switch off reaches the active deck, and the standby deck stays off.
    rig.controller.set_analysis_enabled(false);
    assert!(!rig.primary.analysis_enabled());
    assert!(!rig.secondary.analysis_enabled());
}

#[test]
fn short_song_falls_back_to_gapless() {
    let mut rig = FakeControllerRig::new(true);
    rig.controller.set_crossfade_seconds(2);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["s1", "s2"], SHORT_SONG_MS)));
    rig.play_and_load();
    assert!(rig.primary.has_next());

    rig.emit_active_position(1500);
    assert_eq!(rig.controller.active_deck_id(), DeckId::Primary);
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert_eq!(rig.controller.active_deck_id(), DeckId::Primary);
    assert_eq!(rig.secondary.playback_state(), PlaybackState::Stopped);
}

#[test]
fn disabled_in_external_sequencing_stop_after_current_and_repeat_one() {
    let mut rig = FakeControllerRig::new(true);
    rig.controller.set_crossfade_seconds(2);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["l1", "l2"], LONG_SONG_MS)));

    rig.controller
        .mutate_queue(|q| q.set_stop_after_current(true));
    rig.play_and_load();
    assert!(!rig.primary.has_next());
    rig.emit_active_position(5000);
    assert_eq!(rig.controller.active_deck_id(), DeckId::Primary);

    rig.controller
        .mutate_queue(|q| q.set_stop_after_current(false));
    rig.controller.set_repeat(RepeatMode::One);
    assert!(rig.primary.has_next());
    rig.controller.stop();
    rig.pump();

    rig.controller.set_repeat(RepeatMode::Off);
    rig.controller.set_external_sequencing(true);
    rig.controller
        .set_upcoming(Some(rg_song("l2", LONG_SONG_MS, 0.0)));
    rig.play_and_load();
    assert!(rig.primary.has_next());
}

#[test]
fn pause_and_resume_freeze_and_continue_crossfade() {
    let mut rig = FakeControllerRig::new(true);
    rig.controller.set_crossfade_seconds(2);
    rig.controller.set_volume(80);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["l1", "l2"], LONG_SONG_MS)));
    rig.play_and_load();

    rig.emit_active_position(4200);
    assert_eq!(rig.controller.active_deck_id(), DeckId::Secondary);
    rig.finish_active_load();
    rig.advance_crossfade(400);

    rig.controller.pause();
    rig.pump();
    assert!(!rig.controller.is_playing());
    assert_eq!(rig.primary.playback_state(), PlaybackState::Paused);
    assert_eq!(rig.secondary.playback_state(), PlaybackState::Paused);
    let paused_in_vol = rig.secondary.volume_percent();
    assert!(paused_in_vol > 0.0 && paused_in_vol < 79.0);

    // Advancing clock while paused does not advance ramp or stop outgoing.
    rig.advance_crossfade(500);
    assert_eq!(rig.primary.playback_state(), PlaybackState::Paused);
    assert!((rig.secondary.volume_percent() - paused_in_vol).abs() < 0.5);

    rig.controller.play();
    rig.pump();
    assert!(rig.controller.is_playing());
    rig.advance_crossfade(2000);
    assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);
    assert!((rig.secondary.volume_percent() - 80.0).abs() < 0.5);
}

#[test]
fn transport_interruptions_abort_crossfade_cleanly() {
    // Seek during crossfade.
    {
        let mut rig = FakeControllerRig::new(true);
        rig.controller.set_crossfade_seconds(2);
        rig.controller.set_volume(90);
        rig.controller
            .mutate_queue(|q| q.append(make_songs(&["l1", "l2"], LONG_SONG_MS)));
        rig.play_and_load();
        rig.emit_active_position(4500);
        assert_eq!(rig.controller.active_deck_id(), DeckId::Secondary);
        rig.finish_active_load();

        rig.controller.seek(2000);
        rig.pump();
        assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);
        assert!((rig.secondary.volume_percent() - 90.0).abs() < 0.5);
        assert!(rig.controller.position_ms() >= 1900);
    }

    // Next during crossfade.
    {
        let mut rig = FakeControllerRig::new(true);
        rig.controller.set_crossfade_seconds(2);
        rig.controller.set_volume(75);
        rig.controller
            .mutate_queue(|q| q.append(make_songs(&["l1", "l2", "l3"], LONG_SONG_MS)));
        rig.play_and_load();
        rig.emit_active_position(4500);
        assert_eq!(rig.controller.active_deck_id(), DeckId::Secondary);

        rig.controller.next();
        rig.pump();
        rig.finish_active_load();
        assert_eq!(rig.controller.queue().current_index(), Some(2));
        assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);
        assert_eq!(rig.secondary.playback_state(), PlaybackState::Playing);
        assert!((rig.secondary.volume_percent() - 75.0).abs() < 0.5);
    }

    // Stop during crossfade.
    {
        let mut rig = FakeControllerRig::new(true);
        rig.controller.set_crossfade_seconds(2);
        rig.controller
            .mutate_queue(|q| q.append(make_songs(&["l1", "l2"], LONG_SONG_MS)));
        rig.play_and_load();
        rig.emit_active_position(4500);
        assert_eq!(rig.controller.active_deck_id(), DeckId::Secondary);

        rig.controller.stop();
        rig.pump();
        assert!(!rig.controller.is_playing());
        assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);
        assert_eq!(rig.secondary.playback_state(), PlaybackState::Stopped);
    }

    // play_index and play_songs during crossfade.
    {
        let mut rig = FakeControllerRig::new(true);
        rig.controller.set_crossfade_seconds(2);
        rig.controller.set_volume(70);
        rig.controller
            .mutate_queue(|q| q.append(make_songs(&["l1", "l2", "l3"], LONG_SONG_MS)));
        rig.play_and_load();
        rig.emit_active_position(4500);
        assert_eq!(rig.controller.active_deck_id(), DeckId::Secondary);

        rig.controller.play_index(0);
        rig.pump();
        rig.finish_active_load();
        assert_eq!(rig.controller.queue().current_index(), Some(0));
        assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);
        assert!((rig.secondary.volume_percent() - 70.0).abs() < 0.5);

        rig.controller
            .play_songs(make_songs(&["l2", "l3"], LONG_SONG_MS), 0);
        rig.pump();
        rig.finish_active_load();
        assert_eq!(rig.controller.queue().current_index(), Some(0));
        assert_eq!(rig.controller.current_song().expect("song").id, "l2");
        assert!((rig.secondary.volume_percent() - 70.0).abs() < 0.5);
    }
}

#[test]
fn live_property_and_setting_changes_during_crossfade() {
    let mut rig = FakeControllerRig::new(true);
    rig.controller.set_crossfade_seconds(2);
    rig.controller.set_volume(80);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["l1", "l2"], LONG_SONG_MS)));
    rig.play_and_load();

    rig.emit_active_position(4500);
    assert_eq!(rig.controller.active_deck_id(), DeckId::Secondary);
    rig.finish_active_load();

    rig.controller.set_volume(50);
    rig.controller.set_muted(true);
    rig.controller.set_speed(1.5);
    rig.controller.set_pitch_correction(false);
    rig.pump();

    assert!(rig.primary.muted());
    assert!(rig.secondary.muted());
    assert!((rig.secondary.speed() - 1.5).abs() < 0.02);
    assert!(!rig.secondary.pitch_correction());

    rig.controller.set_muted(false);
    rig.advance_crossfade(2000);
    assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);
    assert!(!rig.secondary.muted());
    assert!((rig.secondary.volume_percent() - 50.0).abs() < 0.5);
}

#[test]
fn crossfade_seconds_changed_mid_song_and_mid_crossfade() {
    let mut rig = FakeControllerRig::new(true);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["l1", "l2", "l3"], LONG_SONG_MS)));
    rig.play_and_load();
    assert!(rig.primary.has_next());

    rig.emit_active_position(4500);
    rig.controller.set_crossfade_seconds(2);
    rig.pump();
    assert_eq!(rig.controller.active_deck_id(), DeckId::Secondary);
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    rig.finish_active_load();

    rig.controller.set_crossfade_seconds(0);
    rig.pump();
    assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);
    assert!((rig.secondary.volume_percent() - 100.0).abs() < 0.5);
    assert!(rig.secondary.has_next());
}

#[test]
fn failed_incoming_load_aborts_crossfade_and_skips_to_next() {
    let mut rig = FakeControllerRig::new(true);
    rig.controller.set_crossfade_seconds(2);
    rig.controller.set_volume(85);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["l1", "missing", "l3"], LONG_SONG_MS)));
    rig.play_and_load();

    rig.emit_active_position(4500);
    assert_eq!(rig.controller.active_deck_id(), DeckId::Secondary);
    // Secondary fails to open "missing"; controller aborts crossfade and skips to "l3".
    rig.finish_active_load();
    rig.finish_active_load();

    assert_eq!(rig.controller.queue().current_index(), Some(2));
    assert!(
        rig.events
            .iter()
            .any(|e| matches!(e, ControllerEvent::ErrorOccurred(_)))
    );
    assert!(rig.controller.is_playing());
    assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);
    assert_eq!(rig.secondary.playback_state(), PlaybackState::Playing);
    assert!((rig.secondary.volume_percent() - 85.0).abs() < 0.5);
}

#[test]
fn volume_scale_applies_across_crossfade() {
    let mut rig = FakeControllerRig::new(true);
    rig.controller.set_crossfade_seconds(2);
    rig.controller.set_volume(80);
    rig.controller.set_volume_scale(0.5);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["l1", "l2"], LONG_SONG_MS)));
    rig.play_and_load();

    assert!((rig.primary.volume_percent() - 40.0).abs() < 0.5);
    rig.emit_active_position(4500);
    assert_eq!(rig.controller.active_deck_id(), DeckId::Secondary);
    rig.finish_active_load();
    rig.advance_crossfade(2000);
    assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);
    assert!((rig.secondary.volume_percent() - 40.0).abs() < 0.5);
    assert_eq!(rig.controller.volume(), 80);

    rig.controller.set_volume_scale(1.0);
    rig.pump();
    assert!((rig.secondary.volume_percent() - 80.0).abs() < 0.5);
}
