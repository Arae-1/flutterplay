//! `Equalizer`, the equalizer of the settings page: the switch, the preamp, the gains of the ten bands, the automatic headroom, and the
//! presets. It is the Rust port of the C++ class `Equalizer` (`src/ui/glue/equalizer.h`). The rules are in
//! `flutterplay_desktop_logic::equalizer`.
//!
//! The object shows a change at once (as the C++ class does) and sends the full settings to the core (`Command::SetEqualizer`). The core
//! answers with `Update::Equalizer`; the object takes that answer. The user presets are kept here (the UI stores them) and sent to the
//! core (`Command::SetEqualizerUserPresets`). A change made before the core runs waits: the object sends its values when the core
//! sends its first state.
//!
//! NAMES. The C++ class `Equalizer` is still in the program, so this class is in the namespace `Flutterplay::Rust`. The class is anonymous in
//! QML (owned by the playback object).

use std::pin::Pin;
use std::sync::Mutex;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QString, QStringList, QVariant};
use flutterplay_core::{Command, EqSettings, EqualizerPreset, EqualizerState, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::equalizer::{
    can_save_name, clamp, current_preset, delete_user_preset, find_preset, headroom,
    save_user_preset, with_gain, with_preset,
};

use crate::qt_support::dispatcher::subscribe;
use crate::runtime;

/// The newest state of the core that the object has seen. Only a test reads it.
static LAST_CORE: Mutex<Option<EqSettings>> = Mutex::new(None);

/// Forget the last state of the core (a new core starts without one).
pub fn forget_last_core() {
    *LAST_CORE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
}

/// The gains that the core sent last, for the tests of the object (`None` before the first state of the core).
pub fn last_core_settings() -> Option<EqSettings> {
    *LAST_CORE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/core/qlist/qlist_QVariant.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
    }

    // The texts and the entries of the lists (src/ui/shim/equalizertexts.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/equalizertexts.h");
        #[rust_name = "preset_title"]
        fn equalizerPresetTitle(id: &QString) -> QString;
        #[rust_name = "band_labels"]
        fn equalizerBandLabels() -> QStringList;
        #[rust_name = "preset_entry"]
        fn equalizerPresetEntry(id: &QString, name: &QString, built_in: bool) -> QVariant;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(bool, enabled, READ = enabled_value, WRITE = set_enabled, NOTIFY = settings_changed)]
        #[qproperty(f64, preamp_db, READ = preamp_value, WRITE = set_preamp_db, NOTIFY = settings_changed)]
        #[qproperty(QList_QVariant, gains_db, READ = gains_list, NOTIFY = settings_changed)]
        #[qproperty(bool, auto_headroom, READ = auto_headroom_value, WRITE = set_auto_headroom, NOTIFY = settings_changed)]
        #[qproperty(f64, headroom_db, READ = headroom_value, NOTIFY = settings_changed)]
        #[qproperty(QList_QVariant, presets, READ = presets_list, NOTIFY = presets_changed)]
        #[qproperty(QString, current_preset, READ = current_preset_id, NOTIFY = settings_changed)]
        #[qproperty(QStringList, band_labels, READ = band_label_list, CONSTANT)]
        #[qproperty(f64, min_gain_db, READ, CONSTANT)]
        #[qproperty(f64, max_gain_db, READ, CONSTANT)]
        type Equalizer = super::EqualizerRust;

        #[qsignal]
        fn settings_changed(self: Pin<&mut Equalizer>);
        #[qsignal]
        fn presets_changed(self: Pin<&mut Equalizer>);

        /// Set the gain of one band in dB. A band outside the range does nothing. A gain outside the range moves to the range.
        #[qinvokable]
        fn set_gain(self: Pin<&mut Equalizer>, band: i32, db: f64);
        /// Set the gains and the preamp of a preset. The switch on and off stays.
        #[qinvokable]
        fn apply_preset(self: Pin<&mut Equalizer>, id: &QString);
        /// True when savePreset() accepts the name.
        #[qinvokable]
        fn can_save_preset(self: &Equalizer, name: &QString) -> bool;
        /// Save the gains and the preamp as a user preset. A user preset with the same name is replaced.
        #[qinvokable]
        fn save_preset(self: Pin<&mut Equalizer>, name: &QString) -> bool;
        /// Delete a user preset. A built-in preset cannot be deleted.
        #[qinvokable]
        fn delete_preset(self: Pin<&mut Equalizer>, id: &QString);

        fn set_enabled(self: Pin<&mut Equalizer>, enabled: bool);
        fn set_preamp_db(self: Pin<&mut Equalizer>, db: f64);
        fn set_auto_headroom(self: Pin<&mut Equalizer>, enabled: bool);
        fn enabled_value(self: &Equalizer) -> bool;
        fn preamp_value(self: &Equalizer) -> f64;
        fn auto_headroom_value(self: &Equalizer) -> bool;
        fn gains_list(self: &Equalizer) -> QList_QVariant;
        fn headroom_value(self: &Equalizer) -> f64;
        fn presets_list(self: &Equalizer) -> QList_QVariant;
        fn current_preset_id(self: &Equalizer) -> QString;
        fn band_label_list(self: &Equalizer) -> QStringList;
    }

    impl cxx_qt::Threading for Equalizer {}
    impl cxx_qt::Initialize for Equalizer {}
}

pub use ffi::Equalizer;

/// The newest state of the core.
struct CoreState(EqualizerState);

impl Delta for CoreState {
    fn merge(&mut self, newer: Self) {
        *self = newer;
    }
}

/// The state of the object.
pub struct EqualizerRust {
    settings: EqSettings,
    user_presets: Vec<EqualizerPreset>,
    /// A change or a list of user presets waits for the core. The core is not running yet.
    pending: bool,
    /// The first state of the core has come (the core sends its values once it runs).
    core_started: bool,
    min_gain_db: f64,
    max_gain_db: f64,
    registration: Option<Registration>,
}

impl Default for EqualizerRust {
    fn default() -> Self {
        Self {
            settings: EqSettings::default(),
            user_presets: Vec::new(),
            pending: false,
            core_started: false,
            min_gain_db: EqSettings::MIN_GAIN_DB,
            max_gain_db: EqSettings::MAX_GAIN_DB,
            registration: None,
        }
    }
}

impl cxx_qt::Initialize for Equalizer {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Equalizer(state) => Some(CoreState(state.clone())),
                _ => None,
            },
            Self::apply_core_state,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl Equalizer {
    /// Take the state of the core. Its first state is the start: the values of the object go to the core when a change waited, else the
    /// object takes the state of the core. Later states are only recorded: an answer to an older command must not undo a newer change.
    fn apply_core_state(mut self: Pin<&mut Self>, state: CoreState) {
        *LAST_CORE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(state.0.settings);
        if self.rust().core_started {
            return;
        }
        self.as_mut().rust_mut().get_mut().core_started = true;
        if self.rust().pending {
            self.as_mut().push_to_core();
            return;
        }
        let settings = clamp(&state.0.settings);
        if settings != self.rust().settings {
            self.as_mut().rust_mut().get_mut().settings = settings;
            self.as_mut().settings_changed();
        }
    }

    /// Show new values. The object moves the values to their ranges. Nothing happens when they are the same.
    fn update(mut self: Pin<&mut Self>, settings: EqSettings) {
        let clamped = clamp(&settings);
        if clamped == self.rust().settings {
            return;
        }
        self.as_mut().rust_mut().get_mut().settings = clamped;
        self.as_mut().settings_changed();
        self.push_to_core();
    }

    /// Send the values and the user presets to the core, or wait until the core runs.
    fn push_to_core(mut self: Pin<&mut Self>) {
        match runtime::core() {
            Some(core) => {
                core.send(Command::SetEqualizer(self.rust().settings));
                core.send(Command::SetEqualizerUserPresets(
                    self.rust().user_presets.clone(),
                ));
                self.as_mut().rust_mut().get_mut().pending = false;
            }
            None => self.as_mut().rust_mut().get_mut().pending = true,
        }
    }

    fn set_user_presets(mut self: Pin<&mut Self>, presets: Vec<EqualizerPreset>) {
        if presets == self.rust().user_presets {
            return;
        }
        self.as_mut().rust_mut().get_mut().user_presets = presets;
        self.as_mut().presets_changed();
        // The current preset can change with the list.
        self.as_mut().settings_changed();
        self.push_to_core();
    }

    fn set_enabled(self: Pin<&mut Self>, enabled: bool) {
        let mut settings = self.rust().settings;
        settings.enabled = enabled;
        self.update(settings);
    }

    fn set_preamp_db(self: Pin<&mut Self>, db: f64) {
        let mut settings = self.rust().settings;
        settings.preamp_db = db;
        self.update(settings);
    }

    fn set_auto_headroom(self: Pin<&mut Self>, enabled: bool) {
        let mut settings = self.rust().settings;
        settings.auto_headroom = enabled;
        self.update(settings);
    }

    fn set_gain(self: Pin<&mut Self>, band: i32, db: f64) {
        if let Some(settings) = with_gain(&self.rust().settings, band, db) {
            self.update(settings);
        }
    }

    fn apply_preset(self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        let preset = find_preset(&id, &self.rust().user_presets).cloned();
        if let Some(preset) = preset {
            let settings = with_preset(&self.rust().settings, &preset);
            self.update(settings);
        }
    }

    fn can_save_preset(&self, name: &QString) -> bool {
        can_save_name(&name.to_string(), &self.built_in_names())
    }

    fn save_preset(mut self: Pin<&mut Self>, name: &QString) -> bool {
        let name = name.to_string();
        if !self.can_save_preset(&QString::from(name.as_str())) {
            return false;
        }
        let settings = self.rust().settings;
        let presets = save_user_preset(&self.rust().user_presets, &name, &settings);
        self.as_mut().set_user_presets(presets);
        true
    }

    fn delete_preset(mut self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        if let Some(presets) = delete_user_preset(&self.rust().user_presets, &id) {
            self.as_mut().set_user_presets(presets);
        }
    }

    fn enabled_value(&self) -> bool {
        self.rust().settings.enabled
    }

    fn preamp_value(&self) -> f64 {
        self.rust().settings.preamp_db
    }

    fn auto_headroom_value(&self) -> bool {
        self.rust().settings.auto_headroom
    }

    fn gains_list(&self) -> QList<QVariant> {
        let mut gains = QList::<QVariant>::default();
        for gain in self.rust().settings.gains_db {
            gains.append(QVariant::from(&gain));
        }
        gains
    }

    fn headroom_value(&self) -> f64 {
        headroom(&self.rust().settings)
    }

    fn built_in_names(&self) -> Vec<String> {
        flutterplay_desktop_logic::equalizer::built_in_presets()
            .iter()
            .map(|preset| ffi::preset_title(&QString::from(preset.id.as_str())).to_string())
            .collect()
    }

    fn presets_list(&self) -> QList<QVariant> {
        let mut list = QList::<QVariant>::default();
        for preset in flutterplay_desktop_logic::equalizer::built_in_presets() {
            let title = ffi::preset_title(&QString::from(preset.id.as_str()));
            list.append(ffi::preset_entry(
                &QString::from(preset.id.as_str()),
                &title,
                true,
            ));
        }
        for preset in &self.rust().user_presets {
            list.append(ffi::preset_entry(
                &QString::from(preset.id.as_str()),
                &QString::from(preset.name.as_str()),
                false,
            ));
        }
        list
    }

    fn current_preset_id(&self) -> QString {
        QString::from(
            current_preset(&self.rust().settings, &self.rust().user_presets)
                .unwrap_or_default()
                .as_str(),
        )
    }

    fn band_label_list(&self) -> QStringList {
        ffi::band_labels()
    }

    /// Return the stored user presets.
    pub(crate) fn current_user_presets(&self) -> Vec<EqualizerPreset> {
        self.rust().user_presets.clone()
    }

    /// Apply stored settings and user presets from `AppSettings`.
    pub(crate) fn apply_stored(
        mut self: Pin<&mut Self>,
        settings: EqSettings,
        user_presets: Vec<EqualizerPreset>,
    ) {
        let clamped = clamp(&settings);
        let presets_changed = user_presets != self.rust().user_presets;
        let settings_changed = clamped != self.rust().settings || presets_changed;
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.settings = clamped;
            state.user_presets = user_presets;
        }
        if presets_changed {
            self.as_mut().presets_changed();
        }
        if settings_changed {
            self.as_mut().settings_changed();
        }
        if self.rust().core_started {
            self.push_to_core();
        } else {
            self.as_mut().rust_mut().get_mut().pending = true;
        }
    }
}
