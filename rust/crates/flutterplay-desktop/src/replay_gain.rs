//! `ReplayGain`, the ReplayGain options of the settings page: the mode, the preamp, the gain of a song without a value, and the clipping
//! prevention. It is the Rust port of the C++ class `ReplayGain` (`src/ui/glue/replaygain.h`). The rules are in
//! `flutterplay_desktop_logic::replay_gain`.
//!
//! The object shows a change at once and sends the options to the core (`Command::SetReplayGain`). The core answers with
//! `Update::ReplayGain`, which the object takes. A change made before the core runs waits until the core sends its first state.
//!
//! NAMES. The C++ class `ReplayGain` is still in the program, so this class is in the namespace `Flutterplay::Rust`. The class is anonymous
//! in QML (owned by the playback object).

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QVariant};
use flutterplay_core::{Command, ReplayGainSettings, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::replay_gain::{mode_number, mode_of};

use crate::qt_support::dispatcher::subscribe;
use crate::runtime;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/core/qlist/qlist_QVariant.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
    }

    // The entries of the list of modes (src/ui/shim/equalizertexts.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/equalizertexts.h");
        #[rust_name = "mode_entry"]
        fn replayGainModeEntry(mode: i32) -> QVariant;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(i32, mode, READ = mode_value, WRITE = set_mode, NOTIFY = settings_changed)]
        #[qproperty(QList_QVariant, modes, READ = modes_list, CONSTANT)]
        #[qproperty(f64, preamp_db, READ = preamp_value, WRITE = set_preamp_db, NOTIFY = settings_changed)]
        #[qproperty(f64, fallback_db, READ = fallback_value, WRITE = set_fallback_db, NOTIFY = settings_changed)]
        #[qproperty(bool, prevent_clipping, READ = prevent_value, WRITE = set_prevent_clipping, NOTIFY = settings_changed)]
        #[qproperty(f64, min_preamp_db, READ, CONSTANT)]
        #[qproperty(f64, max_preamp_db, READ, CONSTANT)]
        #[qproperty(f64, min_fallback_db, READ, CONSTANT)]
        #[qproperty(f64, max_fallback_db, READ, CONSTANT)]
        type ReplayGain = super::ReplayGainRust;

        #[qsignal]
        fn settings_changed(self: Pin<&mut ReplayGain>);

        fn set_mode(self: Pin<&mut ReplayGain>, mode: i32);
        fn set_preamp_db(self: Pin<&mut ReplayGain>, db: f64);
        fn set_fallback_db(self: Pin<&mut ReplayGain>, db: f64);
        fn set_prevent_clipping(self: Pin<&mut ReplayGain>, prevent: bool);
        fn mode_value(self: &ReplayGain) -> i32;
        fn modes_list(self: &ReplayGain) -> QList_QVariant;
        fn preamp_value(self: &ReplayGain) -> f64;
        fn fallback_value(self: &ReplayGain) -> f64;
        fn prevent_value(self: &ReplayGain) -> bool;
    }

    impl cxx_qt::Threading for ReplayGain {}
    impl cxx_qt::Initialize for ReplayGain {}
}

pub use ffi::ReplayGain;

/// Forget the last state of the core (a new core starts without one).
pub fn forget_last_core() {
    *LAST_CORE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
}

/// The options that the core sent last, for the tests of the object (`None` before the first state of the core).
static LAST_CORE: std::sync::Mutex<Option<ReplayGainSettings>> = std::sync::Mutex::new(None);

/// The options that the core sent last.
pub fn last_core_settings() -> Option<ReplayGainSettings> {
    *LAST_CORE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The newest state of the core.
struct CoreSettings(ReplayGainSettings);

impl Delta for CoreSettings {
    fn merge(&mut self, newer: Self) {
        *self = newer;
    }
}

/// The state of the object.
pub struct ReplayGainRust {
    settings: ReplayGainSettings,
    /// A change waits for the core. The core is not running yet.
    pending: bool,
    /// The first state of the core has come.
    core_started: bool,
    min_preamp_db: f64,
    max_preamp_db: f64,
    min_fallback_db: f64,
    max_fallback_db: f64,
    registration: Option<Registration>,
}

impl Default for ReplayGainRust {
    fn default() -> Self {
        Self {
            settings: ReplayGainSettings::default(),
            pending: false,
            core_started: false,
            min_preamp_db: ReplayGainSettings::MIN_PREAMP_DB,
            max_preamp_db: ReplayGainSettings::MAX_PREAMP_DB,
            min_fallback_db: ReplayGainSettings::MIN_FALLBACK_DB,
            max_fallback_db: ReplayGainSettings::MAX_FALLBACK_DB,
            registration: None,
        }
    }
}

impl cxx_qt::Initialize for ReplayGain {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::ReplayGain(settings) => Some(CoreSettings(*settings)),
                _ => None,
            },
            Self::apply_core_state,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl ReplayGain {
    /// Take the state of the core. Its first state is the start (see the equalizer): a waiting change goes to the core, else the object
    /// takes the state. Later states are only recorded.
    fn apply_core_state(mut self: Pin<&mut Self>, state: CoreSettings) {
        *LAST_CORE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(state.0);
        if self.rust().core_started {
            return;
        }
        self.as_mut().rust_mut().get_mut().core_started = true;
        if self.rust().pending {
            self.as_mut().push_to_core();
            return;
        }
        let settings = state.0.clamped();
        if settings != self.rust().settings {
            self.as_mut().rust_mut().get_mut().settings = settings;
            self.as_mut().settings_changed();
        }
    }

    /// Show new options. The object moves the values to their ranges. Nothing happens when they are the same.
    fn update(mut self: Pin<&mut Self>, settings: ReplayGainSettings) {
        let clamped = settings.clamped();
        if clamped == self.rust().settings {
            return;
        }
        self.as_mut().rust_mut().get_mut().settings = clamped;
        self.as_mut().settings_changed();
        self.push_to_core();
    }

    fn push_to_core(mut self: Pin<&mut Self>) {
        match runtime::core() {
            Some(core) => {
                core.send(Command::SetReplayGain(self.rust().settings));
                self.as_mut().rust_mut().get_mut().pending = false;
            }
            None => self.as_mut().rust_mut().get_mut().pending = true,
        }
    }

    fn set_mode(self: Pin<&mut Self>, mode: i32) {
        let Some(mode) = mode_of(mode) else {
            return;
        };
        let mut settings = self.rust().settings;
        settings.mode = mode;
        self.update(settings);
    }

    fn set_preamp_db(self: Pin<&mut Self>, db: f64) {
        let mut settings = self.rust().settings;
        settings.preamp_db = db;
        self.update(settings);
    }

    fn set_fallback_db(self: Pin<&mut Self>, db: f64) {
        let mut settings = self.rust().settings;
        settings.fallback_db = db;
        self.update(settings);
    }

    fn set_prevent_clipping(self: Pin<&mut Self>, prevent: bool) {
        let mut settings = self.rust().settings;
        settings.prevent_clipping = prevent;
        self.update(settings);
    }

    fn mode_value(&self) -> i32 {
        mode_number(self.rust().settings.mode)
    }

    fn modes_list(&self) -> QList<QVariant> {
        let mut list = QList::<QVariant>::default();
        for number in 0..4 {
            list.append(ffi::mode_entry(number));
        }
        list
    }

    fn preamp_value(&self) -> f64 {
        self.rust().settings.preamp_db
    }

    fn fallback_value(&self) -> f64 {
        self.rust().settings.fallback_db
    }

    fn prevent_value(&self) -> bool {
        self.rust().settings.prevent_clipping
    }

    /// Apply stored ReplayGain settings from `AppSettings`.
    pub(crate) fn apply_stored(mut self: Pin<&mut Self>, settings: ReplayGainSettings) {
        let clamped = settings.clamped();
        let changed = clamped != self.rust().settings;
        if changed {
            self.as_mut().rust_mut().get_mut().settings = clamped;
            self.as_mut().settings_changed();
        }
        if self.rust().core_started {
            self.push_to_core();
        } else {
            self.as_mut().rust_mut().get_mut().pending = true;
        }
    }
}
