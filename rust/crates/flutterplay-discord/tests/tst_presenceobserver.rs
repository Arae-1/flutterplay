// SPDX-License-Identifier: GPL-3.0-or-later
//! The port of tst_presenceobserver.cpp. The C++ test used a real controller on the null audio output. The Rust crate reads the playback
//! through the trait `PlaybackSource`, so the test uses a fake playback that sends the same events as the controller. The Discord side is a
//! fake server on a Unix socket in a temporary folder.
mod common;

use common::{FakeDiscord, WAIT_MS, activity_of, eventually, eventually_eq, is_clear, wait};
use flutterplay_discord::protocol::Frame;
use flutterplay_discord::{
    PlaybackEvent, PlaybackSource, PresenceObserver, PresenceSettings, PresenceStateKind,
    PresenceTimer, State,
};
use flutterplay_types::Song;
use serde_json::{Map, Value};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;
use tokio::sync::mpsc;
use tokio::time::Instant;

const NOW_MS: i64 = 1_700_000_000_000;
const ID: &str = "700000000000000001";

fn song(id: &str, title: &str, artist: &str) -> Song {
    Song {
        id: id.into(),
        title: title.into(),
        artist_name: artist.into(),
        album_name: format!("Album of {id}"),
        duration_ms: 30_000,
        ..Song::default()
    }
}

struct PlaybackState {
    songs: Vec<Song>,
    index: usize,
    playing: bool,
    base_ms: i64,
    since: Instant,
    speed: f64,
    cover_art_url: Option<String>,
}

/// A playback with the events of the controller. The position runs in real time while the playback plays.
struct FakePlayback {
    state: Mutex<PlaybackState>,
    events: mpsc::UnboundedSender<PlaybackEvent>,
}

impl PlaybackSource for FakePlayback {
    fn current_song(&self) -> Option<Song> {
        let state = self.state.lock().unwrap();
        state.songs.get(state.index).cloned()
    }

    fn duration_ms(&self) -> i64 {
        30_000
    }

    fn is_playing(&self) -> bool {
        self.state.lock().unwrap().playing
    }

    fn position_ms(&self) -> i64 {
        let state = self.state.lock().unwrap();
        if state.playing {
            state.base_ms + (state.since.elapsed().as_millis() as f64 * state.speed) as i64
        } else {
            state.base_ms
        }
    }

    fn engine_speed(&self) -> f64 {
        self.state.lock().unwrap().speed
    }

    fn cover_art_url(&self) -> Option<String> {
        self.state.lock().unwrap().cover_art_url.clone()
    }
}

impl FakePlayback {
    fn emit(&self, events: &[PlaybackEvent]) {
        for event in events {
            let _ = self.events.send(*event);
        }
    }

    fn add_songs(&self, count: usize) {
        {
            let mut state = self.state.lock().unwrap();
            for i in 0..count {
                state.songs.push(song(
                    &format!("s{i}"),
                    &format!("Title {i}"),
                    &format!("Artist {i}"),
                ));
            }
        }
        self.emit(&[PlaybackEvent::CurrentSongChanged]);
    }

    fn play(&self) {
        {
            let mut state = self.state.lock().unwrap();
            state.playing = true;
            state.since = Instant::now();
        }
        self.emit(&[
            PlaybackEvent::PlayBegan,
            PlaybackEvent::DurationChanged,
            PlaybackEvent::PlayingChanged,
        ]);
    }

    fn pause(&self) {
        let position = self.position_ms();
        {
            let mut state = self.state.lock().unwrap();
            state.playing = false;
            state.base_ms = position;
        }
        self.emit(&[PlaybackEvent::PlayingChanged]);
    }

    fn resume(&self) {
        {
            let mut state = self.state.lock().unwrap();
            state.playing = true;
            state.since = Instant::now();
        }
        self.emit(&[PlaybackEvent::PlayingChanged]);
    }

    fn seek(&self, ms: i64) {
        {
            let mut state = self.state.lock().unwrap();
            state.base_ms = ms;
            state.since = Instant::now();
        }
        self.emit(&[PlaybackEvent::Seeked]);
    }

    fn set_speed(&self, speed: f64) {
        let position = self.position_ms();
        {
            let mut state = self.state.lock().unwrap();
            state.base_ms = position;
            state.since = Instant::now();
            state.speed = speed;
        }
        self.emit(&[PlaybackEvent::EngineSpeedChanged(speed)]);
    }

    fn next(&self) {
        {
            let mut state = self.state.lock().unwrap();
            state.index += 1;
            state.base_ms = 0;
            state.since = Instant::now();
        }
        self.emit(&[
            PlaybackEvent::CurrentSongChanged,
            PlaybackEvent::DurationChanged,
        ]);
    }

    fn stop(&self) {
        {
            let mut state = self.state.lock().unwrap();
            state.playing = false;
            state.base_ms = 0;
        }
        self.emit(&[PlaybackEvent::PlayEnded, PlaybackEvent::PlayingChanged]);
    }

    /// Load a song paused, as the application does at the start with a restored queue. No play begins.
    fn restore(&self, song: Song, position_ms: i64) {
        {
            let mut state = self.state.lock().unwrap();
            state.songs = vec![song];
            state.index = 0;
            state.playing = false;
            state.base_ms = position_ms;
        }
        self.emit(&[
            PlaybackEvent::CurrentSongChanged,
            PlaybackEvent::DurationChanged,
            PlaybackEvent::Seeked,
        ]);
    }
}

struct Fixture {
    dir: TempDir,
    playback: Arc<FakePlayback>,
    observer: PresenceObserver,
    discord: FakeDiscord,
}

fn make_fixture() -> Fixture {
    let dir = TempDir::new().unwrap();
    let (events, receiver) = mpsc::unbounded_channel();
    let playback = Arc::new(FakePlayback {
        state: Mutex::new(PlaybackState {
            songs: Vec::new(),
            index: 0,
            playing: false,
            base_ms: 0,
            since: Instant::now(),
            speed: 1.0,
            cover_art_url: None,
        }),
        events,
    });
    let observer = PresenceObserver::new(playback.clone(), receiver);
    observer.set_debounce_ms(30);
    observer.set_clock(|| NOW_MS);
    observer
        .client()
        .set_socket_directories(vec![dir.path().to_owned()]);
    observer.client().set_retry_delays_ms(vec![60]);
    observer.client().set_rate_limit(1000, 1000);
    let discord = FakeDiscord::new(dir.path());
    Fixture {
        dir,
        playback,
        observer,
        discord,
    }
}

fn enabled_settings() -> PresenceSettings {
    PresenceSettings {
        enabled: true,
        application_id: ID.into(),
        ..PresenceSettings::default()
    }
}

async fn commands_are(f: &Fixture, count: usize) {
    eventually_eq(WAIT_MS, || f.discord.commands().len(), count).await;
}

fn last_activity(f: &Fixture) -> Map<String, Value> {
    activity_of(f.discord.commands().last().unwrap())
}

fn timestamp(activity: &Map<String, Value>, key: &str) -> i64 {
    activity["timestamps"][key].as_i64().unwrap()
}

#[tokio::test]
async fn off_by_default_nothing_connects() {
    let mut f = make_fixture();
    f.discord.listen();
    f.playback.add_songs(2);
    f.playback.play();
    eventually(WAIT_MS, "the position moves", || {
        f.playback.position_ms() > 200
    })
    .await;
    f.playback.pause();
    f.playback.seek(5000);
    wait(300).await;
    assert_eq!(f.observer.client().state(), State::Stopped);
    assert_eq!(f.discord.connection_count(), 0);
}

#[tokio::test]
async fn enabled_without_a_valid_id_nothing_connects() {
    let mut f = make_fixture();
    f.discord.listen();
    for id in ["", "abc", "123"] {
        f.observer.set_settings(PresenceSettings {
            application_id: id.into(),
            ..enabled_settings()
        });
    }
    f.playback.add_songs(2);
    f.playback.play();
    wait(300).await;
    assert_eq!(f.observer.client().state(), State::Stopped);
    assert_eq!(f.discord.connection_count(), 0);
}

#[tokio::test]
async fn discord_not_running_is_quiet_while_playing() {
    let mut f = make_fixture(); // The fake server does not listen.
    f.observer.set_settings(enabled_settings());
    f.playback.add_songs(2);
    f.playback.play();
    eventually(WAIT_MS, "the position moves", || {
        f.playback.position_ms() > 200
    })
    .await;
    eventually_eq(WAIT_MS, || f.observer.client().state(), State::NotFound).await;
    // Discord starts later: the activity of the song that plays goes out.
    f.discord.listen();
    commands_are(&f, 1).await;
    assert_eq!(last_activity(&f)["details"].as_str(), Some("Title 0"));
}

#[tokio::test]
async fn playing_shows_song_type_and_timer() {
    let mut f = make_fixture();
    f.discord.listen();
    f.observer.set_settings(enabled_settings());
    f.playback.add_songs(2);
    f.playback.play();
    commands_are(&f, 1).await;
    let activity = last_activity(&f);
    assert_eq!(activity["type"].as_i64(), Some(2));
    assert_eq!(activity["details"].as_str(), Some("Title 0"));
    assert_eq!(activity["state"].as_str(), Some("Artist 0"));
    assert_eq!(
        activity["assets"]["large_text"].as_str(),
        Some("Album of s0")
    );
    let start = timestamp(&activity, "start");
    assert!((NOW_MS / 1000 - 5..=NOW_MS / 1000).contains(&start));
}

#[tokio::test]
async fn pause_shows_paused_with_no_timer_and_resume_brings_the_timer_back() {
    let mut f = make_fixture();
    f.discord.listen();
    f.observer.set_settings(enabled_settings());
    f.playback.add_songs(2);
    f.playback.play();
    commands_are(&f, 1).await;
    f.playback.pause();
    commands_are(&f, 2).await;
    let mut activity = last_activity(&f);
    assert_eq!(activity["state"].as_str(), Some("Paused \u{00B7} Artist 0"));
    assert!(!activity.contains_key("timestamps"));
    f.playback.resume();
    commands_are(&f, 3).await;
    activity = last_activity(&f);
    assert_eq!(activity["state"].as_str(), Some("Artist 0"));
    assert!(activity.contains_key("timestamps"));
}

#[tokio::test]
async fn seek_moves_the_timestamps() {
    let mut f = make_fixture();
    f.discord.listen();
    f.observer.set_settings(enabled_settings());
    f.playback.add_songs(2);
    f.playback.play();
    commands_are(&f, 1).await;
    f.playback.seek(20_000);
    commands_are(&f, 2).await;
    let start = timestamp(&last_activity(&f), "start");
    let delta = start - NOW_MS / 1000;
    assert!((-22..=-19).contains(&delta), "{delta}");
}

#[tokio::test]
async fn seek_burst_gives_one_update() {
    let mut f = make_fixture();
    f.discord.listen();
    f.observer.set_settings(enabled_settings());
    f.playback.add_songs(2);
    f.playback.play();
    commands_are(&f, 1).await;
    for i in 1..=15 {
        f.playback.seek(i * 1000);
    }
    commands_are(&f, 2).await;
    wait(200).await;
    assert_eq!(f.discord.commands().len(), 2);
}

#[tokio::test]
async fn double_speed_changes_the_length_of_the_bar() {
    let mut f = make_fixture();
    f.discord.listen();
    f.observer.set_settings(PresenceSettings {
        timer: PresenceTimer::Bar,
        ..enabled_settings()
    });
    f.playback.add_songs(2);
    f.playback.play();
    commands_are(&f, 1).await;
    let mut activity = last_activity(&f);
    assert!((timestamp(&activity, "end") - timestamp(&activity, "start") - 30).abs() <= 1);
    f.playback.set_speed(2.0);
    commands_are(&f, 2).await;
    activity = last_activity(&f);
    assert!((timestamp(&activity, "end") - timestamp(&activity, "start") - 15).abs() <= 1);
}

#[tokio::test]
async fn next_song_changes_the_text() {
    let mut f = make_fixture();
    f.discord.listen();
    f.observer.set_settings(enabled_settings());
    f.playback.add_songs(2);
    f.playback.play();
    commands_are(&f, 1).await;
    f.playback.next();
    commands_are(&f, 2).await;
    assert_eq!(last_activity(&f)["details"].as_str(), Some("Title 1"));
}

#[tokio::test]
async fn stop_clears_the_activity() {
    let mut f = make_fixture();
    f.discord.listen();
    f.observer.set_settings(enabled_settings());
    f.playback.add_songs(2);
    f.playback.play();
    commands_are(&f, 1).await;
    f.playback.stop();
    commands_are(&f, 2).await;
    assert!(is_clear(f.discord.commands().last().unwrap()));
    assert_eq!(f.observer.current_state().kind, PresenceStateKind::Stopped);
}

#[tokio::test]
async fn loaded_paused_queue_shows_nothing() {
    let mut f = make_fixture();
    f.discord.listen();
    f.observer.set_settings(enabled_settings());
    f.playback
        .restore(song("s0", "Title 0", "Artist 0"), 10_000);
    eventually_eq(WAIT_MS, || f.observer.client().state(), State::Connected).await;
    wait(300).await;
    assert!(f.discord.commands().is_empty());
    assert_eq!(f.observer.current_state().kind, PresenceStateKind::Stopped);
}

#[tokio::test]
async fn switching_off_clears_and_disconnects() {
    let mut f = make_fixture();
    f.discord.listen();
    f.observer.set_settings(enabled_settings());
    f.playback.add_songs(2);
    f.playback.play();
    commands_are(&f, 1).await;
    f.observer.set_settings(PresenceSettings {
        enabled: false,
        ..enabled_settings()
    });
    eventually_eq(WAIT_MS, || f.observer.client().state(), State::Stopped).await;
    commands_are(&f, 2).await;
    assert!(is_clear(f.discord.commands().last().unwrap()));
    f.playback.pause();
    f.playback.resume();
    wait(300).await;
    assert_eq!(f.discord.commands().len(), 2);
    assert_eq!(f.discord.connection_count(), 1);
}

#[tokio::test]
async fn shutdown_clears_the_activity_at_once() {
    let mut f = make_fixture();
    f.discord.listen();
    f.observer.set_settings(enabled_settings());
    f.playback.add_songs(2);
    f.playback.play();
    commands_are(&f, 1).await;
    f.observer.shutdown().await;
    assert_eq!(f.observer.client().state(), State::Stopped);
    commands_are(&f, 2).await;
    assert!(is_clear(f.discord.commands().last().unwrap()));
}

#[tokio::test]
async fn changed_template_updates_the_activity() {
    let mut f = make_fixture();
    f.discord.listen();
    let mut settings = enabled_settings();
    f.observer.set_settings(settings.clone());
    f.playback.add_songs(2);
    f.playback.play();
    commands_are(&f, 1).await;
    settings.playing.details = "Now: {title} ({speed})".into();
    f.observer.set_settings(settings);
    commands_are(&f, 2).await;
    assert_eq!(
        last_activity(&f)["details"].as_str(),
        Some("Now: Title 0 (1x)")
    );
    assert_eq!(f.discord.connection_count(), 1);
}

#[tokio::test]
async fn sent_data_holds_no_address() {
    let mut f = make_fixture();
    f.discord.listen();
    f.observer.set_settings(PresenceSettings {
        small_image_key: "pause".into(),
        ..enabled_settings()
    });
    f.playback.add_songs(2);
    f.playback.play();
    commands_are(&f, 1).await;
    f.playback.pause();
    commands_are(&f, 2).await;
    let folder = f.dir.path().to_string_lossy().into_owned();
    for Frame { payload, .. } in f.discord.frames() {
        let text = String::from_utf8_lossy(&payload);
        assert!(!text.contains("://"));
        assert!(!text.contains(&folder));
    }
}

#[tokio::test]
async fn cover_art_changed_updates_the_activity_large_image() {
    let mut f = make_fixture();
    f.discord.listen();
    f.observer.set_settings(enabled_settings());
    f.playback.add_songs(1);
    f.playback.play();
    commands_are(&f, 1).await;
    assert_eq!(
        last_activity(&f)["assets"]["large_image"].as_str(),
        Some("flutterplay")
    );

    let url = "https://coverartarchive.org/release-group/b1392450-e666-3926-a536-22c65f834433/front-500";
    f.playback.state.lock().unwrap().cover_art_url = Some(url.into());
    f.playback.emit(&[PlaybackEvent::CoverArtChanged]);
    commands_are(&f, 2).await;
    assert_eq!(
        last_activity(&f)["assets"]["large_image"].as_str(),
        Some(url)
    );
}
