//! The view of the play queue: the rows, the current song, and the shuffle and repeat modes that the queue shows.
//!
//! The view does not change the queue itself. The core owns the queue (`Update::Queue`) and the playback (`Update::Player`). The view
//! takes these updates in order and tells Qt what changed. The commands of the QML calls go to the core through a sink; the view
//! changes only when the update comes back.
//!
//! A replace (`ListDiff::Reset`) that comes with the player update directly after it keeps the change of the current song inside the
//! reset: the signal `currentSongChanged` comes between `modelAboutToBeReset` and `modelReset`, as in the C++ class. The listener
//! then sees the new rows.

use araeplay_core::{ListDiff, PlayerState, Update};
use araeplay_queue::{QueueEntry, RepeatMode};

use crate::dispatcher::Delta;
use crate::rows::{RowsHost, apply_diff};

/// One update of the core for the queue view.
#[derive(Debug, Clone, PartialEq)]
pub enum QueueFeed {
    Queue(ListDiff<QueueEntry>),
    Player(PlayerState),
}

/// The updates for the queue view, in the order of the core. The merge keeps the order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct QueueDelta(pub Vec<QueueFeed>);

impl Delta for QueueDelta {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// The filter of the dispatcher: the queue and the player updates.
pub fn queue_delta(update: &Update) -> Option<QueueDelta> {
    match update {
        Update::Queue(diff) => Some(QueueDelta(vec![QueueFeed::Queue(diff.clone())])),
        Update::Player(state) => Some(QueueDelta(vec![QueueFeed::Player(state.clone())])),
        _ => None,
    }
}

/// The values of the view besides the rows.
///
/// The `core_*` values are the last values that the core sent. A value that the view sets at once (a setter, or a clear) is
/// replaced only by a core value that differs from the last core value. So an old answer of the core does not undo it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QueueState {
    /// The row of the current song. -1 when the queue is empty.
    pub current_index: i32,
    /// The id of the current entry. 0 when the queue is empty.
    pub current_entry_id: u64,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    core_index: i32,
    core_entry_id: u64,
    core_shuffle: bool,
    core_repeat: RepeatMode,
    /// A clear was set at once. The updates of the core are older than the clear until the reset of the empty queue comes.
    clear_pending: bool,
    /// The repeat modes that the user set and the core has not answered yet, oldest first. An answer of the core that is not the
    /// newest of them is older than a later command, so it does not show.
    pub repeat_sent: Vec<RepeatMode>,
}

/// The Qt side of the view. The Qt object implements it with its signals.
pub trait QueueHost: RowsHost<QueueEntry> {
    fn queue_state(&self) -> &QueueState;
    fn queue_state_mut(&mut self) -> &mut QueueState;
    fn content_changed(&mut self);
    fn count_changed(&mut self);
    fn current_index_changed(&mut self);
    fn current_song_changed(&mut self);
    fn current_song_data_changed(&mut self);
    fn shuffle_changed(&mut self);
    fn repeat_changed(&mut self);
}

/// Clear the rows at once, as the C++ queue does. The core sends the reset of the empty queue later. Until that reset comes, the
/// updates of the core are older than the clear, and `apply_feeds` drops them. An empty queue has nothing to clear.
pub fn clear_at_once<H: QueueHost>(host: &mut H) {
    if host.rows().is_empty() {
        return;
    }
    host.begin_reset_model();
    host.rows_mut().items.clear();
    host.end_reset_model();
    host.count_changed();
    host.content_changed();
    host.queue_state_mut().clear_pending = true;
    if host.queue_state().current_index != -1 {
        host.queue_state_mut().current_index = -1;
        host.current_index_changed();
    }
    if host.queue_state().current_entry_id != 0 {
        host.queue_state_mut().current_entry_id = 0;
        host.current_song_changed();
    }
}

/// Apply the updates of the core, in their order.
pub fn apply_feeds<H: QueueHost>(host: &mut H, feeds: Vec<QueueFeed>) {
    let mut feeds = feeds.into_iter().peekable();
    while let Some(feed) = feeds.next() {
        if host.queue_state().clear_pending {
            // Only the reset of the empty queue answers the clear. Everything before it is older than the clear.
            let answers_clear =
                matches!(&feed, QueueFeed::Queue(ListDiff::Reset(items)) if items.is_empty());
            if !answers_clear {
                continue;
            }
            host.queue_state_mut().clear_pending = false;
        }
        match feed {
            QueueFeed::Queue(ListDiff::Reset(items)) => {
                let before = host.rows().len();
                host.begin_reset_model();
                host.rows_mut().items = items;
                // A player update that comes directly after the reset belongs to it.
                if let Some(QueueFeed::Player(_)) = feeds.peek()
                    && let Some(QueueFeed::Player(state)) = feeds.next()
                {
                    apply_player(host, &state, false);
                }
                host.end_reset_model();
                count_if_changed(host, before);
                host.content_changed();
            }
            QueueFeed::Queue(diff) => {
                let before = host.rows().len();
                let is_change = matches!(diff, ListDiff::Change { .. });
                let changed_at = match &diff {
                    ListDiff::Change { at, .. } => Some(*at),
                    _ => None,
                };
                apply_diff(host, diff);
                count_if_changed(host, before);
                if is_change {
                    if changed_at.is_some_and(|at| at as i32 == host.queue_state().current_index) {
                        host.current_song_data_changed();
                    }
                } else {
                    host.content_changed();
                }
            }
            QueueFeed::Player(state) => apply_player(host, &state, true),
        }
    }
}

/// Tell Qt about a change of the number of rows.
fn count_if_changed<H: QueueHost>(host: &mut H, before: usize) {
    if host.rows().len() != before {
        host.count_changed();
    }
}

/// Apply the player update: the current song, the current row, the shuffle switch, and the repeat mode.
/// A value takes effect only when the core changed it since its last update (see `QueueState`).
/// With `announce_rows` the rows of the old and the new current row get `dataChanged`. Inside a reset they do not (the reset gives all rows).
fn apply_player<H: QueueHost>(host: &mut H, state: &PlayerState, announce_rows: bool) {
    if state.current_entry_id != host.queue_state().core_entry_id {
        host.queue_state_mut().core_entry_id = state.current_entry_id;
        if state.current_entry_id != host.queue_state().current_entry_id {
            host.queue_state_mut().current_entry_id = state.current_entry_id;
            host.current_song_changed();
        }
    }
    let index = state.queue_index.map_or(-1, |row| row as i32);
    if index != host.queue_state().core_index {
        host.queue_state_mut().core_index = index;
        let old = host.queue_state().current_index;
        if index != old {
            host.queue_state_mut().current_index = index;
            // The flag of the current row is a role of each row: Qt gets the old row and the new row.
            for row in [old, index] {
                if announce_rows && row >= 0 && (row as usize) < host.rows().len() {
                    host.rows_changed(row as usize, row as usize);
                }
            }
            host.current_index_changed();
        }
    }
    if state.shuffle != host.queue_state().core_shuffle {
        host.queue_state_mut().core_shuffle = state.shuffle;
        if state.shuffle != host.queue_state().shuffle {
            host.queue_state_mut().shuffle = state.shuffle;
            host.shuffle_changed();
        }
    }
    if state.repeat != host.queue_state().core_repeat {
        host.queue_state_mut().core_repeat = state.repeat;
        if take_repeat_answer(host.queue_state_mut(), state.repeat)
            && state.repeat != host.queue_state().repeat
        {
            host.queue_state_mut().repeat = state.repeat;
            host.repeat_changed();
        }
    }
}

/// Take the answer of the core for a repeat mode. An answer that is older than a command of the user does not show, and the
/// answers that the user sent are taken off the list. An answer that is no sent mode is a change of the core, so it shows.
fn take_repeat_answer(state: &mut QueueState, repeat: RepeatMode) -> bool {
    match state.repeat_sent.iter().position(|sent| *sent == repeat) {
        Some(position) => {
            state.repeat_sent.drain(..=position);
            state.repeat_sent.is_empty()
        }
        None => {
            state.repeat_sent.clear();
            true
        }
    }
}

/// True when a row can be the target of a row command (remove, move, select). A negative row is never valid.
pub fn is_row(len: usize, row: i32) -> bool {
    row >= 0 && (row as usize) < len
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A host that writes each Qt call to a log. The rows are the same rules as in `rows`.
    #[derive(Default)]
    struct Recorder {
        rows: crate::rows::RowsModel<QueueEntry>,
        state: QueueState,
        log: Vec<String>,
    }

    impl RowsHost<QueueEntry> for Recorder {
        fn rows(&self) -> &crate::rows::RowsModel<QueueEntry> {
            &self.rows
        }
        fn rows_mut(&mut self) -> &mut crate::rows::RowsModel<QueueEntry> {
            &mut self.rows
        }
        fn begin_reset_model(&mut self) {
            self.log.push("about to reset".into());
        }
        fn end_reset_model(&mut self) {
            self.log.push("reset".into());
        }
        fn begin_insert_rows(&mut self, first: usize, last: usize) {
            self.log.push(format!("insert {first}-{last}"));
        }
        fn end_insert_rows(&mut self) {}
        fn begin_remove_rows(&mut self, first: usize, last: usize) {
            self.log.push(format!("remove {first}-{last}"));
        }
        fn end_remove_rows(&mut self) {}
        fn begin_move_rows(&mut self, first: usize, last: usize, destination: usize) -> bool {
            self.log
                .push(format!("move {first}-{last} to {destination}"));
            true
        }
        fn end_move_rows(&mut self) {}
        fn rows_changed(&mut self, first: usize, last: usize) {
            self.log.push(format!("data {first}-{last}"));
        }
    }

    impl QueueHost for Recorder {
        fn queue_state(&self) -> &QueueState {
            &self.state
        }
        fn queue_state_mut(&mut self) -> &mut QueueState {
            &mut self.state
        }
        fn content_changed(&mut self) {
            self.log.push("content".into());
        }
        fn count_changed(&mut self) {
            self.log.push("count".into());
        }
        fn current_index_changed(&mut self) {
            self.log.push("index".into());
        }
        fn current_song_changed(&mut self) {
            self.log.push("song".into());
        }
        fn current_song_data_changed(&mut self) {
            self.log.push("song data".into());
        }
        fn shuffle_changed(&mut self) {
            self.log.push("shuffle".into());
        }
        fn repeat_changed(&mut self) {
            self.log.push("repeat".into());
        }
    }

    fn entry(id: u64) -> QueueEntry {
        QueueEntry {
            id,
            song: araeplay_types::Song {
                id: id.to_string(),
                ..Default::default()
            },
        }
    }

    fn player(entry_id: u64, index: Option<usize>) -> PlayerState {
        PlayerState {
            current_entry_id: entry_id,
            queue_index: index,
            ..Default::default()
        }
    }

    #[test]
    fn a_replace_announces_the_song_inside_the_reset() {
        let mut host = Recorder::default();
        apply_feeds(
            &mut host,
            vec![
                QueueFeed::Queue(ListDiff::Reset(vec![entry(1), entry(2)])),
                QueueFeed::Player(player(2, Some(1))),
            ],
        );
        assert_eq!(
            host.log,
            vec![
                "about to reset",
                "song",
                "index",
                "reset",
                "count",
                "content",
            ]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>()
        );
        assert_eq!(host.state.current_index, 1);
    }

    #[test]
    fn a_change_of_the_current_row_tells_the_old_and_the_new_row() {
        let mut host = Recorder::default();
        apply_feeds(
            &mut host,
            vec![
                QueueFeed::Queue(ListDiff::Reset(vec![entry(1), entry(2)])),
                QueueFeed::Player(player(1, Some(0))),
            ],
        );
        host.log.clear();
        apply_feeds(&mut host, vec![QueueFeed::Player(player(2, Some(1)))]);
        assert_eq!(host.log, vec!["song", "data 0-0", "data 1-1", "index"]);
    }

    #[test]
    fn a_change_of_an_entry_at_the_current_row_is_a_song_data_change() {
        let mut host = Recorder::default();
        apply_feeds(
            &mut host,
            vec![
                QueueFeed::Queue(ListDiff::Reset(vec![entry(1), entry(2)])),
                QueueFeed::Player(player(2, Some(1))),
            ],
        );
        host.log.clear();
        apply_feeds(
            &mut host,
            vec![QueueFeed::Queue(ListDiff::Change {
                at: 0,
                item: entry(1),
            })],
        );
        assert_eq!(host.log, vec!["data 0-0"]);
        host.log.clear();
        apply_feeds(
            &mut host,
            vec![QueueFeed::Queue(ListDiff::Change {
                at: 1,
                item: entry(2),
            })],
        );
        assert_eq!(host.log, vec!["data 1-1", "song data"]);
    }

    #[test]
    fn the_queue_empties_with_one_count_change() {
        let mut host = Recorder::default();
        apply_feeds(
            &mut host,
            vec![QueueFeed::Queue(ListDiff::Reset(vec![entry(1), entry(2)]))],
        );
        host.log.clear();
        apply_feeds(
            &mut host,
            vec![
                QueueFeed::Queue(ListDiff::Reset(Vec::new())),
                QueueFeed::Player(player(0, None)),
            ],
        );
        assert_eq!(host.log.iter().filter(|line| *line == "count").count(), 1);
        assert_eq!(host.state.current_index, -1);
    }

    #[test]
    fn a_move_keeps_the_rows_of_the_core_rule() {
        let mut host = Recorder::default();
        apply_feeds(
            &mut host,
            vec![QueueFeed::Queue(ListDiff::Reset(vec![
                entry(1),
                entry(2),
                entry(3),
                entry(4),
            ]))],
        );
        apply_feeds(
            &mut host,
            vec![QueueFeed::Queue(ListDiff::Move {
                from: 1,
                to: 3,
                count: 1,
            })],
        );
        let ids: Vec<u64> = host.rows.iter().map(|e| e.id).collect();
        assert_eq!(ids, vec![1, 3, 4, 2]);
    }

    #[test]
    fn a_negative_row_is_never_valid() {
        assert!(!is_row(3, -1));
        assert!(!is_row(3, 3));
        assert!(is_row(3, 2));
    }

    #[test]
    fn shuffle_and_repeat_send_a_signal_only_on_a_change() {
        let mut host = Recorder::default();
        let state = PlayerState {
            shuffle: true,
            repeat: RepeatMode::All,
            ..Default::default()
        };
        apply_feeds(&mut host, vec![QueueFeed::Player(state.clone())]);
        apply_feeds(&mut host, vec![QueueFeed::Player(state)]);
        assert_eq!(host.log.iter().filter(|line| *line == "shuffle").count(), 1);
        assert_eq!(host.log.iter().filter(|line| *line == "repeat").count(), 1);
    }

    #[test]
    fn merged_deltas_keep_their_order() {
        let mut first = QueueDelta(vec![QueueFeed::Player(player(1, Some(0)))]);
        first.merge(QueueDelta(vec![QueueFeed::Player(player(2, Some(1)))]));
        assert_eq!(first.0.len(), 2);
        assert_eq!(first.0[1], QueueFeed::Player(player(2, Some(1))));
    }
}
