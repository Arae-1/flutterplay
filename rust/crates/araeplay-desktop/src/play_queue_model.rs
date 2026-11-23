//! `PlayQueueModel`, the view of the play queue. It is the Rust port of the C++ class `PlayQueueModel` (`src/core/queue/playqueuemodel.h`)
//! as the QML pages see it. The rules are in `araeplay_desktop_logic::play_queue`.
//!
//! The view does not own the queue. It takes the updates of the core (`Update::Queue`, `Update::Player`) through the dispatcher, once
//! `follow_updates` runs. A QML call sends a command to the core through the command sender, and returns at once. The rows and the
//! current song change only when the update of the core comes back.
//!
//! NAMES. The C++ class `PlayQueueModel` is still in the program until the cutover ends, so this class is in the namespace
//! `Araeplay::Rust`. The enum is `PlayQueueModelRepeatMode`; QML sees `RepeatMode` through the shim `PlayQueueModelEnums`.

use std::pin::Pin;
use std::sync::mpsc::Sender;

use araeplay_core::Command;
use araeplay_desktop_logic::dispatcher::Registration;
use araeplay_desktop_logic::fields::{FIRST_ROLE, SONG_ROLES, role_value};
use araeplay_desktop_logic::play_queue::{
    QueueDelta, QueueFeed, QueueHost, QueueState, apply_feeds, clear_at_once, is_row, queue_delta,
};
use araeplay_desktop_logic::rows::RowsModel;
use araeplay_queue::{QueueEntry, RepeatMode};
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QModelIndex, QVariant};

use crate::group_playback::CLEARS_AT_ONCE;
use crate::qt_support::cleared;
use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::rows::rows_host;
use crate::qt_support::variant::field_variant;

/// The role of the flag "is the current song" (after the properties of a song).
const IS_CURRENT_ROLE: i32 = FIRST_ROLE + SONG_ROLES.len() as i32;

#[cxx_qt::bridge]
pub(crate) mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qbytearray.h");
        type QByteArray = cxx_qt_lib::QByteArray;
        include!("cxx-qt-lib/qhash_i32_QByteArray.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/core/qlist/qlist_i32.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
    }

    // The modes of the queue. The Rust object of the modes is a C++ class of the same namespace.
    unsafe extern "C++" {
        include!("araeplay_desktop/src/playback_modes.cxxqt.h");
        #[namespace = "Araeplay::Rust"]
        type PlaybackModes;
    }

    /// The repeat modes. The values are those of the C++ enum.
    #[qenum(PlayQueueModel)]
    enum PlayQueueModelRepeatMode {
        RepeatOff,
        RepeatAll,
        RepeatOne,
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[namespace = "Araeplay::Rust"]
        #[qproperty(i32, count, READ = count_value, NOTIFY = count_changed)]
        #[qproperty(i32, current_index, READ = current_index_value, NOTIFY = current_index_changed)]
        #[qproperty(bool, shuffle, READ = shuffle_value, WRITE = set_shuffle, NOTIFY = shuffle_changed)]
        #[qproperty(PlayQueueModelRepeatMode, repeat, READ = repeat_value, WRITE = set_repeat, NOTIFY = repeat_changed)]
        #[qproperty(*mut PlaybackModes, modes, READ, CONSTANT)]
        type PlayQueueModel = super::PlayQueueModelRust;

        #[qsignal]
        fn content_changed(self: Pin<&mut PlayQueueModel>);
        #[qsignal]
        fn count_changed(self: Pin<&mut PlayQueueModel>);
        #[qsignal]
        fn current_index_changed(self: Pin<&mut PlayQueueModel>);
        #[qsignal]
        fn current_song_changed(self: Pin<&mut PlayQueueModel>);
        #[qsignal]
        fn current_song_data_changed(self: Pin<&mut PlayQueueModel>);
        #[qsignal]
        fn playable_changed(self: Pin<&mut PlayQueueModel>);
        #[qsignal]
        fn shuffle_changed(self: Pin<&mut PlayQueueModel>);
        #[qsignal]
        fn repeat_changed(self: Pin<&mut PlayQueueModel>);
        /// The song of the current row, after each update of the queue. The shim connects it to the controller (QVariant gadget, or
        /// an invalid value when the row has no song).
        #[qsignal]
        fn current_song_offered(self: Pin<&mut PlayQueueModel>, song: QVariant);

        fn count_value(self: &PlayQueueModel) -> i32;
        fn current_index_value(self: &PlayQueueModel) -> i32;
        fn shuffle_value(self: &PlayQueueModel) -> bool;
        fn repeat_value(self: &PlayQueueModel) -> PlayQueueModelRepeatMode;
        fn set_shuffle(self: Pin<&mut PlayQueueModel>, shuffle: bool);
        fn set_repeat(self: Pin<&mut PlayQueueModel>, repeat: PlayQueueModelRepeatMode);

        /// Set the modes of the queue. The queue does not own them. Called once, before the first update.
        unsafe fn set_modes(self: Pin<&mut PlayQueueModel>, modes: *mut PlaybackModes);
        /// Show a repeat mode at once, without the core. The controller sends it on `repeatRequested` (see `repeat_index`).
        #[qinvokable]
        fn show_repeat(self: Pin<&mut PlayQueueModel>, repeat: i32);
        /// Show the shuffle switch at once, without the core. The controller sends it on `shuffleRequested`.
        #[qinvokable]
        fn show_shuffle(self: Pin<&mut PlayQueueModel>, shuffle: bool);
        /// Show the current row at once, without the core. The playback object sends it on `playRequested`.
        #[qinvokable]
        fn show_current_index(self: Pin<&mut PlayQueueModel>, row: i32);
        /// Take the updates of the core from now on. A second call does nothing.
        fn follow_updates(self: Pin<&mut PlayQueueModel>);
        /// Send the commands of the calls to the core, through the forwarder of the playback object.
        fn set_command_forwarder(self: Pin<&mut PlayQueueModel>);

        /// Ask the core to play the song of a row. Returns false for a row outside the queue.
        #[qinvokable]
        fn set_current_index(self: Pin<&mut PlayQueueModel>, row: i32) -> bool;
        /// Ask the core to remove the entry of a row. Returns false for a row outside the queue.
        #[qinvokable]
        fn remove_at(self: Pin<&mut PlayQueueModel>, row: i32) -> bool;
        /// Ask the core to move the entry of a row to another row. Returns false when a row is outside the queue.
        #[qinvokable]
        #[cxx_name = "move"]
        fn move_entry(self: Pin<&mut PlayQueueModel>, from: i32, to: i32) -> bool;
        /// Ask the core to clear the queue.
        #[qinvokable]
        fn clear(self: Pin<&mut PlayQueueModel>);
        /// The song in a row as a Song value. Invalid for a wrong row.
        #[qinvokable]
        fn item(self: &PlayQueueModel, row: i32) -> QVariant;

        #[cxx_override]
        fn data(self: &PlayQueueModel, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        fn row_count(self: &PlayQueueModel, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn role_names(self: &PlayQueueModel) -> QHash_i32_QByteArray;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        fn begin_reset_model(self: Pin<&mut PlayQueueModel>);
        #[inherit]
        fn end_reset_model(self: Pin<&mut PlayQueueModel>);
        #[inherit]
        unsafe fn begin_insert_rows(
            self: Pin<&mut PlayQueueModel>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_insert_rows(self: Pin<&mut PlayQueueModel>);
        #[inherit]
        unsafe fn begin_remove_rows(
            self: Pin<&mut PlayQueueModel>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_remove_rows(self: Pin<&mut PlayQueueModel>);
        #[inherit]
        unsafe fn begin_move_rows(
            self: Pin<&mut PlayQueueModel>,
            source_parent: &QModelIndex,
            source_first: i32,
            source_last: i32,
            destination_parent: &QModelIndex,
            destination_child: i32,
        ) -> bool;
        #[inherit]
        unsafe fn end_move_rows(self: Pin<&mut PlayQueueModel>);
        #[inherit]
        fn index(self: &PlayQueueModel, row: i32, column: i32, parent: &QModelIndex)
        -> QModelIndex;
        #[inherit]
        #[qsignal]
        fn data_changed(
            self: Pin<&mut PlayQueueModel>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );
    }

    impl cxx_qt::Threading for PlayQueueModel {}
}

pub use ffi::PlayQueueModel;

rows_host!(QueueRows, PlayQueueModel, QueueEntry, rows);

/// The state of the view.
pub struct PlayQueueModelRust {
    rows: RowsModel<QueueEntry>,
    state: QueueState,
    modes: *mut ffi::PlaybackModes,
    /// The commands of the QML calls go here. Empty until the playback object sets it.
    command_sender: Option<Sender<Command>>,
    /// The subscription to the updates of the core. It exists once `follow_updates` ran.
    registration: Option<Registration>,
}

impl Default for PlayQueueModelRust {
    fn default() -> Self {
        Self {
            rows: RowsModel::default(),
            state: QueueState::default(),
            modes: std::ptr::null_mut(),
            command_sender: None,
            registration: None,
        }
    }
}

impl QueueHost for QueueRows<'_> {
    fn queue_state(&self) -> &QueueState {
        &CxxQtType::rust(&*self.0).state
    }

    fn queue_state_mut(&mut self) -> &mut QueueState {
        &mut CxxQtType::rust_mut(self.0.as_mut()).get_mut().state
    }

    fn content_changed(&mut self) {
        self.0.as_mut().content_changed();
    }

    fn count_changed(&mut self) {
        self.0.as_mut().count_changed();
    }

    fn current_index_changed(&mut self) {
        self.0.as_mut().current_index_changed();
    }

    fn current_song_changed(&mut self) {
        self.0.as_mut().current_song_changed();
    }

    fn current_song_data_changed(&mut self) {
        self.0.as_mut().current_song_data_changed();
    }

    fn shuffle_changed(&mut self) {
        self.0.as_mut().shuffle_changed();
    }

    fn repeat_changed(&mut self) {
        self.0.as_mut().repeat_changed();
    }
}

impl PlayQueueModelRust {
    /// Set the sender of the commands. The playback object calls it through the Rust side; the QML pages never do.
    pub fn set_command_sender(&mut self, sender: Sender<Command>) {
        self.command_sender = Some(sender);
    }
}

fn to_queue_mode(repeat: ffi::PlayQueueModelRepeatMode) -> RepeatMode {
    match repeat {
        ffi::PlayQueueModelRepeatMode::RepeatAll => RepeatMode::All,
        ffi::PlayQueueModelRepeatMode::RepeatOne => RepeatMode::One,
        _ => RepeatMode::Off,
    }
}

/// The index of a repeat mode in a signal of the controller and the slot `show_repeat`. The C++ enums differ by the bridge, so the
/// index is the value that crosses the connection.
pub(crate) fn repeat_index(repeat: RepeatMode) -> i32 {
    match repeat {
        RepeatMode::Off => 0,
        RepeatMode::All => 1,
        RepeatMode::One => 2,
    }
}

fn repeat_from_index(index: i32) -> RepeatMode {
    match index {
        1 => RepeatMode::All,
        2 => RepeatMode::One,
        _ => RepeatMode::Off,
    }
}

fn from_queue_mode(repeat: RepeatMode) -> ffi::PlayQueueModelRepeatMode {
    match repeat {
        RepeatMode::Off => ffi::PlayQueueModelRepeatMode::RepeatOff,
        RepeatMode::All => ffi::PlayQueueModelRepeatMode::RepeatAll,
        RepeatMode::One => ffi::PlayQueueModelRepeatMode::RepeatOne,
    }
}

impl PlayQueueModel {
    fn count_value(&self) -> i32 {
        self.rust().rows.len() as i32
    }

    fn current_index_value(&self) -> i32 {
        self.rust().state.current_index
    }

    pub(crate) fn shuffle_value(&self) -> bool {
        self.rust().state.shuffle
    }

    fn repeat_value(&self) -> ffi::PlayQueueModelRepeatMode {
        from_queue_mode(self.rust().state.repeat)
    }

    /// Set the shuffle switch at once, as the C++ queue does. The core confirms it later.
    fn set_shuffle(mut self: Pin<&mut Self>, shuffle: bool) {
        if self.as_mut().show_shuffle_mode(shuffle) {
            self.send_command(Command::SetShuffle(shuffle));
        }
    }

    fn show_shuffle(self: Pin<&mut Self>, shuffle: bool) {
        self.show_shuffle_mode(shuffle);
    }

    /// Show the shuffle switch. Returns false when it is shown already.
    fn show_shuffle_mode(mut self: Pin<&mut Self>, shuffle: bool) -> bool {
        if self.rust().state.shuffle == shuffle {
            return false;
        }
        self.as_mut().rust_mut().get_mut().state.shuffle = shuffle;
        self.as_mut().shuffle_changed();
        true
    }

    /// Show the current row at once. The rows of the new list come later, so the song is not offered here: the playback object
    /// offers the song of the play.
    fn show_current_index(mut self: Pin<&mut Self>, row: i32) {
        if self.rust().state.current_index == row {
            return;
        }
        self.as_mut().rust_mut().get_mut().state.current_index = row;
        self.as_mut().current_index_changed();
    }

    /// Offer the song of the current row to the controller. An invalid value means no song.
    fn offer_current_song(mut self: Pin<&mut Self>) {
        let row = self.rust().state.current_index;
        let song = self
            .rust()
            .rows
            .get_signed(row)
            .map(|entry| crate::library_model::song_gadget(&entry.song))
            .unwrap_or_default();
        self.as_mut().current_song_offered(song);
    }

    /// Set the repeat mode at once, as the C++ queue does. The core confirms it later.
    fn set_repeat(mut self: Pin<&mut Self>, repeat: ffi::PlayQueueModelRepeatMode) {
        let repeat = to_queue_mode(repeat);
        if self.as_mut().show_repeat_mode(repeat) {
            self.send_command(Command::SetRepeat(repeat));
        }
    }

    fn show_repeat(self: Pin<&mut Self>, repeat: i32) {
        self.show_repeat_mode(repeat_from_index(repeat));
    }

    /// Show a repeat mode at once. The core confirms it later. Returns false when the mode is shown already.
    fn show_repeat_mode(mut self: Pin<&mut Self>, repeat: RepeatMode) -> bool {
        if self.rust().state.repeat == repeat {
            return false;
        }
        let state = &mut self.as_mut().rust_mut().get_mut().state;
        state.repeat = repeat;
        state.repeat_sent.push(repeat);
        self.as_mut().repeat_changed();
        true
    }

    pub(crate) unsafe fn set_modes(mut self: Pin<&mut Self>, modes: *mut ffi::PlaybackModes) {
        self.as_mut().rust_mut().get_mut().modes = modes;
    }

    fn set_command_forwarder(self: Pin<&mut Self>) {
        CxxQtType::rust_mut(self)
            .get_mut()
            .set_command_sender(crate::playback::command_forwarder());
    }

    pub(crate) fn follow_updates(mut self: Pin<&mut Self>) {
        if self.rust().registration.is_some() {
            return;
        }
        let thread = self.qt_thread();
        let registration = subscribe(thread, queue_delta, |object, delta: QueueDelta| {
            object.apply_updates(delta);
        });
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }

    /// Apply the updates of the core. Runs on the thread of the object.
    fn apply_updates(mut self: Pin<&mut Self>, delta: QueueDelta) {
        // The song of the row is offered when the rows or the current row change. A player update alone keeps the rows of before.
        let rows_change = delta
            .0
            .iter()
            .any(|feed| matches!(feed, QueueFeed::Queue(_)));
        let row_before = self.rust().state.current_index;
        {
            let mut host = QueueRows(self.as_mut());
            apply_feeds(&mut host, delta.0);
        }
        if rows_change || self.rust().state.current_index != row_before {
            self.offer_current_song();
        }
    }

    fn send_command(&self, command: Command) {
        if let Some(sender) = &self.rust().command_sender {
            // A closed receiver means the core is gone. Nothing to do then.
            let _ = sender.send(command);
        }
    }

    fn set_current_index(self: Pin<&mut Self>, row: i32) -> bool {
        if !is_row(self.rust().rows.len(), row) {
            return false;
        }
        self.send_command(Command::PlayIndex(row as usize));
        true
    }

    fn remove_at(self: Pin<&mut Self>, row: i32) -> bool {
        let Some(entry) = self.rust().rows.get_signed(row) else {
            return false;
        };
        let entry_id = entry.id;
        self.send_command(Command::QueueRemove {
            entry_ids: vec![entry_id],
        });
        true
    }

    fn move_entry(self: Pin<&mut Self>, from: i32, to: i32) -> bool {
        let len = self.rust().rows.len();
        if !is_row(len, from) || !is_row(len, to) {
            return false;
        }
        let Some(entry) = self.rust().rows.get_signed(from) else {
            return false;
        };
        let entry_id = entry.id;
        self.send_command(Command::QueueMove {
            entry_id,
            to: to as usize,
        });
        true
    }

    /// Clear the rows at once, as the C++ queue does. The core sends the empty queue later.
    fn clear(mut self: Pin<&mut Self>) {
        // A member that may not control the queue waits for the group, so it does not clear the rows here.
        if CLEARS_AT_ONCE.load(std::sync::atomic::Ordering::Relaxed) {
            let mut host = QueueRows(self.as_mut());
            clear_at_once(&mut host);
            cleared::publish();
        }
        self.send_command(Command::QueueClear);
    }

    fn item(&self, row: i32) -> QVariant {
        match self.rust().rows.get_signed(row) {
            Some(entry) => crate::library_model::song_gadget(&entry.song),
            None => QVariant::default(),
        }
    }

    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            self.rust().rows.len() as i32
        }
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        if !index.is_valid() || index.parent().is_valid() {
            return QVariant::default();
        }
        let state = self.rust();
        let Some(entry) = usize::try_from(index.row())
            .ok()
            .and_then(|row| state.rows.get(row))
        else {
            return QVariant::default();
        };
        if role == IS_CURRENT_ROLE {
            return field_variant(araeplay_desktop_logic::fields::FieldValue::Bool(
                usize::try_from(state.state.current_index).ok()
                    == usize::try_from(index.row()).ok(),
            ));
        }
        let Some(name) = usize::try_from(role - FIRST_ROLE)
            .ok()
            .and_then(|position| SONG_ROLES.get(position))
        else {
            return QVariant::default();
        };
        match role_value(&entry.song, name) {
            Some(value) => field_variant(value),
            None => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut names = QHash::<QHashPair_i32_QByteArray>::default();
        for (index, name) in SONG_ROLES.iter().enumerate() {
            names.insert(FIRST_ROLE + index as i32, QByteArray::from(*name));
        }
        names.insert(IS_CURRENT_ROLE, QByteArray::from("isCurrent"));
        names
    }
}
