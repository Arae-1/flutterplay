// SPDX-License-Identifier: GPL-3.0-or-later
//! Gapless playback through the controller and the deck adapter, with a real mpv (`ao=null`).
//! This test has no C++ original.
//! It covers `AudioPlayerDeck::set_next` and the restart counts of the controller on a real player.

mod common;

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::write_click_track;
use flutterplay_mpv::{MpvAudioPlayer, Options};
use flutterplay_platform::{AnalysisFrame, EngineState, PlayerEvents, PositionSample, StreamInfo};
use flutterplay_playback::{
    AudioPlayerDeck, ControllerEvent, DeckId, EngineEvent, PlaybackController, PlaybackState,
};
use flutterplay_queue::PlayQueue;
use flutterplay_types::Song;

struct Sink(Mutex<Sender<EngineEvent>>);

impl Sink {
    fn push(&self, event: EngineEvent) {
        let _ = self.0.lock().unwrap().send(event);
    }
}

impl PlayerEvents for Sink {
    fn position(&self, sample: PositionSample) {
        self.push(EngineEvent::Position(sample));
    }
    fn state(&self, state: EngineState) {
        self.push(EngineEvent::State(state));
    }
    fn track_changed(&self, token: u64) {
        self.push(EngineEvent::TrackChanged(token));
    }
    fn levels(&self, frame: AnalysisFrame) {
        self.push(EngineEvent::Levels(frame));
    }
    fn duration(&self, duration_ms: Option<i64>) {
        self.push(EngineEvent::Duration(duration_ms));
    }
    fn stream_info(&self, info: StreamInfo) {
        self.push(EngineEvent::StreamInfo(info));
    }
}

struct Rig {
    deck: Arc<AudioPlayerDeck<MpvAudioPlayer>>,
    controller: PlaybackController,
    receiver: Receiver<EngineEvent>,
    events: Vec<ControllerEvent>,
    states: Vec<PlaybackState>,
    dir: tempfile::TempDir,
}

fn song(id: &str, seconds: i64) -> Song {
    Song {
        id: id.to_owned(),
        title: id.to_owned(),
        duration_ms: seconds * 1000,
        ..Song::default()
    }
}

impl Rig {
    fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        let player = MpvAudioPlayer::new(
            &Options {
                audio_output: "null".to_owned(),
                ..Options::default()
            },
            Arc::new(Sink(Mutex::new(sender))),
        )
        .expect("mpv starts");
        let deck = Arc::new(AudioPlayerDeck::new(player));
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_owned();
        let mut controller = PlaybackController::new(deck.clone(), PlayQueue::with_seed(1));
        controller.set_local_file_provider(Some(Box::new(move |song| {
            root.join(format!("{}.wav", song.id))
                .to_string_lossy()
                .into_owned()
        })));
        Self {
            deck,
            controller,
            receiver,
            events: Vec::new(),
            states: Vec::new(),
            dir,
        }
    }

    fn make_file(&self, id: &str, seconds: u32) {
        write_click_track(&self.dir.path().join(format!("{id}.wav")), seconds);
    }

    /// Feed the events of mpv to the deck and the controller until `done` is true or the time ends.
    fn run_until(&mut self, done: impl Fn(&Rig) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(15);
        while Instant::now() < end {
            self.events.extend(self.controller.take_events());
            if done(self) {
                return true;
            }
            if let Ok(event) = self.receiver.recv_timeout(Duration::from_millis(20)) {
                match &event {
                    EngineEvent::State(state) => self.deck.record_engine_state(state, false),
                    EngineEvent::Position(sample) => self.deck.record_position(*sample),
                    EngineEvent::Duration(duration) => self.deck.record_duration(*duration),
                    EngineEvent::StreamInfo(info) => self.deck.record_stream_info(info),
                    _ => {}
                }
                self.controller.on_engine_event(DeckId::Primary, event);
                self.states
                    .push(flutterplay_playback::DeckPlayer::playback_state(
                        self.deck.as_ref(),
                    ));
            }
        }
        false
    }

    /// Feed the events for 800 ms.
    fn settle(&mut self) {
        let end = Instant::now() + Duration::from_millis(800);
        self.run_until(|_| Instant::now() >= end);
    }

    fn count(&self, matches: impl Fn(&ControllerEvent) -> bool) -> usize {
        self.events.iter().filter(|event| matches(event)).count()
    }
}

#[test]
fn a_song_added_after_the_load_plays_without_a_gap() {
    let mut rig = Rig::new();
    rig.make_file("t1", 3);
    rig.make_file("t2", 2);
    rig.controller
        .mutate_queue(|queue| queue.append(vec![song("t1", 3)]));
    rig.controller.play();
    assert!(
        rig.run_until(|rig| rig.count(|e| matches!(e, ControllerEvent::PlaybackRestarted)) >= 1)
    );
    // The queue gets a second song: the controller sets it as the next file of the running player.
    rig.controller
        .mutate_queue(|queue| queue.append(vec![song("t2", 2)]));
    assert!(rig.run_until(|rig| rig.controller.has_next()));
    rig.states.clear();
    assert!(rig.run_until(|rig| rig.controller.queue().current_index() == Some(1)));
    assert!(
        !rig.states
            .iter()
            .any(|state| matches!(state, PlaybackState::Stopped | PlaybackState::Loading)),
        "states: {:?}",
        rig.states
    );
    let began: Vec<_> = rig
        .events
        .iter()
        .filter_map(|event| match event {
            ControllerEvent::PlayBegan(song) => Some(song.id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(began, vec!["t1", "t2"]);
    // One load gave one file-loaded event and one restart. A gapless change gives no load.
    assert_eq!(rig.count(|e| matches!(e, ControllerEvent::FileLoaded)), 1);
    assert_eq!(
        rig.count(|e| matches!(e, ControllerEvent::PlaybackRestarted)),
        1
    );
}

#[test]
fn one_load_and_one_seek_give_one_restart_each() {
    let mut rig = Rig::new();
    rig.make_file("t1", 20);
    rig.controller
        .mutate_queue(|queue| queue.append(vec![song("t1", 20)]));
    rig.controller.play();
    assert!(
        rig.run_until(|rig| rig.count(|e| matches!(e, ControllerEvent::PlaybackRestarted)) >= 1)
    );
    // A second restart of the same load would come soon after the first.
    rig.settle();
    assert_eq!(rig.count(|e| matches!(e, ControllerEvent::FileLoaded)), 1);
    assert_eq!(
        rig.count(|e| matches!(e, ControllerEvent::PlaybackRestarted)),
        1
    );
    rig.controller.seek(8_000);
    assert!(
        rig.run_until(|rig| rig.count(|e| matches!(e, ControllerEvent::PlaybackRestarted)) >= 2)
    );
    rig.settle();
    assert_eq!(
        rig.count(|e| matches!(e, ControllerEvent::PlaybackRestarted)),
        2
    );
}

#[test]
fn gapless_next_song_plays_after_stop() {
    let mut rig = Rig::new();
    rig.make_file("t1", 2);
    rig.make_file("t2", 2);
    rig.controller
        .mutate_queue(|queue| queue.append(vec![song("t1", 2), song("t2", 2)]));
    rig.controller.play();
    assert!(
        rig.run_until(|rig| rig.count(|e| matches!(e, ControllerEvent::PlaybackRestarted)) >= 1)
    );
    rig.controller.stop();
    rig.settle();
    rig.events.clear();
    rig.controller.play();
    assert!(
        rig.run_until(|rig| rig.count(|e| matches!(e, ControllerEvent::PlaybackRestarted)) >= 1)
    );
    assert!(rig.run_until(|rig| rig.controller.queue().current_index() == Some(1)));
    assert!(rig.run_until(|rig| rig.controller.position_ms() >= 500));
}

#[test]
fn gapless_next_song_plays_after_restore() {
    let mut rig = Rig::new();
    rig.make_file("t1", 2);
    rig.make_file("t2", 2);
    rig.controller
        .restore(vec![song("t1", 2), song("t2", 2)], 0, 0);
    rig.settle();
    rig.events.clear();
    rig.controller.play();
    assert!(
        rig.run_until(|rig| rig.count(|e| matches!(e, ControllerEvent::PlaybackRestarted)) >= 1)
    );
    assert!(rig.run_until(|rig| rig.controller.queue().current_index() == Some(1)));
    assert!(
        rig.run_until(|rig| rig.controller.position_ms() >= 500),
        "t2 must advance instead of staying paused after restore()"
    );
}

#[test]
fn gapless_next_song_plays_after_queue_finished_halt() {
    let mut rig = Rig::new();
    rig.make_file("t0", 2);
    rig.make_file("t1", 2);
    rig.make_file("t2", 2);
    rig.controller
        .mutate_queue(|queue| queue.append(vec![song("t0", 2)]));
    rig.controller.play();
    assert!(rig.run_until(|rig| !rig.controller.is_playing()));
    rig.settle();

    rig.events.clear();
    rig.controller
        .play_songs(vec![song("t1", 2), song("t2", 2)], 0);
    assert!(
        rig.run_until(|rig| rig.count(|e| matches!(e, ControllerEvent::PlaybackRestarted)) >= 1)
    );
    assert!(rig.run_until(|rig| rig.controller.queue().current_index() == Some(1)));
    assert!(
        rig.run_until(|rig| rig.controller.position_ms() >= 500),
        "t2 must advance instead of staying paused after prior queue end"
    );
}
