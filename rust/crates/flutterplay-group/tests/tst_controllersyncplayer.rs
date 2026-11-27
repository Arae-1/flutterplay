// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of `src/group/autotests/tst_controllersyncplayer.cpp`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use flutterplay_group::{
    AudioPlayerController, ControllerEvent, ControllerSyncPlayer, PlaybackControl,
    TransportDelegate,
};
use flutterplay_group_sync::SyncPlayer;
use flutterplay_platform::{
    AudioPlayer, EngineState, EqSettings, LoadRequest, PlayerCaps, PlayerEvents, PositionSample,
};
use flutterplay_queue::RepeatMode;
use flutterplay_types::Song;
use tokio::sync::mpsc;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SimState {
    Stopped,
    Loading,
    Playing,
    Paused,
}

struct SimAudioInner {
    state: SimState,
    speed: f64,
    position_us: i64,
    last_tick: Instant,
    events: Option<Arc<dyn PlayerEvents>>,
}

struct FakeAudioPlayer {
    inner: Arc<Mutex<SimAudioInner>>,
}

impl FakeAudioPlayer {
    fn new() -> Arc<Self> {
        let inner = Arc::new(Mutex::new(SimAudioInner {
            state: SimState::Stopped,
            speed: 1.0,
            position_us: 0,
            last_tick: Instant::now(),
            events: None,
        }));
        let inner_ref = Arc::clone(&inner);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(10));
            loop {
                interval.tick().await;
                let (events, pos_us) = {
                    let mut guard = inner_ref.lock().unwrap_or_else(|e| e.into_inner());
                    let now = Instant::now();
                    let dt = now.duration_since(guard.last_tick);
                    guard.last_tick = now;
                    if guard.state == SimState::Playing {
                        let delta_us = (dt.as_secs_f64() * 1_000_000.0 * guard.speed) as i64;
                        guard.position_us += delta_us;
                        (guard.events.clone(), Some(guard.position_us))
                    } else {
                        (None, None)
                    }
                };
                if let (Some(ev), Some(media_us)) = (events, pos_us) {
                    ev.position(PositionSample {
                        media_us,
                        clock_ns: 0,
                    });
                }
            }
        });
        Arc::new(Self { inner })
    }

    fn set_events(&self, events: Arc<dyn PlayerEvents>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.events = Some(events);
    }

    fn state(&self) -> SimState {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).state
    }

    fn speed(&self) -> f64 {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).speed
    }
}

impl AudioPlayer for FakeAudioPlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps {
            exact_position: true,
            ..PlayerCaps::default()
        }
    }

    fn load(&self, req: LoadRequest) {
        let inner_ref = Arc::clone(&self.inner);
        {
            let mut guard = inner_ref.lock().unwrap_or_else(|e| e.into_inner());
            guard.state = SimState::Loading;
            guard.position_us = (req.start_position_ms as i64) * 1000;
            guard.last_tick = Instant::now();
        }
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(10)).await;
            let (events, pos_us) = {
                let mut guard = inner_ref.lock().unwrap_or_else(|e| e.into_inner());
                guard.state = if req.start_paused {
                    SimState::Paused
                } else {
                    SimState::Playing
                };
                guard.last_tick = Instant::now();
                (guard.events.clone(), guard.position_us)
            };
            if let Some(ev) = events {
                ev.state(EngineState::Ready);
                ev.position(PositionSample {
                    media_us: pos_us,
                    clock_ns: 0,
                });
            }
        });
    }

    fn set_paused(&self, paused: bool) {
        let (events, pos_us) = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.state = if paused {
                SimState::Paused
            } else {
                SimState::Playing
            };
            guard.last_tick = Instant::now();
            (guard.events.clone(), guard.position_us)
        };
        if let Some(ev) = events {
            ev.position(PositionSample {
                media_us: pos_us,
                clock_ns: 0,
            });
        }
    }

    fn seek(&self, position_ms: u64) {
        let inner_ref = Arc::clone(&self.inner);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(10)).await;
            let (events, pos_us) = {
                let mut guard = inner_ref.lock().unwrap_or_else(|e| e.into_inner());
                guard.position_us = (position_ms as i64) * 1000;
                guard.last_tick = Instant::now();
                (guard.events.clone(), guard.position_us)
            };
            if let Some(ev) = events {
                ev.state(EngineState::Ready);
                ev.position(PositionSample {
                    media_us: pos_us,
                    clock_ns: 0,
                });
            }
        });
    }

    fn set_speed(&self, speed: f64) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.speed = speed;
    }

    fn set_volume(&self, _volume: f32) {}
    fn set_equalizer(&self, _eq: Option<EqSettings>) {}
}

async fn wait_events(
    rx: &mut mpsc::UnboundedReceiver<ControllerEvent>,
    expected_loaded: usize,
    expected_restarted: usize,
    loaded: &mut usize,
    restarted: &mut usize,
) {
    timeout(WAIT, async {
        while *loaded < expected_loaded || *restarted < expected_restarted {
            match rx.recv().await {
                Some(ControllerEvent::FileLoaded) => *loaded += 1,
                Some(ControllerEvent::PlaybackRestarted) => *restarted += 1,
                Some(_) => {}
                None => panic!("channel closed"),
            }
        }
    })
    .await
    .expect("events timed out");
}

#[tokio::test(flavor = "multi_thread")]
async fn load_seek_pause_and_speed_reach_the_player() {
    let player = FakeAudioPlayer::new();
    let controller = AudioPlayerController::new(Arc::clone(&player) as Arc<dyn AudioPlayer>);
    player.set_events(Arc::clone(&controller) as Arc<dyn PlayerEvents>);
    controller.set_stream_url_provider(Some(Arc::new(|song| {
        format!("file:///tmp/{}.wav", song.id)
    })));

    let song = Song {
        id: "long".to_owned(),
        duration_ms: 30_000,
        ..Song::default()
    };
    controller.queue_append(vec![song]);
    controller.queue_set_current_index(Some(0));
    controller.set_external_sequencing(true);

    let mut rx = controller.subscribe();
    let mut sync_player =
        ControllerSyncPlayer::new(Arc::clone(&controller) as Arc<dyn PlaybackControl>);
    let mut loaded = 0usize;
    let mut restarted = 0usize;

    // Load paused: the file loads, and no audio runs.
    sync_player.load("", true);
    wait_events(&mut rx, 1, 1, &mut loaded, &mut restarted).await;
    assert_eq!(player.state(), SimState::Paused);
    assert!(!controller.is_playing());

    // Seek while paused.
    sync_player.seek(10.0);
    wait_events(&mut rx, 1, 2, &mut loaded, &mut restarted).await;
    assert_eq!(player.state(), SimState::Paused);

    // Speed and start.
    sync_player.set_speed(1.5);
    sync_player.set_paused(false);
    timeout(WAIT, async {
        while player.state() != SimState::Playing {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("playing");
    assert!(controller.is_playing());
    timeout(WAIT, async {
        while sync_player.audio_pts().is_none() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("audio pts");
    assert!(sync_player.audio_pts().expect("pts") > 9.5);
    assert!((player.speed() - 1.5).abs() < 0.001);

    sync_player.set_paused(true);
    timeout(WAIT, async {
        while player.state() != SimState::Paused {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("paused");
    assert!(!controller.is_playing());
}

#[tokio::test(flavor = "multi_thread")]
async fn commands_bypass_the_transport_delegate() {
    struct RefuseDelegate {
        calls: Arc<Mutex<usize>>,
    }
    impl RefuseDelegate {
        fn bump(&self) {
            *self.calls.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        }
    }
    impl TransportDelegate for RefuseDelegate {
        fn play(&self) {
            self.bump();
        }
        fn pause(&self) {
            self.bump();
        }
        fn next(&self) {
            self.bump();
        }
        fn previous(&self) {
            self.bump();
        }
        fn seek(&self, _: i64) {
            self.bump();
        }
        fn play_index(&self, _: usize) {
            self.bump();
        }
        fn stop(&self) {
            self.bump();
        }
        fn play_songs(&self, _: Vec<Song>, _: usize) {
            self.bump();
        }
        fn set_shuffle(&self, _: bool) {
            self.bump();
        }
        fn set_repeat(&self, _: RepeatMode) {
            self.bump();
        }
    }

    let player = FakeAudioPlayer::new();
    let controller = AudioPlayerController::new(Arc::clone(&player) as Arc<dyn AudioPlayer>);
    player.set_events(Arc::clone(&controller) as Arc<dyn PlayerEvents>);
    controller.set_stream_url_provider(Some(Arc::new(|song| {
        format!("file:///tmp/{}.wav", song.id)
    })));

    let song = Song {
        id: "long".to_owned(),
        duration_ms: 30_000,
        ..Song::default()
    };
    controller.queue_append(vec![song]);
    controller.queue_set_current_index(Some(0));

    let calls = Arc::new(Mutex::new(0usize));
    controller.set_transport_delegate(Some(Arc::new(RefuseDelegate {
        calls: Arc::clone(&calls),
    })));

    let mut rx = controller.subscribe();
    let mut sync_player =
        ControllerSyncPlayer::new(Arc::clone(&controller) as Arc<dyn PlaybackControl>);
    let mut loaded = 0usize;
    let mut restarted = 0usize;

    sync_player.load("", false);
    wait_events(&mut rx, 1, 1, &mut loaded, &mut restarted).await;
    assert_eq!(player.state(), SimState::Playing);
    assert!(controller.is_playing());
    assert_eq!(*calls.lock().unwrap_or_else(|e| e.into_inner()), 0);
}
