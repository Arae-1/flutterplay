// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of `src/group/autotests/tst_groupplayback.cpp`.
#![allow(clippy::type_complexity)]

use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use flutterplay_group::{
    AudioPlayerController, CommandResult, ControllerEvent, GroupMode, GroupPlayback,
    GroupPlaybackConfig, GroupPlaybackEvent, GuestTransportError, Placement, PlaybackControl,
    RepeatMode, SongCheck, SongInfo, limits,
};
use flutterplay_group_sync::Clock;
use flutterplay_group_sync::peerwatchdog::PeerWatchdogConfig;
use flutterplay_group_sync::syncmath::{PositionReading, offset_between};
use flutterplay_group_sync::testing::clock::SkewedClock;
use flutterplay_group_wire::Text;
use flutterplay_platform::{
    AudioPlayer, DiscoveredService, DiscoveryBrowser, DiscoveryEvent, DiscoveryPublisher,
    EngineState, EqSettings, LoadRequest, NextTrack, PlayerCaps, PlayerEvents, PositionSample,
};
use flutterplay_queue::{PlayQueueSync, PlayQueueSyncTiming, SyncOutput, SyncTimer};
use flutterplay_types::Song;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio::time::timeout;

/// The tests share the CPU and the clocks, and the C++ tests run one after the other, so the tests here do the same.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const WAIT: Duration = Duration::from_secs(20);
const SONG_SECONDS: i64 = 8;
const SONG_DURATION_US: i64 = SONG_SECONDS * 1_000_000;
const NOMINAL_LENGTH_MS: i64 = 60_000;

#[derive(Clone)]
struct RealClock(Arc<Instant>);

impl RealClock {
    fn new() -> Self {
        Self(Arc::new(Instant::now()))
    }
}

impl Clock for RealClock {
    fn now_ns(&self) -> i64 {
        self.0.elapsed().as_nanos().min(i64::MAX as u128) as i64
    }
}

fn make_song(id: &str) -> Song {
    Song {
        id: id.to_owned(),
        title: format!("Title {id}"),
        artist_name: "Artist".to_owned(),
        album_name: "Album".to_owned(),
        duration_ms: NOMINAL_LENGTH_MS,
        ..Song::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SimState {
    Stopped,
    Loading,
    Playing,
    Paused,
}

struct SimPlayerInner {
    state: SimState,
    speed: f64,
    position_us: i64,
    last_tick: Instant,
    current_url: String,
    next: Option<NextTrack>,
    states: Vec<SimState>,
    began: Vec<String>,
    events: Option<Arc<dyn PlayerEvents>>,
    clock: RealClock,
}

impl SimPlayerInner {
    fn set_state(&mut self, state: SimState) {
        if self.state != state {
            self.state = state;
            self.states.push(state);
        }
    }
}

struct SimAudioPlayer {
    inner: Arc<Mutex<SimPlayerInner>>,
    tick_task: JoinHandle<()>,
}

impl Drop for SimAudioPlayer {
    fn drop(&mut self) {
        self.tick_task.abort();
    }
}

impl SimAudioPlayer {
    fn new(clock: RealClock) -> Arc<Self> {
        let inner = Arc::new(Mutex::new(SimPlayerInner {
            state: SimState::Stopped,
            speed: 1.0,
            position_us: 0,
            last_tick: Instant::now(),
            current_url: String::new(),
            next: None,
            states: Vec::new(),
            began: Vec::new(),
            events: None,
            clock,
        }));
        let inner_ref = Arc::clone(&inner);
        let tick_task = tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(10));
            loop {
                interval.tick().await;
                let action = {
                    let mut guard = inner_ref.lock().unwrap_or_else(|e| e.into_inner());
                    let now = Instant::now();
                    let dt = now.duration_since(guard.last_tick);
                    guard.last_tick = now;
                    if guard.state != SimState::Playing {
                        None
                    } else {
                        let delta_us = (dt.as_secs_f64() * 1_000_000.0 * guard.speed) as i64;
                        guard.position_us += delta_us;
                        let clk = guard.clock.now_ns();
                        if guard.position_us >= SONG_DURATION_US {
                            if let Some(next) = guard.next.take() {
                                if next.url.contains("missing") {
                                    guard.set_state(SimState::Stopped);
                                    Some((
                                        guard.events.clone(),
                                        None,
                                        Some(EngineState::Error("missing".to_owned())),
                                        None,
                                    ))
                                } else {
                                    guard.position_us = 0;
                                    guard.current_url = next.url.clone();
                                    guard.began.push(song_id_from_url(&next.url));
                                    Some((
                                        guard.events.clone(),
                                        Some(PositionSample {
                                            media_us: 0,
                                            clock_ns: clk,
                                        }),
                                        None,
                                        Some(next.token),
                                    ))
                                }
                            } else {
                                guard.set_state(SimState::Stopped);
                                Some((guard.events.clone(), None, Some(EngineState::Ended), None))
                            }
                        } else {
                            Some((
                                guard.events.clone(),
                                Some(PositionSample {
                                    media_us: guard.position_us,
                                    clock_ns: clk,
                                }),
                                None,
                                None,
                            ))
                        }
                    }
                };
                if let Some((Some(ev), pos, state, track)) = action {
                    if let Some(token) = track {
                        ev.track_changed(token);
                    }
                    if let Some(st) = state {
                        ev.state(st);
                    }
                    if let Some(sample) = pos {
                        ev.position(sample);
                    }
                }
            }
        });
        Arc::new(Self { inner, tick_task })
    }

    fn set_events(&self, events: Arc<dyn PlayerEvents>) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).events = Some(events);
    }

    fn set_upcoming(&self, next: Option<NextTrack>) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).next = next;
    }

    fn has_next(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .next
            .is_some()
    }

    fn state(&self) -> SimState {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).state
    }

    fn audio_pts(&self) -> Option<f64> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.state == SimState::Playing || guard.state == SimState::Paused {
            Some(guard.position_us as f64 / 1_000_000.0)
        } else {
            None
        }
    }

    fn speed(&self) -> f64 {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).speed
    }

    fn clear_records(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.states.clear();
        guard.began.clear();
    }

    fn saw_gap(&self) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.states.contains(&SimState::Stopped) || guard.states.contains(&SimState::Loading)
    }

    fn began(&self) -> Vec<String> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .began
            .clone()
    }
}

fn song_id_from_url(url: &str) -> String {
    url.trim_end_matches(".wav")
        .rsplit('/')
        .next()
        .unwrap_or(url)
        .to_owned()
}

impl AudioPlayer for SimAudioPlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps {
            gapless: true,
            exact_position: true,
            ..PlayerCaps::default()
        }
    }

    fn load(&self, req: LoadRequest) {
        let inner_ref = Arc::clone(&self.inner);
        {
            let mut guard = inner_ref.lock().unwrap_or_else(|e| e.into_inner());
            guard.set_state(SimState::Loading);
            guard.position_us = (req.start_position_ms as i64) * 1000;
            guard.current_url = req.url.clone();
            guard.next = req.next.clone();
            guard.last_tick = Instant::now();
        }
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(10)).await;
            if req.url.contains("missing") {
                let ev = {
                    let mut guard = inner_ref.lock().unwrap_or_else(|e| e.into_inner());
                    guard.set_state(SimState::Stopped);
                    guard.events.clone()
                };
                if let Some(ev) = ev {
                    ev.state(EngineState::Error("missing".to_owned()));
                }
                return;
            }
            let (ev, pos_us, clk) = {
                let mut guard = inner_ref.lock().unwrap_or_else(|e| e.into_inner());
                guard.set_state(if req.start_paused {
                    SimState::Paused
                } else {
                    SimState::Playing
                });
                guard.began.push(song_id_from_url(&req.url));
                guard.last_tick = Instant::now();
                (
                    guard.events.clone(),
                    guard.position_us,
                    guard.clock.now_ns(),
                )
            };
            if let Some(ev) = ev {
                ev.state(EngineState::Ready);
                ev.position(PositionSample {
                    media_us: pos_us,
                    clock_ns: clk,
                });
            }
        });
    }

    fn set_paused(&self, paused: bool) {
        let (ev, pos_us, clk) = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.set_state(if paused {
                SimState::Paused
            } else {
                SimState::Playing
            });
            guard.last_tick = Instant::now();
            (
                guard.events.clone(),
                guard.position_us,
                guard.clock.now_ns(),
            )
        };
        if let Some(ev) = ev {
            ev.position(PositionSample {
                media_us: pos_us,
                clock_ns: clk,
            });
        }
    }

    fn seek(&self, position_ms: u64) {
        let inner_ref = Arc::clone(&self.inner);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(10)).await;
            let (ev, pos_us, clk) = {
                let mut guard = inner_ref.lock().unwrap_or_else(|e| e.into_inner());
                guard.position_us = (position_ms as i64) * 1000;
                guard.last_tick = Instant::now();
                (
                    guard.events.clone(),
                    guard.position_us,
                    guard.clock.now_ns(),
                )
            };
            if let Some(ev) = ev {
                ev.state(EngineState::Ready);
                ev.position(PositionSample {
                    media_us: pos_us,
                    clock_ns: clk,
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

struct FakePublisher {
    inner: Mutex<FakePublisherInner>,
}

#[derive(Default)]
struct FakePublisherInner {
    active: bool,
    instance: String,
    port: u16,
    txt: BTreeMap<String, Vec<u8>>,
    listener: Option<Arc<dyn Fn(bool) + Send + Sync>>,
}

impl FakePublisher {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(FakePublisherInner::default()),
        })
    }

    fn active(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).active
    }

    fn port(&self) -> u16 {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).port
    }

    fn instance(&self) -> String {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .instance
            .clone()
    }

    fn txt(&self) -> BTreeMap<String, Vec<u8>> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .txt
            .clone()
    }
}

impl DiscoveryPublisher for FakePublisher {
    fn publish(&self, instance_name: &str, port: u16, txt: &BTreeMap<String, Vec<u8>>) {
        let listener = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.active = true;
            guard.instance = instance_name.to_owned();
            guard.port = port;
            guard.txt = txt.clone();
            guard.listener.clone()
        };
        if let Some(cb) = listener {
            cb(true);
        }
    }

    fn set_text(&self, txt: &BTreeMap<String, Vec<u8>>) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).txt = txt.clone();
    }

    fn stop(&self) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).active = false;
    }

    fn set_listener(&self, listener: Option<Arc<dyn Fn(bool) + Send + Sync>>) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .listener = listener;
    }
}

struct FakeBrowserBackend {
    inner: Mutex<FakeBrowserInner>,
}

#[derive(Default)]
struct FakeBrowserInner {
    running: bool,
    listener: Option<Arc<dyn Fn(DiscoveryEvent) + Send + Sync>>,
}

impl FakeBrowserBackend {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(FakeBrowserInner::default()),
        })
    }

    fn running(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).running
    }

    fn add(&self, service: DiscoveredService) {
        let listener = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .listener
            .clone();
        if let Some(cb) = listener {
            cb(DiscoveryEvent::ServiceResolved(service));
        }
    }
}

impl DiscoveryBrowser for FakeBrowserBackend {
    fn start(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).running = true;
        true
    }

    fn stop(&self) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).running = false;
    }

    fn set_listener(&self, listener: Option<Arc<dyn Fn(DiscoveryEvent) + Send + Sync>>) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .listener = listener;
    }
}

/// Port of `src/group/autotests/testlink.h`.
struct TestLink {
    port: u16,
    cut_flag: Arc<AtomicBool>,
    task: JoinHandle<()>,
}

impl TestLink {
    fn new(host_port: u16) -> Self {
        let std_listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind testlink");
        std_listener.set_nonblocking(true).expect("nonblocking");
        let port = std_listener.local_addr().expect("addr").port();
        let listener = TcpListener::from_std(std_listener).expect("tokio listener");
        let cut_flag = Arc::new(AtomicBool::new(false));
        let cut_ref = Arc::clone(&cut_flag);

        let task = tokio::spawn(async move {
            while let Ok((down, _)) = listener.accept().await {
                let _ = down.set_nodelay(true);
                let cut_conn = Arc::clone(&cut_ref);
                tokio::spawn(async move {
                    let Ok(up) = TcpStream::connect(("127.0.0.1", host_port)).await else {
                        return;
                    };
                    let _ = up.set_nodelay(true);
                    let (mut down_r, mut down_w) = down.into_split();
                    let (mut up_r, mut up_w) = up.into_split();
                    let cut_a = Arc::clone(&cut_conn);
                    let cut_b = Arc::clone(&cut_conn);
                    let a = tokio::spawn(async move {
                        let mut buf = [0u8; 8192];
                        while let Ok(n) = down_r.read(&mut buf).await {
                            if n == 0 {
                                break;
                            }
                            if !cut_a.load(Ordering::Relaxed)
                                && up_w.write_all(&buf[..n]).await.is_err()
                            {
                                break;
                            }
                        }
                    });
                    let b = tokio::spawn(async move {
                        let mut buf = [0u8; 8192];
                        while let Ok(n) = up_r.read(&mut buf).await {
                            if n == 0 {
                                break;
                            }
                            if !cut_b.load(Ordering::Relaxed)
                                && down_w.write_all(&buf[..n]).await.is_err()
                            {
                                break;
                            }
                        }
                    });
                    let _ = tokio::join!(a, b);
                });
            }
        });

        Self {
            port,
            cut_flag,
            task,
        }
    }

    fn port(&self) -> u16 {
        self.port
    }

    fn cut(&self) {
        self.cut_flag.store(true, Ordering::Relaxed);
    }

    fn restore(&self) {
        self.cut_flag.store(false, Ordering::Relaxed);
    }
}

impl Drop for TestLink {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Device<C: Clock + Clone + Send + Sync + 'static> {
    player: Arc<SimAudioPlayer>,
    controller: Arc<AudioPlayerController>,
    group: GroupPlayback<C>,
}

impl<C: Clock + Clone + Send + Sync + 'static> Device<C> {
    fn new(
        clock: C,
        real_clock: RealClock,
        failing_songs: Vec<String>,
        publisher: Option<Arc<dyn DiscoveryPublisher>>,
        browser_backend: Option<Arc<dyn DiscoveryBrowser>>,
        configure: impl FnOnce(&mut GroupPlaybackConfig<C>),
    ) -> Self {
        let player = SimAudioPlayer::new(real_clock);
        let controller = AudioPlayerController::new(Arc::clone(&player) as Arc<dyn AudioPlayer>);
        player.set_events(Arc::clone(&controller) as Arc<dyn PlayerEvents>);
        let player_hook = Arc::clone(&player);
        controller.set_upcoming_hook(Some(Arc::new(move |next| {
            player_hook.set_upcoming(next);
        })));
        controller.set_stream_url_provider(Some(Arc::new(move |song| {
            if failing_songs.contains(&song.id) {
                "file:///missing.wav".to_owned()
            } else {
                format!("file:///{}.wav", song.id)
            }
        })));

        let mut config = GroupPlaybackConfig::with_clock(clock);
        config.publisher = publisher;
        config.browser_backend = browser_backend;
        configure(&mut config);
        config.song_resolver = Some(Arc::new(|info: &SongInfo| {
            let mut s = make_song(&info.song_id.to_string_lossy());
            s.title = info.title.to_string_lossy();
            s
        }));

        let group = GroupPlayback::new(Arc::clone(&controller) as Arc<dyn PlaybackControl>, config);
        Self {
            player,
            controller,
            group,
        }
    }

    fn playing(&self, song_id: &str) -> bool {
        self.controller.is_playing()
            && self
                .controller
                .current_song()
                .is_some_and(|s| s.id == song_id)
            && self.player.state() == SimState::Playing
    }

    fn queue_ids(&self) -> Vec<String> {
        self.controller
            .queue_songs()
            .into_iter()
            .map(|s| s.id)
            .collect()
    }
}

fn default_device(real_clock: &RealClock, failing: Vec<String>) -> Device<RealClock> {
    Device::new(
        real_clock.clone(),
        real_clock.clone(),
        failing,
        None,
        None,
        |_| {},
    )
}

fn quick_device(real_clock: &RealClock, budget_ms: u64) -> Device<RealClock> {
    Device::new(
        real_clock.clone(),
        real_clock.clone(),
        Vec::new(),
        None,
        None,
        |config| {
            config.liveness = PeerWatchdogConfig {
                ping_interval_ms: 50,
                dead_timeout_ms: 400,
            };
            config.reconnect_first_delay_ms = 20;
            config.reconnect_max_delay_ms = 100;
            config.reconnect_budget_ms = budget_ms;
        },
    )
}

async fn wait_until(mut cond: impl FnMut() -> bool) {
    timeout(WAIT, async {
        while !cond() {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .expect("condition timed out");
}

async fn form_group<C1, C2>(host: &Device<C1>, members: &[&Device<C2>], mode: GroupMode)
where
    C1: Clock + Clone + Send + Sync + 'static,
    C2: Clock + Clone + Send + Sync + 'static,
{
    assert!(host.group.host("Party", "Party", mode, 0));
    assert!(host.group.in_group());
    assert!(!host.group.join_key().is_empty());
    for (idx, member) in members.iter().enumerate() {
        member.group.join(
            "127.0.0.1",
            host.group.port(),
            &host.group.join_key(),
            &format!("Member{}", idx + 1),
        );
        wait_until(|| member.group.in_group()).await;
    }
    wait_until(|| host.group.state().members.len() == members.len() + 1).await;
}

fn fill_queue<C: Clock + Clone + Send + Sync + 'static>(host: &Device<C>, ids: &[&str]) {
    for id in ids {
        host.group.add(&make_song(id), Placement::End);
    }
}

fn offset_ms<C1, C2>(clock: &RealClock, host: &Device<C1>, other: &Device<C2>) -> f64
where
    C1: Clock + Clone + Send + Sync + 'static,
    C2: Clock + Clone + Send + Sync + 'static,
{
    let Some(h_pts) = host.player.audio_pts() else {
        return 1e9;
    };
    let Some(o_pts) = other.player.audio_pts() else {
        return 1e9;
    };
    let now = clock.now_ns();
    let reference = PositionReading {
        position_ns: (h_pts * 1e9) as i64,
        read_at_ns: now,
        speed: host.player.speed(),
    };
    let reading = PositionReading {
        position_ns: (o_pts * 1e9) as i64,
        read_at_ns: now,
        speed: other.player.speed(),
    };
    offset_between(&reference, &reading) as f64 / 1e6
}

async fn forget_records_after_seek<C1, C2>(host: &Device<C1>, others: &[&Device<C2>], pos_ms: i64)
where
    C1: Clock + Clone + Send + Sync + 'static,
    C2: Clock + Clone + Send + Sync + 'static,
{
    wait_until(|| {
        host.controller.position_ms() >= pos_ms
            && others.iter().all(|d| d.controller.position_ms() >= pos_ms)
    })
    .await;
    host.player.clear_records();
    for d in others {
        d.player.clear_records();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn three_devices_play_the_queue_in_step_with_gapless_changes() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let c1 = SkewedClock::new(clock.clone(), 12_345_000_000, 0.0);
    let c2 = SkewedClock::new(clock.clone(), -7_654_000_000, 0.0);

    let host = default_device(&clock, Vec::new());
    let one = Device::new(c1, clock.clone(), Vec::new(), None, None, |_| {});
    let two = Device::new(c2, clock.clone(), Vec::new(), None, None, |_| {});

    form_group(&host, &[&one, &two], GroupMode::Equal).await;
    assert!(host.group.can_control());
    assert!(one.group.can_control());
    assert_eq!(one.group.group_name(), Text::from("Party"));

    fill_queue(&host, &["a", "b"]);
    one.group.add(&make_song("c"), Placement::End);
    let expected = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
    wait_until(|| host.queue_ids() == expected).await;
    wait_until(|| one.queue_ids() == expected).await;
    wait_until(|| two.queue_ids() == expected).await;
    assert_eq!(one.group.state().queue.len(), 3);

    host.controller.play();
    wait_until(|| host.playing("a") && one.playing("a") && two.playing("a")).await;
    wait_until(|| host.player.has_next() && one.player.has_next() && two.player.has_next()).await;
    tokio::time::sleep(Duration::from_millis(3000)).await;
    assert!(offset_ms(&clock, &host, &one).abs() < 50.0);
    assert!(offset_ms(&clock, &host, &two).abs() < 50.0);

    one.controller.next();
    wait_until(|| host.playing("b") && one.playing("b") && two.playing("b")).await;
    wait_until(|| host.player.has_next() && one.player.has_next() && two.player.has_next()).await;

    host.group.seek((SONG_SECONDS - 3) * 1000);
    forget_records_after_seek(&host, &[&one, &two], (SONG_SECONDS - 3) * 1000 + 300).await;

    wait_until(|| host.playing("c") && one.playing("c") && two.playing("c")).await;
    assert_eq!(host.player.began(), vec!["c"]);
    assert_eq!(one.player.began(), vec!["c"]);
    assert_eq!(two.player.began(), vec!["c"]);
    assert!(!host.player.saw_gap());
    assert!(!one.player.saw_gap());
    assert!(!two.player.saw_gap());
    assert_eq!(
        one.group.state().current_item_id,
        host.group.state().current_item_id
    );
    assert_eq!(
        two.group.state().current_item_id,
        host.group.state().current_item_id
    );
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert!(offset_ms(&clock, &host, &one).abs() < 100.0);
    assert!(offset_ms(&clock, &host, &two).abs() < 100.0);

    two.controller.pause();
    wait_until(|| {
        host.player.state() == SimState::Paused
            && one.player.state() == SimState::Paused
            && two.player.state() == SimState::Paused
    })
    .await;
    host.controller.play();
    wait_until(|| {
        host.player.state() == SimState::Playing
            && one.player.state() == SimState::Playing
            && two.player.state() == SimState::Playing
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn repeat_one_and_shuffle_change_songs_without_a_gap() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = default_device(&clock, Vec::new());
    let one = default_device(&clock, Vec::new());

    form_group(&host, &[&one], GroupMode::Equal).await;
    fill_queue(&host, &["a", "b", "c", "d"]);
    let expected = vec![
        "a".to_owned(),
        "b".to_owned(),
        "c".to_owned(),
        "d".to_owned(),
    ];
    wait_until(|| host.queue_ids() == expected && one.queue_ids() == expected).await;

    host.group.set_repeat(RepeatMode::One);
    host.group.play();
    wait_until(|| host.playing("a") && one.playing("a")).await;
    wait_until(|| host.player.has_next() && one.player.has_next()).await;
    assert_eq!(one.group.repeat(), RepeatMode::One);

    tokio::time::sleep(Duration::from_millis(1000)).await;
    host.group.seek((SONG_SECONDS - 2) * 1000);
    forget_records_after_seek(&host, &[&one], (SONG_SECONDS - 2) * 1000 + 300).await;

    wait_until(|| host.player.began() == vec!["a"] && one.player.began() == vec!["a"]).await;
    assert!(!host.player.saw_gap());
    assert!(!one.player.saw_gap());
    wait_until(|| offset_ms(&clock, &host, &one).abs() < 100.0).await;

    host.group.set_repeat(RepeatMode::Off);
    host.group.set_shuffle(true);
    wait_until(|| host.group.state().upcoming_item_id != 0).await;
    wait_until(|| one.group.state().upcoming_item_id == host.group.state().upcoming_item_id).await;
    let upcoming = host.group.state().upcoming_item_id;
    let next_song = host
        .group
        .state()
        .queue
        .iter()
        .find(|i| i.item_id == upcoming)
        .expect("upcoming item")
        .song
        .song_id
        .to_string_lossy();
    assert_ne!(next_song, "a");

    host.group.seek((SONG_SECONDS - 2) * 1000);
    forget_records_after_seek(&host, &[&one], (SONG_SECONDS - 2) * 1000 + 300).await;
    wait_until(|| host.playing(&next_song) && one.playing(&next_song)).await;
    assert!(!host.player.saw_gap());
    assert!(!one.player.saw_gap());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_cannot_control_in_mode_2_and_suggests() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = default_device(&clock, Vec::new());
    let one = default_device(&clock, Vec::new());
    form_group(&host, &[&one], GroupMode::HostControl).await;
    assert!(host.group.can_control());
    assert!(!one.group.can_control());
    assert_eq!(one.group.mode(), GroupMode::HostControl);

    fill_queue(&host, &["a"]);
    wait_until(|| one.queue_ids() == vec!["a".to_owned()]).await;

    let mut host_rx = host.group.subscribe();
    let mut one_rx = one.group.subscribe();
    one.controller.next();
    one.controller.play();
    one.group.add(&make_song("b"), Placement::End);

    let mut refused_count = 0;
    while let Ok(ev) = one_rx.try_recv() {
        if let GroupPlaybackEvent::CommandRefused { reason, .. } = ev {
            assert_eq!(reason, CommandResult::NotAllowed);
            refused_count += 1;
        }
    }
    assert_eq!(refused_count, 3);
    assert!(!host.controller.is_playing());
    assert_eq!(host.queue_ids(), vec!["a".to_owned()]);

    one.group.suggest(&make_song("b"));
    timeout(WAIT, async {
        loop {
            if matches!(
                host_rx.recv().await,
                Some(GroupPlaybackEvent::SuggestionAdded(_))
            ) {
                break;
            }
        }
    })
    .await
    .expect("suggestion added");
    wait_until(|| host.group.suggestion_count() == 1 && one.group.suggestion_count() == 1).await;

    let sug_id = host.group.state().suggestions[0].suggestion_id;
    host.group.accept(sug_id, true);
    let expected = vec!["a".to_owned(), "b".to_owned()];
    wait_until(|| host.queue_ids() == expected && one.queue_ids() == expected).await;
    timeout(WAIT, async {
        loop {
            if matches!(
                one_rx.recv().await,
                Some(GroupPlaybackEvent::SuggestionResolved { .. })
            ) {
                break;
            }
        }
    })
    .await
    .expect("suggestion resolved");

    host.controller.play();
    wait_until(|| one.playing("a")).await;

    host.group.set_mode(GroupMode::Equal);
    wait_until(|| one.group.can_control()).await;
    one.controller.next();
    wait_until(|| host.playing("b") && one.playing("b")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn enqueue_suggests_in_mode_2_and_keeps_the_order_in_mode_1() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = default_device(&clock, Vec::new());
    let one = default_device(&clock, Vec::new());
    form_group(&host, &[&one], GroupMode::HostControl).await;
    fill_queue(&host, &["a"]);
    wait_until(|| one.queue_ids() == vec!["a".to_owned()]).await;

    let mut one_rx = one.group.subscribe();
    one.group
        .enqueue(&[make_song("b"), make_song("c")], Placement::End);
    wait_until(|| host.group.suggestion_count() == 2).await;
    while let Ok(ev) = one_rx.try_recv() {
        assert!(!matches!(ev, GroupPlaybackEvent::CommandRefused { .. }));
    }
    assert_eq!(host.queue_ids(), vec!["a".to_owned()]);

    host.group.set_mode(GroupMode::Equal);
    wait_until(|| one.group.can_control()).await;
    let q3 = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
    wait_until(|| host.queue_ids() == q3 && one.queue_ids() == q3).await;
    host.controller.play();
    wait_until(|| host.playing("a")).await;

    one.group
        .enqueue(&[make_song("d"), make_song("e")], Placement::AfterCurrent);
    let expected = vec![
        "a".to_owned(),
        "d".to_owned(),
        "e".to_owned(),
        "b".to_owned(),
        "c".to_owned(),
    ];
    wait_until(|| host.queue_ids() == expected && one.queue_ids() == expected).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_host_name_is_not_the_group_name() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let publisher = FakePublisher::new();
    let host = Device::new(
        clock.clone(),
        clock.clone(),
        Vec::new(),
        Some(Arc::clone(&publisher) as Arc<dyn DiscoveryPublisher>),
        None,
        |_| {},
    );
    let one = default_device(&clock, Vec::new());

    assert!(host.group.host("Kitchen", "Alex", GroupMode::Equal, 0));
    one.group.join(
        "127.0.0.1",
        host.group.port(),
        &host.group.join_key(),
        "Sam",
    );
    wait_until(|| one.group.in_group()).await;
    wait_until(|| host.group.state().members.len() == 2).await;

    assert_eq!(host.group.group_name(), Text::from("Kitchen"));
    assert_eq!(publisher.txt().get("name"), Some(&b"Kitchen".to_vec()));
    assert_eq!(host.group.state().members[0].name, Text::from("Alex"));

    fill_queue(&host, &["a"]);
    wait_until(|| host.queue_ids() == vec!["a"] && one.queue_ids() == vec!["a"]).await;
    assert_eq!(host.group.state().queue[0].added_by, Text::from("Alex"));
    wait_until(|| one.group.state().queue[0].added_by == Text::from("Alex")).await;
    assert_eq!(one.group.state().members[0].name, Text::from("Alex"));
    assert_eq!(one.group.group_name(), Text::from("Kitchen"));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_empty_host_name_gets_the_default_name() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = default_device(&clock, Vec::new());
    assert!(host.group.host("Kitchen", "", GroupMode::Equal, 0));
    fill_queue(&host, &["a"]);
    wait_until(|| host.queue_ids() == vec!["a"]).await;
    assert_eq!(host.group.state().queue[0].added_by, Text::from("Host"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_late_joiner_seeks_to_the_group_position() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let c1 = SkewedClock::new(clock.clone(), 12_345_000_000, 0.0);
    let c2 = SkewedClock::new(clock.clone(), -7_654_000_000, 0.0);

    let host = default_device(&clock, Vec::new());
    let one = Device::new(c1, clock.clone(), Vec::new(), None, None, |_| {});
    let late = Device::new(c2, clock.clone(), Vec::new(), None, None, |_| {});

    form_group(&host, &[&one], GroupMode::Equal).await;
    fill_queue(&host, &["a", "b"]);
    wait_until(|| one.queue_ids() == vec!["a", "b"]).await;
    host.group.play();
    wait_until(|| one.playing("a")).await;
    tokio::time::sleep(Duration::from_millis(3000)).await;

    late.group.join(
        "127.0.0.1",
        host.group.port(),
        &host.group.join_key(),
        "Late",
    );
    wait_until(|| late.group.in_group()).await;
    wait_until(|| late.playing("a")).await;
    wait_until(|| late.player.has_next()).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let pts = late.player.audio_pts().expect("pts");
    assert!(pts > 3.0, "pts was {pts}");
    assert!(offset_ms(&clock, &host, &late).abs() < 100.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_that_cannot_play_a_song_stays_silent_and_recovers() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = default_device(&clock, Vec::new());
    let one = default_device(&clock, Vec::new());
    let weak = default_device(&clock, vec!["b".to_owned()]);
    form_group(&host, &[&one, &weak], GroupMode::Equal).await;
    fill_queue(&host, &["a", "b", "c"]);
    let expected = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
    wait_until(|| {
        host.queue_ids() == expected && one.queue_ids() == expected && weak.queue_ids() == expected
    })
    .await;

    let mut weak_rx = weak.group.subscribe();
    let mut one_rx = one.group.subscribe();

    host.group.play();
    wait_until(|| host.playing("a") && one.playing("a") && weak.playing("a")).await;

    host.group.next();
    wait_until(|| host.playing("b") && one.playing("b")).await;
    let skipped = timeout(WAIT, async {
        loop {
            if let Some(GroupPlaybackEvent::SongSkippedLocally { song_id, .. }) =
                weak_rx.recv().await
            {
                return song_id;
            }
        }
    })
    .await
    .expect("skipped");
    assert_eq!(skipped, "b");
    while let Ok(ev) = one_rx.try_recv() {
        assert!(!matches!(ev, GroupPlaybackEvent::SongSkippedLocally { .. }));
    }
    assert!(weak.group.in_group());
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(!weak.controller.is_playing());
    assert!(host.group.in_group());

    host.group.next();
    wait_until(|| host.playing("c") && one.playing("c") && weak.playing("c")).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert!(offset_ms(&clock, &host, &weak).abs() < 100.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_own_queue_waits_aside_and_the_server_queue_is_not_written() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = default_device(&clock, Vec::new());
    let one = default_device(&clock, Vec::new());

    let mut ctrl_rx = host.controller.subscribe();
    let mut group_rx = host.group.subscribe();
    let mut queue_sync = PlayQueueSync::new(PlayQueueSyncTiming {
        save_delay_ms: 80,
        position_interval_ms: 250,
    });
    queue_sync.skip_restore();
    let mut server_saves = 0usize;

    // Own queue writes to server as usual.
    host.controller
        .restore(vec![make_song("d"), make_song("e")], Some(1), 1500);
    host.controller.queue_append(vec![make_song("a")]);
    while let Ok(ev) = ctrl_rx.try_recv() {
        if let ControllerEvent::QueueEvents(qevs) = ev {
            queue_sync.handle_queue_events(&qevs);
        }
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    host.controller.with_queue(|q| {
        queue_sync.on_timer(SyncTimer::Save, q);
        for out in queue_sync.take_output() {
            if matches!(out, SyncOutput::SaveRemote(_)) {
                server_saves += 1;
                queue_sync.on_save_finished(Ok(()), q);
            }
        }
    });
    assert!(server_saves >= 1);
    let saves_before = server_saves;

    // Enter group -> suspend sync.
    form_group(&host, &[&one], GroupMode::Equal).await;
    while let Ok(ev) = group_rx.try_recv() {
        if let GroupPlaybackEvent::InGroupChanged(in_group) = ev {
            queue_sync.set_suspended(in_group);
        }
    }
    assert!(host.queue_ids().is_empty());
    host.group.set_mute(true);
    fill_queue(&host, &["b", "c"]);
    host.group.play();
    wait_until(|| host.playing("b") && one.playing("b")).await;
    host.group.next();
    wait_until(|| host.playing("c")).await;
    while let Ok(ev) = ctrl_rx.try_recv() {
        if let ControllerEvent::QueueEvents(qevs) = ev {
            queue_sync.handle_queue_events(&qevs);
        }
    }
    host.controller.with_queue(|q| {
        queue_sync.on_timer(SyncTimer::Save, q);
        for out in queue_sync.take_output() {
            if matches!(out, SyncOutput::SaveRemote(_)) {
                server_saves += 1;
            }
        }
    });
    assert_eq!(server_saves, saves_before);
    assert_eq!(host.queue_ids(), vec!["b", "c"]);

    // Leave group -> own queue returns, paused at old position.
    host.group.leave();
    while let Ok(ev) = group_rx.try_recv() {
        if let GroupPlaybackEvent::InGroupChanged(in_group) = ev {
            queue_sync.set_suspended(in_group);
        }
    }
    assert!(!host.group.in_group());
    assert!(!host.group.is_muted());
    assert_eq!(host.queue_ids(), vec!["d", "e", "a"]);
    assert_eq!(host.controller.queue_current_index(), Some(1));
    assert!(!host.controller.is_playing());
    assert_eq!(host.controller.position_ms(), 1500);
    // The Rust audio player trait has no stop call, so the controller pauses the player (see the C++ test, which expects Stopped).
    assert_eq!(host.player.state(), SimState::Paused);
    assert!(host.controller.transport_delegate().is_none());

    host.controller.play();
    wait_until(|| host.playing("e")).await;
    host.controller.queue_append(vec![make_song("c")]);
    while let Ok(ev) = ctrl_rx.try_recv() {
        if let ControllerEvent::QueueEvents(qevs) = ev {
            queue_sync.handle_queue_events(&qevs);
        }
    }
    host.controller.with_queue(|q| {
        queue_sync.on_timer(SyncTimer::Save, q);
        for out in queue_sync.take_output() {
            if matches!(out, SyncOutput::SaveRemote(_)) {
                server_saves += 1;
                queue_sync.on_save_finished(Ok(()), q);
            }
        }
    });
    assert!(server_saves > saves_before);
    wait_until(|| !one.group.in_group()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn each_device_begins_the_next_song_without_a_gap_when_a_song_ends() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = default_device(&clock, Vec::new());
    let one = default_device(&clock, Vec::new());

    form_group(&host, &[&one], GroupMode::Equal).await;
    fill_queue(&host, &["a", "b"]);
    wait_until(|| host.queue_ids() == vec!["a", "b"] && one.queue_ids() == vec!["a", "b"]).await;

    host.group.play();
    wait_until(|| host.playing("a") && one.playing("a")).await;

    // The count of the plays is in the test of the core, `each_device_counts_its_own_plays`. Here each device must begin
    // song a, then begin song b without a gap, when song a ends.
    wait_until(|| host.player.began() == vec!["a", "b"] && one.player.began() == vec!["a", "b"])
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn leaving_and_the_end_of_the_session_are_seen_on_the_other_devices() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = default_device(&clock, Vec::new());
    let one = default_device(&clock, Vec::new());
    let two = default_device(&clock, Vec::new());

    one.controller.restore(vec![make_song("e")], Some(0), 0);
    form_group(&host, &[&one, &two], GroupMode::Equal).await;
    assert!(one.queue_ids().is_empty());

    let mut host_rx = host.group.subscribe();
    two.group.leave();
    assert!(!two.group.in_group());
    let left_name = timeout(WAIT, async {
        loop {
            if let Some(GroupPlaybackEvent::MemberLeft(name)) = host_rx.recv().await {
                return name;
            }
        }
    })
    .await
    .expect("memberLeft");
    assert_eq!(left_name, Text::from("Member2"));
    wait_until(|| host.group.member_count() == 2).await;

    let mut one_rx = one.group.subscribe();
    host.group.leave();
    let ended = timeout(WAIT, async {
        loop {
            if let Some(GroupPlaybackEvent::SessionEnded(reason)) = one_rx.recv().await {
                return reason;
            }
        }
    })
    .await
    .expect("sessionEnded");
    assert_eq!(ended, GuestTransportError::SessionEnded);
    assert!(!one.group.in_group());
    assert_eq!(one.queue_ids(), vec!["e"]);
    assert!(!one.controller.is_playing());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_host_announces_the_group_and_the_browser_lists_it() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let publisher = FakePublisher::new();
    let host_backend = FakeBrowserBackend::new();
    let member_backend = FakeBrowserBackend::new();

    let host = Device::new(
        clock.clone(),
        clock.clone(),
        Vec::new(),
        Some(Arc::clone(&publisher) as Arc<dyn DiscoveryPublisher>),
        Some(Arc::clone(&host_backend) as Arc<dyn DiscoveryBrowser>),
        |_| {},
    );
    let other = Device::new(
        clock.clone(),
        clock.clone(),
        Vec::new(),
        None,
        Some(Arc::clone(&member_backend) as Arc<dyn DiscoveryBrowser>),
        |_| {},
    );
    assert!(!publisher.active());

    assert!(host.group.host("Kitchen", "Kitchen", GroupMode::Equal, 0));
    assert!(publisher.active());
    assert_eq!(publisher.port(), host.group.port());
    assert_eq!(publisher.txt().get("name"), Some(&b"Kitchen".to_vec()));

    let other_browser = other.group.browser().expect("browser");
    let host_browser = host.group.browser().expect("browser");
    assert!(!member_backend.running());
    assert!(other.group.start_browsing());
    assert!(member_backend.running());

    let service = DiscoveredService {
        key: publisher.instance(),
        host_name: String::new(),
        addresses: vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        port: publisher.port(),
        txt: publisher.txt(),
    };
    member_backend.add(service.clone());
    assert_eq!(other_browser.len(), 1);
    host_backend.add(service);
    assert_eq!(host_browser.len(), 0);

    other.group.stop_browsing();
    assert!(!member_backend.running());
    assert_eq!(other_browser.len(), 0);

    host.group.leave();
    assert!(!publisher.active());
}

fn member_with_checks(
    clock: &RealClock,
    answers: HashMap<String, SongCheck>,
    asked: Option<Arc<Mutex<Vec<String>>>>,
) -> Device<RealClock> {
    Device::new(
        clock.clone(),
        clock.clone(),
        Vec::new(),
        None,
        None,
        move |config| {
            config.check_song = Some(Arc::new(move |id, _, _, done| {
                if let Some(asked_ref) = &asked {
                    asked_ref
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(id.to_owned());
                }
                done(answers.get(id).copied().unwrap_or(SongCheck::Unknown));
            }));
        },
    )
}

async fn run_probe(
    host: &Device<RealClock>,
    member: &Device<RealClock>,
    song_ids: &[&str],
) -> (usize, usize) {
    assert!(host.group.host("Party", "Party", GroupMode::Equal, 0));
    for id in song_ids {
        host.group.add(&make_song(id), Placement::End);
    }
    wait_until(|| host.group.state().queue.len() == song_ids.len()).await;

    let mut rx = member.group.subscribe();
    member.group.join(
        "127.0.0.1",
        host.group.port(),
        &host.group.join_key(),
        "Sam",
    );
    wait_until(|| member.group.in_group()).await;
    timeout(WAIT, async {
        loop {
            if let Some(GroupPlaybackEvent::ServerProbeFinished { matched, checked }) =
                rx.recv().await
            {
                return (matched, checked);
            }
        }
    })
    .await
    .expect("probe finished")
}

#[tokio::test(flavor = "multi_thread")]
async fn the_probe_counts_matches_and_no_matches() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = default_device(&clock, Vec::new());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut answers = HashMap::new();
    answers.insert("a".to_owned(), SongCheck::Match);
    answers.insert("b".to_owned(), SongCheck::NoMatch);
    answers.insert("c".to_owned(), SongCheck::Match);
    let member = member_with_checks(&clock, answers, Some(Arc::clone(&asked)));
    let (matched, checked) = run_probe(&host, &member, &["a", "b", "c"]).await;
    assert_eq!(matched, 2);
    assert_eq!(checked, 3);
    assert_eq!(
        *asked.lock().unwrap_or_else(|e| e.into_inner()),
        vec!["a", "b", "c"]
    );
    assert!(!GroupPlayback::<RealClock>::suggests_other_server(2, 3));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_answer_is_not_a_checked_song() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = default_device(&clock, Vec::new());
    let mut answers = HashMap::new();
    answers.insert("a".to_owned(), SongCheck::NoMatch);
    answers.insert("b".to_owned(), SongCheck::Unknown);
    let member = member_with_checks(&clock, answers, None);
    let (matched, checked) = run_probe(&host, &member, &["a", "b"]).await;
    assert_eq!(matched, 0);
    assert_eq!(checked, 1);
    assert!(GroupPlayback::<RealClock>::suggests_other_server(0, 1));
}

#[test]
fn the_threshold_is_less_than_half() {
    assert!(!GroupPlayback::<RealClock>::suggests_other_server(0, 0));
    assert!(GroupPlayback::<RealClock>::suggests_other_server(0, 5));
    assert!(GroupPlayback::<RealClock>::suggests_other_server(2, 5));
    assert!(!GroupPlayback::<RealClock>::suggests_other_server(3, 5));
    assert!(!GroupPlayback::<RealClock>::suggests_other_server(1, 2));
    assert!(GroupPlayback::<RealClock>::suggests_other_server(1, 3));
    assert!(!GroupPlayback::<RealClock>::suggests_other_server(5, 5));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_probe_ends_at_the_timeout_and_late_answers_are_dropped() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = default_device(&clock, Vec::new());
    let late_slot: Arc<Mutex<Option<Box<dyn FnOnce(SongCheck) + Send>>>> =
        Arc::new(Mutex::new(None));
    let late_ref = Arc::clone(&late_slot);
    let member = Device::new(
        clock.clone(),
        clock.clone(),
        Vec::new(),
        None,
        None,
        move |config| {
            config.probe_timeout_ms = 200;
            config.check_song = Some(Arc::new(move |id, _, _, done| {
                if id == "a" {
                    done(SongCheck::Match);
                } else {
                    *late_ref.lock().unwrap_or_else(|e| e.into_inner()) = Some(done);
                }
            }));
        },
    );
    let mut rx = member.group.subscribe();
    let (matched, checked) = run_probe(&host, &member, &["a", "b"]).await;
    assert_eq!(matched, 1);
    assert_eq!(checked, 1);
    while let Ok(ev) = rx.try_recv() {
        if matches!(ev, GroupPlaybackEvent::ServerProbeFinished { .. }) {
            break;
        }
    }
    let late = late_slot
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .expect("late cb");
    late(SongCheck::NoMatch);
    tokio::time::sleep(Duration::from_millis(50)).await;
    while let Ok(ev) = rx.try_recv() {
        assert!(!matches!(
            ev,
            GroupPlaybackEvent::ServerProbeFinished { .. }
        ));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn leaving_stops_the_probe() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = default_device(&clock, Vec::new());
    let pending_slot: Arc<Mutex<Option<Box<dyn FnOnce(SongCheck) + Send>>>> =
        Arc::new(Mutex::new(None));
    let pending_ref = Arc::clone(&pending_slot);
    let member = Device::new(
        clock.clone(),
        clock.clone(),
        Vec::new(),
        None,
        None,
        move |config| {
            config.check_song = Some(Arc::new(move |_, _, _, done| {
                *pending_ref.lock().unwrap_or_else(|e| e.into_inner()) = Some(done);
            }));
        },
    );

    assert!(host.group.host("Party", "Party", GroupMode::Equal, 0));
    host.group.add(&make_song("a"), Placement::End);
    wait_until(|| host.group.state().queue.len() == 1).await;

    let mut rx = member.group.subscribe();
    member.group.join(
        "127.0.0.1",
        host.group.port(),
        &host.group.join_key(),
        "Sam",
    );
    wait_until(|| {
        pending_slot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    })
    .await;
    member.group.leave();
    let pending = pending_slot
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .expect("pending");
    pending(SongCheck::Match);
    tokio::time::sleep(Duration::from_millis(200)).await;
    while let Ok(ev) = rx.try_recv() {
        assert!(!matches!(
            ev,
            GroupPlaybackEvent::ServerProbeFinished { .. }
        ));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_without_a_check_function_makes_no_probe() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = default_device(&clock, Vec::new());
    let member = default_device(&clock, Vec::new());

    assert!(host.group.host("Party", "Party", GroupMode::Equal, 0));
    host.group.add(&make_song("a"), Placement::End);
    wait_until(|| host.group.state().queue.len() == 1).await;

    let mut rx = member.group.subscribe();
    member.group.join(
        "127.0.0.1",
        host.group.port(),
        &host.group.join_key(),
        "Sam",
    );
    wait_until(|| member.group.in_group()).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    while let Ok(ev) = rx.try_recv() {
        assert!(!matches!(
            ev,
            GroupPlaybackEvent::ServerProbeFinished { .. }
        ));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_host_gives_library_songs_to_the_probe_when_the_queue_is_empty() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = Device::new(
        clock.clone(),
        clock.clone(),
        Vec::new(),
        None,
        None,
        |config| {
            config.sample_songs = Some(Arc::new(|count| {
                (0..count)
                    .map(|i| SongInfo {
                        song_id: Text::from(format!("lib{i}").as_str()),
                        title: Text::from("T"),
                        artist: Text::from("A"),
                        album: Text::null(),
                        duration_ms: 0,
                    })
                    .collect()
            }));
        },
    );
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut answers = HashMap::new();
    answers.insert("lib0".to_owned(), SongCheck::Match);
    let member = member_with_checks(&clock, answers, Some(Arc::clone(&asked)));
    let (_matched, checked) = run_probe(&host, &member, &[]).await;
    assert_eq!(
        asked.lock().unwrap_or_else(|e| e.into_inner()).len(),
        limits::MAX_PROBE_SAMPLES
    );
    assert_eq!(checked, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_key_fails_the_join_and_the_kick_ends_the_membership() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = default_device(&clock, Vec::new());
    let one = default_device(&clock, Vec::new());
    let two = default_device(&clock, Vec::new());

    one.controller.restore(vec![make_song("e")], Some(0), 0);
    assert!(host.group.host("Party", "Party", GroupMode::Equal, 0));

    let mut one_rx = one.group.subscribe();
    one.group
        .join("127.0.0.1", host.group.port(), "wrong1", "Sam");
    assert!(one.group.is_joining());
    let err = timeout(WAIT, async {
        loop {
            if let Some(GroupPlaybackEvent::JoinFailed(err)) = one_rx.recv().await {
                return err;
            }
        }
    })
    .await
    .expect("joinFailed");
    assert_eq!(err, GuestTransportError::WrongKey);
    assert!(!one.group.in_group());
    assert!(!one.group.is_joining());
    assert_eq!(one.queue_ids(), vec!["e"]);
    assert!(one.controller.transport_delegate().is_none());

    two.group.join(
        "127.0.0.1",
        host.group.port(),
        &host.group.join_key(),
        "Kim",
    );
    wait_until(|| two.group.in_group()).await;

    let mut host_rx = host.group.subscribe();
    let mut two_rx = two.group.subscribe();
    let old_key = host.group.join_key();
    host.group.kick(two.group.self_id());

    let ended = timeout(WAIT, async {
        loop {
            if let Some(GroupPlaybackEvent::SessionEnded(reason)) = two_rx.recv().await {
                return reason;
            }
        }
    })
    .await
    .expect("ended");
    assert_eq!(ended, GuestTransportError::Kicked);
    timeout(WAIT, async {
        loop {
            if let Some(GroupPlaybackEvent::JoinKeyRotated(_)) = host_rx.recv().await {
                break;
            }
        }
    })
    .await
    .expect("rotated");
    assert_ne!(host.group.join_key(), old_key);
    assert!(!two.group.in_group());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_joins_again_after_the_link_was_cut_and_keeps_its_place_in_the_list() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = quick_device(&clock, 20_000);
    let member = quick_device(&clock, 20_000);

    assert!(host.group.host("Party", "Alex", GroupMode::Equal, 0));
    host.group.add(&make_song("a"), Placement::End);
    wait_until(|| host.group.state().queue.len() == 1).await;

    let link = TestLink::new(host.group.port());
    member
        .group
        .join("127.0.0.1", link.port(), &host.group.join_key(), "Sam");
    wait_until(|| member.group.in_group()).await;
    wait_until(|| member.queue_ids() == vec!["a"]).await;

    let mut rx = member.group.subscribe();
    link.cut();
    wait_until(|| member.group.is_reconnecting()).await;
    assert!(member.group.in_group());
    assert_eq!(member.group.group_name(), Text::from("Party"));
    assert_eq!(member.queue_ids(), vec!["a"]);
    assert!(!member.controller.is_playing());
    wait_until(|| host.group.state().members.len() == 1).await;

    link.restore();
    wait_until(|| !member.group.is_reconnecting()).await;
    let mut saw_reconnected = false;
    while let Ok(ev) = rx.try_recv() {
        match ev {
            GroupPlaybackEvent::Reconnected => saw_reconnected = true,
            GroupPlaybackEvent::SessionEnded(_) => panic!("unexpected sessionEnded"),
            _ => {}
        }
    }
    assert!(saw_reconnected);
    assert!(member.group.in_group());
    wait_until(|| host.group.state().members.len() == 2).await;
    assert_eq!(
        host.group.state().members.last().expect("sam").name,
        Text::from("Sam")
    );
    assert_eq!(member.group.state().queue.len(), 1);
    assert_eq!(member.group.group_name(), Text::from("Party"));
    assert_eq!(member.group.state().members[0].name, Text::from("Alex"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_that_gives_up_gets_its_own_queue_back() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = quick_device(&clock, 20_000);
    let member = quick_device(&clock, 300);
    member.controller.restore(vec![make_song("e")], Some(0), 0);

    assert!(host.group.host("Party", "Party", GroupMode::Equal, 0));
    let link = TestLink::new(host.group.port());
    member
        .group
        .join("127.0.0.1", link.port(), &host.group.join_key(), "Sam");
    wait_until(|| member.group.in_group()).await;

    let mut rx = member.group.subscribe();
    link.cut();
    let ended = timeout(WAIT, async {
        loop {
            if let Some(GroupPlaybackEvent::SessionEnded(reason)) = rx.recv().await {
                return reason;
            }
        }
    })
    .await
    .expect("ended");
    assert_eq!(ended, GuestTransportError::ConnectionLost);
    assert!(!member.group.in_group());
    assert!(!member.group.is_reconnecting());
    assert_eq!(member.queue_ids(), vec!["e"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_that_leaves_during_the_new_tries_does_not_come_back() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = quick_device(&clock, 20_000);
    let member = quick_device(&clock, 20_000);

    assert!(host.group.host("Party", "Party", GroupMode::Equal, 0));
    let link = TestLink::new(host.group.port());
    member
        .group
        .join("127.0.0.1", link.port(), &host.group.join_key(), "Sam");
    wait_until(|| member.group.in_group()).await;

    link.cut();
    wait_until(|| member.group.is_reconnecting()).await;
    member.group.leave();
    link.restore();

    assert!(!member.group.in_group());
    assert!(!member.group.is_reconnecting());
    wait_until(|| host.group.state().members.len() == 1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(host.group.state().members.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kicked_member_does_not_try_again() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = quick_device(&clock, 20_000);
    let member = quick_device(&clock, 20_000);

    assert!(host.group.host("Party", "Party", GroupMode::Equal, 0));
    member.group.join(
        "127.0.0.1",
        host.group.port(),
        &host.group.join_key(),
        "Sam",
    );
    wait_until(|| member.group.in_group()).await;

    let mut rx = member.group.subscribe();
    host.group.kick(member.group.self_id());

    let ended = timeout(WAIT, async {
        loop {
            if let Some(GroupPlaybackEvent::SessionEnded(reason)) = rx.recv().await {
                return reason;
            }
        }
    })
    .await
    .expect("ended");
    assert_eq!(ended, GuestTransportError::Kicked);
    tokio::time::sleep(Duration::from_millis(300)).await;
    while let Ok(ev) = rx.try_recv() {
        assert!(!matches!(ev, GroupPlaybackEvent::ReconnectingChanged(_)));
    }
    assert_eq!(host.group.state().members.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_group_that_ended_does_not_get_a_new_try_either() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = quick_device(&clock, 20_000);
    let member = quick_device(&clock, 20_000);

    assert!(host.group.host("Party", "Party", GroupMode::Equal, 0));
    member.group.join(
        "127.0.0.1",
        host.group.port(),
        &host.group.join_key(),
        "Sam",
    );
    wait_until(|| member.group.in_group()).await;

    let mut rx = member.group.subscribe();
    host.group.leave();
    let ended = timeout(WAIT, async {
        loop {
            if let Some(GroupPlaybackEvent::SessionEnded(reason)) = rx.recv().await {
                return reason;
            }
        }
    })
    .await
    .expect("ended");
    assert_eq!(ended, GuestTransportError::SessionEnded);
    while let Ok(ev) = rx.try_recv() {
        assert!(!matches!(ev, GroupPlaybackEvent::ReconnectingChanged(_)));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_does_not_try_again_with_a_key_that_changed() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = quick_device(&clock, 20_000);
    let member = quick_device(&clock, 20_000);
    let other = quick_device(&clock, 20_000);

    assert!(host.group.host("Party", "Party", GroupMode::Equal, 0));
    let link = TestLink::new(host.group.port());
    other.group.join(
        "127.0.0.1",
        host.group.port(),
        &host.group.join_key(),
        "Kim",
    );
    wait_until(|| other.group.in_group()).await;
    member
        .group
        .join("127.0.0.1", link.port(), &host.group.join_key(), "Sam");
    wait_until(|| member.group.in_group()).await;

    let mut rx = member.group.subscribe();
    link.cut();
    wait_until(|| member.group.is_reconnecting()).await;

    host.group.kick(other.group.self_id());
    link.restore();

    let ended = timeout(WAIT, async {
        loop {
            if let Some(GroupPlaybackEvent::SessionEnded(reason)) = rx.recv().await {
                return reason;
            }
        }
    })
    .await
    .expect("ended");
    assert_eq!(ended, GuestTransportError::WrongKey);
    assert!(!member.group.in_group());
    assert!(!member.group.is_reconnecting());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_that_is_silent_loses_no_one_but_the_silent_member() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let host = quick_device(&clock, 20_000);
    let kept = quick_device(&clock, 20_000);
    let lost = quick_device(&clock, 20_000);

    assert!(host.group.host("Party", "Party", GroupMode::Equal, 0));
    let link = TestLink::new(host.group.port());
    kept.group.join(
        "127.0.0.1",
        host.group.port(),
        &host.group.join_key(),
        "Kim",
    );
    wait_until(|| kept.group.in_group()).await;
    lost.group
        .join("127.0.0.1", link.port(), &host.group.join_key(), "Sam");
    wait_until(|| lost.group.in_group()).await;
    wait_until(|| host.group.state().members.len() == 3).await;

    let mut host_rx = host.group.subscribe();
    link.cut();
    let left_name = timeout(WAIT, async {
        loop {
            if let Some(GroupPlaybackEvent::MemberLeft(name)) = host_rx.recv().await {
                return name;
            }
        }
    })
    .await
    .expect("memberLeft");
    assert_eq!(left_name, Text::from("Sam"));
    assert_eq!(host.group.state().members.len(), 2);
    assert!(kept.group.in_group());
    assert!(!kept.group.is_reconnecting());
}

#[tokio::test(flavor = "multi_thread")]
async fn dropping_group_playback_releases_its_controller_reference() {
    let _serial = SERIAL.lock().await;
    let clock = RealClock::new();
    let device = default_device(&clock, Vec::new());
    let controller = Arc::clone(&device.controller);
    assert!(device.group.host("Party", "Party", GroupMode::Equal, 0));
    assert!(Arc::strong_count(&controller) > 3);
    drop(device.group);
    for _ in 0..20 {
        if Arc::strong_count(&controller) == 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    // `controller`, `device.controller`, and `device.player` hold the remaining 3 references.
    assert_eq!(Arc::strong_count(&controller), 3);
}
