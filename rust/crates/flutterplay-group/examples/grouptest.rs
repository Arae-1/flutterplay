// SPDX-License-Identifier: GPL-3.0-or-later
//! Rust role for the cross test with the C++ tool `flutterplay-grouptest` (`src/group/tools/grouptest.cpp`).
//!
//! The tool runs ONE role of a group in this process, on the real network. It uses the real
//! group code of this crate and a simulated audio player (the position follows a monotonic clock).
//! The log lines and the exit codes are the lines and codes of the C++ tool, so that
//! `src/group/tools/groupsync_analyze.py` reads the logs of both tools:
//!
//! - `T <ns> <role> audio-pts <seconds>`: `<ns>` is CLOCK_REALTIME in nanoseconds.
//! - `T <ns> <role> event <text>`.
//! - The host prints `JOIN key=<key> address=<address>:<port>` when it listens.
//! - Exit codes: 0 ok, 2 wrong arguments, 3 the join failed or the group did not form, 4 the connection was lost.
//!
//! Usage: `grouptest host|member [options]`. The options are `--name`, `--port`, `--advertise`, `--address`,
//! `--key`, `--duration`, `--wait-members`, `--queue`, `--seek-at`, `--pause-at`, `--resume-at`, `--interval`,
//! `--timeout`, `--max-seconds`, and `--log`. The tool has no `--server` and no `--trace`: the player makes no audio.

use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use flutterplay_group::{
    AudioPlayerController, GroupMode, GroupPlayback, GroupPlaybackConfig, GroupPlaybackEvent,
    GuestTransportError, Placement, PlaybackControl, SongInfo,
};
use flutterplay_group_sync::Clock;
use flutterplay_platform::{
    AudioPlayer, EngineState, EqSettings, LoadRequest, PlayerCaps, PlayerEvents, PositionSample,
};
use flutterplay_types::Song;

const EXIT_USAGE: u8 = 2;
const EXIT_JOIN_FAILED: u8 = 3;
const EXIT_CONNECTION_LOST: u8 = 4;
const SONG_ID: &str = "s0-0-0";

#[derive(Clone)]
struct MonotonicClock(Arc<Instant>);

impl Clock for MonotonicClock {
    fn now_ns(&self) -> i64 {
        i64::try_from(self.0.elapsed().as_nanos()).unwrap_or(i64::MAX)
    }
}

fn wall_clock_ns() -> i64 {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since_epoch.as_nanos()).unwrap_or(i64::MAX)
}

struct SimInner {
    playing: bool,
    loaded: bool,
    speed: f64,
    /// The position at `since`, in microseconds.
    base_us: f64,
    since: Instant,
    events: Option<Arc<dyn PlayerEvents>>,
}

impl SimInner {
    fn position_us(&self) -> f64 {
        if self.playing {
            self.base_us + self.since.elapsed().as_secs_f64() * 1e6 * self.speed
        } else {
            self.base_us
        }
    }

    fn rebase(&mut self) {
        self.base_us = self.position_us();
        self.since = Instant::now();
    }
}

/// An audio player without audio. The position runs with the speed, and it sends a sample every 10 ms.
struct SimPlayer {
    inner: Mutex<SimInner>,
    clock: MonotonicClock,
}

impl SimPlayer {
    fn new(clock: MonotonicClock) -> Arc<Self> {
        let player = Arc::new(Self {
            inner: Mutex::new(SimInner {
                playing: false,
                loaded: false,
                speed: 1.0,
                base_us: 0.0,
                since: Instant::now(),
                events: None,
            }),
            clock,
        });
        let weak = Arc::downgrade(&player);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(10));
            while let Some(player) = weak.upgrade() {
                interval.tick().await;
                let sample = player.sample();
                let events = player.lock().events.clone();
                if let (Some(events), Some(sample)) = (events, sample) {
                    events.position(sample);
                }
            }
        });
        player
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, SimInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn sample(&self) -> Option<PositionSample> {
        let guard = self.lock();
        guard.loaded.then(|| PositionSample {
            media_us: guard.position_us() as i64,
            clock_ns: self.clock.now_ns(),
        })
    }

    fn set_events(&self, events: Arc<dyn PlayerEvents>) {
        self.lock().events = Some(events);
    }

    /// The position in seconds, read now.
    fn audio_pts(&self) -> Option<f64> {
        let guard = self.lock();
        guard.loaded.then(|| guard.position_us() / 1e6)
    }

    fn report(&self) {
        let sample = self.sample();
        let events = self.lock().events.clone();
        if let (Some(events), Some(sample)) = (events, sample) {
            events.state(EngineState::Ready);
            events.position(sample);
        }
    }
}

impl AudioPlayer for SimPlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps {
            exact_position: true,
            ..PlayerCaps::default()
        }
    }

    fn load(&self, req: LoadRequest) {
        {
            let mut guard = self.lock();
            guard.loaded = true;
            guard.playing = !req.start_paused;
            guard.base_us = req.start_position_ms as f64 * 1000.0;
            guard.since = Instant::now();
        }
        self.report();
    }

    fn set_paused(&self, paused: bool) {
        {
            let mut guard = self.lock();
            guard.rebase();
            guard.playing = !paused;
        }
        self.report();
    }

    fn seek(&self, position_ms: u64) {
        {
            let mut guard = self.lock();
            guard.base_us = position_ms as f64 * 1000.0;
            guard.since = Instant::now();
        }
        self.report();
    }

    fn set_speed(&self, speed: f64) {
        let mut guard = self.lock();
        guard.rebase();
        guard.speed = speed;
    }

    fn set_volume(&self, _volume: f32) {}
    fn set_equalizer(&self, _eq: Option<EqSettings>) {}
}

struct Settings {
    is_host: bool,
    name: String,
    port: u16,
    advertise: String,
    address: String,
    key: String,
    duration_s: u64,
    wait_members: usize,
    queued_before: usize,
    interval_ms: u64,
    timeout_s: u64,
    max_s: u64,
    log_path: Option<String>,
    seeks: Vec<(u64, i64)>,
    pauses: Vec<u64>,
    resumes: Vec<u64>,
}

fn parse_settings(args: &[String]) -> Result<Settings, String> {
    let mode = args.first().map(String::as_str);
    if mode != Some("host") && mode != Some("member") {
        return Err("The mode must be host or member.".to_owned());
    }
    let mut values: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut rest = args[1..].iter();
    while let Some(option) = rest.next() {
        let Some(name) = option.strip_prefix("--") else {
            return Err(format!("Unknown argument {option}."));
        };
        let value = rest
            .next()
            .ok_or_else(|| format!("The option --{name} needs a value."))?;
        values.entry(name).or_default().push(value);
    }
    let text = |name: &str| values.get(name).and_then(|v| v.last().copied());
    let number = |name: &str, default: u64| -> Result<u64, String> {
        text(name).map_or(Ok(default), |v| {
            v.parse()
                .map_err(|_| format!("Wrong value for --{name}: {v}"))
        })
    };
    let is_host = mode == Some("host");
    let mut settings = Settings {
        is_host,
        name: text("name").map_or_else(
            || if is_host { "Host" } else { "Member" }.to_owned(),
            str::to_owned,
        ),
        port: u16::try_from(number("port", 0)?)
            .map_err(|_| "Wrong value for --port.".to_owned())?,
        advertise: text("advertise").unwrap_or_default().to_owned(),
        address: String::new(),
        key: text("key").unwrap_or_default().to_owned(),
        duration_s: number("duration", 30)?,
        wait_members: number("wait-members", 1)? as usize,
        queued_before: number("queue", 0)? as usize,
        interval_ms: number("interval", 250)?,
        timeout_s: number("timeout", 60)?,
        max_s: number("max-seconds", 300)?,
        log_path: text("log").map(str::to_owned),
        seeks: Vec::new(),
        pauses: Vec::new(),
        resumes: Vec::new(),
    };
    if settings.interval_ms < 10 {
        return Err("--interval must be 10 or more.".to_owned());
    }
    let seconds = |v: &str| v.parse::<u64>().map_err(|_| format!("Wrong value: {v}"));
    if is_host {
        for value in values.get("seek-at").into_iter().flatten() {
            let (at, position) = value
                .split_once(':')
                .ok_or_else(|| format!("Wrong value for --seek-at: {value}"))?;
            let position: f64 = position
                .parse()
                .map_err(|_| format!("Wrong value for --seek-at: {value}"))?;
            if position < 0.0 {
                return Err(format!("Wrong value for --seek-at: {value}"));
            }
            settings
                .seeks
                .push((seconds(at)?, (position * 1000.0) as i64));
        }
        for value in values.get("pause-at").into_iter().flatten() {
            settings.pauses.push(seconds(value)?);
        }
        for value in values.get("resume-at").into_iter().flatten() {
            settings.resumes.push(seconds(value)?);
        }
    } else {
        let target = text("address").unwrap_or_default();
        let (host, port) = target.rsplit_once(':').unwrap_or(("", "0"));
        settings.address = host.to_owned();
        settings.port = port.parse().unwrap_or(0);
        if settings.address.is_empty() || settings.port == 0 || settings.key.is_empty() {
            return Err("A member needs --address HOST:PORT and --key.".to_owned());
        }
    }
    Ok(settings)
}

/// The first IPv4 address of this machine that is not a loopback address. Without one, the loopback address.
fn default_address() -> String {
    // A UDP connect sends no packet. It only selects the route and the local address.
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|socket| {
            socket.connect("192.0.2.1:9")?;
            socket.local_addr()
        })
        .map(|addr| addr.ip())
        .ok()
        .filter(|ip| matches!(ip, IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_unspecified()))
        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
        .to_string()
}

fn make_song(index: usize) -> Song {
    Song {
        id: if index == 0 {
            SONG_ID.to_owned()
        } else {
            format!("s0-0-{index}")
        },
        title: format!("Test tone {index} \u{e5}\u{df}\u{4e2d}\u{6587} \u{1F3B5}"),
        artist_name: "grouptest".to_owned(),
        album_name: if index.is_multiple_of(2) {
            "grouptest".to_owned()
        } else {
            String::new()
        },
        duration_ms: 3_600_000 + index as i64 * 1_000,
        ..Song::default()
    }
}

struct Tool {
    settings: Settings,
    role: &'static str,
    player: Arc<SimPlayer>,
    group: Arc<GroupPlayback<MonotonicClock>>,
    log: Mutex<Option<File>>,
    exit: tokio::sync::mpsc::UnboundedSender<u8>,
    finished: Mutex<bool>,
}

impl Tool {
    fn write(&self, line: &str) {
        let mut log = self.log.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(file) = log.as_mut() {
            let _ = writeln!(file, "{line}");
            let _ = file.flush();
        } else {
            println!("{line}");
        }
    }

    fn event(&self, text: &str) {
        self.write(&format!("T {} {} event {text}", wall_clock_ns(), self.role));
    }

    fn sample(&self) {
        if let Some(pts) = self.player.audio_pts() {
            self.write(&format!(
                "T {} {} audio-pts {pts:.6}",
                wall_clock_ns(),
                self.role
            ));
        }
    }

    fn finish(&self, code: u8) {
        {
            let mut finished = self.finished.lock().unwrap_or_else(|e| e.into_inner());
            if *finished {
                return;
            }
            *finished = true;
        }
        self.event(&format!("exit {code}"));
        self.group.leave();
        let _ = self.exit.send(code);
    }

    fn add_songs(&self, count: usize) {
        for index in 0..count {
            self.group.add(&make_song(index), Placement::End);
        }
    }

    fn schedule(self: &Arc<Self>, seconds: u64, action: impl FnOnce(&Tool) + Send + 'static) {
        let tool = Arc::clone(self);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(seconds)).await;
            action(&tool);
        });
    }

    fn start_script(self: &Arc<Self>) {
        self.event("script-start");
        if self.settings.queued_before == 0 {
            self.add_songs(1);
            self.group.play();
        }
        for &(seconds, seek_ms) in &self.settings.seeks {
            self.schedule(seconds, move |tool| {
                tool.event(&format!("action seek {seek_ms}"));
                tool.group.seek(seek_ms);
            });
        }
        for &seconds in &self.settings.pauses {
            self.schedule(seconds, |tool| {
                tool.event("action pause");
                tool.group.pause();
            });
        }
        for &seconds in &self.settings.resumes {
            self.schedule(seconds, |tool| {
                tool.event("action resume");
                tool.group.play();
            });
        }
        self.schedule(self.settings.duration_s, |tool| tool.finish(0));
    }

    fn run_host(self: &Arc<Self>) {
        if !self.group.host(
            &self.settings.name,
            &self.settings.name,
            GroupMode::Equal,
            self.settings.port,
        ) {
            eprintln!("Cannot listen on the port {}", self.settings.port);
            let _ = self.exit.send(EXIT_JOIN_FAILED);
            return;
        }
        let address = if self.settings.advertise.is_empty() {
            default_address()
        } else {
            self.settings.advertise.clone()
        };
        println!(
            "JOIN key={} address={address}:{}",
            self.group.join_key(),
            self.group.port()
        );
        self.event(&format!("listening port {}", self.group.port()));
        if self.settings.queued_before > 0 {
            self.add_songs(self.settings.queued_before);
            self.group.play();
        }
        let tool = Arc::clone(self);
        tokio::spawn(async move {
            let deadline = Instant::now() + Duration::from_secs(tool.settings.timeout_s);
            loop {
                if tool.group.state().members.len() > tool.settings.wait_members {
                    tool.start_script();
                    return;
                }
                if Instant::now() >= deadline {
                    tool.event("error members-missing");
                    tool.finish(EXIT_JOIN_FAILED);
                    return;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        });
    }

    fn run_member(self: &Arc<Self>) {
        let mut events = self.group.subscribe();
        let tool = Arc::clone(self);
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                match event {
                    GroupPlaybackEvent::InGroupChanged(true) => tool.event("joined"),
                    GroupPlaybackEvent::JoinFailed(reason) => {
                        tool.event(&format!("error join-failed {reason:?}"));
                        tool.finish(EXIT_JOIN_FAILED);
                    }
                    GroupPlaybackEvent::SessionEnded(reason) => {
                        tool.event(&format!("session-ended {reason:?}"));
                        tool.finish(if reason == GuestTransportError::SessionEnded {
                            0
                        } else {
                            EXIT_CONNECTION_LOST
                        });
                    }
                    _ => {}
                }
            }
        });
        self.event(&format!(
            "joining {}:{}",
            self.settings.address, self.settings.port
        ));
        self.group.join(
            &self.settings.address,
            self.settings.port,
            &self.settings.key,
            &self.settings.name,
        );
        self.schedule(self.settings.timeout_s, |tool| {
            if !tool.group.in_group() {
                tool.event("error join-timeout");
                tool.finish(EXIT_JOIN_FAILED);
            }
        });
        self.schedule(self.settings.max_s, |tool| tool.finish(0));
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let settings = match parse_settings(&args) {
        Ok(settings) => settings,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let log = match &settings.log_path {
        Some(path) => match File::create(path) {
            Ok(file) => Some(file),
            Err(error) => {
                eprintln!("Cannot write {path}: {error}");
                return ExitCode::from(EXIT_JOIN_FAILED);
            }
        },
        None => None,
    };

    let clock = MonotonicClock(Arc::new(Instant::now()));
    let player = SimPlayer::new(clock.clone());
    let controller = AudioPlayerController::new(Arc::clone(&player) as Arc<dyn AudioPlayer>);
    player.set_events(Arc::clone(&controller) as Arc<dyn PlayerEvents>);
    controller.set_stream_url_provider(Some(Arc::new(|song: &Song| {
        format!("file:///{}.wav", song.id)
    })));
    let mut config = GroupPlaybackConfig::with_clock(clock);
    config.song_resolver = Some(Arc::new(|info: &SongInfo| Song {
        id: info.song_id.to_string_lossy(),
        title: info.title.to_string_lossy(),
        artist_name: info.artist.to_string_lossy(),
        album_name: info.album.to_string_lossy(),
        duration_ms: 3_600_000,
        ..Song::default()
    }));
    let group = Arc::new(GroupPlayback::new(
        Arc::clone(&controller) as Arc<dyn PlaybackControl>,
        config,
    ));

    let (exit, mut exit_rx) = tokio::sync::mpsc::unbounded_channel();
    let tool = Arc::new(Tool {
        role: if settings.is_host { "host" } else { "member" },
        settings,
        player,
        group,
        log: Mutex::new(log),
        exit,
        finished: Mutex::new(false),
    });
    let sampler = Arc::clone(&tool);
    tokio::spawn(async move {
        let mut interval =
            tokio::time::interval(Duration::from_millis(sampler.settings.interval_ms));
        loop {
            interval.tick().await;
            sampler.sample();
        }
    });
    if tool.settings.is_host {
        tool.run_host();
    } else {
        tool.run_member();
    }
    let code = exit_rx.recv().await.unwrap_or(0);
    // A short pause lets the leave message reach the other side.
    tokio::time::sleep(Duration::from_millis(500)).await;
    ExitCode::from(code)
}
