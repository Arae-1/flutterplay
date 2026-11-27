//! `SleepTimer`, the sleep timer of the playback, as a QObject. It is the Rust port of the C++ class `SleepTimer`
//! (`src/ui/glue/sleeptimer.h`).
//!
//! The core runs the timer and sends its state (`Update::SleepTimer`). The core also sends `Update::SleepTimerFinished` when the
//! timer ends on its own. The invokables send the command to the core. The object does not change its state before the core
//! answers. The rules are in `flutterplay_desktop_logic::sleep_timer`, and the texts are in `src/ui/shim/sleeptimer.cpp`.
//!
//! NAMES. The C++ class `SleepTimer` is still in the program until the cutover ends, so this class is in the namespace
//! `Flutterplay::Rust`. The enum `SleepTimerMode` has the bare name `Mode` in QML through the shim `SleepTimerEnums`
//! (src/ui/shim/enums.h).

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use flutterplay_core::{Command, CommandId, SleepTimerMode as CoreMode, SleepTimerState, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::sent::ack_cmd;
use flutterplay_desktop_logic::sleep_timer::{
    Badge, Status, badge, remaining_text, starts_at_end, status,
};

use ffi::{
    sleep_badge_hours_text, sleep_badge_minutes_text, sleep_badge_seconds_text,
    sleep_end_of_album_status, sleep_end_of_queue_status, sleep_end_of_song_status,
    sleep_time_left_status,
};

use crate::qt_support::dispatcher::subscribe;
use crate::runtime;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    // The texts of the timer (src/ui/shim/sleeptimer.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/sleeptimer.h");
        #[rust_name = "sleep_badge_hours_text"]
        fn sleepBadgeHoursText(hours: i32, minutes: i32) -> QString;
        #[rust_name = "sleep_badge_minutes_text"]
        fn sleepBadgeMinutesText(minutes: i32) -> QString;
        #[rust_name = "sleep_badge_seconds_text"]
        fn sleepBadgeSecondsText(seconds: i32) -> QString;
        #[rust_name = "sleep_time_left_status"]
        fn sleepTimeLeftStatus(remaining: &QString) -> QString;
        #[rust_name = "sleep_end_of_song_status"]
        fn sleepEndOfSongStatus() -> QString;
        #[rust_name = "sleep_end_of_album_status"]
        fn sleepEndOfAlbumStatus() -> QString;
        #[rust_name = "sleep_end_of_queue_status"]
        fn sleepEndOfQueueStatus() -> QString;
    }

    /// The modes of the timer. The QML name is `SleepTimer.Mode` (the shim `SleepTimerEnums`).
    #[qenum(SleepTimer)]
    enum SleepTimerMode {
        Off,
        Time,
        EndOfSong,
        EndOfAlbum,
        EndOfQueue,
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(SleepTimerMode, mode, READ = mode_value, NOTIFY = mode_changed)]
        #[qproperty(bool, active, READ = active_value, NOTIFY = mode_changed)]
        #[qproperty(i32, remaining_seconds, READ = remaining_seconds_value, NOTIFY = remaining_changed)]
        #[qproperty(QString, remaining_text, READ = remaining_text_value, NOTIFY = remaining_changed)]
        #[qproperty(QString, badge_text, READ = badge_text_value, NOTIFY = remaining_changed)]
        #[qproperty(QString, status_text, READ = status_text_value, NOTIFY = remaining_changed)]
        #[qproperty(bool, fading, READ = fading_value, NOTIFY = fading_changed)]
        #[qproperty(bool, time_available, READ = time_available_value, NOTIFY = availability_changed)]
        #[qproperty(bool, end_available, READ = end_available_value, NOTIFY = availability_changed)]
        #[qproperty(i32, last_minutes, READ = last_minutes_value, NOTIFY = last_minutes_changed)]
        type SleepTimer = super::SleepTimerRust;

        #[qsignal]
        fn mode_changed(self: Pin<&mut SleepTimer>);
        #[qsignal]
        fn remaining_changed(self: Pin<&mut SleepTimer>);
        #[qsignal]
        fn fading_changed(self: Pin<&mut SleepTimer>);
        #[qsignal]
        fn availability_changed(self: Pin<&mut SleepTimer>);
        #[qsignal]
        fn last_minutes_changed(self: Pin<&mut SleepTimer>);
        /// The timer ended on its own: its time is over, or its scope ended. A cancel does not send it.
        #[qsignal]
        fn finished(self: Pin<&mut SleepTimer>);

        fn mode_value(self: &SleepTimer) -> SleepTimerMode;
        fn active_value(self: &SleepTimer) -> bool;
        fn remaining_seconds_value(self: &SleepTimer) -> i32;
        fn remaining_text_value(self: &SleepTimer) -> QString;
        fn badge_text_value(self: &SleepTimer) -> QString;
        fn status_text_value(self: &SleepTimer) -> QString;
        fn fading_value(self: &SleepTimer) -> bool;
        fn time_available_value(self: &SleepTimer) -> bool;
        fn end_available_value(self: &SleepTimer) -> bool;
        fn last_minutes_value(self: &SleepTimer) -> i32;

        /// Start a timer that pauses the playback after the minutes. Nothing happens when a group does not allow a time timer.
        #[qinvokable]
        fn start_minutes(self: Pin<&mut SleepTimer>, minutes: i32);
        /// Start a timer that waits for the end of the song, of the album, or of the queue. Other modes do nothing.
        #[qinvokable]
        fn start_at_end(self: Pin<&mut SleepTimer>, mode: SleepTimerMode);
        /// End the timer. The playback goes on.
        #[qinvokable]
        fn cancel(self: Pin<&mut SleepTimer>);
        /// Cancel the timer when one runs. Else start a timer with the minutes of the last timer.
        #[qinvokable]
        fn toggle(self: Pin<&mut SleepTimer>);
    }

    impl cxx_qt::Threading for SleepTimer {}
    impl cxx_qt::Initialize for SleepTimer {}
}

pub use ffi::{SleepTimer, SleepTimerMode};

impl Default for SleepTimerMode {
    fn default() -> Self {
        Self::Off
    }
}

/// What the object takes from the core.
enum Feed {
    State(SleepTimerState),
    Finished,
    CommandDone(CommandId),
}

struct Feeds(Vec<Feed>);

impl Delta for Feeds {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// The state of the object. The defaults are the defaults of the core timer: no timer, and 30 minutes.
pub struct SleepTimerRust {
    state: SleepTimerState,
    core_state: SleepTimerState,
    pending_cmd: Option<CommandId>,
    registration: Option<Registration>,
}

impl Default for SleepTimerRust {
    fn default() -> Self {
        let initial = SleepTimerState {
            mode: CoreMode::Off,
            remaining_seconds: 0,
            fading: false,
            last_minutes: 30,
            time_available: true,
            end_available: true,
        };
        Self {
            state: initial,
            core_state: initial,
            pending_cmd: None,
            registration: None,
        }
    }
}

impl cxx_qt::Initialize for SleepTimer {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::SleepTimer(state) => Some(Feeds(vec![Feed::State(*state)])),
                Update::SleepTimerFinished => Some(Feeds(vec![Feed::Finished])),
                Update::CommandDone(id) => Some(Feeds(vec![Feed::CommandDone(*id)])),
                _ => None,
            },
            Self::apply_feeds,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl SleepTimer {
    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        for feed in feeds.0 {
            match feed {
                Feed::State(state) => {
                    self.as_mut().rust_mut().get_mut().core_state = state;
                    if self.rust().pending_cmd.is_none() {
                        self.as_mut().apply_state(state);
                    }
                }
                Feed::Finished => self.as_mut().finished(),
                Feed::CommandDone(done_id) => {
                    let acked =
                        ack_cmd(&mut self.as_mut().rust_mut().get_mut().pending_cmd, done_id);
                    if acked {
                        let core_state = self.rust().core_state;
                        self.as_mut().apply_state(core_state);
                    }
                }
            }
        }
    }

    /// Store the new state. Each signal comes only when its value changed.
    fn apply_state(mut self: Pin<&mut Self>, state: SleepTimerState) {
        let old = self.rust().state;
        self.as_mut().rust_mut().get_mut().state = state;
        if old.mode != state.mode {
            self.as_mut().mode_changed();
        }
        if old.mode != state.mode || old.remaining_seconds != state.remaining_seconds {
            self.as_mut().remaining_changed();
        }
        if old.fading != state.fading {
            self.as_mut().fading_changed();
        }
        if old.time_available != state.time_available || old.end_available != state.end_available {
            self.as_mut().availability_changed();
        }
        if old.last_minutes != state.last_minutes {
            self.as_mut().last_minutes_changed();
        }
    }

    // The methods below show the new state at once, as the C++ class does. The core sends the exact state later.

    fn start_minutes(mut self: Pin<&mut Self>, minutes: i32) {
        let current = self.rust().state;
        if !current.time_available {
            return;
        }
        let id = send(Command::StartSleepTimer { minutes });
        if id.is_some() {
            self.as_mut().rust_mut().get_mut().pending_cmd = id;
        }
        let minutes = minutes.clamp(
            flutterplay_playback::sleep_timer::SleepTimer::MIN_MINUTES,
            flutterplay_playback::sleep_timer::SleepTimer::MAX_MINUTES,
        );
        self.apply_state(SleepTimerState {
            mode: CoreMode::Time,
            remaining_seconds: minutes * 60,
            fading: false,
            last_minutes: minutes,
            ..current
        });
    }

    fn start_at_end(mut self: Pin<&mut Self>, mode: SleepTimerMode) {
        let current = self.rust().state;
        let mode = core_mode(mode);
        if !starts_at_end(mode) || !current.end_available {
            return;
        }
        let id = send(Command::StartSleepTimerAtEnd(mode));
        if id.is_some() {
            self.as_mut().rust_mut().get_mut().pending_cmd = id;
        }
        self.apply_state(SleepTimerState {
            mode,
            remaining_seconds: 0,
            fading: false,
            ..current
        });
    }

    fn cancel(mut self: Pin<&mut Self>) {
        let current = self.rust().state;
        let id = send(Command::CancelSleepTimer);
        if id.is_some() {
            self.as_mut().rust_mut().get_mut().pending_cmd = id;
        }
        self.apply_state(off_state(current));
    }

    fn toggle(mut self: Pin<&mut Self>) {
        let current = self.rust().state;
        let id = send(Command::ToggleSleepTimer);
        if id.is_some() {
            self.as_mut().rust_mut().get_mut().pending_cmd = id;
        }
        if current.mode != CoreMode::Off {
            self.apply_state(off_state(current));
        } else if current.time_available {
            self.apply_state(SleepTimerState {
                mode: CoreMode::Time,
                remaining_seconds: current.last_minutes * 60,
                fading: false,
                ..current
            });
        }
    }

    fn mode_value(&self) -> SleepTimerMode {
        mode_of(self.rust().state.mode)
    }

    fn active_value(&self) -> bool {
        self.rust().state.mode != CoreMode::Off
    }

    fn remaining_seconds_value(&self) -> i32 {
        self.rust().state.remaining_seconds
    }

    fn remaining_text_value(&self) -> QString {
        QString::from(remaining_text(&self.rust().state).as_str())
    }

    fn badge_text_value(&self) -> QString {
        match badge(&self.rust().state) {
            Some(Badge::HoursAndMinutes { hours, minutes }) => {
                sleep_badge_hours_text(hours, minutes)
            }
            Some(Badge::Minutes(minutes)) => sleep_badge_minutes_text(minutes),
            Some(Badge::Seconds(seconds)) => sleep_badge_seconds_text(seconds),
            None => QString::default(),
        }
    }

    fn status_text_value(&self) -> QString {
        match status(&self.rust().state) {
            Status::Off => QString::default(),
            Status::TimeLeft(text) => sleep_time_left_status(&QString::from(text.as_str())),
            Status::EndOfSong => sleep_end_of_song_status(),
            Status::EndOfAlbum => sleep_end_of_album_status(),
            Status::EndOfQueue => sleep_end_of_queue_status(),
        }
    }

    fn fading_value(&self) -> bool {
        self.rust().state.fading
    }

    fn time_available_value(&self) -> bool {
        self.rust().state.time_available
    }

    fn end_available_value(&self) -> bool {
        self.rust().state.end_available
    }

    fn last_minutes_value(&self) -> i32 {
        self.rust().state.last_minutes
    }
}

fn mode_of(mode: CoreMode) -> SleepTimerMode {
    match mode {
        CoreMode::Off => SleepTimerMode::Off,
        CoreMode::Time => SleepTimerMode::Time,
        CoreMode::EndOfSong => SleepTimerMode::EndOfSong,
        CoreMode::EndOfAlbum => SleepTimerMode::EndOfAlbum,
        CoreMode::EndOfQueue => SleepTimerMode::EndOfQueue,
    }
}

/// A generated qenum is a wrapper, so the match has a fallback arm (as `PlayQueueModel` does).
fn core_mode(mode: SleepTimerMode) -> CoreMode {
    match mode {
        SleepTimerMode::Time => CoreMode::Time,
        SleepTimerMode::EndOfSong => CoreMode::EndOfSong,
        SleepTimerMode::EndOfAlbum => CoreMode::EndOfAlbum,
        SleepTimerMode::EndOfQueue => CoreMode::EndOfQueue,
        _ => CoreMode::Off,
    }
}

/// The state after a cancel: no timer, and the other values stay.
fn off_state(current: SleepTimerState) -> SleepTimerState {
    SleepTimerState {
        mode: CoreMode::Off,
        remaining_seconds: 0,
        fading: false,
        ..current
    }
}

fn send(command: Command) -> Option<CommandId> {
    runtime::core().map(|core| core.send(command))
}
