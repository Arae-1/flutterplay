// SPDX-License-Identifier: GPL-3.0-or-later
//! Test of `MprisService` on a private `dbus-daemon`.
//! A fake client reads and sets properties and calls methods.
//! A fake core records the commands.
//! The test never touches the session bus.
//!
//! The runtime has one thread. The worker of the service runs only when the test waits.
//! So the updates that the test makes without a wait give one signal.

use std::collections::HashMap;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use flutterplay_platform::{
    MediaCommand, MediaControls, MediaMetadata, MediaPlaybackState, MediaRepeatMode, MediaState,
};
use flutterplay_platform_linux::mpris::{
    MprisConfig, MprisError, MprisService, NO_TRACK_PATH, OBJECT_PATH, initial_state,
};
use futures_util::StreamExt;
use zbus::message::Type;
use zbus::{Connection, MatchRule, MessageStream, OwnedVariant, Variant};

const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const SERVICE: &str = "org.mpris.MediaPlayer2.testapp";

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start_daemon(dir: &Path) -> (Daemon, String) {
    let socket = dir.join("bus");
    let config = dir.join("bus.conf");
    std::fs::write(
        &config,
        format!(
            "<busconfig><type>session</type><listen>unix:path={}</listen><auth>EXTERNAL</auth>\
             <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
             <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
            socket.display()
        ),
    )
    .unwrap();
    let daemon = Daemon(
        Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .arg("--nofork")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("dbus-daemon must be installed"),
    );
    for _ in 0..200 {
        if socket.exists() {
            return (daemon, format!("unix:path={}", socket.display()));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("dbus-daemon did not create its socket");
}

async fn connect(address: &str) -> Connection {
    zbus::connection::Builder::address(address)
        .build()
        .await
        .unwrap()
}

fn config() -> MprisConfig {
    MprisConfig {
        app_name: "testapp".to_owned(),
        identity: "testapp".to_owned(),
        desktop_entry: "org.example.testapp".to_owned(),
        track_path_prefix: "/org/example/testapp/track".to_owned(),
    }
}

type Changes = Arc<Mutex<Vec<(String, HashMap<String, OwnedVariant>)>>>;

struct Fixture {
    _daemon: Daemon,
    dir: tempfile::TempDir,
    address: String,
    _connection: Connection,
    service: Arc<MprisService>,
    commands: Arc<Mutex<Vec<MediaCommand>>>,
    client: Connection,
    notices: Changes,
    seeks: Arc<Mutex<Vec<i64>>>,
}

async fn collect(client: &Connection, member: &'static str) -> MessageStream {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .path(OBJECT_PATH)
        .interface(if member == "Seeked" {
            PLAYER
        } else {
            PROPERTIES
        })
        .member(member)
        .build()
        .unwrap();
    MessageStream::for_match_rule(rule, client, None)
        .await
        .unwrap()
}

async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let (daemon, address) = start_daemon(dir.path());
    let connection = connect(&address).await;
    let service = Arc::new(
        MprisService::start(&connection, config(), initial_state())
            .await
            .unwrap(),
    );
    let commands = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&commands);
    service.set_command_handler(Some(Arc::new(move |c| sink.lock().unwrap().push(c))));
    let client = connect(&address).await;

    let notices = Changes::default();
    let mut stream = collect(&client, "PropertiesChanged").await;
    let sink = Arc::clone(&notices);
    tokio::spawn(async move {
        while let Some(Ok(message)) = stream.next().await {
            if let Ok((interface, changed, _)) =
                message
                    .body()
                    .deserialize::<(String, HashMap<String, OwnedVariant>, Vec<String>)>()
            {
                sink.lock().unwrap().push((interface, changed));
            }
        }
    });
    let seeks = Arc::new(Mutex::new(Vec::new()));
    let mut stream = collect(&client, "Seeked").await;
    let sink = Arc::clone(&seeks);
    tokio::spawn(async move {
        while let Some(Ok(message)) = stream.next().await {
            if let Ok(position) = message.body().deserialize::<i64>() {
                sink.lock().unwrap().push(position);
            }
        }
    });
    Fixture {
        _daemon: daemon,
        dir,
        address,
        _connection: connection,
        service,
        commands,
        client,
        notices,
        seeks,
    }
}

impl Fixture {
    async fn call(
        &self,
        interface: &str,
        method: &str,
        body: &(impl zbus::export::serde::Serialize + zbus::zvariant::DynamicType),
    ) -> zbus::Result<zbus::Message> {
        self.client
            .call_method(Some(SERVICE), OBJECT_PATH, Some(interface), method, body)
            .await
    }

    async fn get_value(&self, interface: &str, name: &str) -> OwnedVariant {
        let reply = self
            .call(PROPERTIES, "Get", &(interface, name))
            .await
            .unwrap();
        reply.body().deserialize::<OwnedVariant>().unwrap()
    }

    async fn get<T: TryFrom<OwnedVariant>>(&self, interface: &str, name: &str) -> T
    where
        T::Error: std::fmt::Debug,
    {
        T::try_from(self.get_value(interface, name).await).unwrap()
    }

    async fn metadata(&self) -> HashMap<String, OwnedVariant> {
        self.get(PLAYER, "Metadata").await
    }

    async fn set(&self, name: &str, value: Variant<'_>) -> zbus::Result<zbus::Message> {
        self.call(PROPERTIES, "Set", &(PLAYER, name, value)).await
    }

    /// Wait until the condition holds.
    async fn until(&self, condition: impl Fn() -> bool) {
        for _ in 0..200 {
            if condition() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("the condition did not hold in 5 seconds");
    }

    /// Wait so that a signal that would come has come.
    async fn settle(&self) {
        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    fn take_commands(&self) -> Vec<MediaCommand> {
        std::mem::take(&mut *self.commands.lock().unwrap())
    }

    fn take_notices(&self) -> Vec<HashMap<String, OwnedVariant>> {
        std::mem::take(&mut *self.notices.lock().unwrap())
            .into_iter()
            .map(|(_, c)| c)
            .collect()
    }
}

fn meta(id: &str, title: &str) -> MediaMetadata {
    MediaMetadata {
        track_id: id.to_owned(),
        title: title.to_owned(),
        duration_ms: 20_000,
        ..Default::default()
    }
}

fn with_song(id: &str, title: &str) -> MediaState {
    MediaState {
        playback: MediaPlaybackState::Paused,
        can_play: true,
        can_pause: true,
        can_seek: true,
        can_go_previous: true,
        can_go_next: true,
        metadata: Some(meta(id, title)),
        ..initial_state()
    }
}

fn track_path(id: &str) -> String {
    config().track_path(id)
}

#[tokio::test]
async fn the_root_interface_describes_the_application() {
    let f = fixture().await;
    assert_eq!(f.get::<String>(ROOT, "Identity").await, "testapp");
    assert_eq!(
        f.get::<String>(ROOT, "DesktopEntry").await,
        "org.example.testapp"
    );
    assert!(!f.get::<bool>(ROOT, "HasTrackList").await);
    assert!(f.get::<bool>(ROOT, "CanQuit").await);
    assert!(f.get::<bool>(ROOT, "CanRaise").await);
    assert!(
        f.get::<Vec<String>>(ROOT, "SupportedUriSchemes")
            .await
            .is_empty()
    );
    assert!(
        f.get::<Vec<String>>(ROOT, "SupportedMimeTypes")
            .await
            .is_empty()
    );
    assert_eq!(f.get::<f64>(PLAYER, "Rate").await, 1.0);
    assert_eq!(f.get::<f64>(PLAYER, "MinimumRate").await, 0.25);
    assert_eq!(f.get::<f64>(PLAYER, "MaximumRate").await, 4.0);
    assert!(f.get::<bool>(PLAYER, "CanControl").await);
    assert_eq!(f.service.registered_name(), SERVICE);
}

#[tokio::test]
async fn raise_and_quit_reach_the_application() {
    let f = fixture().await;
    f.call(ROOT, "Raise", &()).await.unwrap();
    f.call(ROOT, "Quit", &()).await.unwrap();
    assert_eq!(f.take_commands(), [MediaCommand::Raise, MediaCommand::Quit]);
}

#[tokio::test]
async fn no_song_gives_empty_metadata_with_the_no_track_id() {
    let f = fixture().await;
    let metadata = f.metadata().await;
    assert_eq!(metadata.len(), 1);
    let id = &metadata["mpris:trackid"];
    assert_eq!(id.value_signature().to_string(), "o");
    assert_eq!(
        <zbus::OwnedObjectPath>::try_from(id.try_clone().unwrap())
            .unwrap()
            .as_str(),
        NO_TRACK_PATH
    );
    assert_eq!(f.get::<String>(PLAYER, "PlaybackStatus").await, "Stopped");
    assert!(!f.get::<bool>(PLAYER, "CanPlay").await);
    assert!(!f.get::<bool>(PLAYER, "CanSeek").await);
    assert!(!f.get::<bool>(PLAYER, "CanGoNext").await);
}

#[tokio::test]
async fn the_metadata_holds_the_fields_of_the_song_with_the_types_of_the_specification() {
    let f = fixture().await;
    let cover = f.dir.path().join("cover with space.jpg");
    std::fs::write(&cover, b"x").unwrap();
    let mut state = with_song("a", "First");
    {
        let m = state.metadata.as_mut().unwrap();
        m.album = "An album".into();
        m.artist = "An artist".into();
        m.track_number = 3;
        m.disc_number = 2;
        m.genre = "Jazz".into();
        m.rating = 4;
        m.cover_path = Some(cover.display().to_string());
    }
    f.service.update(state.clone());
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;

    let metadata = f.metadata().await;
    let signature = |key: &str| metadata[key].value_signature().to_string();
    assert_eq!(signature("mpris:trackid"), "o");
    assert_eq!(signature("mpris:length"), "x");
    assert_eq!(signature("xesam:title"), "s");
    assert_eq!(signature("xesam:artist"), "as");
    assert_eq!(signature("xesam:genre"), "as");
    assert_eq!(signature("xesam:trackNumber"), "i");
    assert_eq!(signature("xesam:discNumber"), "i");
    assert_eq!(signature("xesam:userRating"), "d");
    assert_eq!(signature("mpris:artUrl"), "s");

    let owned = |key: &str| metadata[key].try_clone().unwrap();
    assert_eq!(
        <zbus::OwnedObjectPath>::try_from(owned("mpris:trackid"))
            .unwrap()
            .as_str(),
        track_path("a")
    );
    assert_eq!(String::try_from(owned("xesam:title")).unwrap(), "First");
    assert_eq!(String::try_from(owned("xesam:album")).unwrap(), "An album");
    assert_eq!(
        Vec::<String>::try_from(owned("xesam:artist")).unwrap(),
        ["An artist"]
    );
    assert_eq!(
        Vec::<String>::try_from(owned("xesam:genre")).unwrap(),
        ["Jazz"]
    );
    assert_eq!(i32::try_from(owned("xesam:trackNumber")).unwrap(), 3);
    assert_eq!(i32::try_from(owned("xesam:discNumber")).unwrap(), 2);
    assert_eq!(f64::try_from(owned("xesam:userRating")).unwrap(), 0.8);
    assert_eq!(i64::try_from(owned("mpris:length")).unwrap(), 20_000_000);
    let url = String::try_from(owned("mpris:artUrl")).unwrap();
    assert_eq!(
        url,
        format!("file://{}/cover%20with%20space.jpg", f.dir.path().display())
    );

    // A cover file that is not on the disk gives no art URL.
    state.metadata.as_mut().unwrap().cover_path = Some("/nonexistent/c.jpg".into());
    f.service.update(state);
    f.until(|| !f.take_notices().is_empty()).await;
    assert!(!f.metadata().await.contains_key("mpris:artUrl"));
}

#[tokio::test]
async fn a_song_twice_in_the_queue_has_two_track_ids() {
    let f = fixture().await;
    f.service.update(with_song("entry-1", "First"));
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    let first = f.metadata().await["mpris:trackid"].try_clone().unwrap();
    f.service.update(with_song("entry-2", "First"));
    f.until(|| f.notices.lock().unwrap().len() > 1).await;
    let second = f.metadata().await["mpris:trackid"].try_clone().unwrap();
    assert_ne!(first, second);
}

#[tokio::test]
async fn the_playback_status_follows_the_player() {
    let f = fixture().await;
    f.service.update(with_song("a", "First"));
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    assert_eq!(f.get::<String>(PLAYER, "PlaybackStatus").await, "Paused");
    assert!(f.get::<bool>(PLAYER, "CanPlay").await);

    f.call(PLAYER, "Play", &()).await.unwrap();
    f.call(PLAYER, "Pause", &()).await.unwrap();
    f.call(PLAYER, "PlayPause", &()).await.unwrap();
    f.call(PLAYER, "Stop", &()).await.unwrap();
    f.call(PLAYER, "Next", &()).await.unwrap();
    f.call(PLAYER, "Previous", &()).await.unwrap();
    assert_eq!(
        f.take_commands(),
        [
            MediaCommand::Play,
            MediaCommand::Pause,
            MediaCommand::PlayPause,
            MediaCommand::Stop,
            MediaCommand::Next,
            MediaCommand::Previous
        ]
    );

    f.take_notices();
    let mut playing = with_song("a", "First");
    playing.playback = MediaPlaybackState::Playing;
    f.service.update(playing);
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    assert_eq!(f.get::<String>(PLAYER, "PlaybackStatus").await, "Playing");
}

#[tokio::test]
async fn the_can_go_flags_follow_the_state() {
    let f = fixture().await;
    let mut state = with_song("a", "First");
    state.can_go_next = false;
    f.service.update(state);
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    assert!(!f.get::<bool>(PLAYER, "CanGoNext").await);
    assert!(f.get::<bool>(PLAYER, "CanGoPrevious").await);
    assert!(f.get::<bool>(PLAYER, "CanPause").await);
}

#[tokio::test]
async fn seek_and_set_position_use_the_position_of_the_state() {
    let f = fixture().await;
    let mut state = with_song("a", "First");
    state.position_us = 5_000_000;
    f.service.update(state);
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    assert_eq!(f.get::<i64>(PLAYER, "Position").await, 5_000_000);
    let set = |us| MediaCommand::SetPosition {
        track_id: "a".into(),
        position_us: us,
    };

    f.call(PLAYER, "Seek", &(2_000_000_i64,)).await.unwrap();
    assert_eq!(f.take_commands(), [set(7_000_000)]);
    // A seek before the start gives the start.
    f.call(PLAYER, "Seek", &(-60_000_000_i64,)).await.unwrap();
    assert_eq!(f.take_commands(), [set(0)]);

    let current = zbus::ObjectPath::try_from(track_path("a")).unwrap();
    f.call(PLAYER, "SetPosition", &(&current, 9_000_000_i64))
        .await
        .unwrap();
    assert_eq!(f.take_commands(), [set(9_000_000)]);

    // A wrong track id, a negative position, and a position after the end do nothing.
    let wrong = zbus::ObjectPath::try_from(track_path("999")).unwrap();
    f.call(PLAYER, "SetPosition", &(&wrong, 1_000_000_i64))
        .await
        .unwrap();
    f.call(PLAYER, "SetPosition", &(&current, -1_i64))
        .await
        .unwrap();
    f.call(PLAYER, "SetPosition", &(&current, 21_000_000_i64))
        .await
        .unwrap();
    assert_eq!(f.take_commands(), []);

    // A seek past the end goes to the next song.
    f.call(PLAYER, "Seek", &(60_000_000_i64,)).await.unwrap();
    assert_eq!(f.take_commands(), [MediaCommand::Next]);
}

#[tokio::test]
async fn seek_does_nothing_when_the_player_cannot_seek() {
    let f = fixture().await;
    let mut state = with_song("a", "First");
    state.can_seek = false;
    f.service.update(state);
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    let current = zbus::ObjectPath::try_from(track_path("a")).unwrap();
    f.call(PLAYER, "Seek", &(1_000_i64,)).await.unwrap();
    f.call(PLAYER, "SetPosition", &(&current, 1_000_i64))
        .await
        .unwrap();
    assert_eq!(f.take_commands(), []);
}

#[tokio::test]
async fn the_position_runs_on_while_the_player_plays() {
    let f = fixture().await;
    let mut state = with_song("a", "First");
    state.playback = MediaPlaybackState::Playing;
    state.position_us = 1_000_000;
    f.service.update(state.clone());
    tokio::time::sleep(Duration::from_millis(300)).await;
    let position = f.get::<i64>(PLAYER, "Position").await;
    assert!((1_300_000..4_000_000).contains(&position), "{position}");

    // A double rate runs twice as fast, and the position stops at the end of the song.
    state.rate = 2.0;
    state.position_us = 19_900_000;
    f.service.update(state);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(f.get::<i64>(PLAYER, "Position").await, 20_000_000);
}

#[tokio::test]
async fn a_seek_in_the_application_sends_seeked() {
    let f = fixture().await;
    f.service.update(with_song("a", "First"));
    f.settle().await;
    f.service.seeked(12_000_000);
    f.until(|| !f.seeks.lock().unwrap().is_empty()).await;
    assert_eq!(*f.seeks.lock().unwrap(), [12_000_000]);
    assert_eq!(f.get::<i64>(PLAYER, "Position").await, 12_000_000);
}

#[tokio::test]
async fn the_volume_works_both_ways() {
    let f = fixture().await;
    for (set, sent) in [(0.25, 0.25), (7.0, 1.0), (-1.0, 0.0)] {
        f.set("Volume", Variant::F64(set)).await.unwrap();
        assert_eq!(f.take_commands(), [MediaCommand::SetVolume(sent)]);
    }
    // A setter sends no signal of its own. The change comes with the next state.
    f.settle().await;
    assert!(f.take_notices().is_empty());

    let mut state = initial_state();
    state.volume = 0.6;
    f.service.update(state);
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    f.settle().await;
    let notices = f.take_notices();
    assert_eq!(notices.len(), 1);
    assert_eq!(
        f64::try_from(notices[0]["Volume"].try_clone().unwrap()).unwrap(),
        0.6
    );
    assert_eq!(notices[0].len(), 1);
    assert_eq!(f.get::<f64>(PLAYER, "Volume").await, 0.6);
}

#[tokio::test]
async fn the_rate_works_both_ways_within_the_limits() {
    let f = fixture().await;
    for (set, sent) in [(1.5, 1.5), (9.0, 4.0), (0.0, 0.25)] {
        f.set("Rate", Variant::F64(set)).await.unwrap();
        assert_eq!(f.take_commands(), [MediaCommand::SetRate(sent)]);
    }
    let mut state = initial_state();
    state.rate = 2.0;
    f.service.update(state);
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    let notices = f.take_notices();
    assert_eq!(
        f64::try_from(notices[0]["Rate"].try_clone().unwrap()).unwrap(),
        2.0
    );
    assert_eq!(f.get::<f64>(PLAYER, "Rate").await, 2.0);
}

#[tokio::test]
async fn a_group_locks_the_rate_to_the_normal_speed() {
    let f = fixture().await;
    let mut state = initial_state();
    state.rate = 1.0;
    state.min_rate = 1.0;
    state.max_rate = 1.0;
    f.service.update(state);
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    assert_eq!(f.get::<f64>(PLAYER, "MinimumRate").await, 1.0);
    assert_eq!(f.get::<f64>(PLAYER, "MaximumRate").await, 1.0);
    f.set("Rate", Variant::F64(3.0)).await.unwrap();
    assert_eq!(f.take_commands(), []);
}

#[tokio::test]
async fn loop_status_and_shuffle_work_both_ways() {
    let f = fixture().await;
    for (text, mode) in [
        ("Track", MediaRepeatMode::Track),
        ("Playlist", MediaRepeatMode::Playlist),
        ("None", MediaRepeatMode::None),
    ] {
        f.set("LoopStatus", Variant::from(text)).await.unwrap();
        assert_eq!(f.take_commands(), [MediaCommand::SetRepeat(mode)]);
    }
    // A wrong value does nothing.
    f.set("LoopStatus", Variant::from("Sometimes"))
        .await
        .unwrap();
    f.set("Shuffle", Variant::Bool(true)).await.unwrap();
    assert_eq!(f.take_commands(), [MediaCommand::SetShuffle(true)]);

    let mut state = initial_state();
    state.repeat = MediaRepeatMode::Track;
    f.service.update(state.clone());
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    assert_eq!(f.get::<String>(PLAYER, "LoopStatus").await, "Track");
    assert!(!f.get::<bool>(PLAYER, "Shuffle").await);
    state.repeat = MediaRepeatMode::Playlist;
    f.service.update(state);
    f.until(|| f.notices.lock().unwrap().len() > 1).await;
    assert_eq!(f.get::<String>(PLAYER, "LoopStatus").await, "Playlist");
}

#[tokio::test]
async fn one_change_batch_gives_one_notice() {
    let f = fixture().await;
    f.get_value(PLAYER, "Shuffle").await;
    let mut state = initial_state();
    state.repeat = MediaRepeatMode::Playlist;
    f.service.update(state.clone());
    state.shuffle = true;
    f.service.update(state.clone());
    state.volume = 0.4;
    f.service.update(state.clone());
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    f.settle().await;
    let notices = f.notices.lock().unwrap().clone();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].0, PLAYER);
    let mut keys: Vec<_> = notices[0].1.keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["LoopStatus", "Shuffle", "Volume"]);

    // A change that gives the same values gives no notice.
    f.take_notices();
    f.service.update(state);
    f.settle().await;
    assert!(f.take_notices().is_empty());
}

#[tokio::test]
async fn a_song_change_gives_one_notice_with_the_new_song() {
    let f = fixture().await;
    f.service.update(with_song("a", "First"));
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    f.settle().await;
    f.take_notices();

    f.service.update(with_song("b", "Second"));
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    f.settle().await;
    let notices = f.take_notices();
    assert_eq!(notices.len(), 1);
    assert!(notices[0].contains_key("Metadata"));
}

#[tokio::test]
async fn a_cover_that_arrives_later_gives_a_notice_with_the_art_url() {
    let f = fixture().await;
    let cover = f.dir.path().join("cover.jpg");
    let mut state = with_song("a", "First");
    state.metadata.as_mut().unwrap().cover_path = Some(cover.display().to_string());
    f.service.update(state.clone());
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    assert!(!f.metadata().await.contains_key("mpris:artUrl"));
    f.take_notices();

    std::fs::write(&cover, b"x").unwrap();
    f.service.update(state);
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    assert!(f.metadata().await.contains_key("mpris:artUrl"));
}

#[tokio::test]
async fn open_uri_gives_an_error() {
    let f = fixture().await;
    let error = f
        .call(PLAYER, "OpenUri", &("file:///tmp/a.mp3",))
        .await
        .unwrap_err();
    // The bus error name org.freedesktop.DBus.Error.NotSupported becomes this variant.
    assert!(
        matches!(error, zbus::Error::FDO(ref e) if matches!(**e, zbus::fdo::Error::NotSupported(_))),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_handler_can_call_back_into_the_service() {
    let f = fixture().await;
    let cell: Arc<OnceLock<Arc<MprisService>>> = Arc::default();
    let inner = Arc::clone(&cell);
    cell.set(Arc::clone(&f.service)).ok();
    f.service.set_command_handler(Some(Arc::new(move |command| {
        if command == MediaCommand::Next {
            let mut state = initial_state();
            state.shuffle = true;
            inner.get().unwrap().update(state);
        }
    })));
    f.call(PLAYER, "Next", &()).await.unwrap();
    f.until(|| !f.notices.lock().unwrap().is_empty()).await;
    assert!(f.get::<bool>(PLAYER, "Shuffle").await);
}

#[tokio::test]
async fn a_second_instance_uses_the_name_with_its_process_id() {
    let f = fixture().await;
    let other = connect(&f.address).await;
    let second = MprisService::start(&other, config(), initial_state())
        .await
        .unwrap();
    let expected = config().instance_name(std::process::id());
    assert_eq!(second.registered_name(), expected);
    let names: Vec<String> = f
        .client
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "ListNames",
            &(),
        )
        .await
        .unwrap()
        .body()
        .deserialize()
        .unwrap();
    assert!(names.iter().any(|n| n == SERVICE));
    assert!(names.contains(&expected));

    // A third instance in the same process finds both names taken.
    let third_connection = connect(&f.address).await;
    let error = MprisService::start(&third_connection, config(), initial_state())
        .await
        .err()
        .unwrap();
    assert!(matches!(error, MprisError::NamesTaken { .. }), "{error}");

    // The name of the first instance is free again after its service drops.
    drop(second);
    f.settle().await;
    let again = MprisService::start(&third_connection, config(), initial_state())
        .await
        .unwrap();
    assert_eq!(again.registered_name(), expected);
}
