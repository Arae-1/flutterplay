//! `PlayQueueModel`, the view of the play queue. It is the Rust port of the C++ class `PlayQueueModel` (`src/core/queue/playqueuemodel.h`)
//! as the QML pages see it. The rules are in `flutterplay_desktop_logic::play_queue`.
//!
//! The view does not own the queue. It takes the updates of the core (`Update::Queue`, `Update::Player`) through the dispatcher, once
//! `follow_updates` runs. A QML call sends a command to the core through the command sender, and returns at once. The rows and the
//! current song change only when the update of the core comes back.
//!
//! NAMES. The C++ class `PlayQueueModel` is still in the program until the cutover ends, so this class is in the namespace
//! `Flutterplay::Rust`. The enum is `PlayQueueModelRepeatMode`; QML sees `RepeatMode` through the shim `PlayQueueModelEnums`.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QModelIndex, QVariant};
use flutterplay_core::{Command, CommandId};
use flutterplay_desktop_logic::dispatcher::Registration;
use flutterplay_desktop_logic::fields::{FIRST_ROLE, SONG_ROLES, role_value};
use flutterplay_desktop_logic::play_queue::{
    QueueDelta, QueueFeed, QueueHost, QueueState, apply_feeds, clear_at_once, is_row, queue_delta,
    show_step_at_once,
};
use flutterplay_desktop_logic::rows::RowsModel;
use flutterplay_desktop_logic::sent::SentCommand;
use flutterplay_queue::{QueueEntry, RepeatMode};
use flutterplay_types::Song;

use crate::group_playback::GroupPlayback;
use crate::playback::CommandSender;
use crate::playback_controller::PlaybackController;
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
        include!("flutterplay_desktop/src/playback_modes.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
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
        #[namespace = "Flutterplay::Rust"]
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

        fn count_value(self: &PlayQueueModel) -> i32;
        fn current_index_value(self: &PlayQueueModel) -> i32;
        fn shuffle_value(self: &PlayQueueModel) -> bool;
        fn repeat_value(self: &PlayQueueModel) -> PlayQueueModelRepeatMode;
        fn set_shuffle(self: Pin<&mut PlayQueueModel>, shuffle: bool);
        fn set_repeat(self: Pin<&mut PlayQueueModel>, repeat: PlayQueueModelRepeatMode);

        /// Set the modes of the queue. The queue does not own them. Called once, before the first update.
        unsafe fn set_modes(self: Pin<&mut PlayQueueModel>, modes: *mut PlaybackModes);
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
        /// Ask the core to remove the entries of multiple rows. Returns false when no row is in the queue.
        #[qinvokable]
        fn remove_indices(self: Pin<&mut PlayQueueModel>, indices: &QList_i32) -> bool;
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
    /// The controller of the playback object. The queue offers the song of its current row to it. Null until it is linked.
    controller: *mut PlaybackController,
    /// The group of the playback object. The queue checks whether it may apply changes at once. Null until it is linked.
    group: *mut GroupPlayback,
    /// The commands of the QML calls go here. Empty until the playback object sets it.
    command_sender: Option<CommandSender>,
    /// The subscription to the updates of the core. It exists once `follow_updates` ran.
    registration: Option<Registration>,
}

impl Default for PlayQueueModelRust {
    fn default() -> Self {
        Self {
            rows: RowsModel::default(),
            state: QueueState::default(),
            modes: std::ptr::null_mut(),
            controller: std::ptr::null_mut(),
            group: std::ptr::null_mut(),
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
    pub(crate) fn set_command_sender(&mut self, sender: CommandSender) {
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
        if self.rust().state.shuffle == shuffle {
            return;
        }
        let id = self.send_command(Command::SetShuffle(shuffle));
        self.as_mut().show_shuffle_mode(shuffle, id);
    }

    /// Show the shuffle switch at once. Returns false when it is shown already.
    pub(crate) fn show_shuffle_mode(
        mut self: Pin<&mut Self>,
        shuffle: bool,
        id: Option<CommandId>,
    ) -> bool {
        if self.rust().state.shuffle == shuffle {
            return false;
        }
        let state = &mut self.as_mut().rust_mut().get_mut().state;
        state.shuffle = shuffle;
        state.shuffle_sent.push(SentCommand::new(id, shuffle));
        self.as_mut().shuffle_changed();
        true
    }

    /// Show the current row at once. The playback object offers the song of the play. The rows of the new list come later.
    pub(crate) fn show_current_index(mut self: Pin<&mut Self>, row: i32, id: Option<CommandId>) {
        if self.rust().state.current_index == row {
            return;
        }
        let state = &mut self.as_mut().rust_mut().get_mut().state;
        state.current_index = row;
        state.index_sent.push(SentCommand::new(id, row));
        self.as_mut().current_index_changed();
    }

    /// Show the next or previous row at once, as the C++ queue does. The core answer corrects it only when it differs.
    pub(crate) fn show_step(mut self: Pin<&mut Self>, forward: bool, id: Option<CommandId>) {
        if !self.controls_at_once() {
            return;
        }
        let song = {
            let mut host = QueueRows(self.as_mut());
            show_step_at_once(&mut host, forward, id)
        };
        if let Some(song) = song {
            let controller = self.rust().controller;
            if !controller.is_null() {
                // SAFETY: the playback object links the controller and this queue, and both live as long as the playback object. The
                // controller is not borrowed here.
                let controller = unsafe { Pin::new_unchecked(&mut *controller) };
                controller.offer_current_song(Some(song), id);
            }
        }
    }

    /// The song of the current row, if the row has one.
    fn current_song(&self) -> Option<Song> {
        let row = self.rust().state.current_index;
        self.rust()
            .rows
            .get_signed(row)
            .map(|entry| entry.song.clone())
    }

    /// Offer the song of the current row to the controller. The controller shows it at once.
    fn offer_current_song(self: Pin<&mut Self>, cmd_id: Option<CommandId>) {
        let song = self.current_song();
        let controller = self.rust().controller;
        if !controller.is_null() {
            // SAFETY: the playback object links the controller and this queue, and both live as long as the playback object. The
            // controller is not borrowed here.
            let controller = unsafe { Pin::new_unchecked(&mut *controller) };
            controller.offer_current_song(song, cmd_id);
        }
    }

    /// Set the repeat mode at once, as the C++ queue does. The core confirms it later.
    fn set_repeat(mut self: Pin<&mut Self>, repeat: ffi::PlayQueueModelRepeatMode) {
        let repeat = to_queue_mode(repeat);
        if self.rust().state.repeat == repeat {
            return;
        }
        let id = self.send_command(Command::SetRepeat(repeat));
        self.as_mut().show_repeat_mode(repeat, id);
    }

    /// Show a repeat mode at once. The core confirms it later. Returns false when the mode is shown already.
    pub(crate) fn show_repeat_mode(
        mut self: Pin<&mut Self>,
        repeat: RepeatMode,
        id: Option<CommandId>,
    ) -> bool {
        if self.rust().state.repeat == repeat {
            return false;
        }
        let state = &mut self.as_mut().rust_mut().get_mut().state;
        state.repeat = repeat;
        state.repeat_sent.push(SentCommand::new(id, repeat));
        self.as_mut().repeat_changed();
        true
    }

    pub(crate) unsafe fn set_modes(mut self: Pin<&mut Self>, modes: *mut ffi::PlaybackModes) {
        self.as_mut().rust_mut().get_mut().modes = modes;
    }

    /// Link the controller of the playback object. Called once, before the first update.
    pub(crate) unsafe fn set_controller(
        mut self: Pin<&mut Self>,
        controller: *mut PlaybackController,
    ) {
        self.as_mut().rust_mut().get_mut().controller = controller;
    }

    /// Link the group of the playback object. Called once, before the first update.
    ///
    /// # Safety
    /// `group` must be null or point at a live `GroupPlayback` until this object is destroyed.
    pub(crate) unsafe fn set_group(mut self: Pin<&mut Self>, group: *mut GroupPlayback) {
        self.as_mut().rust_mut().get_mut().group = group;
    }

    fn controls_at_once(&self) -> bool {
        let group = self.rust().group;
        if group.is_null() {
            return true;
        }
        // SAFETY: the playback object links the group and this queue, and both live as long as the playback object.
        unsafe { (&*group).controls_at_once() }
    }

    fn set_command_forwarder(self: Pin<&mut Self>) {
        CxxQtType::rust_mut(self)
            .get_mut()
            .set_command_sender(crate::playback::core_command_sender());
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
            let cmd_id = self.rust().state.index_sent.last().and_then(|s| s.id);
            if rows_change || cmd_id.is_some() || self.current_song().is_some() {
                self.offer_current_song(cmd_id);
            }
        }
    }

    fn send_command(&self, command: Command) -> Option<CommandId> {
        if let Some(sender) = &self.rust().command_sender {
            // A closed receiver means the core is gone. Nothing to do then.
            return sender.send(command);
        }
        None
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

    fn remove_indices(self: Pin<&mut Self>, indices: &cxx_qt_lib::QList<i32>) -> bool {
        let mut seen = std::collections::HashSet::new();
        let mut entry_ids = Vec::new();
        for &row in indices.iter() {
            if seen.insert(row)
                && let Some(entry) = self.rust().rows.get_signed(row)
            {
                entry_ids.push(entry.id);
            }
        }
        if entry_ids.is_empty() {
            return false;
        }
        self.send_command(Command::QueueRemove { entry_ids });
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
        let id = self.send_command(Command::QueueClear);
        // A member that may not control the queue waits for the group, so it does not clear the rows here.
        if self.controls_at_once() {
            let mut host = QueueRows(self.as_mut());
            clear_at_once(&mut host, id);
            cleared::publish(id);
        }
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
            return field_variant(flutterplay_desktop_logic::fields::FieldValue::Bool(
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
