//! `Notifier` and `WindowActivity`, the desktop notifications of the player.
//!
//! `Notifier` subscribes to `Update::PlayBegan`, `Update::Player`, `Update::MarkFailed`, and
//! `Update::Session` from the core. It waits at most `COVER_WAIT_MS` for `Core::cover_art_file`
//! and `Core::cover_art`, formats translated error texts via `src/ui/shim/texts.{h,cpp}`,
//! enforces the 30 second error deduplication rule, and sends notifications through
//! `FreedesktopNotifier` or a test `NotificationSender*`.

use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use flutterplay_core::{MarkChange, MarkFailure, PlayerState, SessionState, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::notifier::{
    COVER_REQUEST_SIZE, COVER_WAIT_MS, ErrorSource, NotifierState, SongGateAction,
    error_from_mark_failure,
};
use flutterplay_desktop_logic::playback::error_detail;
use flutterplay_platform::{Notification, NotificationKind, Notifier as PlatformNotifier, Paths};
use flutterplay_platform_linux::XdgPaths;
use flutterplay_platform_linux::notify::{
    FreedesktopNotifier, NotificationRules, NotifierConfig, SongNotice,
    WindowActivity as LinuxWindowActivity, WindowActivitySource, WindowStatus,
};
use flutterplay_types::Song;

use crate::backend::translate;
use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::marks;
use crate::runtime;

#[cxx_qt::bridge]
pub(crate) mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    // Test interfaces of the C++ shim.
    #[namespace = "Flutterplay"]
    unsafe extern "C++" {
        include!("ui/shim/notificationsender.h");
        type NotificationSender;
        include!("ui/shim/windowstate.h");
        type WindowState;
    }

    // Translated notification titles and error texts (src/ui/shim/texts.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/texts.h");
        #[rust_name = "playback_failed_title"]
        fn notifierPlaybackFailedTitle() -> QString;
        #[rust_name = "change_not_saved_title"]
        fn notifierChangeNotSavedTitle() -> QString;
        #[rust_name = "server_did_not_answer_title"]
        fn notifierServerDidNotAnswerTitle() -> QString;
        #[rust_name = "notifier_cannot_play_text"]
        fn notifierCannotPlayText(detail: &QString) -> QString;
        #[rust_name = "notifier_star_failed_text"]
        fn notifierStarFailedText(starred: bool, name: &QString, reason: &QString) -> QString;
        #[rust_name = "notifier_rating_failed_text"]
        fn notifierRatingFailedText(name: &QString, reason: &QString) -> QString;
    }

    // Qt focus and test-sender shims (src/ui/shim/notifier.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/notifier.h");
        #[rust_name = "notifier_send"]
        unsafe fn notifierSend(
            sender: *mut NotificationSender,
            kind: i32,
            title: &QString,
            text: &QString,
            cover_bytes: *const u8,
            cover_len: usize,
        );
        #[rust_name = "notifier_window_is_active"]
        unsafe fn notifierWindowIsActive(window: *const WindowState) -> bool;
        #[rust_name = "focus_window_status"]
        fn focusWindowStatus(visible: &mut bool, minimized: &mut bool) -> u64;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        type WindowActivity = super::WindowActivityRust;

        /// Return true when a window of the application is visible, not minimized, and focused.
        fn is_active(self: &WindowActivity) -> bool;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        type Notifier = super::NotifierRust;

        /// Connect to the session bus and start the D-Bus notifier. Return false on error.
        fn start(self: Pin<&mut Notifier>) -> bool;
        /// Connect to a specific D-Bus address and start the D-Bus notifier. A test uses this.
        fn start_on_address(self: Pin<&mut Notifier>, address: &QString) -> bool;
        /// Enable or disable desktop notifications on song changes.
        fn set_notify_on_song_change(self: Pin<&mut Notifier>, enabled: bool);
        /// Set a test NotificationSender pointer. The caller owns the sender.
        unsafe fn set_sender(self: Pin<&mut Notifier>, sender: *mut NotificationSender);
        /// Set a test WindowState pointer. The caller owns the window state.
        unsafe fn set_window_state(self: Pin<&mut Notifier>, window: *const WindowState);
        /// Override the monotonic error clock in milliseconds for tests. Negative values restore the real clock.
        fn set_test_clock_ms(self: Pin<&mut Notifier>, now_ms: i64);
        /// Override the cover image directory used by `FreedesktopNotifier`. A test uses this.
        fn set_image_dir(self: Pin<&mut Notifier>, path: &QString);
        /// Return the error text from the last failed `start` call, or an empty text on success.
        fn error_message(self: &Notifier) -> QString;
    }

    impl cxx_qt::Threading for Notifier {}
    impl cxx_qt::Initialize for Notifier {}
}

pub use ffi::{Notifier, WindowActivity};

fn notifier_runtime_handle() -> tokio::runtime::Handle {
    if let Some(handle) = runtime::core_handle() {
        return handle;
    }
    static FALLBACK: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    FALLBACK
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .thread_name("flutterplay-notify")
                .enable_all()
                .build()
                .expect("the fallback tokio runtime for Notifier starts")
        })
        .handle()
        .clone()
}

pub(crate) fn default_image_dir() -> PathBuf {
    XdgPaths::from_env("flutterplay")
        .map(|paths| PathBuf::from(paths.cache_dir()).join("notifications"))
        .unwrap_or_else(|_| std::env::temp_dir().join("flutterplay-notifications"))
}

fn kind_number(kind: NotificationKind) -> i32 {
    match kind {
        NotificationKind::Song => 0,
        NotificationKind::Error => 1,
        NotificationKind::GroupMember => 2,
        NotificationKind::GroupSuggestion => 3,
        NotificationKind::GroupNotice => 4,
        NotificationKind::GroupError => 5,
    }
}

fn sync_focus_window(activity: &LinuxWindowActivity, last_id: &Mutex<Option<u64>>) {
    let mut visible = false;
    let mut minimized = false;
    let id = ffi::focus_window_status(&mut visible, &mut minimized);
    let mut prev = last_id.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(old_id) = *prev
        && old_id != id
    {
        activity.remove_window(old_id);
    }
    if id == 0 {
        *prev = None;
    } else {
        activity.set_window(
            id,
            WindowStatus {
                visible,
                minimized,
                focused: true,
            },
        );
        *prev = Some(id);
    }
}

/// The state of `WindowActivity`.
#[derive(Default)]
pub struct WindowActivityRust {
    inner: LinuxWindowActivity,
    last_focus_id: Mutex<Option<u64>>,
}

impl WindowActivity {
    fn is_active(&self) -> bool {
        let rust = self.rust();
        sync_focus_window(&rust.inner, &rust.last_focus_id);
        rust.inner.is_active()
    }
}

/// Active notification delivery target (D-Bus or a test `NotificationSender`).
enum SenderTarget {
    None,
    Qt(*mut ffi::NotificationSender),
    Bus(Arc<FreedesktopNotifier>),
}

// SAFETY: `Qt` holds a C++ pointer that is accessed only on the Qt GUI thread where `Notifier` lives.
unsafe impl Send for SenderTarget {}
// SAFETY: Same invariant; `Notifier::notify` runs on the Qt GUI thread.
unsafe impl Sync for SenderTarget {}

pub(crate) struct SharedSender(Mutex<SenderTarget>);

impl SharedSender {
    pub(crate) fn new() -> Self {
        Self(Mutex::new(SenderTarget::None))
    }

    pub(crate) fn start(&self, address: Option<&str>, image_dir: PathBuf) -> Result<(), String> {
        let handle = notifier_runtime_handle();
        let config = NotifierConfig {
            app_name: "Flutterplay".to_owned(),
            desktop_entry: "local.arae.flutterplay".to_owned(),
            icon_name: "local.arae.flutterplay".to_owned(),
            image_dir,
        };
        let address = address.map(str::to_owned);
        let started = handle.block_on(async move {
            let connection = match address.as_deref() {
                Some(addr) => zbus::connection::Builder::address(addr).build().await?,
                None => zbus::Connection::session().await?,
            };
            FreedesktopNotifier::start(&connection, config).await
        });
        match started {
            Ok(bus) => {
                *self.0.lock().unwrap_or_else(|e| e.into_inner()) =
                    SenderTarget::Bus(Arc::new(bus));
                Ok(())
            }
            Err(error) => Err(error.to_string()),
        }
    }

    pub(crate) fn set_qt_sender(&self, sender: *mut ffi::NotificationSender) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = SenderTarget::Qt(sender);
    }
}

impl PlatformNotifier for SharedSender {
    fn notify(&self, notification: Notification) {
        let bus = {
            let guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
            match &*guard {
                SenderTarget::None => return,
                SenderTarget::Qt(ptr) => {
                    let ptr = *ptr;
                    if ptr.is_null() {
                        return;
                    }
                    let title = QString::from(notification.title.as_str());
                    let body = QString::from(notification.body.as_str());
                    let kind = kind_number(notification.kind);
                    let bytes = notification.image_bytes.as_deref().unwrap_or(&[]);
                    // SAFETY: The test owns the sender for the life of `Notifier`.
                    unsafe {
                        ffi::notifier_send(ptr, kind, &title, &body, bytes.as_ptr(), bytes.len());
                    }
                    return;
                }
                SenderTarget::Bus(bus) => Arc::clone(bus),
            }
        };
        bus.notify(notification);
    }
}

pub(crate) struct SharedWindow {
    window_ptr: Mutex<*const ffi::WindowState>,
    activity: LinuxWindowActivity,
    last_focus_id: Mutex<Option<u64>>,
}

impl SharedWindow {
    pub(crate) fn new() -> Self {
        Self {
            window_ptr: Mutex::new(std::ptr::null()),
            activity: LinuxWindowActivity::new(),
            last_focus_id: Mutex::new(None),
        }
    }

    pub(crate) fn set_window_state(&self, window: *const ffi::WindowState) {
        *self.window_ptr.lock().unwrap_or_else(|e| e.into_inner()) = window;
    }
}

// SAFETY: The pointer and `QGuiApplication::focusWindow()` are accessed only on the Qt GUI thread.
unsafe impl Send for SharedWindow {}
// SAFETY: Same invariant; `WindowActivitySource::is_active` runs on the Qt GUI thread.
unsafe impl Sync for SharedWindow {}

impl WindowActivitySource for SharedWindow {
    fn is_active(&self) -> bool {
        let ptr = *self.window_ptr.lock().unwrap_or_else(|e| e.into_inner());
        if !ptr.is_null() {
            // SAFETY: The test owns `WindowState` for the life of `Notifier`.
            return unsafe { ffi::notifier_window_is_active(ptr) };
        }
        sync_focus_window(&self.activity, &self.last_focus_id);
        self.activity.is_active()
    }
}

struct SharedClock {
    start: Instant,
    test_ms: AtomicI64,
}

impl SharedClock {
    fn new() -> Self {
        Self {
            start: Instant::now(),
            test_ms: AtomicI64::new(-1),
        }
    }

    fn set_test_ms(&self, now_ms: i64) {
        self.test_ms.store(now_ms, Ordering::Relaxed);
    }

    fn now_ms(&self) -> i64 {
        let test = self.test_ms.load(Ordering::Relaxed);
        if test >= 0 {
            test
        } else {
            i64::try_from(self.start.elapsed().as_millis()).unwrap_or(i64::MAX)
        }
    }
}

/// Core updates queued for `Notifier`.
enum Feed {
    PlayBegan(Box<Song>),
    Player(Box<PlayerState>),
    MarkFailed(Box<MarkFailure>),
    Session(Box<SessionState>),
}

struct Feeds(Vec<Feed>);

impl Delta for Feeds {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// The state of `Notifier`.
pub struct NotifierRust {
    logic: NotifierState,
    rules: NotificationRules,
    sender: Arc<SharedSender>,
    window: Arc<SharedWindow>,
    clock: Arc<SharedClock>,
    notify_on_song_change: bool,
    last_playing: bool,
    image_dir: PathBuf,
    error_message: QString,
    pending_notice: Option<SongNotice>,
    active_cover_request: Option<u64>,
    cover_timer: Option<tokio::task::JoinHandle<()>>,
    registration: Option<Registration>,
}

impl Default for NotifierRust {
    fn default() -> Self {
        let sender = Arc::new(SharedSender::new());
        let window = Arc::new(SharedWindow::new());
        let clock = Arc::new(SharedClock::new());
        let rules_clock = Arc::clone(&clock);
        let rules = NotificationRules::new(
            Arc::clone(&sender) as Arc<dyn PlatformNotifier>,
            Arc::clone(&window) as Arc<dyn WindowActivitySource>,
            "",
        )
        .with_clock(move || rules_clock.now_ms());
        Self {
            logic: NotifierState::new(""),
            rules,
            sender,
            window,
            clock,
            notify_on_song_change: true,
            last_playing: false,
            image_dir: default_image_dir(),
            error_message: QString::default(),
            pending_notice: None,
            active_cover_request: None,
            cover_timer: None,
            registration: None,
        }
    }
}

impl Drop for NotifierRust {
    fn drop(&mut self) {
        if let Some(timer) = self.cover_timer.take() {
            timer.abort();
        }
    }
}

impl cxx_qt::Initialize for Notifier {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::PlayBegan(song) => {
                    Some(Feeds(vec![Feed::PlayBegan(Box::new(song.clone()))]))
                }
                Update::Player(state) => Some(Feeds(vec![Feed::Player(Box::new(state.clone()))])),
                Update::MarkFailed(failure) => {
                    Some(Feeds(vec![Feed::MarkFailed(Box::new(failure.clone()))]))
                }
                Update::Session(state) => Some(Feeds(vec![Feed::Session(Box::new(state.clone()))])),
                _ => None,
            },
            Self::apply_feeds,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

fn song_notice_of(song: &Song) -> SongNotice {
    SongNotice {
        id: song.id.clone(),
        title: song.title.clone(),
        artist: song.artist_name.clone(),
        album: song.album_name.clone(),
    }
}

fn format_error(source: &ErrorSource) -> (String, String) {
    match source {
        ErrorSource::Playback(error) => {
            let title = ffi::playback_failed_title().to_string();
            let detail = QString::from(error_detail(error));
            let body = ffi::notifier_cannot_play_text(&detail).to_string();
            (title, body)
        }
        ErrorSource::Mark {
            change,
            kind,
            item_id,
            error,
        } => {
            let title = ffi::change_not_saved_title().to_string();
            let name = marks::lookup_name(*kind, item_id).unwrap_or_else(|| item_id.clone());
            let name_q = QString::from(name.as_str());
            let reason = translate(error.text, &error.detail, error.number);
            let body = match change {
                MarkChange::Star => ffi::notifier_star_failed_text(true, &name_q, &reason),
                MarkChange::Unstar => ffi::notifier_star_failed_text(false, &name_q, &reason),
                MarkChange::Rating => ffi::notifier_rating_failed_text(&name_q, &reason),
            }
            .to_string();
            (title, body)
        }
        ErrorSource::Sync(error) => {
            let title = ffi::server_did_not_answer_title().to_string();
            let body = translate(error.text, &error.detail, error.number).to_string();
            (title, body)
        }
    }
}

impl Notifier {
    fn start(self: Pin<&mut Self>) -> bool {
        self.start_with_address(None)
    }

    fn start_on_address(self: Pin<&mut Self>, address: &QString) -> bool {
        let text = address.to_string();
        self.start_with_address(Some(&text))
    }

    fn start_with_address(mut self: Pin<&mut Self>, address: Option<&str>) -> bool {
        let image_dir = self.rust().image_dir.clone();
        match self.rust().sender.start(address, image_dir) {
            Ok(()) => {
                self.as_mut().rust_mut().get_mut().error_message = QString::default();
                true
            }
            Err(error) => {
                self.as_mut().rust_mut().get_mut().error_message = QString::from(error.as_str());
                false
            }
        }
    }

    fn set_notify_on_song_change(mut self: Pin<&mut Self>, enabled: bool) {
        let state = self.as_mut().rust_mut().get_mut();
        state.notify_on_song_change = enabled;
        state.rules.set_notify_on_song_change(enabled);
    }

    unsafe fn set_sender(self: Pin<&mut Self>, sender: *mut ffi::NotificationSender) {
        self.rust().sender.set_qt_sender(sender);
    }

    unsafe fn set_window_state(self: Pin<&mut Self>, window: *const ffi::WindowState) {
        self.rust().window.set_window_state(window);
    }

    fn set_test_clock_ms(self: Pin<&mut Self>, now_ms: i64) {
        self.rust().clock.set_test_ms(now_ms);
    }

    fn set_image_dir(mut self: Pin<&mut Self>, path: &QString) {
        self.as_mut().rust_mut().get_mut().image_dir = PathBuf::from(path.to_string());
    }

    fn error_message(&self) -> QString {
        self.rust().error_message.clone()
    }

    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        let items = feeds.0;
        for index in 0..items.len() {
            match &items[index] {
                Feed::PlayBegan(song) => {
                    let song = (**song).clone();
                    let next_player = items[index + 1..].iter().find_map(|item| match item {
                        Feed::Player(state) => Some(&**state),
                        _ => None,
                    });
                    let playing_now = match next_player {
                        Some(player) => player.playing,
                        None => self.rust().last_playing,
                    };
                    if playing_now {
                        self.as_mut().handle_play_began(song);
                    } else {
                        self.as_mut()
                            .rust_mut()
                            .get_mut()
                            .logic
                            .current_song_changed(&song.id, false);
                    }
                }
                Feed::Player(state) => self.as_mut().handle_player((**state).clone()),
                Feed::MarkFailed(failure) => {
                    let source = error_from_mark_failure(failure);
                    self.as_mut().handle_error(&source);
                }
                Feed::Session(session) => {
                    let error = self
                        .as_mut()
                        .rust_mut()
                        .get_mut()
                        .logic
                        .take_sync_error(session);
                    if let Some(source) = error {
                        self.as_mut().handle_error(&source);
                    }
                }
            }
        }
    }

    fn handle_play_began(mut self: Pin<&mut Self>, song: Song) {
        let active = self.rust().window.is_active();
        let notify = self.rust().notify_on_song_change;
        let action = self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .play_began(&song, notify, active);
        self.run_song_action(action);
    }

    fn handle_player(mut self: Pin<&mut Self>, player: PlayerState) {
        let active = self.rust().window.is_active();
        let notify = self.rust().notify_on_song_change;
        let (action, error) = {
            let state = self.as_mut().rust_mut().get_mut();
            state.last_playing = player.playing;
            let action = state.logic.on_player_state(&player, notify, active);
            let error = state.logic.take_player_error(&player);
            (action, error)
        };
        self.as_mut().run_song_action(action);
        if let Some(source) = error {
            self.handle_error(&source);
        }
    }

    fn run_song_action(mut self: Pin<&mut Self>, action: SongGateAction) {
        match action {
            SongGateAction::Ignore => {}
            SongGateAction::SendNow(song) => {
                self.as_mut().cancel_cover_wait();
                self.rust().rules.send_song(&song_notice_of(&song), None);
            }
            SongGateAction::FetchCover {
                song,
                cover_key,
                request,
            } => {
                self.as_mut().cancel_cover_wait();
                let notice = song_notice_of(&song);
                let Some(core) = runtime::core() else {
                    self.rust().rules.send_song(&notice, None);
                    return;
                };
                {
                    let state = self.as_mut().rust_mut().get_mut();
                    state.pending_notice = Some(notice);
                    state.active_cover_request = Some(request);
                }
                let thread = self.qt_thread();
                let handle = notifier_runtime_handle();
                let timer = handle.spawn(async move {
                    tokio::time::sleep(Duration::from_millis(COVER_WAIT_MS)).await;
                    let _ = thread.queue(move |object| object.on_cover_timeout(request));
                });
                self.as_mut().rust_mut().get_mut().cover_timer = Some(timer);

                let fetch_thread = self.qt_thread();
                let core_handle = core.runtime_handle().clone();
                core_handle.spawn(async move {
                    let bytes = load_cover_bytes(&core, &cover_key).await;
                    let _ =
                        fetch_thread.queue(move |object| object.on_cover_arrived(request, bytes));
                });
            }
        }
    }

    fn cancel_cover_wait(mut self: Pin<&mut Self>) {
        let state = self.as_mut().rust_mut().get_mut();
        state.active_cover_request = None;
        state.pending_notice = None;
        if let Some(timer) = state.cover_timer.take() {
            timer.abort();
        }
    }

    fn on_cover_arrived(mut self: Pin<&mut Self>, request: u64, bytes: Option<Vec<u8>>) {
        let note = self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .cover_arrived(request, bytes);
        let Some(note) = note else {
            return;
        };
        let notice = {
            let state = self.as_mut().rust_mut().get_mut();
            if state.active_cover_request == Some(request) {
                state.active_cover_request = None;
                if let Some(timer) = state.cover_timer.take() {
                    timer.abort();
                }
            }
            state.pending_notice.take()
        };
        self.deliver_song(note, notice);
    }

    fn on_cover_timeout(mut self: Pin<&mut Self>, request: u64) {
        if self.rust().active_cover_request != Some(request) {
            return;
        }
        let (note, notice) = {
            let state = self.as_mut().rust_mut().get_mut();
            state.active_cover_request = None;
            state.cover_timer = None;
            (state.logic.cover_timed_out(), state.pending_notice.take())
        };
        if let Some(note) = note {
            self.deliver_song(note, notice);
        }
    }

    fn deliver_song(self: Pin<&mut Self>, note: Notification, notice: Option<SongNotice>) {
        if let Some(notice) = notice {
            self.rust().rules.send_song(&notice, note.image_bytes);
        } else {
            self.rust().sender.notify(note);
        }
    }

    fn handle_error(mut self: Pin<&mut Self>, source: &ErrorSource) {
        let (title, body) = format_error(source);
        let now_ms = self.rust().clock.now_ms();
        let allowed = self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .report_error(&title, &body, now_ms)
            .is_some();
        if allowed {
            self.rust().rules.report_error(&title, &body);
        }
    }
}

async fn load_cover_bytes(core: &flutterplay_core::Core, cover_key: &str) -> Option<Vec<u8>> {
    if let Some(path) = core
        .cover_art_file(cover_key.to_owned(), COVER_REQUEST_SIZE)
        .await
    {
        let read = tokio::task::spawn_blocking(move || std::fs::read(path).ok())
            .await
            .ok()
            .flatten()
            .filter(|bytes| !bytes.is_empty());
        if read.is_some() {
            return read;
        }
    }
    core.cover_art(cover_key.to_owned(), COVER_REQUEST_SIZE, true)
        .await
        .ok()
        .filter(|bytes| !bytes.is_empty())
}
