// SPDX-License-Identifier: GPL-3.0-or-later
//! The rules of the offline controller (QML name `Offline`). The C++ class is `OfflineController`
//! (`src/ui/glue/offlinecontroller.cpp`). The desktop object calls these rules, emits the signals that
//! [`Changes`] names, and sends the commands that the returned effects name.
//!
//! The rules do no I/O and use no Qt type. The folder checks are given by the caller as a function, so
//! the caller decides whether a check creates the folder.

use std::collections::{HashMap, HashSet};

use flutterplay_core::DownloadsState;
use flutterplay_offline::offline_downloader::TransferState;
use flutterplay_offline::offline_store::{NeededSong, OfflinePin, PinKind};
use flutterplay_offline::{
    FileProgress, MoveProgress, OfflineQuality, OfflineSettings, Overview, PinError, RootProblem,
    StopReason,
};

/// The state of one item. The order follows the C++ enum `ItemState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ItemState {
    #[default]
    NotPinned,
    Waiting,
    Downloading,
    Ready,
    Failed,
}

/// The problem that stops all downloads. The order follows the C++ enum `Problem`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Problem {
    #[default]
    NoProblem,
    FolderMissing,
    DiskFull,
    WriteError,
}

/// What a tooltip of a state says. The desktop object translates it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateTip {
    /// No text (not pinned).
    None,
    Waiting,
    Downloading,
    Ready,
    /// The download failed. `reason` is the reason of the song, when the song has one.
    Failed {
        reason: Option<flutterplay_offline::OfflineError>,
    },
}

/// A pin that waits for the folder, or that the user asked for. `name` is for the messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub kind: PinKind,
    pub item_id: String,
    pub name: String,
}

/// The progress of the first batch of downloads. `progress` is -1 when no download waits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Batch {
    pub total: i32,
    pub done: i32,
    pub progress: f64,
    last_pending: i32,
}

impl Default for Batch {
    fn default() -> Self {
        Self {
            total: 0,
            done: 0,
            progress: -1.0,
            last_pending: 0,
        }
    }
}

/// The values that changed. The desktop object emits the signal of each flag that is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Changes {
    pub revision: bool,
    pub has_pins: bool,
    pub storage: bool,
    pub quality: bool,
    pub overview: bool,
    pub downloading: bool,
    pub paused: bool,
    pub batch: bool,
    pub problem: bool,
    pub moving: bool,
    pub button_visible: bool,
    /// The state of the rows of the pin list may have changed.
    pub rows: bool,
    /// The pins or the counts of the files changed, so the object shall read the pins and the needed songs again.
    pub reload: bool,
}

impl Changes {
    pub fn merge(&mut self, other: Changes) {
        self.revision |= other.revision;
        self.has_pins |= other.has_pins;
        self.storage |= other.storage;
        self.quality |= other.quality;
        self.overview |= other.overview;
        self.downloading |= other.downloading;
        self.paused |= other.paused;
        self.batch |= other.batch;
        self.problem |= other.problem;
        self.moving |= other.moving;
        self.button_visible |= other.button_visible;
        self.rows |= other.rows;
        self.reload |= other.reload;
    }
}

/// What the object does after a pin request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinEffect {
    /// Nothing more to do.
    Nothing,
    /// Show the passive message of the offline mode guard.
    OfflineGuard,
    /// Send `Command::Unpin`.
    Unpin,
    /// Send `Command::Pin`.
    Pin,
    /// Open the folder dialog (and keep the request until the folder is chosen).
    AskFolder { first_request: bool },
}

/// What the object does after a folder request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderEffect {
    /// Nothing more to do.
    Nothing,
    /// The folder is not usable. Show its text.
    Refused(RootProblem),
    /// Send `Command::ConfirmFolder` and then `Command::Pin` for each queued request.
    Confirm {
        directory: String,
        pins: Vec<Request>,
    },
    /// Send `Command::ChangeStorageDirectory`.
    Move { directory: String },
}

/// The state of the controller in memory.
#[derive(Debug, Clone)]
pub struct Controller {
    /// The folder that the default setting means.
    pub default_directory: String,
    /// The folder as stored. Empty means the default folder.
    pub stored_directory: String,
    pub storage_chosen: bool,
    /// The quality as the key of the settings (`original` or `mp3@192`).
    pub quality_key: String,
    pub pins: Vec<OfflinePin>,
    index: HashMap<String, usize>,
    songs: HashMap<String, NeededSong>,
    pending_pins: HashMap<String, String>,
    pending_unpins: HashSet<String>,
    pub requests: Vec<Request>,
    active: Vec<FileProgress>,
    /// The number of changes of the pins and of the files. The downloads state carries it.
    downloads_revision: u64,
    pub revision: i32,
    pub overview: Overview,
    pub stop_reason: StopReason,
    /// The downloader runs. The state of the downloads has the flag.
    pub running: bool,
    pub downloading: bool,
    pub paused: bool,
    pub problem: Problem,
    pub button_visible: bool,
    pub batch: Batch,
    pub moving: bool,
    pub move_progress: f64,
    pub move_files_done: i32,
    pub move_files_total: i32,
    /// True while the device is offline. The guard of a pin reads it.
    pub offline: bool,
}

impl Controller {
    /// The controller before the first state of the core. The stored settings come with `apply_stored`.
    pub fn new(default_directory: &str) -> Self {
        Self {
            default_directory: default_directory.to_owned(),
            stored_directory: String::new(),
            storage_chosen: false,
            quality_key: "original".to_owned(),
            pins: Vec::new(),
            index: HashMap::new(),
            songs: HashMap::new(),
            pending_pins: HashMap::new(),
            pending_unpins: HashSet::new(),
            requests: Vec::new(),
            active: Vec::new(),
            downloads_revision: 0,
            revision: 0,
            overview: Overview::default(),
            stop_reason: StopReason::None,
            running: false,
            downloading: false,
            paused: false,
            problem: Problem::NoProblem,
            button_visible: false,
            batch: Batch::default(),
            moving: false,
            move_progress: 0.0,
            move_files_done: 0,
            move_files_total: 0,
            offline: false,
        }
    }

    /// The folder that the files use now. It is the stored folder, or the default folder when the app stores no folder.
    pub fn effective_directory(&self) -> String {
        if self.stored_directory.is_empty() {
            self.default_directory.clone()
        } else {
            self.stored_directory.clone()
        }
    }

    pub fn has_pins(&self) -> bool {
        !self.pins.is_empty()
    }

    pub fn waiting_count(&self) -> i32 {
        self.overview.queued + self.overview.downloading
    }

    pub fn failed_count(&self) -> i32 {
        self.overview.failed
    }

    pub fn ready_count(&self) -> i32 {
        self.overview.ready
    }

    pub fn used_bytes(&self) -> i64 {
        self.overview.ready_bytes
    }

    fn bump_revision(&mut self, changes: &mut Changes) {
        self.revision += 1;
        changes.revision = true;
    }

    /// The stored folder and quality. The object calls it at the start, and after each stored change.
    pub fn apply_stored(&mut self, directory: &str, quality_key: &str, chosen: bool) -> Changes {
        let mut changes = Changes::default();
        let before_directory = self.effective_directory();
        if self.storage_chosen != chosen
            || before_directory != self.effective_directory_of(directory)
        {
            changes.storage = true;
        }
        self.stored_directory = directory.to_owned();
        self.storage_chosen = chosen;
        if self.quality_key != quality_key {
            self.quality_key = quality_key.to_owned();
            changes.quality = true;
        }
        changes
    }

    fn effective_directory_of(&self, stored: &str) -> String {
        if stored.is_empty() {
            self.default_directory.clone()
        } else {
            stored.to_owned()
        }
    }

    /// The quality for a request. `original` is the original file for any bit rate. `None` for a value that is not allowed.
    pub fn quality_key_for(format: &str, bit_rate: i32) -> Option<String> {
        if format == "original" {
            return Some("original".to_owned());
        }
        OfflineQuality::transcoded(bit_rate, format).map(|quality| quality.key())
    }

    /// The new quality after a valid request. The object stores the key with `Command::SetOfflineSettings`.
    pub fn apply_quality(&mut self, key: &str) -> Changes {
        let mut changes = Changes::default();
        if self.quality_key != key {
            self.quality_key = key.to_owned();
            changes.quality = true;
        }
        changes
    }

    /// The change of the pins of one item. The effect says what to send.
    pub fn set_pinned(
        &mut self,
        kind: PinKind,
        item_id: &str,
        name: &str,
        pinned: bool,
    ) -> (Changes, PinEffect) {
        let mut changes = Changes::default();
        let key = key_of(kind, item_id);
        if !pinned {
            self.pending_unpins.insert(key.clone());
            self.pending_pins.remove(&key);
            self.requests
                .retain(|request| key_of(request.kind, &request.item_id) != key);
            self.bump_revision(&mut changes);
            changes.rows = true;
            return (changes, PinEffect::Unpin);
        }
        if self.offline {
            return (changes, PinEffect::OfflineGuard);
        }
        let request = Request {
            kind,
            item_id: item_id.to_owned(),
            name: name.to_owned(),
        };
        if !self.storage_chosen {
            let first_request = self.requests.is_empty();
            if !self.request_matches(&key) {
                self.requests.push(request);
            }
            self.bump_revision(&mut changes);
            changes.rows = true;
            return (changes, PinEffect::AskFolder { first_request });
        }
        self.start_pin(&request, &mut changes);
        (changes, PinEffect::Pin)
    }

    fn start_pin(&mut self, request: &Request, changes: &mut Changes) {
        let key = key_of(request.kind, &request.item_id);
        self.pending_pins.insert(key.clone(), request.name.clone());
        self.pending_unpins.remove(&key);
        self.bump_revision(changes);
        changes.rows = true;
    }

    fn request_matches(&self, key: &str) -> bool {
        self.requests
            .iter()
            .any(|request| key_of(request.kind, &request.item_id) == key)
    }

    /// A pin failed. Return the name of the item and the error when the message shows. Otherwise return `None`.
    pub fn pin_failed(
        &mut self,
        kind: PinKind,
        item_id: &str,
        error: PinError,
    ) -> (Changes, Option<(String, PinError)>) {
        let mut changes = Changes::default();
        let key = key_of(kind, item_id);
        if error == PinError::None
            || error == PinError::Busy
            || !self.pending_pins.contains_key(&key)
        {
            return (changes, None);
        }
        let name = self.pending_pins.remove(&key).unwrap_or_default();
        self.bump_revision(&mut changes);
        changes.rows = true;
        (changes, Some((name, error)))
    }

    /// Whether a pin of the item is on, as the check mark shows it.
    pub fn is_pinned(&self, kind: PinKind, item_id: &str) -> bool {
        let key = key_of(kind, item_id);
        if self.pending_pins.contains_key(&key) || self.request_matches(&key) {
            return true;
        }
        self.index.contains_key(&key) && !self.pending_unpins.contains(&key)
    }

    /// The state of a song.
    pub fn song_state(&self, song_id: &str) -> ItemState {
        let Some(song) = self.songs.get(song_id) else {
            return ItemState::NotPinned;
        };
        let transferring = self.active.iter().any(|file| {
            file.song_id == song_id
                && matches!(
                    file.state,
                    TransferState::Starting | TransferState::Receiving | TransferState::Finishing
                )
        });
        if transferring {
            return ItemState::Downloading;
        }
        // A song with a file is ready, also while a new quality waits or a new try failed.
        if song.has_file {
            return ItemState::Ready;
        }
        if song.state == flutterplay_offline::offline_store::FileState::Failed {
            ItemState::Failed
        } else {
            ItemState::Waiting
        }
    }

    /// The reason of the failure of a song, when the cache has one.
    pub fn song_reason(&self, song_id: &str) -> Option<flutterplay_offline::OfflineError> {
        self.songs.get(song_id).map(|song| song.error)
    }

    /// The state of a pin. A song pin has the state of its song.
    pub fn state_of_pin(&self, pin: &OfflinePin) -> ItemState {
        if pin.kind == PinKind::Song {
            return self.song_state(&pin.item_id);
        }
        if pin.failed_count > 0 && pin.pending_count == 0 {
            return ItemState::Failed;
        }
        if pin.playable_count == pin.song_count {
            return ItemState::Ready;
        }
        if self.downloading {
            ItemState::Downloading
        } else {
            ItemState::Waiting
        }
    }

    /// The state of an album, a playlist, or a song by its kind and id.
    pub fn container_state(&self, kind: PinKind, item_id: &str) -> ItemState {
        let key = key_of(kind, item_id);
        match self.index.get(&key) {
            Some(&index) => self.state_of_pin(&self.pins[index]),
            None if self.pending_pins.contains_key(&key) => ItemState::Waiting,
            None => ItemState::NotPinned,
        }
    }

    /// The tooltip of a state. A failed state of a song gives its reason.
    pub fn state_tip(&self, state: ItemState, song_id: &str) -> StateTip {
        match state {
            ItemState::NotPinned => StateTip::None,
            ItemState::Waiting => StateTip::Waiting,
            ItemState::Downloading => StateTip::Downloading,
            ItemState::Ready => StateTip::Ready,
            ItemState::Failed => StateTip::Failed {
                reason: self.song_reason(song_id).filter(|reason| !reason.is_none()),
            },
        }
    }

    /// Replace the pins and the needed songs with one read of the library. Returns the changes of the read.
    pub fn apply_snapshot(
        &mut self,
        pins: Vec<OfflinePin>,
        songs: HashMap<String, NeededSong>,
    ) -> Changes {
        let mut changes = Changes::default();
        let had_pins = self.has_pins();
        self.pins = pins;
        self.songs = songs;
        self.index = self
            .pins
            .iter()
            .enumerate()
            .map(|(index, pin)| (key_of(pin.kind, &pin.item_id), index))
            .collect();
        // A request is settled when the pin list shows its result.
        let index = &self.index;
        self.pending_pins.retain(|key, _| !index.contains_key(key));
        self.pending_unpins.retain(|key| index.contains_key(key));
        changes.has_pins = had_pins != self.has_pins();
        self.bump_revision(&mut changes);
        changes.rows = true;
        changes.merge(self.update_status());
        changes
    }

    /// The server changed: all state of the old server goes. The new pins come with the next snapshot.
    pub fn reset_for_server(&mut self) -> Changes {
        let had_pins = self.has_pins();
        let mut changes = Changes::default();
        self.pins.clear();
        self.index.clear();
        self.songs.clear();
        self.pending_pins.clear();
        self.pending_unpins.clear();
        self.requests.clear();
        self.batch.total = 0;
        self.batch.done = 0;
        self.batch.last_pending = 0;
        changes.has_pins = had_pins;
        changes.batch = true;
        self.bump_revision(&mut changes);
        changes.merge(self.update_status());
        changes
    }

    /// Apply the state of the downloader.
    pub fn apply_downloads(&mut self, state: &DownloadsState) -> Changes {
        let mut changes = Changes::default();
        let overview = state.overview;
        if overview.queued != self.overview.queued
            || overview.downloading != self.overview.downloading
            || overview.ready != self.overview.ready
            || overview.failed != self.overview.failed
            || overview.ready_bytes != self.overview.ready_bytes
        {
            changes.overview = true;
        }
        let states_changed = active_states(&self.active) != active_states(&state.active);
        let revision_changed = state.revision != self.downloads_revision;
        self.overview = overview;
        self.active = state.active.clone();
        self.stop_reason = state.stop_reason;
        self.running = state.running;
        if self.paused != state.paused {
            self.paused = state.paused;
            changes.paused = true;
        }
        // A new count of files or a new revision of the pins changes what the snapshot holds. A change of a transfer does not.
        changes.reload = revision_changed || changes.overview;
        if revision_changed || changes.overview || states_changed {
            self.downloads_revision = state.revision;
            self.bump_revision(&mut changes);
        }
        if state.moving != self.moving {
            self.moving = state.moving;
            changes.moving = true;
        }
        changes.moving |= self.apply_move_progress(state.move_progress);
        changes.merge(self.update_batch());
        changes.merge(self.update_status());
        changes.rows = true;
        changes
    }

    /// The fraction and the file counts of the move. Returns true when a value changed.
    fn apply_move_progress(&mut self, progress: MoveProgress) -> bool {
        let fraction = if progress.bytes_total > 0 {
            progress.bytes_done as f64 / progress.bytes_total as f64
        } else if progress.files_total > 0 {
            f64::from(progress.files_done) / f64::from(progress.files_total)
        } else {
            0.0
        };
        if fraction == self.move_progress
            && progress.files_done == self.move_files_done
            && progress.files_total == self.move_files_total
        {
            return false;
        }
        self.move_progress = fraction;
        self.move_files_done = progress.files_done;
        self.move_files_total = progress.files_total;
        true
    }

    /// The first batch: the total grows with new downloads, and the done count is the total less the waiting count.
    fn update_batch(&mut self) -> Changes {
        let mut changes = Changes::default();
        let pending = self.waiting_count();
        let mut total = self.batch.total;
        let mut done = 0;
        let mut progress = -1.0;
        if pending == 0 {
            total = 0;
            self.batch.last_pending = 0;
        } else {
            if pending > self.batch.last_pending {
                total += pending - self.batch.last_pending;
            }
            self.batch.last_pending = pending;
            done = (total - pending).max(0);
            let active: f64 = self
                .active
                .iter()
                .filter(|file| file.bytes_total > 0)
                .map(|file| (file.bytes_done as f64 / file.bytes_total as f64).min(1.0))
                .sum();
            progress = ((f64::from(done) + active) / f64::from(total)).clamp(0.0, 1.0);
        }
        if total != self.batch.total || done != self.batch.done || progress != self.batch.progress {
            self.batch.total = total;
            self.batch.done = done;
            self.batch.progress = progress;
            changes.batch = true;
        }
        changes
    }

    /// The problem, the flags of the downloads, and the visibility of the button.
    pub fn update_status(&mut self) -> Changes {
        let mut changes = Changes::default();
        let problem = match self.stop_reason {
            StopReason::NoStorage if self.storage_chosen => Problem::FolderMissing,
            StopReason::DiskFull => Problem::DiskFull,
            StopReason::WriteError => Problem::WriteError,
            _ => Problem::NoProblem,
        };
        if problem != self.problem {
            self.problem = problem;
            changes.problem = true;
        }
        let downloading = self.running && self.waiting_count() > 0;
        if downloading != self.downloading {
            self.downloading = downloading;
            changes.downloading = true;
        }
        let visible = self.has_pins()
            || self.waiting_count() > 0
            || self.failed_count() > 0
            || self.problem != Problem::NoProblem
            || self.moving;
        if visible != self.button_visible {
            self.button_visible = visible;
            changes.button_visible = true;
        }
        changes.rows = true;
        changes
    }

    /// The folder choice. `check` gives the problem of a folder, and it may create the folder.
    pub fn confirm_folder(
        &mut self,
        directory: &str,
        check: impl Fn(&str) -> RootProblem,
    ) -> (Changes, FolderEffect) {
        let mut changes = Changes::default();
        if !self.storage_chosen {
            let clean = OfflineSettings::clean_directory(directory);
            let problem = if clean.is_empty() {
                RootProblem::NotAbsolute
            } else {
                check(&clean)
            };
            if problem != RootProblem::None {
                return (changes, FolderEffect::Refused(problem));
            }
            self.stored_directory = if clean == self.default_directory {
                String::new()
            } else {
                clean.clone()
            };
            self.storage_chosen = true;
            changes.storage = true;
            let pins = std::mem::take(&mut self.requests);
            for request in &pins {
                self.start_pin(request, &mut changes);
            }
            self.bump_revision(&mut changes);
            return (
                changes,
                FolderEffect::Confirm {
                    directory: clean,
                    pins,
                },
            );
        }
        if !self.requests.is_empty() {
            let pins = std::mem::take(&mut self.requests);
            for request in &pins {
                self.start_pin(request, &mut changes);
            }
            self.bump_revision(&mut changes);
            return (
                changes,
                FolderEffect::Confirm {
                    directory: String::new(),
                    pins,
                },
            );
        }
        (changes, FolderEffect::Nothing)
    }

    /// The user closed the folder dialog. All waiting pins are dropped. Return true when requests were dropped.
    pub fn cancel_folder_choice(&mut self) -> (Changes, bool) {
        let mut changes = Changes::default();
        if !self.requests.is_empty() {
            self.requests.clear();
            self.bump_revision(&mut changes);
            changes.rows = true;
            return (changes, true);
        }
        (changes, false)
    }

    /// Move the files to another folder. Before the first choice this is the same as the choice.
    pub fn change_folder(
        &mut self,
        directory: &str,
        check: impl Fn(&str) -> RootProblem,
    ) -> (Changes, FolderEffect) {
        if !self.storage_chosen {
            return self.confirm_folder(directory, check);
        }
        if self.moving {
            return (Changes::default(), FolderEffect::Nothing);
        }
        let mut changes = Changes::default();
        if self.move_progress != 0.0 || self.move_files_done != 0 || self.move_files_total != 0 {
            self.move_progress = 0.0;
            self.move_files_done = 0;
            self.move_files_total = 0;
            changes.moving = true;
        }
        (
            changes,
            FolderEffect::Move {
                directory: directory.to_owned(),
            },
        )
    }

    /// A move ended. Returns the changes and whether the free space of the folder must read again.
    pub fn move_finished(&mut self, ok: bool) -> (Changes, bool) {
        let was_moving = self.moving || self.move_progress != 0.0 || self.move_files_total != 0;
        self.moving = false;
        self.move_progress = 0.0;
        self.move_files_done = 0;
        self.move_files_total = 0;
        let mut changes = Changes {
            moving: was_moving,
            ..Changes::default()
        };
        changes.merge(self.update_status());
        (changes, ok)
    }
}

/// The key of a pin: the kind and the id.
pub fn key_of(kind: PinKind, item_id: &str) -> String {
    format!("{}/{}", kind as i32, item_id)
}

/// The state of the active files without the bytes: a change of a state is a change of the files.
fn active_states(files: &[FileProgress]) -> Vec<(String, TransferState)> {
    let mut states: Vec<(String, TransferState)> = files
        .iter()
        .map(|file| (file.song_id.clone(), file.state))
        .collect();
    states.sort_by(|a, b| a.0.cmp(&b.0));
    states
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_problem(_: &str) -> RootProblem {
        RootProblem::None
    }

    fn pin(kind: PinKind, id: &str, name: &str) -> OfflinePin {
        OfflinePin {
            kind,
            item_id: id.to_owned(),
            name: name.to_owned(),
            song_count: 3,
            ..OfflinePin::default()
        }
    }

    fn controller() -> Controller {
        let mut controller = Controller::new("/data/offline");
        controller.apply_stored("", "original", true);
        controller
    }

    #[test]
    fn the_stored_folder_is_the_default_when_empty() {
        let mut controller = Controller::new("/data/offline");
        controller.apply_stored("", "original", false);
        assert_eq!(controller.effective_directory(), "/data/offline");
        controller.apply_stored("/mnt/music", "original", true);
        assert_eq!(controller.effective_directory(), "/mnt/music");
    }

    #[test]
    fn a_pin_is_on_at_once_and_has_no_pin_before_the_snapshot() {
        let mut controller = controller();
        let (changes, effect) = controller.set_pinned(PinKind::Album, "al1", "Blue", true);
        assert_eq!(effect, PinEffect::Pin);
        assert!(controller.is_pinned(PinKind::Album, "al1"));
        assert!(!controller.has_pins());
        assert!(changes.revision);
    }

    #[test]
    fn a_pin_without_a_chosen_folder_asks_for_it_and_keeps_the_last_request() {
        let mut controller = Controller::new("/data/offline");
        controller.apply_stored("", "original", false);
        let (changes, effect) = controller.set_pinned(PinKind::Album, "al1", "Blue", true);
        assert_eq!(effect, PinEffect::AskFolder { first_request: true });
        assert!(changes.revision);
        assert!(controller.is_pinned(PinKind::Album, "al1"));
        let (_, effect) = controller.set_pinned(PinKind::Album, "al2", "Red", true);
        assert_eq!(effect, PinEffect::AskFolder { first_request: false });
        assert_eq!(
            controller
                .requests
                .iter()
                .map(|r| r.item_id.as_str())
                .collect::<Vec<_>>(),
            vec!["al1", "al2"]
        );
        let (_, folder_effect) = controller.confirm_folder("/data/offline", no_problem);
        assert_eq!(
            folder_effect,
            FolderEffect::Confirm {
                directory: "/data/offline".to_owned(),
                pins: vec![
                    Request {
                        kind: PinKind::Album,
                        item_id: "al1".to_owned(),
                        name: "Blue".to_owned(),
                    },
                    Request {
                        kind: PinKind::Album,
                        item_id: "al2".to_owned(),
                        name: "Red".to_owned(),
                    },
                ],
            }
        );
        assert!(controller.is_pinned(PinKind::Album, "al1"));
        assert!(controller.is_pinned(PinKind::Album, "al2"));
    }

    #[test]
    fn cancelling_the_folder_drops_the_request_and_the_revision_goes_up() {
        let mut controller = Controller::new("/data/offline");
        controller.apply_stored("", "original", false);
        controller.set_pinned(PinKind::Album, "al1", "Blue", true);
        let before = controller.revision;
        let (changes, dropped) = controller.cancel_folder_choice();
        assert!(dropped);
        assert!(changes.revision);
        assert!(controller.revision > before);
        assert!(!controller.is_pinned(PinKind::Album, "al1"));
    }

    #[test]
    fn a_pin_in_offline_mode_gives_the_guard_and_an_unpin_still_works() {
        let mut controller = controller();
        controller.offline = true;
        let (changes, effect) = controller.set_pinned(PinKind::Album, "al2", "Other", true);
        assert_eq!(effect, PinEffect::OfflineGuard);
        assert_eq!(changes, Changes::default());
        assert!(!controller.is_pinned(PinKind::Album, "al2"));
        let (_, effect) = controller.set_pinned(PinKind::Album, "al1", "Blue", false);
        assert_eq!(effect, PinEffect::Unpin);
    }

    #[test]
    fn a_failed_pin_gives_its_name_once_and_clears_the_check_mark() {
        let mut controller = controller();
        controller.set_pinned(PinKind::Album, "al1", "Blue", true);
        let (_, text) = controller.pin_failed(PinKind::Album, "al1", PinError::ServerError);
        assert_eq!(text, Some(("Blue".to_owned(), PinError::ServerError)));
        assert!(!controller.is_pinned(PinKind::Album, "al1"));
        let (_, text) = controller.pin_failed(PinKind::Album, "al1", PinError::ServerError);
        assert_eq!(text, None);
        let (_, text) = controller.pin_failed(PinKind::Album, "al9", PinError::Busy);
        assert_eq!(text, None);
    }

    #[test]
    fn a_snapshot_settles_the_pending_pin_and_counts_the_pins() {
        let mut controller = controller();
        controller.set_pinned(PinKind::Album, "al1", "Blue", true);
        let changes =
            controller.apply_snapshot(vec![pin(PinKind::Album, "al1", "Blue")], HashMap::new());
        assert!(changes.has_pins);
        assert!(controller.has_pins());
        assert!(controller.is_pinned(PinKind::Album, "al1"));
        let changes = controller.apply_snapshot(Vec::new(), HashMap::new());
        assert!(changes.has_pins);
        assert!(!controller.has_pins());
    }

    #[test]
    fn a_pending_unpin_hides_the_pin_until_the_snapshot_drops_it() {
        let mut controller = controller();
        controller.apply_snapshot(vec![pin(PinKind::Album, "al1", "Blue")], HashMap::new());
        assert!(controller.is_pinned(PinKind::Album, "al1"));
        controller.set_pinned(PinKind::Album, "al1", "Blue", false);
        assert!(!controller.is_pinned(PinKind::Album, "al1"));
        controller.apply_snapshot(Vec::new(), HashMap::new());
        assert!(!controller.is_pinned(PinKind::Album, "al1"));
    }

    #[test]
    fn a_song_state_follows_the_file_and_the_transfer() {
        let mut controller = controller();
        let mut songs = HashMap::new();
        songs.insert(
            "s1".to_owned(),
            NeededSong {
                state: flutterplay_offline::offline_store::FileState::Queued,
                has_file: false,
                error: Default::default(),
            },
        );
        controller.apply_snapshot(Vec::new(), songs);
        assert_eq!(controller.song_state("s1"), ItemState::Waiting);
        assert_eq!(controller.song_state("zz"), ItemState::NotPinned);
        controller.active = vec![FileProgress {
            song_id: "s1".to_owned(),
            state: TransferState::Receiving,
            ..FileProgress::default()
        }];
        assert_eq!(controller.song_state("s1"), ItemState::Downloading);
    }

    #[test]
    fn an_album_is_ready_when_all_its_songs_are_and_a_failed_song_without_pending_fails_it() {
        let mut controller = controller();
        let mut album = pin(PinKind::Album, "al1", "Blue");
        album.playable_count = 3;
        controller.apply_snapshot(vec![album.clone()], HashMap::new());
        assert_eq!(
            controller.container_state(PinKind::Album, "al1"),
            ItemState::Ready
        );
        album.playable_count = 1;
        album.failed_count = 1;
        controller.apply_snapshot(vec![album], HashMap::new());
        assert_eq!(
            controller.container_state(PinKind::Album, "al1"),
            ItemState::Failed
        );
        assert_eq!(
            controller.container_state(PinKind::Album, "al2"),
            ItemState::NotPinned
        );
    }

    #[test]
    fn the_problem_follows_the_stop_reason() {
        let mut controller = controller();
        let mut state = DownloadsState {
            stop_reason: StopReason::DiskFull,
            ..DownloadsState::default()
        };
        controller.apply_downloads(&state);
        assert_eq!(controller.problem, Problem::DiskFull);
        assert!(controller.button_visible);
        state.stop_reason = StopReason::None;
        let changes = controller.apply_downloads(&state);
        assert!(changes.problem);
        assert_eq!(controller.problem, Problem::NoProblem);
    }

    #[test]
    fn a_new_revision_or_new_counts_ask_for_a_new_snapshot_and_a_transfer_does_not() {
        let mut controller = controller();
        let mut state = DownloadsState::default();
        let changes = controller.apply_downloads(&state);
        assert!(!changes.reload);
        state.revision = 1;
        assert!(controller.apply_downloads(&state).reload);
        assert!(!controller.apply_downloads(&state).reload);
        state.overview.ready = 1;
        assert!(controller.apply_downloads(&state).reload);
        state.active = vec![FileProgress {
            song_id: "s1".to_owned(),
            state: TransferState::Receiving,
            bytes_done: 5,
            bytes_total: 10,
            ..FileProgress::default()
        }];
        let changes = controller.apply_downloads(&state);
        assert!(!changes.reload);
        assert!(changes.revision);
    }

    #[test]
    fn the_pause_of_the_downloader_is_a_change_once() {
        let mut controller = controller();
        let mut state = DownloadsState::default();
        assert!(!controller.apply_downloads(&state).paused);
        state.paused = true;
        assert!(controller.apply_downloads(&state).paused);
        assert!(controller.paused);
        assert!(!controller.apply_downloads(&state).paused);
        state.paused = false;
        assert!(controller.apply_downloads(&state).paused);
    }

    #[test]
    fn the_batch_total_grows_with_new_downloads_and_ends_at_minus_one() {
        let mut controller = controller();
        let mut state = DownloadsState {
            running: true,
            ..DownloadsState::default()
        };
        state.overview.queued = 3;
        controller.apply_downloads(&state);
        assert_eq!(controller.batch.total, 3);
        assert_eq!(controller.batch.done, 0);
        state.overview.queued = 1;
        state.overview.ready = 2;
        controller.apply_downloads(&state);
        assert_eq!(controller.batch.done, 2);
        assert_eq!(controller.batch.total, 3);
        state.overview.queued = 0;
        controller.apply_downloads(&state);
        assert_eq!(controller.batch.total, 0);
        assert_eq!(controller.batch.progress, -1.0);
    }

    #[test]
    fn the_quality_of_a_request_is_checked_and_the_original_takes_any_rate() {
        assert_eq!(
            Controller::quality_key_for("original", 0).as_deref(),
            Some("original")
        );
        assert_eq!(
            Controller::quality_key_for("opus", 96).as_deref(),
            Some("opus@96")
        );
        assert_eq!(Controller::quality_key_for("opus", 100), None);
        assert_eq!(Controller::quality_key_for("flac", 96), None);
        let mut controller = controller();
        assert!(controller.apply_quality("opus@96").quality);
        assert!(!controller.apply_quality("opus@96").quality);
    }

    #[test]
    fn a_folder_check_refuses_an_unusable_folder_and_keeps_the_choice() {
        let mut controller = Controller::new("/data/offline");
        controller.apply_stored("", "original", false);
        let (changes, effect) = controller.confirm_folder("relative", no_problem);
        assert_eq!(effect, FolderEffect::Refused(RootProblem::NotAbsolute));
        assert_eq!(changes, Changes::default());
        assert!(!controller.storage_chosen);
        let (changes, effect) = controller.confirm_folder("/mnt/music", no_problem);
        assert!(changes.storage);
        assert_eq!(
            effect,
            FolderEffect::Confirm {
                directory: "/mnt/music".to_owned(),
                pins: Vec::new(),
            }
        );
        assert!(controller.storage_chosen);
        assert_eq!(controller.effective_directory(), "/mnt/music");
    }

    #[test]
    fn a_folder_check_that_fails_gives_its_problem() {
        let mut controller = Controller::new("/data/offline");
        controller.apply_stored("", "original", false);
        let (_, effect) = controller.confirm_folder("/a/file", |_| RootProblem::NotADirectory);
        assert_eq!(effect, FolderEffect::Refused(RootProblem::NotADirectory));
    }

    #[test]
    fn a_folder_that_is_the_default_is_stored_as_empty() {
        let mut controller = Controller::new("/data/offline");
        controller.apply_stored("", "original", false);
        controller.confirm_folder("/data/offline", no_problem);
        assert_eq!(controller.stored_directory, "");
    }

    #[test]
    fn a_move_before_the_first_choice_is_the_choice_and_during_a_move_nothing_happens() {
        let mut controller = Controller::new("/data/offline");
        controller.apply_stored("", "original", false);
        let (_, effect) = controller.change_folder("/mnt/music", no_problem);
        assert!(matches!(effect, FolderEffect::Confirm { .. }));
        controller.apply_stored("/mnt/music", "original", true);
        controller.moving = true;
        let (_, effect) = controller.change_folder("/mnt/other", no_problem);
        assert_eq!(effect, FolderEffect::Nothing);
    }

    #[test]
    fn a_move_end_clears_the_progress_and_reports_a_clean_success_for_the_free_space() {
        let mut controller = controller();
        controller.moving = true;
        controller.move_files_total = 4;
        let (changes, refresh) = controller.move_finished(true);
        assert!(changes.moving);
        assert!(refresh);
        assert!(!controller.moving);
        assert_eq!(controller.move_files_total, 0);
    }

    #[test]
    fn the_state_of_a_reset_server_has_no_pins_and_no_songs() {
        let mut controller = controller();
        controller.apply_snapshot(vec![pin(PinKind::Album, "al1", "Blue")], HashMap::new());
        controller.set_pinned(PinKind::Album, "al2", "Red", true);
        let changes = controller.reset_for_server();
        assert!(changes.has_pins);
        assert!(!controller.has_pins());
        assert!(!controller.is_pinned(PinKind::Album, "al2"));
        assert!(!controller.is_pinned(PinKind::Album, "al1"));
    }
}
