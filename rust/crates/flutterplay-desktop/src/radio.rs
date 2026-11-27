//! `RadioStations`, the internet radio stations of the server, as a list model. It is the Rust port of the C++ class
//! `RadioStations` (`src/ui/glue/radiostations.h`).
//!
//! The model loads the stations when the session is ready, clears them when the server changes or the session is not ready, and
//! reads them again on `refresh`, at the end of a sync, when the device goes online again, and on `Update::RadioStationsChanged`.
//!
//! A write that the input rules refuse shows its text at once. The core checks the same rules and sends its own notices. This
//! object does not show the notices of the input, so each error comes once.
//!
//! NAMES. The C++ class `RadioStations` is still in the program until the cutover ends, so this class is in the namespace
//! `Flutterplay::Rust`. Its group rule (no station in a group) comes with the group objects (S23). The core checks it too.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QModelIndex, QString, QVariant};
use flutterplay_core::{Command, CoreError, NoticeCode, SessionPhase, Update};
use flutterplay_desktop_logic::backend::message_of;
use flutterplay_desktop_logic::bookmarks::{WriteRefusal, write_refusal};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::radio::{
    self as rules, InputError, role_names, rows_of_station, station_text,
};
use flutterplay_types::InternetRadioStation;

use ffi::{
    radio_added_text, radio_address_text, radio_deleted_text, radio_home_page_text,
    radio_in_group_text, radio_missing_input_text, radio_offline_text, radio_station_value,
    radio_updated_text,
};

use crate::backend::{OfflineMode as OfflineModeRust, translate};
use crate::qt_support::dispatcher::subscribe;
use crate::runtime;
use crate::search::block_on_core;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
    }

    unsafe extern "C++" {
        include!("flutterplay_desktop/src/backend.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type OfflineMode;
    }

    // The texts and the value of a station (src/ui/shim/radio.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/radio.h");
        #[rust_name = "radio_offline_text"]
        fn radioOfflineText() -> QString;
        #[rust_name = "radio_in_group_text"]
        fn radioInGroupText() -> QString;
        #[rust_name = "radio_missing_input_text"]
        fn radioMissingInputText() -> QString;
        #[rust_name = "radio_home_page_text"]
        fn radioHomePageText() -> QString;
        #[rust_name = "radio_address_text"]
        fn radioAddressText() -> QString;
        #[rust_name = "radio_added_text"]
        fn radioAddedText() -> QString;
        #[rust_name = "radio_updated_text"]
        fn radioUpdatedText() -> QString;
        #[rust_name = "radio_deleted_text"]
        fn radioDeletedText() -> QString;
        #[rust_name = "radio_station_value"]
        fn radioStationValue(
            id: &QString,
            name: &QString,
            stream_url: &QString,
            home_page_url: &QString,
            cover_art_id: &QString,
        ) -> QVariant;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(i32, count, READ, NOTIFY = count_changed)]
        #[qproperty(bool, loading, READ, NOTIFY = loading_changed)]
        #[qproperty(bool, loaded, READ, NOTIFY = loaded_changed)]
        #[qproperty(QString, error_message, READ, NOTIFY = error_changed)]
        type RadioStations = super::RadioStationsRust;

        #[qsignal]
        fn count_changed(self: Pin<&mut RadioStations>);
        #[qsignal]
        fn loading_changed(self: Pin<&mut RadioStations>);
        #[qsignal]
        fn loaded_changed(self: Pin<&mut RadioStations>);
        #[qsignal]
        fn error_changed(self: Pin<&mut RadioStations>);
        #[qsignal]
        fn station_created(self: Pin<&mut RadioStations>);
        #[qsignal]
        fn station_updated(self: Pin<&mut RadioStations>, station_id: &QString);
        #[qsignal]
        fn station_deleted(self: Pin<&mut RadioStations>, station_id: &QString);
        #[qsignal]
        fn message(self: Pin<&mut RadioStations>, text: &QString);
        #[qsignal]
        fn error_occurred(self: Pin<&mut RadioStations>, text: &QString);

        /// Link the offline mode of the backend. Writes, refreshes, and playback read the offline state at once from it. Plain,
        /// not an invokable. The owner calls it once after both objects exist.
        ///
        /// # Safety
        /// `offline` must be null or point at a live `OfflineMode` until this object is destroyed.
        unsafe fn link_offline_mode(self: Pin<&mut RadioStations>, offline: *mut OfflineMode);

        /// Reload the stations from the server.
        #[qinvokable]
        fn refresh(self: Pin<&mut RadioStations>);
        /// Create a station on the server (C++ `createStation(QString,QString)`).
        #[qinvokable]
        #[cxx_name = "createStation"]
        fn create_station(self: Pin<&mut RadioStations>, name: &QString, stream_url: &QString);
        /// Create a station with a home page on the server (C++ `createStation(QString,QString,QString)`).
        #[qinvokable]
        #[cxx_name = "createStation"]
        fn create_station_with_home_page(
            self: Pin<&mut RadioStations>,
            name: &QString,
            stream_url: &QString,
            home_page_url: &QString,
        );
        /// Change a station on the server (C++ `updateStation(QString,QString,QString)`).
        #[qinvokable]
        #[cxx_name = "updateStation"]
        fn update_station(
            self: Pin<&mut RadioStations>,
            id: &QString,
            name: &QString,
            stream_url: &QString,
        );
        /// Change a station with a home page on the server (C++ `updateStation(QString,QString,QString,QString)`).
        #[qinvokable]
        #[cxx_name = "updateStation"]
        fn update_station_with_home_page(
            self: Pin<&mut RadioStations>,
            id: &QString,
            name: &QString,
            stream_url: &QString,
            home_page_url: &QString,
        );
        /// Delete a station on the server.
        #[qinvokable]
        fn delete_station(self: Pin<&mut RadioStations>, id: &QString);
        /// Replace the queue with the station of a row and play it.
        #[qinvokable]
        fn play_station(self: Pin<&mut RadioStations>, row: i32);
        /// The station of a row as an InternetRadioStation value, or an invalid value for a wrong row.
        #[qinvokable]
        fn item(self: &RadioStations, row: i32) -> QVariant;
        /// True when the address uses the http or https scheme and has a host.
        #[qinvokable]
        fn is_valid_stream_url(self: &RadioStations, url: &QString) -> bool;

        #[cxx_override]
        fn data(self: &RadioStations, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        fn row_count(self: &RadioStations, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn role_names(self: &RadioStations) -> QHash_i32_QByteArray;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        fn begin_reset_model(self: Pin<&mut RadioStations>);
        #[inherit]
        fn end_reset_model(self: Pin<&mut RadioStations>);
        #[inherit]
        unsafe fn begin_remove_rows(
            self: Pin<&mut RadioStations>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_remove_rows(self: Pin<&mut RadioStations>);
    }

    impl cxx_qt::Threading for RadioStations {}
    impl cxx_qt::Initialize for RadioStations {}
}

pub use ffi::RadioStations;

/// What the object takes from the core.
enum Feed {
    Session {
        ready: bool,
        epoch: u64,
        syncing: bool,
    },
    Offline(bool),
    StationsChanged,
    Refused(CoreError),
    /// The core created, changed, or deleted a station. The detail is the id of the station (empty after a create).
    Notice {
        code: NoticeCode,
        id: String,
    },
}

struct Feeds(Vec<Feed>);

impl Delta for Feeds {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// The state of the model.
pub struct RadioStationsRust {
    stations: Vec<InternetRadioStation>,
    count: i32,
    loading: bool,
    loaded: bool,
    error_message: QString,
    ready: bool,
    epoch: Option<u64>,
    syncing: bool,
    offline: bool,
    offline_mode: *mut ffi::OfflineMode,
    /// Changes with each read and each clear. The object drops an answer of an older read.
    serial: u64,
    registration: Option<Registration>,
}

impl Default for RadioStationsRust {
    fn default() -> Self {
        Self {
            stations: Vec::new(),
            count: 0,
            loading: false,
            loaded: false,
            error_message: QString::default(),
            ready: false,
            epoch: None,
            syncing: false,
            offline: false,
            offline_mode: std::ptr::null_mut(),
            serial: 0,
            registration: None,
        }
    }
}

impl cxx_qt::Initialize for RadioStations {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| {
                let feed = match update {
                    Update::Session(state) => Feed::Session {
                        ready: state.phase == SessionPhase::Ready,
                        epoch: state.server_epoch,
                        syncing: state.syncing,
                    },
                    Update::Offline(state) => Feed::Offline(state.is_offline()),
                    Update::RadioStationsChanged => Feed::StationsChanged,
                    Update::RadioStationFailed(error) => Feed::Refused(error.clone()),
                    Update::Notice(notice)
                        if matches!(
                            notice.code,
                            NoticeCode::RadioStationCreated
                                | NoticeCode::RadioStationUpdated
                                | NoticeCode::RadioStationDeleted
                                | NoticeCode::NotAvailableInGroup
                        ) =>
                    {
                        Feed::Notice {
                            code: notice.code,
                            id: notice.detail.clone(),
                        }
                    }
                    _ => return None,
                };
                Some(Feeds(vec![feed]))
            },
            Self::apply_feeds,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl RadioStations {
    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        for feed in feeds.0 {
            match feed {
                Feed::Session {
                    ready,
                    epoch,
                    syncing,
                } => self.as_mut().apply_session(ready, epoch, syncing),
                Feed::Offline(offline) => {
                    let (was, ready, loaded, loading) = {
                        let state = self.as_mut().rust_mut().get_mut();
                        let was = state.offline;
                        state.offline = offline;
                        (was, state.ready, state.loaded, state.loading)
                    };
                    if was && !offline && ready && !loaded && !loading {
                        self.as_mut().refresh();
                    }
                }
                Feed::StationsChanged => self.as_mut().refresh(),
                Feed::Refused(error) => {
                    let message = message_of(&error);
                    let text = translate(message.text, &message.detail, message.number);
                    self.as_mut().error_occurred(&text);
                }
                Feed::Notice { code, id } => match code {
                    NoticeCode::RadioStationCreated => {
                        self.as_mut().station_created();
                        let text = radio_added_text();
                        self.as_mut().message(&text);
                    }
                    NoticeCode::RadioStationUpdated => {
                        let id = QString::from(id.as_str());
                        self.as_mut().station_updated(&id);
                        let text = radio_updated_text();
                        self.as_mut().message(&text);
                    }
                    NoticeCode::NotAvailableInGroup => {
                        // A station does not play in a group (the core refuses it).
                        let text = radio_in_group_text();
                        self.as_mut().error_occurred(&text);
                    }
                    _ => self.as_mut().apply_deleted(&id),
                },
            }
        }
    }

    /// The server changed or the session ended. A new server clears the model and reads the stations. A sync that ends while the
    /// session is ready reads them again, as the C++ class does.
    fn apply_session(mut self: Pin<&mut Self>, ready: bool, epoch: u64, syncing: bool) {
        let (changed, sync_ended) = {
            let state = self.as_mut().rust_mut().get_mut();
            state.ready = ready;
            let changed = state.epoch != Some(epoch);
            state.epoch = Some(epoch);
            let sync_ended = state.syncing && !syncing;
            state.syncing = syncing;
            (changed, sync_ended)
        };
        if !ready {
            self.as_mut().clear();
        } else if changed {
            self.as_mut().clear();
            self.as_mut().refresh();
        } else if sync_ended {
            self.as_mut().refresh();
        }
    }

    fn clear(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().get_mut().serial += 1;
        self.as_mut().set_loading(false);
        self.as_mut().set_loaded(false);
        self.as_mut().set_error(QString::default());
        self.as_mut().set_stations(Vec::new());
    }

    fn set_loading(mut self: Pin<&mut Self>, loading: bool) {
        if self.rust().loading != loading {
            self.as_mut().rust_mut().get_mut().loading = loading;
            self.as_mut().loading_changed();
        }
    }

    fn set_loaded(mut self: Pin<&mut Self>, loaded: bool) {
        if self.rust().loaded != loaded {
            self.as_mut().rust_mut().get_mut().loaded = loaded;
            self.as_mut().loaded_changed();
        }
    }

    fn set_error(mut self: Pin<&mut Self>, text: QString) {
        if self.rust().error_message != text {
            self.as_mut().rust_mut().get_mut().error_message = text;
            self.as_mut().error_changed();
        }
    }

    fn set_stations(mut self: Pin<&mut Self>, stations: Vec<InternetRadioStation>) {
        let before = self.rust().count;
        self.as_mut().begin_reset_model();
        let count = i32::try_from(stations.len()).unwrap_or(i32::MAX);
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.stations = stations;
            state.count = count;
        }
        self.as_mut().end_reset_model();
        if before != count {
            self.as_mut().count_changed();
        }
    }

    /// Set the link to the offline mode of the backend.
    ///
    /// # Safety
    /// See the declaration in the bridge.
    unsafe fn link_offline_mode(mut self: Pin<&mut Self>, offline: *mut ffi::OfflineMode) {
        self.as_mut().rust_mut().get_mut().offline_mode = offline;
    }

    /// True while the offline state is offline: from the linked offline mode if linked, else from the core update.
    fn is_offline(&self) -> bool {
        let offline = self.rust().offline_mode;
        if offline.is_null() {
            return self.rust().offline;
        }
        // SAFETY: the owner of the offline mode keeps it alive until this object is destroyed (see `link_offline_mode`).
        let offline = unsafe { &*(offline as *const OfflineModeRust) };
        offline.is_shown_offline()
    }

    /// Read the stations of the server on a thread. A refusal of the rules (no ready server, or offline) does nothing here.
    fn refresh(mut self: Pin<&mut Self>) {
        let (ready, offline) = (self.rust().ready, self.is_offline());
        if write_refusal(ready, offline).is_some() {
            return;
        }
        let serial = {
            let state = self.as_mut().rust_mut().get_mut();
            state.serial += 1;
            state.serial
        };
        self.as_mut().set_loading(true);
        self.as_mut().set_error(QString::default());
        let Some(core) = runtime::core() else {
            self.as_mut().set_loading(false);
            return;
        };
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let answer = block_on_core(core.radio_stations());
            let _ = thread.queue(move |object| object.apply_read(serial, answer));
        });
    }

    fn apply_read(
        mut self: Pin<&mut Self>,
        serial: u64,
        answer: Result<Vec<InternetRadioStation>, CoreError>,
    ) {
        if serial != self.rust().serial {
            return;
        }
        self.as_mut().set_loading(false);
        match answer {
            Ok(list) => {
                self.as_mut().set_stations(list);
                self.as_mut().set_loaded(true);
            }
            Err(error) => {
                let message = message_of(&error);
                let text = translate(message.text, &message.detail, message.number);
                self.as_mut().set_error(text.clone());
                self.as_mut().error_occurred(&text);
            }
        }
    }

    /// The core deleted a station: its rows go at once, and the signal and the message follow.
    fn apply_deleted(mut self: Pin<&mut Self>, station_id: &str) {
        let rows = rows_of_station(&self.rust().stations, station_id);
        for row in rows {
            let index = QModelIndex::default();
            let position = i32::try_from(row).unwrap_or(i32::MAX);
            // SAFETY: the row is a row of the list that the model holds, and the model removes it at once.
            unsafe { self.as_mut().begin_remove_rows(&index, position, position) };
            {
                let state = self.as_mut().rust_mut().get_mut();
                state.stations.remove(row);
                state.count = i32::try_from(state.stations.len()).unwrap_or(i32::MAX);
            }
            // SAFETY: this ends the removal that began above.
            unsafe { self.as_mut().end_remove_rows() };
            self.as_mut().count_changed();
        }
        let id = QString::from(station_id);
        self.as_mut().station_deleted(&id);
        let text = radio_deleted_text();
        self.as_mut().message(&text);
    }

    /// The refusal of a write: the offline text is shown, the other refusal is silent.
    fn refused_write(mut self: Pin<&mut Self>) -> bool {
        match write_refusal(self.rust().ready, self.is_offline()) {
            None => false,
            Some(WriteRefusal::NoServer) => true,
            Some(WriteRefusal::Offline) => {
                let text = radio_offline_text();
                self.as_mut().error_occurred(&text);
                true
            }
        }
    }

    /// Show the error of the user input. True when the input is refused.
    fn input_refused(
        mut self: Pin<&mut Self>,
        name: &QString,
        stream_url: &QString,
        home_page_url: &QString,
    ) -> bool {
        let checked = rules::check_input(
            &name.to_string(),
            &stream_url.to_string(),
            &home_page_url.to_string(),
        );
        let text = match checked {
            Ok(()) => return false,
            Err(InputError::NameOrStream) => radio_missing_input_text(),
            Err(InputError::HomePage) => radio_home_page_text(),
        };
        self.as_mut().error_occurred(&text);
        true
    }

    fn send(&self, command: Command) {
        if let Some(core) = runtime::core() {
            core.send(command);
        }
    }

    fn create_station(self: Pin<&mut Self>, name: &QString, stream_url: &QString) {
        self.create(name, stream_url, &QString::default());
    }

    fn create_station_with_home_page(
        self: Pin<&mut Self>,
        name: &QString,
        stream_url: &QString,
        home_page_url: &QString,
    ) {
        self.create(name, stream_url, home_page_url);
    }

    fn create(
        mut self: Pin<&mut Self>,
        name: &QString,
        stream_url: &QString,
        home_page_url: &QString,
    ) {
        if self.as_mut().refused_write()
            || self.as_mut().input_refused(name, stream_url, home_page_url)
        {
            return;
        }
        self.send(Command::CreateRadioStation {
            name: name.to_string(),
            stream_url: stream_url.to_string(),
            home_page_url: home_page_url.to_string(),
        });
    }

    fn update_station(self: Pin<&mut Self>, id: &QString, name: &QString, stream_url: &QString) {
        self.update(id, name, stream_url, &QString::default());
    }

    fn update_station_with_home_page(
        self: Pin<&mut Self>,
        id: &QString,
        name: &QString,
        stream_url: &QString,
        home_page_url: &QString,
    ) {
        self.update(id, name, stream_url, home_page_url);
    }

    fn update(
        mut self: Pin<&mut Self>,
        id: &QString,
        name: &QString,
        stream_url: &QString,
        home_page_url: &QString,
    ) {
        let id = id.to_string();
        if id.is_empty()
            || self.as_mut().refused_write()
            || self.as_mut().input_refused(name, stream_url, home_page_url)
        {
            return;
        }
        self.send(Command::UpdateRadioStation {
            id,
            name: name.to_string(),
            stream_url: stream_url.to_string(),
            home_page_url: home_page_url.to_string(),
        });
    }

    fn delete_station(mut self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        if id.is_empty() || self.as_mut().refused_write() {
            return;
        }
        self.send(Command::DeleteRadioStation { id });
    }

    fn play_station(mut self: Pin<&mut Self>, row: i32) {
        let Some(station) = usize::try_from(row)
            .ok()
            .and_then(|row| self.rust().stations.get(row))
            .cloned()
        else {
            return;
        };
        if self.is_offline() {
            let text = radio_offline_text();
            self.as_mut().error_occurred(&text);
            return;
        }
        if !rules::is_valid_stream_url(&station.stream_url) {
            let text = radio_address_text();
            self.as_mut().error_occurred(&text);
            return;
        }
        self.send(Command::PlayRadio {
            station_id: station.id,
            name: station.name,
            stream_url: station.stream_url,
            cover_art_id: station.cover_art_id,
        });
    }

    fn item(&self, row: i32) -> QVariant {
        let station = usize::try_from(row)
            .ok()
            .and_then(|row| self.rust().stations.get(row));
        match station {
            Some(station) => radio_station_value(
                &QString::from(station.id.as_str()),
                &QString::from(station.name.as_str()),
                &QString::from(station.stream_url.as_str()),
                &QString::from(station.home_page_url.as_str()),
                &QString::from(station.cover_art_id.as_str()),
            ),
            None => QVariant::default(),
        }
    }

    fn is_valid_stream_url(&self, url: &QString) -> bool {
        rules::is_valid_stream_url(&url.to_string())
    }

    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            self.rust().count
        }
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let station = (index.is_valid() && !index.parent().is_valid())
            .then(|| usize::try_from(index.row()).ok())
            .flatten()
            .and_then(|row| self.rust().stations.get(row));
        match station.and_then(|station| station_text(station, role)) {
            Some(text) => QVariant::from(&QString::from(text)),
            None => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut names = QHash::<QHashPair_i32_QByteArray>::default();
        for (number, name) in role_names() {
            names.insert(number, QByteArray::from(name));
        }
        names
    }
}
