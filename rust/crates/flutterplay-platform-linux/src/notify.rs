// SPDX-License-Identifier: GPL-3.0-or-later
//! The desktop notifier on `org.freedesktop.Notifications`, behind the `Notifier` trait, and the
//! rules that decide when a notification goes out.
//!
//! `FreedesktopNotifier` sends the notifications. It has these rules from the C++ sender:
//! - A notification has no buttons, so the action list is empty. The service ignores
//!   `ActionInvoked`.
//! - The service keeps the id of the last notification of each kind.
//!   A new notification of that kind sends this id as `replaces_id`. So quick changes do not stack.
//!   When the daemon closes a notification for any reason, the service forgets the id.
//!   The next notification is new.
//! - The urgency is low for song and group information, and normal for the two error kinds.
//! - The icon is `dialog-error` for the error kinds. For the rest it is the file URL of the icon of the application when
//!   the data directories have it (see `icon`), else the name `local.arae.flutterplay`.
//! - The cover goes out as the hint `image-path` (a `file:` URL).
//!   The service writes the encoded bytes to a file in the image directory.
//!   It removes the file when the notification is replaced or closed.
//!
//! `NotificationRules` has the rules of the C++ `Notifier` class.
//! These rules are the song gate, the window rule, and the limit of the same error.
//! `WindowActivity` has the rule of the C++ `WindowActivity` class.
//! These types have no I/O.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::icon;
use flutterplay_platform::{Notification, NotificationKind, Notifier};
use futures_util::StreamExt;
use tokio::sync::mpsc;
use zbus::{Connection, Proxy, Variant};

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const INTERFACE: &str = "org.freedesktop.Notifications";
const ERROR_ICON: &str = "dialog-error";

/// The time in milliseconds that a song notification waits for its cover.
pub const COVER_WAIT_MS: u64 = 1000;
/// The time in milliseconds in which the same error sends one notification only.
pub const ERROR_INTERVAL_MS: i64 = 30_000;

/// Urgency levels of the specification.
const URGENCY_LOW: u8 = 0;
const URGENCY_NORMAL: u8 = 1;

const KINDS: [NotificationKind; 6] = [
    NotificationKind::Song,
    NotificationKind::Error,
    NotificationKind::GroupMember,
    NotificationKind::GroupSuggestion,
    NotificationKind::GroupNotice,
    NotificationKind::GroupError,
];

fn kind_index(kind: NotificationKind) -> usize {
    KINDS.iter().position(|k| *k == kind).unwrap_or(0)
}

fn is_error(kind: NotificationKind) -> bool {
    matches!(kind, NotificationKind::Error | NotificationKind::GroupError)
}

/// The name of the event in the notify file of KDE (`data/flutterplay.notifyrc`).
fn event_name(kind: NotificationKind) -> &'static str {
    match kind {
        NotificationKind::Song => "songChanged",
        NotificationKind::Error => "error",
        NotificationKind::GroupMember => "group-member",
        NotificationKind::GroupSuggestion => "group-suggestion",
        NotificationKind::GroupNotice => "group-notice",
        NotificationKind::GroupError => "group-error",
    }
}

fn urgency(kind: NotificationKind) -> u8 {
    if is_error(kind) {
        URGENCY_NORMAL
    } else {
        URGENCY_LOW
    }
}

/// Escape the text for a server that shows markup in the body.
fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The names and the directory of the notifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotifierConfig {
    /// The name of the application (`app_name`). KDE also uses it as the name of the component.
    pub app_name: String,
    /// The hint `desktop-entry`: the name of the desktop file without `.desktop`.
    pub desktop_entry: String,
    /// The icon name of the application.
    pub icon_name: String,
    /// The directory for the cover files. The notifier makes it when it is not there.
    pub image_dir: PathBuf,
}

/// One notification on its way to the daemon.
struct Slot {
    id: u32,
    image: Option<PathBuf>,
}

/// Sends the notifications on the bus. Drop the value to stop the worker and to remove the cover
/// files.
pub struct FreedesktopNotifier {
    queue: mpsc::UnboundedSender<Notification>,
}

impl FreedesktopNotifier {
    /// Start the worker on `connection`. Call this inside a tokio runtime.
    /// The call fails when the bus gives an error.
    /// The call does not need a notification daemon. A missing daemon makes each notification fail without any effect.
    pub async fn start(connection: &Connection, config: NotifierConfig) -> zbus::Result<Self> {
        let proxy = Proxy::new(connection, SERVICE, PATH, INTERFACE).await?;
        // The stream exists before the first notification, so no closed signal is lost.
        let closed = proxy.receive_signal("NotificationClosed").await?;
        let (queue, receiver) = mpsc::unbounded_channel();
        tokio::spawn(run(proxy, closed, receiver, config));
        Ok(Self { queue })
    }
}

impl Notifier for FreedesktopNotifier {
    fn notify(&self, notification: Notification) {
        let _ = self.queue.send(notification);
    }
}

async fn run(
    proxy: Proxy<'static>,
    mut closed: zbus::proxy::SignalStream<'static>,
    mut queue: mpsc::UnboundedReceiver<Notification>,
    config: NotifierConfig,
) {
    let mut slots: [Option<Slot>; 6] = Default::default();
    let mut sequence = 0_u64;
    let mut markup: Option<bool> = None;
    loop {
        tokio::select! {
            item = queue.recv() => {
                let Some(notification) = item else { break };
                let markup = match markup {
                    Some(value) => value,
                    None => match supports_markup(&proxy).await {
                        Some(value) => {
                            markup = Some(value);
                            value
                        }
                        None => false,
                    },
                };
                sequence += 1;
                send(&proxy, &config, &mut slots, notification, sequence, markup).await;
            }
            signal = closed.next() => {
                let Some(signal) = signal else { break };
                if let Ok((id, _reason)) = signal.body().deserialize::<(u32, u32)>() {
                    forget(&mut slots, id);
                }
            }
        }
    }
    for slot in slots.into_iter().flatten() {
        remove_image(slot.image);
    }
}

async fn supports_markup(proxy: &Proxy<'_>) -> Option<bool> {
    proxy
        .call::<_, _, Vec<String>>("GetCapabilities", &())
        .await
        .ok()
        .map(|caps| caps.iter().any(|c| c == "body-markup"))
}

fn forget(slots: &mut [Option<Slot>; 6], id: u32) {
    for slot in slots.iter_mut() {
        if slot.as_ref().is_some_and(|s| s.id == id) {
            remove_image(slot.take().and_then(|s| s.image));
        }
    }
}

fn remove_image(path: Option<PathBuf>) {
    if let Some(path) = path {
        let _ = std::fs::remove_file(path);
    }
}

/// Write the cover and return its path.
/// The file name is new for each notification, because a daemon can keep an image by its path.
fn write_image(config: &NotifierConfig, bytes: &[u8], sequence: u64) -> Option<PathBuf> {
    std::fs::create_dir_all(&config.image_dir).ok()?;
    let extension = if bytes.starts_with(b"\x89PNG") {
        "png"
    } else if bytes.starts_with(b"\xff\xd8") {
        "jpg"
    } else {
        "img"
    };
    let name = format!("cover-{}-{sequence}.{extension}", std::process::id());
    let path = config.image_dir.join(name);
    std::fs::write(&path, bytes).ok()?;
    Some(path)
}

async fn send(
    proxy: &Proxy<'_>,
    config: &NotifierConfig,
    slots: &mut [Option<Slot>; 6],
    notification: Notification,
    sequence: u64,
    markup: bool,
) {
    let index = kind_index(notification.kind);
    let replaces = slots[index].as_ref().map_or(0, |s| s.id);
    let image = notification
        .image_bytes
        .as_deref()
        .filter(|b| !b.is_empty())
        .and_then(|b| write_image(config, b, sequence));

    let mut hints: HashMap<&str, Variant<'_>> = HashMap::new();
    hints.insert("urgency", Variant::U8(urgency(notification.kind)));
    hints.insert(
        "desktop-entry",
        Variant::from(config.desktop_entry.as_str()),
    );
    hints.insert("x-kde-appname", Variant::from(config.app_name.as_str()));
    hints.insert(
        "x-kde-eventId",
        Variant::from(event_name(notification.kind)),
    );
    if let Some(url) = image
        .as_deref()
        .and_then(|p| url::Url::from_file_path(p).ok())
    {
        hints.insert("image-path", Variant::from(String::from(url)));
    }
    let body = if markup {
        escape_markup(&notification.body)
    } else {
        notification.body.clone()
    };
    let icon = if is_error(notification.kind) {
        ERROR_ICON.to_owned()
    } else {
        let dirs = icon::data_dirs(&|name| std::env::var(name).ok());
        icon::icon_reference(&config.icon_name, &dirs)
    };
    let actions: Vec<&str> = Vec::new();
    let result = proxy
        .call::<_, _, u32>(
            "Notify",
            &(
                config.app_name.as_str(),
                replaces,
                icon.as_str(),
                notification.title.as_str(),
                body.as_str(),
                actions,
                hints,
                -1_i32,
            ),
        )
        .await;
    let previous = slots[index].take();
    remove_image(previous.and_then(|s| s.image));
    match result {
        Ok(id) => slots[index] = Some(Slot { id, image }),
        Err(_) => remove_image(image),
    }
}

/// The data of a song for the rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SongNotice {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
}

impl SongNotice {
    /// "Artist - Album", or the one part that the song has.
    pub fn details(&self) -> String {
        [self.artist.as_str(), self.album.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" - ")
    }
}

/// Tells whether the user works in a window of the application.
pub trait WindowActivitySource: Send + Sync {
    /// True when a window of the application is on the screen, is not minimized, and has the focus.
    fn is_active(&self) -> bool;
}

/// The state of one window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowStatus {
    pub visible: bool,
    pub minimized: bool,
    pub focused: bool,
}

/// The state of all windows of the application (main window, mini player, settings window).
/// The toolkit code reports each change of a window.
/// A window that has the focus, is on the screen, and is not minimized makes the application active.
#[derive(Debug, Default)]
pub struct WindowActivity {
    windows: Mutex<HashMap<u64, WindowStatus>>,
}

impl WindowActivity {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the state of a window. The key is any number that is the same for one window.
    pub fn set_window(&self, window: u64, status: WindowStatus) {
        self.windows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(window, status);
    }

    /// Forget a window that is gone.
    pub fn remove_window(&self, window: u64) {
        self.windows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&window);
    }
}

impl WindowActivitySource for WindowActivity {
    fn is_active(&self) -> bool {
        self.windows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .any(|w| w.focused && w.visible && !w.minimized)
    }
}

#[derive(Default)]
struct RulesState {
    last_song_id: String,
    /// The time of the last notification of each error.
    error_times: HashMap<String, i64>,
}

/// The rules of the notifications of the application.
///
/// Song: a play of another song than the last one gives a notification when the option is on and no window is active.
/// A restore of the queue, a step while paused, the same song again, and a repeat give none.
/// Error: a notification always goes out, also when a window is active and when the option is off.
/// But the same error gives one notification in `ERROR_INTERVAL_MS`.
///
/// The caller waits for the cover (at most `COVER_WAIT_MS`) between `play_began` and `send_song`.
pub struct NotificationRules {
    sender: Arc<dyn Notifier>,
    window: Arc<dyn WindowActivitySource>,
    clock: Box<dyn Fn() -> i64 + Send + Sync>,
    notify_on_song_change: AtomicBool,
    state: Mutex<RulesState>,
}

impl NotificationRules {
    /// `current_song_id` is the id of the song that is current at the start. Use an empty value for none.
    /// The option "notify on song change" is on.
    pub fn new(
        sender: Arc<dyn Notifier>,
        window: Arc<dyn WindowActivitySource>,
        current_song_id: impl Into<String>,
    ) -> Self {
        let start = Instant::now();
        Self {
            sender,
            window,
            clock: Box::new(move || i64::try_from(start.elapsed().as_millis()).unwrap_or(i64::MAX)),
            notify_on_song_change: AtomicBool::new(true),
            state: Mutex::new(RulesState {
                last_song_id: current_song_id.into(),
                ..Default::default()
            }),
        }
    }

    /// Replace the clock, in milliseconds. The values shall only rise. A test uses this.
    pub fn with_clock(mut self, clock: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        self.clock = Box::new(clock);
        self
    }

    pub fn set_notify_on_song_change(&self, on: bool) {
        self.notify_on_song_change.store(on, Ordering::Relaxed);
    }

    fn state(&self) -> std::sync::MutexGuard<'_, RulesState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The current song changed. A song that becomes current without audio is known.
    /// Examples are a restore or a step while paused. Its later play is no news.
    pub fn current_song_changed(&self, song_id: &str, playing: bool) {
        if !playing {
            self.state().last_song_id = song_id.to_owned();
        }
    }

    /// A play began. Return true when the caller shall send a song notification.
    pub fn play_began(&self, song: &SongNotice) -> bool {
        {
            let mut state = self.state();
            if state.last_song_id == song.id {
                return false;
            }
            state.last_song_id = song.id.clone();
        }
        self.notify_on_song_change.load(Ordering::Relaxed) && !self.window.is_active()
    }

    /// Send the notification of a song. `cover` is the encoded image, when the cover is there.
    pub fn send_song(&self, song: &SongNotice, cover: Option<Vec<u8>>) {
        self.sender.notify(Notification {
            kind: NotificationKind::Song,
            title: song.title.clone(),
            body: song.details(),
            image_bytes: cover,
        });
    }

    /// Send an error, unless the same error went out in the last `ERROR_INTERVAL_MS`. Return true
    /// when the notification went out.
    pub fn report_error(&self, title: &str, message: &str) -> bool {
        let now = (self.clock)();
        {
            let mut state = self.state();
            state
                .error_times
                .retain(|_, time| now - *time < ERROR_INTERVAL_MS);
            let key = format!("{title}\n{message}");
            if state.error_times.contains_key(&key) {
                return false;
            }
            state.error_times.insert(key, now);
        }
        self.sender.notify(Notification {
            kind: NotificationKind::Error,
            title: title.to_owned(),
            body: message.to_owned(),
            image_bytes: None,
        });
        true
    }

    /// Send a notification of any other kind, without a rule.
    pub fn send(&self, kind: NotificationKind, title: &str, text: &str) {
        self.sender.notify(Notification {
            kind,
            title: title.to_owned(),
            body: text.to_owned(),
            image_bytes: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicI64;

    #[derive(Default)]
    struct Recorder(Mutex<Vec<Notification>>);
    impl Notifier for Recorder {
        fn notify(&self, notification: Notification) {
            self.0.lock().unwrap().push(notification);
        }
    }
    impl Recorder {
        fn count(&self, kind: NotificationKind) -> usize {
            self.0
                .lock()
                .unwrap()
                .iter()
                .filter(|n| n.kind == kind)
                .count()
        }
    }

    struct Fixed(AtomicBool);
    impl WindowActivitySource for Fixed {
        fn is_active(&self) -> bool {
            self.0.load(Ordering::Relaxed)
        }
    }

    struct Fixture {
        recorder: Arc<Recorder>,
        window: Arc<Fixed>,
        now: Arc<AtomicI64>,
        rules: NotificationRules,
    }

    fn fixture(start_song: &str) -> Fixture {
        let recorder = Arc::new(Recorder::default());
        let window = Arc::new(Fixed(AtomicBool::new(false)));
        let now = Arc::new(AtomicI64::new(0));
        let clock = Arc::clone(&now);
        let rules = NotificationRules::new(recorder.clone(), window.clone(), start_song)
            .with_clock(move || clock.load(Ordering::Relaxed));
        Fixture {
            recorder,
            window,
            now,
            rules,
        }
    }

    fn song(index: u32) -> SongNotice {
        SongNotice {
            id: format!("s{index}"),
            title: format!("Title {index}"),
            artist: format!("Artist {index}"),
            album: format!("Album {index}"),
        }
    }

    /// The play of a song as the core reports it: the rule, then the notification.
    fn play(f: &Fixture, song: &SongNotice) {
        if f.rules.play_began(song) {
            f.rules.send_song(song, None);
        }
    }

    #[test]
    fn a_song_change_with_an_inactive_window_sends_one_notification() {
        let f = fixture("");
        play(&f, &song(1));
        let calls = f.recorder.0.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].kind, NotificationKind::Song);
        assert_eq!(calls[0].title, "Title 1");
        assert_eq!(calls[0].body, "Artist 1 - Album 1");
    }

    #[test]
    fn a_song_with_one_part_of_the_details_shows_that_part() {
        let mut no_album = song(1);
        no_album.album.clear();
        assert_eq!(no_album.details(), "Artist 1");
        no_album.artist.clear();
        assert_eq!(no_album.details(), "");
    }

    #[test]
    fn a_cover_goes_with_the_song_notification() {
        let f = fixture("");
        f.rules.send_song(&song(1), Some(vec![1, 2, 3]));
        assert_eq!(
            f.recorder.0.lock().unwrap()[0].image_bytes,
            Some(vec![1, 2, 3])
        );
    }

    #[test]
    fn an_active_window_gets_no_song_notification() {
        let f = fixture("");
        f.window.0.store(true, Ordering::Relaxed);
        play(&f, &song(1));
        play(&f, &song(2));
        assert!(f.recorder.0.lock().unwrap().is_empty());
    }

    #[test]
    fn the_restore_of_the_queue_and_its_play_send_nothing() {
        let f = fixture("");
        f.rules.current_song_changed("s2", false); // The restore: a current song without audio.
        play(&f, &song(2)); // The play of the restored song is no news.
        assert!(f.recorder.0.lock().unwrap().is_empty());
    }

    #[test]
    fn the_song_at_the_start_is_known() {
        let f = fixture("s1");
        play(&f, &song(1));
        assert!(f.recorder.0.lock().unwrap().is_empty());
    }

    #[test]
    fn the_same_song_again_sends_nothing() {
        let f = fixture("");
        play(&f, &song(1));
        for _ in 0..3 {
            play(&f, &song(1)); // pause and play, stop and play, play index 0
        }
        assert_eq!(f.recorder.count(NotificationKind::Song), 1);
        play(&f, &song(2));
        let calls = f.recorder.0.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[1].title, "Title 2");
    }

    #[test]
    fn a_step_while_paused_sends_nothing() {
        let f = fixture("");
        play(&f, &song(1));
        f.rules.current_song_changed("s2", false);
        play(&f, &song(2));
        assert_eq!(f.recorder.count(NotificationKind::Song), 1);
    }

    #[test]
    fn a_step_while_playing_does_not_mark_the_song_as_seen() {
        let f = fixture("");
        play(&f, &song(1));
        f.rules.current_song_changed("s2", true);
        play(&f, &song(2));
        assert_eq!(f.recorder.count(NotificationKind::Song), 2);
    }

    #[test]
    fn with_the_setting_off_songs_send_nothing_and_errors_still_send() {
        let f = fixture("");
        f.rules.set_notify_on_song_change(false);
        play(&f, &song(1));
        play(&f, &song(2));
        assert!(f.recorder.0.lock().unwrap().is_empty());
        assert!(f.rules.report_error("The change was not saved", "Title 2"));
        assert_eq!(f.recorder.count(NotificationKind::Error), 1);
    }

    #[test]
    fn an_error_sends_also_when_the_window_is_active() {
        let f = fixture("");
        f.window.0.store(true, Ordering::Relaxed);
        assert!(f.rules.report_error("The change was not saved", "Title 1"));
        let calls = f.recorder.0.lock().unwrap();
        assert!(!calls[0].title.is_empty());
        assert!(calls[0].body.contains("Title 1"));
    }

    #[test]
    fn the_same_error_sends_once_in_thirty_seconds() {
        let f = fixture("");
        assert!(f.rules.report_error("t", "m"));
        assert!(!f.rules.report_error("t", "m"));
        f.now.store(ERROR_INTERVAL_MS - 1, Ordering::Relaxed);
        assert!(!f.rules.report_error("t", "m"));
        assert!(f.rules.report_error("t", "other"));
        f.now.store(ERROR_INTERVAL_MS, Ordering::Relaxed);
        assert!(f.rules.report_error("t", "m"));
        assert_eq!(f.recorder.count(NotificationKind::Error), 3);
    }

    #[test]
    fn other_kinds_go_out_without_a_rule() {
        let f = fixture("");
        f.window.0.store(true, Ordering::Relaxed);
        f.rules
            .send(NotificationKind::GroupMember, "Group", "A joined");
        assert_eq!(f.recorder.count(NotificationKind::GroupMember), 1);
    }

    #[test]
    fn no_window_is_not_active() {
        assert!(!WindowActivity::new().is_active());
    }

    #[test]
    fn any_window_of_the_application_counts() {
        let activity = WindowActivity::new();
        let focused = WindowStatus {
            visible: true,
            minimized: false,
            focused: true,
        };
        for window in [1, 2, 3] {
            activity.set_window(window, focused);
            assert!(activity.is_active());
            activity.remove_window(window);
            assert!(!activity.is_active());
        }
    }

    #[test]
    fn hidden_minimized_and_unfocused_windows_are_not_active() {
        let activity = WindowActivity::new();
        let focused = WindowStatus {
            visible: true,
            minimized: false,
            focused: true,
        };
        activity.set_window(1, focused);
        assert!(activity.is_active());
        activity.set_window(
            1,
            WindowStatus {
                visible: false,
                ..focused
            },
        );
        assert!(!activity.is_active());
        activity.set_window(
            1,
            WindowStatus {
                minimized: true,
                ..focused
            },
        );
        assert!(!activity.is_active());
        activity.set_window(
            1,
            WindowStatus {
                focused: false,
                ..focused
            },
        );
        assert!(!activity.is_active());
    }

    #[test]
    fn the_notification_text_maps_to_the_bus_values() {
        assert_eq!(urgency(NotificationKind::Song), URGENCY_LOW);
        assert_eq!(urgency(NotificationKind::GroupNotice), URGENCY_LOW);
        assert_eq!(urgency(NotificationKind::Error), URGENCY_NORMAL);
        assert_eq!(urgency(NotificationKind::GroupError), URGENCY_NORMAL);
        assert_eq!(escape_markup("a < b & c > d"), "a &lt; b &amp; c &gt; d");
        for (index, kind) in KINDS.iter().enumerate() {
            assert_eq!(kind_index(*kind), index);
        }
    }
}
