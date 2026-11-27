// SPDX-License-Identifier: GPL-3.0-or-later
//! Play queue state machine (`playqueuemodel.*` of the C++ code).
//!
//! The rows stay in the order that the user sees. The same song can appear more than once.
//! Each entry keeps a unique id while it stays in the queue. The id is never reused.
//! With shuffle enabled, the queue keeps a separate play order next to the rows.

use std::collections::HashMap;
use std::fmt;

use flutterplay_types::Song;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

use crate::playbackmodes::{PlaybackModes, ShuffleStyle};
use crate::shuffle::shuffled_order;

/// Repeat behavior of the play queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    /// Play the current song again.
    /// The playback controller counts the repeats. Then it resets to `Off`.
    One,
}

/// Filter function that tells whether a song can play now.
pub type PlayableFilter = Box<dyn Fn(&Song) -> bool + Send + Sync>;

/// Find the song that plays after `position` (forward) or before it (backward) in a play order.
///
/// The order has `length` entries. `is_playable` takes an index of the order.
/// The search starts next to `position`. It does not test `position` itself.
/// With repeat `All`, the search wraps around the ends.
/// Return the index of the song found, or `None`.
/// Also return the count of unplayable songs that the search skipped.
/// This rule is the one of [`PlayQueue`]. A view that has no shuffle order can use it too.
pub fn step_in_order(
    length: usize,
    position: usize,
    forward: bool,
    repeat: RepeatMode,
    is_playable: impl Fn(usize) -> bool,
) -> (Option<usize>, usize) {
    for (passed, step) in (1..=length).enumerate() {
        let index = if forward {
            let mut index = position + step;
            if index >= length {
                if repeat != RepeatMode::All {
                    break;
                }
                index -= length;
            }
            index
        } else if position >= step {
            position - step
        } else {
            if repeat != RepeatMode::All {
                break;
            }
            position + length - step
        };
        if is_playable(index) {
            return (Some(index), passed);
        }
    }
    (None, 0)
}

/// One item in the play queue with a stable entry id.
#[derive(Debug, Clone, PartialEq)]
pub struct QueueEntry {
    /// Unique id for this entry while it stays in the queue. Ids are never reused.
    pub id: u64,
    pub song: Song,
}

/// One entry in the full play order of the queue, with whether it can play now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayOrderEntry {
    pub id: u64,
    pub playable: bool,
}

/// List diff emitted by [`PlayQueue`] mutations.
#[derive(Debug, Clone, PartialEq)]
pub enum QueueDiff {
    Reset(Vec<QueueEntry>),
    Insert {
        at: usize,
        entries: Vec<QueueEntry>,
    },
    Remove {
        at: usize,
        count: usize,
    },
    /// Move `count` rows from `from` to final index `to` (matching `QList::move(from, to)`).
    Move {
        from: usize,
        to: usize,
        count: usize,
    },
    EntryChanged {
        at: usize,
        entry: Box<QueueEntry>,
    },
    CurrentFlagChanged {
        at: usize,
        is_current: bool,
    },
}

/// State change events emitted by [`PlayQueue`].
#[derive(Debug, Clone, PartialEq)]
pub enum QueueEvent {
    /// The current entry changed. This event comes before `Diff(Reset)` and `Diff(Insert)`.
    /// Playback then starts before the UI views rebuild the rows.
    CurrentSongChanged,
    Diff(QueueDiff),
    CountChanged(usize),
    ContentChanged,
    CurrentIndexChanged(Option<usize>),
    /// The data of the current song changed via [`PlayQueue::update_song`].
    CurrentSongDataChanged,
    ShuffleChanged(bool),
    RepeatChanged(RepeatMode),
    PlayableChanged,
    ModesChanged(PlaybackModes),
}

/// Ordered list of songs. It has a current song, a shuffle mode, a repeat mode, and a playable filter.
pub struct PlayQueue {
    entries: Vec<QueueEntry>,
    playable: Option<PlayableFilter>,
    rows_by_uid: HashMap<u64, usize>,
    order: Vec<u64>,
    current: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
    next_uid: u64,
    rng: StdRng,
    modes: PlaybackModes,
    events: Vec<QueueEvent>,
}

impl fmt::Debug for PlayQueue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlayQueue")
            .field("count", &self.entries.len())
            .field("current", &self.current)
            .field("shuffle", &self.shuffle)
            .field("repeat", &self.repeat)
            .field("modes", &self.modes)
            .finish()
    }
}

impl Default for PlayQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayQueue {
    /// Create an empty play queue with an OS-seeded random generator.
    pub fn new() -> Self {
        let seed = getrandom::u64().expect("the system random source is not available");
        Self::with_seed(seed)
    }

    /// Create an empty play queue with a deterministic seed. For tests.
    pub fn with_seed(seed: u64) -> Self {
        Self {
            entries: Vec::new(),
            playable: None,
            rows_by_uid: HashMap::new(),
            order: Vec::new(),
            current: None,
            shuffle: false,
            repeat: RepeatMode::Off,
            next_uid: 1,
            rng: StdRng::seed_from_u64(seed),
            modes: PlaybackModes::new(),
            events: Vec::new(),
        }
    }

    /// Make the shuffle reproducible. For tests.
    pub fn seed_random(&mut self, seed: u64) {
        self.rng = StdRng::seed_from_u64(seed);
    }

    /// Pick a random row of a list with `count` rows. Return 0 for an empty list.
    pub fn random_row(&mut self, count: usize) -> usize {
        if count == 0 {
            return 0;
        }
        self.rng.random_range(0..count)
    }

    /// Take all pending events emitted since the last call.
    pub fn take_events(&mut self) -> Vec<QueueEvent> {
        std::mem::take(&mut self.events)
    }

    /// Set the function that tells which songs can play. Set `None` when all songs can play.
    /// The queue keeps all songs in all cases.
    pub fn set_playable_filter(&mut self, filter: Option<PlayableFilter>) {
        self.playable = filter;
        self.events.push(QueueEvent::PlayableChanged);
    }

    /// Tell listeners that the playable filter gives different answers now.
    pub fn refresh_playable(&mut self) {
        self.events.push(QueueEvent::PlayableChanged);
    }

    /// True when the song in `row` can play. A row outside the queue gives false.
    pub fn is_playable(&self, row: usize) -> bool {
        let Some(entry) = self.entries.get(row) else {
            return false;
        };
        self.playable
            .as_ref()
            .is_none_or(|filter| filter(&entry.song))
    }

    /// Return the number of entries in the queue.
    pub fn count(&self) -> usize {
        self.entries.len()
    }

    /// True when the queue has no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Return the current row index, or `None` when the queue is empty.
    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    /// True when shuffle mode is active.
    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    /// Turn shuffle mode on or off.
    pub fn set_shuffle(&mut self, shuffle: bool) {
        if self.shuffle == shuffle {
            return;
        }
        self.shuffle = shuffle;
        self.rebuild_order();
        self.events.push(QueueEvent::ShuffleChanged(shuffle));
    }

    /// Return the active repeat mode.
    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    /// Set the repeat mode.
    pub fn set_repeat(&mut self, repeat: RepeatMode) {
        if self.repeat != repeat {
            self.repeat = repeat;
            self.events.push(QueueEvent::RepeatChanged(repeat));
        }
    }

    /// Return a read-only reference to the play modes.
    pub fn modes(&self) -> &PlaybackModes {
        &self.modes
    }

    /// Set stop-after-current mode.
    pub fn set_stop_after_current(&mut self, stop: bool) {
        if self.modes.set_stop_after_current(stop) {
            self.events.push(QueueEvent::ModesChanged(self.modes));
        }
    }

    /// Set the shuffle style. Rebuilds the play order when shuffle is active.
    pub fn set_shuffle_style(&mut self, style: ShuffleStyle) {
        if self.modes.set_shuffle_style(style) {
            if self.shuffle {
                self.rebuild_order();
            }
            self.events.push(QueueEvent::ModesChanged(self.modes));
        }
    }

    /// Set auto-continue mode.
    pub fn set_auto_continue(&mut self, auto_continue: bool) {
        if self.modes.set_auto_continue(auto_continue) {
            self.events.push(QueueEvent::ModesChanged(self.modes));
        }
    }

    /// Set repeat count for single-song repeat.
    pub fn set_repeat_count(&mut self, count: i32) {
        if self.modes.set_repeat_count(count) {
            self.events.push(QueueEvent::ModesChanged(self.modes));
        }
    }

    /// Return all entries in row order.
    pub fn entries(&self) -> &[QueueEntry] {
        &self.entries
    }

    /// Return all songs in row order.
    pub fn songs(&self) -> Vec<Song> {
        self.entries
            .iter()
            .map(|entry| entry.song.clone())
            .collect()
    }

    /// Return the song at `row`, or `None` when out of bounds.
    pub fn song_at(&self, row: usize) -> Option<&Song> {
        self.entries.get(row).map(|entry| &entry.song)
    }

    /// Return the current song, or `None` when the queue is empty.
    pub fn current_song(&self) -> Option<&Song> {
        self.current.and_then(|row| self.song_at(row))
    }

    /// Return the unique id of the current entry, or `0` when the queue is empty.
    pub fn current_entry_id(&self) -> u64 {
        self.current_uid()
    }

    /// Return the row of the song that follows the current song in the play order and can play.
    /// Return `None` when there is no next playable song.
    pub fn next_index(&self) -> Option<usize> {
        self.next_index_counting_skipped().0
    }

    /// Same as [`Self::next_index`], and also returns the count of unplayable songs skipped.
    pub fn next_index_counting_skipped(&self) -> (Option<usize>, usize) {
        self.step_index_counting_skipped(true)
    }

    /// The row of the song at `index` of the play order, when the song can play.
    fn playable_row_at_order(&self, index: usize) -> Option<usize> {
        self.row_of_uid(self.order[index])
            .filter(|&row| self.is_playable(row))
    }

    /// The row of the next or previous playable song, with the count of unplayable songs skipped.
    fn step_index_counting_skipped(&self, forward: bool) -> (Option<usize>, usize) {
        let Some(position) = self.order_position() else {
            return (None, 0);
        };
        let (index, skipped) =
            step_in_order(self.order.len(), position, forward, self.repeat, |index| {
                self.playable_row_at_order(index).is_some()
            });
        (
            index.and_then(|index| self.playable_row_at_order(index)),
            skipped,
        )
    }

    /// Return the rows of the songs after the current song in the play order, in that order.
    /// Repeat mode does not add rows.
    pub fn upcoming_rows(&self) -> Vec<usize> {
        let Some(position) = self.order_position() else {
            return Vec::new();
        };
        let mut rows = Vec::with_capacity(self.order.len().saturating_sub(position + 1));
        for &uid in &self.order[position + 1..] {
            if let Some(row) = self.row_of_uid(uid) {
                rows.push(row);
            }
        }
        rows
    }

    /// Return the ids of the entries after the current song in the play order, in that order.
    /// The ids are the ids of the entries (see [`QueueEntry::id`]). A view can find the rows without the order.
    pub fn upcoming_entry_ids(&self) -> Vec<u64> {
        let Some(position) = self.order_position() else {
            return Vec::new();
        };
        self.order[position + 1..]
            .iter()
            .copied()
            .filter(|&uid| self.row_of_uid(uid).is_some())
            .collect()
    }

    /// Return every entry in the full play order with whether it can play now.
    /// Entries before the current song stay in the order so backward steps match [`Self::previous_index`].
    pub fn play_order(&self) -> Vec<PlayOrderEntry> {
        self.order
            .iter()
            .filter_map(|&id| {
                let row = self.row_of_uid(id)?;
                Some(PlayOrderEntry {
                    id,
                    playable: self.is_playable(row),
                })
            })
            .collect()
    }

    /// Return the row of the song before the current song in the play order that can play.
    /// Return `None` when there is no previous playable song.
    pub fn previous_index(&self) -> Option<usize> {
        self.previous_index_counting_skipped().0
    }

    /// Same as [`Self::previous_index`], and also returns the count of unplayable songs skipped.
    pub fn previous_index_counting_skipped(&self) -> (Option<usize>, usize) {
        self.step_index_counting_skipped(false)
    }

    /// Set the current song to `row`. Return false when `row` is outside the queue.
    pub fn set_current_index(&mut self, row: usize) -> bool {
        if row >= self.entries.len() {
            return false;
        }
        if Some(row) == self.current {
            return true;
        }
        let previous_row = self.current;
        let previous_uid = self.current_uid();
        if self.shuffle {
            // A song that the user picks plays now. Unplayed songs stay in the play order after it.
            let picked = self.entries[row].id;
            self.order.retain(|&id| id != picked);
            let insert_at = self.order_position().map_or(0, |pos| pos + 1);
            self.order.insert(insert_at, picked);
        }
        self.current = Some(row);
        self.announce_current(previous_row, previous_uid, false);
        true
    }

    /// Make the next playable song the current song. Return false when there is none.
    pub fn go_to_next(&mut self) -> bool {
        let Some(row) = self.next_index() else {
            return false;
        };
        self.move_cursor(row)
    }

    /// Make the previous playable song the current song. Return false when there is none.
    pub fn go_to_previous(&mut self) -> bool {
        let Some(row) = self.previous_index() else {
            return false;
        };
        self.move_cursor(row)
    }

    /// Add songs at the end of the queue.
    pub fn append(&mut self, songs: Vec<Song>) {
        self.insert_entries(self.entries.len(), songs, false);
    }

    /// Add songs after the current song. With shuffle enabled, they also play next.
    pub fn play_next(&mut self, songs: Vec<Song>) {
        let row = self.current.map_or(0, |cur| cur + 1);
        self.insert_entries(row, songs, true);
    }

    /// Replace the whole queue. The song at `start_row` becomes the current song.
    /// An out-of-range `start_row` selects row `0` (or `None` when `songs` is empty).
    pub fn replace(&mut self, songs: Vec<Song>, start_row: usize) {
        let previous_row = self.current;
        let previous_uid = self.current_uid();

        self.entries.clear();
        self.entries.reserve(songs.len());
        for song in songs {
            let id = self.next_uid;
            self.next_uid += 1;
            self.entries.push(QueueEntry { id, song });
        }
        self.rebuild_rows_by_uid();
        self.current = if self.entries.is_empty() {
            None
        } else if start_row < self.entries.len() {
            Some(start_row)
        } else {
            Some(0)
        };
        self.rebuild_order();

        let song_announced = self.announce_song_before_views(previous_uid);
        self.events
            .push(QueueEvent::Diff(QueueDiff::Reset(self.entries.clone())));
        self.events
            .push(QueueEvent::CountChanged(self.entries.len()));
        self.events.push(QueueEvent::ContentChanged);
        self.announce_current(previous_row, previous_uid, song_announced);
    }

    /// Remove one song. When it is the current song, the next song in the play order becomes current.
    /// If there is no next song, the previous song becomes current. Return false when `row` is out of bounds.
    pub fn remove_at(&mut self, row: usize) -> bool {
        if row >= self.entries.len() {
            return false;
        }
        let previous_row = self.current;
        let previous_uid = self.current_uid();
        let removes_current = Some(row) == self.current;

        let mut replacement = 0u64;
        if removes_current && let Some(position) = self.order_position() {
            if position + 1 < self.order.len() {
                replacement = self.order[position + 1];
            } else if position > 0 {
                replacement = self.order[position - 1];
            }
        }

        let removed_uid = self.entries[row].id;
        self.order.retain(|&id| id != removed_uid);
        self.entries.remove(row);
        self.rebuild_rows_by_uid();
        if self.entries.is_empty() {
            self.current = None;
        } else if removes_current {
            self.current = self.row_of_uid(replacement);
        } else if let Some(cur) = self.current
            && row < cur
        {
            self.current = Some(cur - 1);
        }

        self.events
            .push(QueueEvent::Diff(QueueDiff::Remove { at: row, count: 1 }));
        self.events
            .push(QueueEvent::CountChanged(self.entries.len()));
        self.events.push(QueueEvent::ContentChanged);
        self.announce_current(previous_row, previous_uid, false);
        true
    }

    /// Move one song from `from` to `to`. The current song stays the same entry.
    /// Return false when either index is out of bounds.
    pub fn move_entry(&mut self, from: usize, to: usize) -> bool {
        if from >= self.entries.len() || to >= self.entries.len() {
            return false;
        }
        if from == to {
            return true;
        }
        let previous_row = self.current;
        let previous_uid = self.current_uid();

        let moved = self.entries.remove(from);
        self.entries.insert(to, moved);
        self.rebuild_rows_by_uid();
        self.current = self.row_of_uid(previous_uid);
        if !self.shuffle {
            self.rebuild_order();
        }

        self.events
            .push(QueueEvent::Diff(QueueDiff::Move { from, to, count: 1 }));
        self.events.push(QueueEvent::ContentChanged);
        self.announce_current(previous_row, previous_uid, false);
        true
    }

    /// Remove all songs from the queue.
    pub fn clear(&mut self) {
        if !self.entries.is_empty() {
            self.replace(Vec::new(), 0);
        }
    }

    /// Update every entry whose song has `song_id`. Keep the order and the current song unchanged.
    pub fn update_song(&mut self, song_id: &str, mut change: impl FnMut(&mut Song)) {
        let mut current_changed = false;
        for row in 0..self.entries.len() {
            if self.entries[row].song.id == song_id {
                change(&mut self.entries[row].song);
                self.events.push(QueueEvent::Diff(QueueDiff::EntryChanged {
                    at: row,
                    entry: Box::new(self.entries[row].clone()),
                }));
                current_changed = current_changed || Some(row) == self.current;
            }
        }
        if current_changed {
            self.events.push(QueueEvent::CurrentSongDataChanged);
        }
    }

    fn row_of_uid(&self, uid: u64) -> Option<usize> {
        self.rows_by_uid.get(&uid).copied()
    }

    fn current_uid(&self) -> u64 {
        self.current
            .and_then(|row| self.entries.get(row))
            .map_or(0, |entry| entry.id)
    }

    fn order_position(&self) -> Option<usize> {
        let uid = self.current_uid();
        self.order.iter().position(|&id| id == uid)
    }

    fn rebuild_rows_by_uid(&mut self) {
        self.rows_by_uid.clear();
        self.rows_by_uid.reserve(self.entries.len());
        for (row, entry) in self.entries.iter().enumerate() {
            self.rows_by_uid.insert(entry.id, row);
        }
    }

    fn rebuild_order(&mut self) {
        self.order.clear();
        self.order.reserve(self.entries.len());
        if !self.shuffle {
            for entry in &self.entries {
                self.order.push(entry.id);
            }
            return;
        }

        // The current entry goes first. The other entries follow in the active shuffle style.
        let current = self.current_uid();
        let mut others = Vec::new();
        let mut songs = Vec::new();
        for entry in &self.entries {
            if entry.id != current {
                others.push(entry.id);
                songs.push(entry.song.clone());
            }
        }
        if current != 0 {
            self.order.push(current);
        }
        for index in shuffled_order(&songs, self.modes.shuffle_style(), &mut self.rng) {
            self.order.push(others[index]);
        }
    }

    fn insert_entries(&mut self, row: usize, songs: Vec<Song>, play_next_in_order: bool) {
        if songs.is_empty() {
            return;
        }
        let previous_row = self.current;
        let previous_uid = self.current_uid();
        let was_empty = self.entries.is_empty();

        let mut added = Vec::with_capacity(songs.len());
        for song in songs {
            let id = self.next_uid;
            self.next_uid += 1;
            added.push(QueueEntry { id, song });
        }
        for (i, entry) in added.iter().cloned().enumerate() {
            self.entries.insert(row + i, entry);
        }
        self.rebuild_rows_by_uid();

        if was_empty {
            self.current = Some(0);
        } else if let Some(cur) = self.current
            && row <= cur
        {
            self.current = Some(cur + added.len());
        }

        if was_empty || !self.shuffle {
            self.rebuild_order();
        } else {
            // Insert new songs into the part of the play order that has not played yet.
            let first_free = self.order_position().map_or(0, |pos| pos + 1);
            for (i, entry) in added.iter().enumerate() {
                let place = if play_next_in_order {
                    first_free + i
                } else {
                    self.rng.random_range(first_free..=self.order.len())
                };
                self.order.insert(place, entry.id);
            }
        }

        let song_announced = self.announce_song_before_views(previous_uid);
        self.events.push(QueueEvent::Diff(QueueDiff::Insert {
            at: row,
            entries: added,
        }));
        self.events
            .push(QueueEvent::CountChanged(self.entries.len()));
        self.events.push(QueueEvent::ContentChanged);
        self.announce_current(previous_row, previous_uid, song_announced);
    }

    fn move_cursor(&mut self, row: usize) -> bool {
        let previous_row = self.current;
        let previous_uid = self.current_uid();
        self.current = Some(row);
        self.announce_current(previous_row, previous_uid, false);
        true
    }

    fn announce_song_before_views(&mut self, previous_uid: u64) -> bool {
        if self.current_uid() == previous_uid {
            return false;
        }
        self.events.push(QueueEvent::CurrentSongChanged);
        true
    }

    fn announce_current(
        &mut self,
        previous_row: Option<usize>,
        previous_uid: u64,
        song_announced: bool,
    ) {
        let uid = self.current_uid();
        if uid != previous_uid {
            if let Some(old_row) = self.row_of_uid(previous_uid) {
                self.events
                    .push(QueueEvent::Diff(QueueDiff::CurrentFlagChanged {
                        at: old_row,
                        is_current: false,
                    }));
            }
            if let Some(cur_row) = self.current {
                self.events
                    .push(QueueEvent::Diff(QueueDiff::CurrentFlagChanged {
                        at: cur_row,
                        is_current: true,
                    }));
            }
        }
        if self.current != previous_row {
            self.events
                .push(QueueEvent::CurrentIndexChanged(self.current));
        }
        if uid != previous_uid && !song_announced {
            self.events.push(QueueEvent::CurrentSongChanged);
        }
    }
}
