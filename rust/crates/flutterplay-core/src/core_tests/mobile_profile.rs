// SPDX-License-Identifier: GPL-3.0-or-later
//! Core behavior under an Android-like platform profile (single deck, reduced player caps, no mDNS or no group).

use flutterplay_playback::ReplayGainMode;

use super::*;
use crate::{GroupEvent, GroupMode, GroupPlatform, ReplayGainSettings};

fn android_caps() -> PlayerCaps {
    PlayerCaps {
        equalizer: false,
        analysis: false,
        replaygain: false,
        crossfade: false,
        gapless: true,
        exact_position: false,
        speed_steps: 0.01,
    }
}

/// Minimal mobile player that relies on the default trait no-ops for unsupported features.
struct MinimalMobilePlayer {
    events: Arc<dyn PlayerEvents>,
    caps: PlayerCaps,
    loads: Arc<Mutex<Vec<LoadRequest>>>,
    speeds: Arc<Mutex<Vec<f64>>>,
    seeks: Arc<Mutex<Vec<u64>>>,
}

impl AudioPlayer for MinimalMobilePlayer {
    fn capabilities(&self) -> PlayerCaps {
        self.caps
    }
    fn load(&self, req: LoadRequest) {
        if !req.url.is_empty() {
            self.events.state(EngineState::Loading);
        }
        self.loads.lock().expect("lock").push(req);
    }
    fn set_paused(&self, _: bool) {}
    fn seek(&self, position_ms: u64) {
        self.seeks.lock().expect("lock").push(position_ms);
    }
    fn set_speed(&self, speed: f64) {
        self.speeds.lock().expect("lock").push(speed);
    }
    fn set_volume(&self, _: f32) {}
    fn set_equalizer(&self, _: Option<EqSettings>) {}
}

#[test]
fn single_deck_gapless_playback_ignores_crossfade_and_transitions_cleanly() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1", "s2"], "s1", 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], android_caps());
    harness.until("the queue", |h| h.queue.len() == 2);

    // Crossfade setting updates player state, but single-deck playback will not start a crossfade.
    harness.core.send(Command::SetCrossfadeSeconds(5));
    harness.until("crossfade configured", |h| h.player.crossfade_seconds == 5);

    harness.core.send(Command::PlayIndex(0));
    harness.until("s1 loaded", |_| last_load_url(&calls).contains("id=s1"));
    let events = engine_events(&calls);
    events.state(EngineState::Ready);
    harness.until("playing", |h| h.player.playing);

    // With secondary_player = None, gapless prefetch arms s2 even when crossfade_seconds > 0.
    harness.until("s2 prefetched", |_| {
        calls
            .lock()
            .expect("lock")
            .nexts
            .iter()
            .flatten()
            .any(|next| next.url.contains("id=s2"))
    });
    let next_token = calls
        .lock()
        .expect("lock")
        .nexts
        .iter()
        .flatten()
        .last()
        .expect("prefetched s2")
        .token;

    // Advancing within 5 seconds of the end of s1 must not trigger a crossfade swap.
    events.position(flutterplay_platform::PositionSample {
        media_us: 199_000_000,
        clock_ns: 1,
    });
    let check_done = harness.core.send(Command::SetCrossfadeSeconds(5));
    harness.until("sync after near-end position", |h| {
        h.commands_done.contains(&check_done)
    });
    assert_eq!(harness.player.queue_index, Some(0));
    assert_eq!(harness.plays_began.len(), 1);

    // Gapless track transition advances cleanly to s2.
    events.track_changed(next_token);
    harness.until("s2 became current", |h| h.player.queue_index == Some(1));
    assert_eq!(harness.plays_began.len(), 2);
    assert_eq!(harness.plays_began[1].id, "s2");
    assert_eq!(harness.plays_ended, 1);

    harness.core.send(Command::Stop);
    harness.until("playback stopped", |h| h.plays_ended == 2);
}

#[test]
fn equalizer_commands_update_state_without_calling_player_and_unsupported_features_do_not_fail() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1"], "s1", 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], android_caps());
    harness.until("initial equalizer state", |h| h.equalizer.is_some());

    harness.core.send(Command::SetEqualizerEnabled(true));
    harness.core.send(Command::SetEqualizerBand {
        band: 2,
        gain_db: 6.0,
    });
    harness.core.send(Command::SetEqualizerPreamp(-3.0));
    harness.until("equalizer state updated", |h| {
        h.equalizer.as_ref().is_some_and(|eq| {
            eq.settings.enabled && eq.settings.gains_db[2] == 6.0 && eq.settings.preamp_db == -3.0
        })
    });
    harness.core.send(Command::ApplyEqualizerPreset {
        id: "bass-boost".to_owned(),
    });
    harness.until("preset applied in state", |h| {
        h.equalizer
            .as_ref()
            .and_then(|eq| eq.current_preset.as_deref())
            == Some("bass-boost")
    });
    // Core gates AudioPlayer::set_equalizer on PlayerCaps::equalizer.
    assert!(calls.lock().expect("lock").equalizers.is_empty());

    // ReplayGain updates state cleanly even when PlayerCaps::replaygain is false.
    harness
        .core
        .send(Command::SetReplayGain(ReplayGainSettings {
            mode: ReplayGainMode::Track,
            ..ReplayGainSettings::default()
        }));
    harness.until("replaygain state updated", |h| {
        h.replay_gain
            .is_some_and(|rg| rg.mode == ReplayGainMode::Track)
    });

    // Analysis commands do not panic or emit levels when the engine does not report them.
    let enable_id = harness.core.send(Command::SetAnalysisEnabled(true));
    let req_id = harness.core.send(Command::RequestAnalysis);
    harness.until("analysis commands handled", |h| {
        h.commands_done.contains(&req_id) && h.commands_done.contains(&enable_id)
    });
    assert!(harness.core.analysis_enabled());
    assert_eq!(harness.levels, 0);

    let disable_id = harness.core.send(Command::SetAnalysisEnabled(false));
    harness.until("analysis disabled", |h| {
        h.commands_done.contains(&disable_id)
    });
    assert!(!harness.core.analysis_enabled());
}

#[test]
fn minimal_mobile_player_handles_speed_seek_and_default_noops() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1"], "s1", 0));
    let loads = Arc::new(Mutex::new(Vec::new()));
    let speeds = Arc::new(Mutex::new(Vec::new()));
    let seeks = Arc::new(Mutex::new(Vec::new()));
    let player_loads = Arc::clone(&loads);
    let player_speeds = Arc::clone(&speeds);
    let player_seeks = Arc::clone(&seeks);
    let player_slot: Arc<Mutex<Option<Arc<dyn PlayerEvents>>>> = Arc::default();
    let slot_ref = Arc::clone(&player_slot);

    let mut harness = Harness::connected_with_decks(
        transport,
        &[],
        Box::new(move |events| {
            *slot_ref.lock().expect("lock") = Some(Arc::clone(&events));
            Arc::new(MinimalMobilePlayer {
                events,
                caps: android_caps(),
                loads: player_loads,
                speeds: player_speeds,
                seeks: player_seeks,
            })
        }),
        None,
        None,
    );
    harness.until("queue restored", |h| h.queue.len() == 1);

    harness.core.send(Command::PlayIndex(0));
    harness.until("s1 loaded", |_| {
        loads
            .lock()
            .expect("lock")
            .last()
            .is_some_and(|req| req.url.contains("id=s1"))
    });
    let events = player_slot
        .lock()
        .expect("lock")
        .clone()
        .expect("player events");
    events.state(EngineState::Ready);
    harness.until("playing", |h| h.player.playing);

    harness.core.send(Command::SetSpeed(1.25));
    harness.core.send(Command::SetPitchCorrection(false));
    harness.until("speed and pitch updated", |h| {
        h.player.speed == 1.25 && !h.player.pitch_correction
    });
    assert_eq!(harness.engine_speeds, [1.25]);
    assert!(speeds.lock().expect("lock").contains(&1.25));

    harness.core.send(Command::Seek {
        position_ms: 15_000,
    });
    harness.until("seeked", |h| h.seeks == [15_000]);
    assert_eq!(*seeks.lock().expect("lock"), [15_000]);

    // Default AudioPlayer no-op methods (analysis, replaygain) are safe to invoke.
    let done = harness.core.send(Command::RequestAnalysis);
    harness.until("analysis noop acknowledged", |h| {
        h.commands_done.contains(&done)
    });
    assert_eq!(harness.levels, 0);
}

#[test]
fn group_none_and_mdns_free_group_platform_behave_cleanly() {
    // 1. Platform with group: None reports unavailability without panicking.
    let (mut no_group, _) =
        Harness::connected_recording(RecordingTransport::ok(), &[], android_caps());
    assert!(
        no_group
            .core
            .host_group_now("Phone Room", "Phone", GroupMode::Equal, 0)
            .is_none()
    );
    no_group.until("host_group_now unavailable", |h| {
        h.group_events.contains(&GroupEvent::Unavailable)
    });

    no_group.group_events.clear();
    no_group.core.send(Command::GroupHost {
        group_name: "Room".to_owned(),
        display_name: "Phone".to_owned(),
        mode: GroupMode::Equal,
        port: 0,
    });
    no_group.core.send(Command::GroupJoin {
        address: "127.0.0.1".to_owned(),
        port: 12345,
        key: "key".to_owned(),
        name: "Phone".to_owned(),
    });
    no_group.core.send(Command::GroupStartBrowsing);
    no_group.core.send(Command::GroupStopBrowsing);
    let leave_id = no_group.core.send(Command::GroupLeave);
    no_group.until("unavailable events emitted", |h| {
        h.commands_done.contains(&leave_id)
            && h.group_events
                .iter()
                .filter(|ev| **ev == GroupEvent::Unavailable)
                .count()
                == 2
            && h.group_events.contains(&GroupEvent::BrowsingUnavailable)
    });

    // 2. Platform with GroupPlatform { publisher: None, browser: None } supports direct TCP groups without mDNS.
    let clock = TestClock::new();
    let make_mobile_harness = |clock: &TestClock| {
        let clock_arc = Arc::new(clock.clone());
        Harness::connected_with_decks(
            RecordingTransport::ok(),
            &[],
            Box::new(|events| {
                Arc::new(MinimalMobilePlayer {
                    events,
                    caps: android_caps(),
                    loads: Arc::default(),
                    speeds: Arc::default(),
                    seeks: Arc::default(),
                })
            }),
            None,
            Some(GroupPlatform {
                clock: clock_arc,
                publisher: None,
                browser: None,
            }),
        )
    };

    let mut host = make_mobile_harness(&clock);
    let mut guest = make_mobile_harness(&clock);

    guest.core.send(Command::GroupStartBrowsing);
    guest.until("browsing unavailable without browser", |h| {
        h.group_events.contains(&GroupEvent::BrowsingUnavailable)
    });

    host.core.send(Command::GroupHost {
        group_name: "Mobile Room".to_owned(),
        display_name: "Phone".to_owned(),
        mode: GroupMode::Equal,
        port: 0,
    });
    host.until("group hosted without mdns", |h| {
        h.group.in_group && h.group.port != 0 && !h.group.join_key.is_empty()
    });

    guest.core.send(Command::GroupJoin {
        address: "127.0.0.1".to_owned(),
        port: host.group.port,
        key: host.group.join_key.clone(),
        name: "Guest".to_owned(),
    });
    guest.until("guest joined", |h| {
        h.group.in_group && h.group.members.len() == 2
    });
    host.until("host sees guest", |h| h.group.members.len() == 2);

    guest.core.send(Command::GroupLeave);
    host.core.send(Command::GroupLeave);
    guest.until("guest left", |h| !h.group.in_group);
    host.until("host left", |h| !h.group.in_group);
}
