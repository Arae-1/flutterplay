// SPDX-License-Identifier: GPL-3.0-or-later
//! MPRIS 2 media player service on zbus, behind the `MediaControls` trait.
//!
//! The service exports the interfaces `org.mpris.MediaPlayer2` and
//! `org.mpris.MediaPlayer2.Player` at `/org/mpris/MediaPlayer2`.
//! The core pushes the player state with `MediaControls::update`.
//! The service answers the property reads from that state.
//! It sends the commands of the clients to the command handler.
//!
//! Rules that the C++ `Mpris` class has, and this service keeps:
//! - All changes between two flushes give one `PropertiesChanged` signal.
//!   The signal holds only the properties with a new value.
//!   `Position` is never in the signal.
//! - A setter of a property only sends a command.
//!   The property changes when the core pushes the new state.
//!   So the setters do not send their own `PropertiesChanged` signal.
//! - `Position` is the pushed position plus the time that has passed while the state is `Playing`.
//! - A seek before the start goes to the start. A seek after the end sends `Next`.
//! - `SetPosition` needs the id of the current track and a position inside the track.
//! - The volume goes to the range 0 to 1. The rate goes to the range of the state.
//! - The rate does not change while the minimum and the maximum are the same.
//!   This happens when a group locks the speed.
//! - A `LoopStatus` that is not allowed does nothing. `OpenUri` gives `NotSupported`.
//!
//! The service has no Qt types and no fixed names.
//! The caller gives the names in `MprisConfig`.
//! The caller gives the connection in `MprisService::start`.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use flutterplay_platform::{
    MediaCommand, MediaControls, MediaMetadata, MediaPlaybackState, MediaRepeatMode, MediaState,
};
use tokio::sync::Notify;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, ObjectPath, OwnedVariant, Variant, interface};

/// The object path of every MPRIS player.
pub const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";
/// The track id when no song is current. The MPRIS specification defines this path.
pub const NO_TRACK_PATH: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";
const PLAYER_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";
const NAME_PREFIX: &str = "org.mpris.MediaPlayer2.";

type Handler = Arc<dyn Fn(MediaCommand) + Send + Sync>;

/// The names of the application in MPRIS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MprisConfig {
    /// The last part of the bus name. The bus name is `org.mpris.MediaPlayer2.<app_name>`.
    pub app_name: String,
    /// The value of `Identity`.
    pub identity: String,
    /// The value of `DesktopEntry`: the name of the desktop file without `.desktop`.
    pub desktop_entry: String,
    /// The prefix of the object path of a track, without a final slash.
    pub track_path_prefix: String,
}

impl MprisConfig {
    /// The bus name of the first instance.
    pub fn service_name(&self) -> String {
        format!("{NAME_PREFIX}{}", self.app_name)
    }

    /// The bus name of an instance that finds the first name taken. The number is the process id.
    pub fn instance_name(&self, pid: u32) -> String {
        format!("{}.instance{pid}", self.service_name())
    }

    /// The object path of a track. Characters that a path does not allow become `_`.
    pub fn track_path(&self, track_id: &str) -> String {
        let id: String = track_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let id = if id.is_empty() { "_".to_owned() } else { id };
        format!("{}/{id}", self.track_path_prefix.trim_end_matches('/'))
    }
}

/// The reason why the service did not start.
#[derive(Debug)]
pub enum MprisError {
    /// The object path is in use on the connection.
    PathInUse,
    /// Another process owns both bus names.
    NamesTaken { first: String, second: String },
    /// The bus gave an error.
    Bus(zbus::Error),
}

impl fmt::Display for MprisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PathInUse => write!(f, "The object path {OBJECT_PATH} is in use."),
            Self::NamesTaken { first, second } => {
                write!(
                    f,
                    "Another process owns the bus names {first} and {second}."
                )
            }
            Self::Bus(error) => write!(f, "The bus gave an error: {error}"),
        }
    }
}

impl std::error::Error for MprisError {}

impl From<zbus::Error> for MprisError {
    fn from(error: zbus::Error) -> Self {
        Self::Bus(error)
    }
}

/// The state that a client can see, without the position.
#[derive(Debug, Clone, PartialEq)]
struct Snapshot {
    playback_status: &'static str,
    loop_status: &'static str,
    shuffle: bool,
    metadata: BTreeMap<String, Variant<'static>>,
    volume: f64,
    rate: f64,
    minimum_rate: f64,
    maximum_rate: f64,
    can_go_next: bool,
    can_go_previous: bool,
    can_play: bool,
    can_pause: bool,
    can_seek: bool,
}

fn dict(map: &BTreeMap<String, Variant<'static>>) -> HashMap<String, OwnedVariant> {
    map.iter()
        .filter_map(|(key, value)| Some((key.clone(), OwnedVariant::try_from(value).ok()?)))
        .collect()
}

fn metadata_map(
    config: &MprisConfig,
    metadata: Option<&MediaMetadata>,
) -> BTreeMap<String, Variant<'static>> {
    let mut map = BTreeMap::new();
    let track_path = |path: &str| {
        Variant::ObjectPath(ObjectPath::try_from(path.to_owned()).expect("the track path is valid"))
    };
    let Some(meta) = metadata else {
        map.insert("mpris:trackid".to_owned(), track_path(NO_TRACK_PATH));
        return map;
    };
    let mut set = |key: &str, value: Variant<'static>| {
        map.insert(key.to_owned(), value);
    };
    set(
        "mpris:length",
        Variant::I64(
            i64::try_from(meta.duration_ms)
                .unwrap_or(i64::MAX / 1000)
                .saturating_mul(1000),
        ),
    );
    set("xesam:title", Variant::from(meta.title.clone()));
    if !meta.album.is_empty() {
        set("xesam:album", Variant::from(meta.album.clone()));
    }
    if !meta.artist.is_empty() {
        set("xesam:artist", Variant::from(vec![meta.artist.clone()]));
    }
    if meta.track_number > 0 {
        set(
            "xesam:trackNumber",
            Variant::I32(i32::try_from(meta.track_number).unwrap_or(i32::MAX)),
        );
    }
    if meta.disc_number > 0 {
        set(
            "xesam:discNumber",
            Variant::I32(i32::try_from(meta.disc_number).unwrap_or(i32::MAX)),
        );
    }
    if !meta.genre.is_empty() {
        set("xesam:genre", Variant::from(vec![meta.genre.clone()]));
    }
    if meta.rating > 0 {
        set(
            "xesam:userRating",
            Variant::F64(f64::from(meta.rating) / 5.0),
        );
    }
    if let Some(url) = cover_url(meta.cover_path.as_deref()) {
        set("mpris:artUrl", Variant::from(url));
    }
    set(
        "mpris:trackid",
        track_path(&config.track_path(&meta.track_id)),
    );
    map
}

/// The `file:` URL of a cover file. There is no URL when the file is not on the disk.
fn cover_url(path: Option<&str>) -> Option<String> {
    let path = Path::new(path.filter(|p| !p.is_empty())?);
    if !path.is_file() {
        return None;
    }
    url::Url::from_file_path(path).ok().map(String::from)
}

impl Snapshot {
    fn of(config: &MprisConfig, state: &MediaState) -> Self {
        Self {
            playback_status: match state.playback {
                MediaPlaybackState::Stopped => "Stopped",
                MediaPlaybackState::Paused => "Paused",
                MediaPlaybackState::Playing => "Playing",
            },
            loop_status: match state.repeat {
                MediaRepeatMode::None => "None",
                MediaRepeatMode::Track => "Track",
                MediaRepeatMode::Playlist => "Playlist",
            },
            shuffle: state.shuffle,
            metadata: metadata_map(config, state.metadata.as_ref()),
            volume: state.volume,
            rate: state.rate,
            minimum_rate: state.min_rate,
            maximum_rate: state.max_rate,
            can_go_next: state.can_go_next,
            can_go_previous: state.can_go_previous,
            can_play: state.can_play,
            can_pause: state.can_pause,
            can_seek: state.can_seek,
        }
    }

    /// The properties of `self` that differ from `old`, with the names of the specification.
    fn changes_from(&self, old: &Snapshot) -> HashMap<&'static str, Variant<'static>> {
        let mut changed = HashMap::new();
        macro_rules! diff {
            ($field:ident, $name:literal, $value:expr) => {
                if self.$field != old.$field {
                    changed.insert($name, Variant::from($value));
                }
            };
        }
        diff!(playback_status, "PlaybackStatus", self.playback_status);
        diff!(loop_status, "LoopStatus", self.loop_status);
        diff!(shuffle, "Shuffle", self.shuffle);
        if self.metadata != old.metadata {
            changed.insert("Metadata", Variant::from(dict(&self.metadata)));
        }
        diff!(volume, "Volume", self.volume);
        diff!(rate, "Rate", self.rate);
        diff!(minimum_rate, "MinimumRate", self.minimum_rate);
        diff!(maximum_rate, "MaximumRate", self.maximum_rate);
        diff!(can_go_next, "CanGoNext", self.can_go_next);
        diff!(can_go_previous, "CanGoPrevious", self.can_go_previous);
        diff!(can_play, "CanPlay", self.can_play);
        diff!(can_pause, "CanPause", self.can_pause);
        diff!(can_seek, "CanSeek", self.can_seek);
        changed
    }
}

struct Inner {
    state: MediaState,
    /// The position of `state` is the position at this instant.
    anchor: Instant,
    /// What the last signal announced.
    sent: Snapshot,
    /// The positions of `Seeked` signals that wait for the flush.
    seeks: Vec<i64>,
}

impl Inner {
    /// The position now, in microseconds.
    fn position_us(&self) -> i64 {
        let mut position = self.state.position_us;
        if self.state.playback == MediaPlaybackState::Playing {
            let elapsed = self.anchor.elapsed().as_micros() as f64;
            position = position.saturating_add((elapsed * self.state.rate.max(0.0)) as i64);
        }
        let length = self.length_us();
        if length > 0 {
            position = position.min(length);
        }
        position.max(0)
    }

    fn length_us(&self) -> i64 {
        self.state.metadata.as_ref().map_or(0, |m| {
            i64::try_from(m.duration_ms)
                .unwrap_or(i64::MAX / 1000)
                .saturating_mul(1000)
        })
    }
}

struct Shared {
    config: MprisConfig,
    inner: Mutex<Inner>,
    handler: Mutex<Option<Handler>>,
    wake: Notify,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Send a command. The call holds no lock, so the handler can call back into the service.
    fn send(&self, command: MediaCommand) {
        let handler = self
            .handler
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(handler) = handler {
            handler(command);
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot::of(&self.config, &self.lock().state)
    }
}

struct RootInterface(Arc<Shared>);

#[interface(name = "org.mpris.MediaPlayer2")]
impl RootInterface {
    fn raise(&self) {
        self.0.send(MediaCommand::Raise);
    }

    fn quit(&self) {
        self.0.send(MediaCommand::Quit);
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_quit(&self) -> bool {
        true
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_raise(&self) -> bool {
        true
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn identity(&self) -> String {
        self.0.config.identity.clone()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn desktop_entry(&self) -> String {
        self.0.config.desktop_entry.clone()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

struct PlayerInterface(Arc<Shared>);

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl PlayerInterface {
    fn next(&self) {
        self.0.send(MediaCommand::Next);
    }

    fn previous(&self) {
        self.0.send(MediaCommand::Previous);
    }

    fn pause(&self) {
        self.0.send(MediaCommand::Pause);
    }

    fn play_pause(&self) {
        self.0.send(MediaCommand::PlayPause);
    }

    fn stop(&self) {
        self.0.send(MediaCommand::Stop);
    }

    fn play(&self) {
        self.0.send(MediaCommand::Play);
    }

    fn seek(&self, offset: i64) {
        let command = {
            let inner = self.0.lock();
            let Some(meta) = inner
                .state
                .metadata
                .as_ref()
                .filter(|_| inner.state.can_seek)
            else {
                return;
            };
            let target = inner.position_us().saturating_add(offset);
            let length = inner.length_us();
            if length > 0 && target > length {
                MediaCommand::Next
            } else {
                MediaCommand::SetPosition {
                    track_id: meta.track_id.clone(),
                    position_us: target.max(0),
                }
            }
        };
        self.0.send(command);
    }

    fn set_position(&self, track_id: ObjectPath<'_>, position: i64) {
        let command = {
            let inner = self.0.lock();
            let Some(meta) = inner
                .state
                .metadata
                .as_ref()
                .filter(|_| inner.state.can_seek)
            else {
                return;
            };
            let length_us = inner.length_us();
            if track_id.as_str() != self.0.config.track_path(&meta.track_id)
                || position < 0
                || (length_us > 0 && position > length_us)
            {
                return;
            }
            MediaCommand::SetPosition {
                track_id: meta.track_id.clone(),
                position_us: position,
            }
        };
        self.0.send(command);
    }

    /// The player opens no URI, and the list of the URI schemes is empty.
    fn open_uri(&self, _uri: String) -> zbus::fdo::Result<()> {
        Err(zbus::fdo::Error::NotSupported(
            "The player cannot open a URI.".to_owned(),
        ))
    }

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property(emits_changed_signal = "false"))]
    fn playback_status(&self) -> String {
        self.0.snapshot().playback_status.to_owned()
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn loop_status(&self) -> String {
        self.0.snapshot().loop_status.to_owned()
    }

    #[zbus(property)]
    fn set_loop_status(&self, status: String) {
        let repeat = match status.as_str() {
            "None" => MediaRepeatMode::None,
            "Track" => MediaRepeatMode::Track,
            "Playlist" => MediaRepeatMode::Playlist,
            _ => return,
        };
        self.0.send(MediaCommand::SetRepeat(repeat));
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn rate(&self) -> f64 {
        self.0.lock().state.rate
    }

    #[zbus(property)]
    fn set_rate(&self, rate: f64) {
        let (min, max) = {
            let inner = self.0.lock();
            (inner.state.min_rate, inner.state.max_rate)
        };
        if rate.is_finite() && min < max {
            self.0.send(MediaCommand::SetRate(rate.clamp(min, max)));
        }
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn shuffle(&self) -> bool {
        self.0.lock().state.shuffle
    }

    #[zbus(property)]
    fn set_shuffle(&self, shuffle: bool) {
        self.0.send(MediaCommand::SetShuffle(shuffle));
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn metadata(&self) -> HashMap<String, OwnedVariant> {
        dict(&self.0.snapshot().metadata)
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn volume(&self) -> f64 {
        self.0.lock().state.volume
    }

    #[zbus(property)]
    fn set_volume(&self, volume: f64) {
        if volume.is_finite() {
            self.0.send(MediaCommand::SetVolume(volume.clamp(0.0, 1.0)));
        }
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        self.0.lock().position_us()
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn minimum_rate(&self) -> f64 {
        self.0.lock().state.min_rate
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn maximum_rate(&self) -> f64 {
        self.0.lock().state.max_rate
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn can_go_next(&self) -> bool {
        self.0.lock().state.can_go_next
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn can_go_previous(&self) -> bool {
        self.0.lock().state.can_go_previous
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn can_play(&self) -> bool {
        self.0.lock().state.can_play
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn can_pause(&self) -> bool {
        self.0.lock().state.can_pause
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn can_seek(&self) -> bool {
        self.0.lock().state.can_seek
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }
}

/// The state of the player before the core pushes the first state: no song, normal speed.
pub fn initial_state() -> MediaState {
    MediaState {
        volume: 1.0,
        rate: 1.0,
        min_rate: 0.25,
        max_rate: 4.0,
        ..MediaState::default()
    }
}

/// The MPRIS service of one application. Drop the value to remove the service from the bus.
pub struct MprisService {
    shared: Arc<Shared>,
    connection: Connection,
    registered_name: String,
    worker: tokio::task::JoinHandle<()>,
    handle: tokio::runtime::Handle,
}

impl MprisService {
    /// Export the interfaces on `connection` and take the bus name. The first instance gets `org.mpris.MediaPlayer2.<app_name>`.
    /// When another process owns this name, the service takes the name with the process id.
    /// Call this inside a tokio runtime.
    pub async fn start(
        connection: &Connection,
        config: MprisConfig,
        initial: MediaState,
    ) -> Result<Self, MprisError> {
        let sent = Snapshot::of(&config, &initial);
        let shared = Arc::new(Shared {
            config,
            inner: Mutex::new(Inner {
                state: initial,
                anchor: Instant::now(),
                sent,
                seeks: Vec::new(),
            }),
            handler: Mutex::new(None),
            wake: Notify::new(),
        });
        let server = connection.object_server();
        if server
            .at(OBJECT_PATH, RootInterface(Arc::clone(&shared)))
            .await?
            .is_some()
        {
            return Err(MprisError::PathInUse);
        }
        server
            .at(OBJECT_PATH, PlayerInterface(Arc::clone(&shared)))
            .await?;

        let names = [
            shared.config.service_name(),
            shared.config.instance_name(std::process::id()),
        ];
        let mut registered = None;
        for name in &names {
            // The default flags allow another process to take the name. This service does not.
            match connection
                .request_name_with_flags(name.as_str(), zbus::fdo::RequestNameFlags::DO_NOT_QUEUE)
                .await
            {
                Ok(_) => {
                    registered = Some(name.clone());
                    break;
                }
                Err(zbus::Error::NameTaken) => {}
                Err(error) => {
                    remove_objects(connection).await;
                    return Err(error.into());
                }
            }
        }
        let Some(registered_name) = registered else {
            remove_objects(connection).await;
            let [first, second] = names;
            return Err(MprisError::NamesTaken { first, second });
        };

        let worker = tokio::spawn(flush_loop(connection.clone(), Arc::clone(&shared)));
        Ok(Self {
            shared,
            connection: connection.clone(),
            registered_name,
            worker,
            handle: tokio::runtime::Handle::current(),
        })
    }

    /// The bus name that the service owns.
    pub fn registered_name(&self) -> &str {
        &self.registered_name
    }

    /// The configuration of the names.
    pub fn config(&self) -> &MprisConfig {
        &self.shared.config
    }
}

async fn remove_objects(connection: &Connection) {
    let server = connection.object_server();
    let _ = server.remove::<RootInterface, _>(OBJECT_PATH).await;
    let _ = server.remove::<PlayerInterface, _>(OBJECT_PATH).await;
}

impl Drop for MprisService {
    fn drop(&mut self) {
        self.worker.abort();
        let connection = self.connection.clone();
        let name = self.registered_name.clone();
        self.handle.spawn(async move {
            remove_objects(&connection).await;
            let _ = connection.release_name(name.as_str()).await;
        });
    }
}

impl MediaControls for MprisService {
    fn update(&self, state: MediaState) {
        {
            let mut inner = self.shared.lock();
            inner.state = state;
            inner.anchor = Instant::now();
        }
        self.shared.wake.notify_one();
    }

    fn seeked(&self, position_us: i64) {
        {
            let mut inner = self.shared.lock();
            inner.state.position_us = position_us;
            inner.anchor = Instant::now();
            inner.seeks.push(position_us);
        }
        self.shared.wake.notify_one();
    }

    fn set_command_handler(&self, handler: Option<Arc<dyn Fn(MediaCommand) + Send + Sync>>) {
        *self
            .shared
            .handler
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = handler;
    }
}

/// Send the signals for the changes. One worker sends all signals, so the order is the order of
/// the calls. A burst of updates gives one `PropertiesChanged` signal.
async fn flush_loop(connection: Connection, shared: Arc<Shared>) {
    loop {
        shared.wake.notified().await;
        let (changed, seeks) = {
            let mut inner = shared.lock();
            let current = Snapshot::of(&shared.config, &inner.state);
            let changed = current.changes_from(&inner.sent);
            inner.sent = current;
            (changed, std::mem::take(&mut inner.seeks))
        };
        if !changed.is_empty() {
            let body = (PLAYER_INTERFACE, changed, Vec::<&str>::new());
            let _ = connection
                .emit_signal(
                    None::<&str>,
                    OBJECT_PATH,
                    PROPERTIES_INTERFACE,
                    "PropertiesChanged",
                    &body,
                )
                .await;
        }
        if seeks.is_empty() {
            continue;
        }
        let Ok(emitter) = SignalEmitter::new(&connection, OBJECT_PATH) else {
            continue;
        };
        for position in seeks {
            let _ = PlayerInterface::seeked(&emitter, position).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> MprisConfig {
        MprisConfig {
            app_name: "testapp".to_owned(),
            identity: "testapp".to_owned(),
            desktop_entry: "org.example.testapp".to_owned(),
            track_path_prefix: "/org/example/testapp/track".to_owned(),
        }
    }

    #[test]
    fn names_follow_the_specification() {
        let config = config();
        assert_eq!(config.service_name(), "org.mpris.MediaPlayer2.testapp");
        assert_eq!(
            config.instance_name(42),
            "org.mpris.MediaPlayer2.testapp.instance42"
        );
    }

    #[test]
    fn a_track_path_is_always_a_valid_object_path() {
        let config = config();
        assert_eq!(config.track_path("12"), "/org/example/testapp/track/12");
        for id in ["", "a b/c", "ü-1", "s0-0-1"] {
            let path = config.track_path(id);
            assert!(ObjectPath::try_from(path.as_str()).is_ok(), "{path}");
        }
        assert_ne!(config.track_path("1"), config.track_path("2"));
    }

    #[test]
    fn no_track_metadata_has_only_the_no_track_id() {
        let map = metadata_map(&config(), None);
        assert_eq!(map.len(), 1);
        assert_eq!(
            map["mpris:trackid"],
            Variant::ObjectPath(ObjectPath::try_from(NO_TRACK_PATH).unwrap())
        );
    }

    #[test]
    fn empty_fields_are_left_out_of_the_metadata() {
        let meta = MediaMetadata {
            track_id: "1".into(),
            title: "T".into(),
            ..Default::default()
        };
        let map = metadata_map(&config(), Some(&meta));
        let keys: Vec<_> = map.keys().map(String::as_str).collect();
        assert_eq!(keys, ["mpris:length", "mpris:trackid", "xesam:title"]);
    }

    #[test]
    fn a_missing_cover_file_gives_no_art_url() {
        assert_eq!(cover_url(None), None);
        assert_eq!(cover_url(Some("")), None);
        assert_eq!(cover_url(Some("/nonexistent/cover.jpg")), None);
    }

    #[test]
    fn the_diff_holds_only_new_values() {
        let config = config();
        let old = Snapshot::of(&config, &initial_state());
        let mut state = initial_state();
        assert!(Snapshot::of(&config, &state).changes_from(&old).is_empty());
        state.shuffle = true;
        state.volume = 0.4;
        let mut keys: Vec<_> = Snapshot::of(&config, &state)
            .changes_from(&old)
            .into_keys()
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, ["Shuffle", "Volume"]);
    }
}
