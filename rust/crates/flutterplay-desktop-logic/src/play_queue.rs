//! The view of the play queue: the rows, the current song, and the shuffle and repeat modes that the queue shows.
//!
//! The view does not change the queue itself. The core owns the queue (`Update::Queue`) and the playback (`Update::Player`). The view
//! takes these updates in order and tells Qt what changed. The commands of the QML calls go to the core through a sink; the view
//! changes only when the update comes back.
//!
//! A replace (`ListDiff::Reset`) that comes with the player update directly after it keeps the change of the current song inside the
//! reset: the signal `currentSongChanged` comes between `modelAboutToBeReset` and `modelReset`, as in the C++ class. The listener
//! then sees the new rows.

use flutterplay_core::{CommandId, ListDiff, PlayOrderEntry, PlayerState, Update};
use flutterplay_queue::{QueueEntry, RepeatMode, step_in_order};
use flutterplay_types::Song;

use crate::dispatcher::Delta;
use crate::rows::{RowsHost, apply_diff};
use crate::sent::{SentCommand, ack_sent, apply_core_value};

/// One update of the core for the queue view.
#[derive(Debug, Clone, PartialEq)]
pub enum QueueFeed {
    Queue(ListDiff<QueueEntry>),
    Player(PlayerState),
    PlayOrder(Vec<PlayOrderEntry>),
    CommandDone(CommandId),
}

/// The updates for the queue view, in the order of the core. The merge keeps the order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct QueueDelta(pub Vec<QueueFeed>);

impl Delta for QueueDelta {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// The filter of the dispatcher: the queue, player, play order, and command-ack updates.
pub fn queue_delta(update: &Update) -> Option<QueueDelta> {
    match update {
        Update::Queue(diff) => Some(QueueDelta(vec![QueueFeed::Queue(diff.clone())])),
        Update::Player(state) => Some(QueueDelta(vec![QueueFeed::Player(state.clone())])),
        Update::PlayOrder(order) => Some(QueueDelta(vec![QueueFeed::PlayOrder(order.clone())])),
        Update::CommandDone(id) => Some(QueueDelta(vec![QueueFeed::CommandDone(*id)])),
        _ => None,
    }
}

/// The values of the view besides the rows.
///
/// The `core_*` values are the last values that the core sent. A value that the view sets at once (a setter, or a clear) is
/// replaced only by a core value that differs from the last core value, or reconciled when `CommandDone` finishes all pending commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueState {
    /// The row of the current song. -1 when the queue is empty.
    pub current_index: i32,
    /// The id of the current entry. 0 when the queue is empty.
    pub current_entry_id: u64,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    /// Full play order from the core (entry ids and playability), used for immediate next/previous stepping in shuffle mode.
    pub play_order: Vec<PlayOrderEntry>,
    core_index: i32,
    core_entry_id: u64,
    core_shuffle: bool,
    core_repeat: RepeatMode,
    /// The clear takes effect at once. The updates of the core are older than the clear until the reset of the empty queue or `CommandDone` comes.
    clear_pending: bool,
    clear_cmd: Option<CommandId>,
    /// The repeat modes that the user set and the core has not answered yet, oldest first.
    pub repeat_sent: Vec<SentCommand<RepeatMode>>,
    /// The shuffle switches that the user set and the core has not answered yet, oldest first.
    pub shuffle_sent: Vec<SentCommand<bool>>,
    /// The current-row overrides that the user set at once and the core has not answered yet, oldest first.
    pub index_sent: Vec<SentCommand<i32>>,
    /// The current-entry-id overrides that the user set at once and the core has not answered yet, oldest first.
    pub entry_id_sent: Vec<SentCommand<u64>>,
}

impl Default for QueueState {
    fn default() -> Self {
        Self {
            current_index: -1,
            current_entry_id: 0,
            shuffle: false,
            repeat: RepeatMode::Off,
            play_order: Vec::new(),
            core_index: -1,
            core_entry_id: 0,
            core_shuffle: false,
            core_repeat: RepeatMode::Off,
            clear_pending: false,
            clear_cmd: None,
            repeat_sent: Vec::new(),
            shuffle_sent: Vec::new(),
            index_sent: Vec::new(),
            entry_id_sent: Vec::new(),
        }
    }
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

/// Clear the rows at once, as the C++ queue does. The core sends the reset of the empty queue later. Until that reset or `CommandDone`
/// comes, the updates of the core are older than the clear, and `apply_feeds` drops them. An empty queue has nothing to clear.
pub fn clear_at_once<H: QueueHost>(host: &mut H, cmd_id: Option<CommandId>) {
    if host.rows().is_empty() {
        return;
    }
    host.begin_reset_model();
    host.rows_mut().items.clear();
    host.end_reset_model();
    host.count_changed();
    host.content_changed();
    {
        let state = host.queue_state_mut();
        state.clear_pending = true;
        state.clear_cmd = cmd_id;
    }
    if host.queue_state().current_index != -1 {
        let state = host.queue_state_mut();
        state.current_index = -1;
        if cmd_id.is_some() {
            state.index_sent.push(SentCommand::new(cmd_id, -1));
        }
        host.current_index_changed();
    }
    if host.queue_state().current_entry_id != 0 {
        let state = host.queue_state_mut();
        state.current_entry_id = 0;
        if cmd_id.is_some() {
            state.entry_id_sent.push(SentCommand::new(cmd_id, 0));
        }
        host.current_song_changed();
    }
}

/// Apply the updates of the core, in their order.
pub fn apply_feeds<H: QueueHost>(host: &mut H, feeds: Vec<QueueFeed>) {
    let mut feeds = feeds.into_iter().peekable();
    while let Some(feed) = feeds.next() {
        if host.queue_state().clear_pending {
            let done_clears = matches!(
                &feed,
                QueueFeed::CommandDone(done_id)
                    if host.queue_state().clear_cmd.is_some_and(|id| id <= *done_id)
            );
            let reset_clears =
                matches!(&feed, QueueFeed::Queue(ListDiff::Reset(items)) if items.is_empty());
            if !reset_clears && !done_clears {
                continue;
            }
            host.queue_state_mut().clear_pending = false;
            host.queue_state_mut().clear_cmd = None;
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
            QueueFeed::PlayOrder(order) => {
                host.queue_state_mut().play_order = order;
            }
            QueueFeed::CommandDone(done_id) => apply_command_done(host, done_id),
        }
    }
}

/// Tell Qt about a change of the number of rows.
fn count_if_changed<H: QueueHost>(host: &mut H, before: usize) {
    if host.rows().len() != before {
        host.count_changed();
    }
}

fn announce_index_change<H: QueueHost>(host: &mut H, old: i32, new: i32, announce_rows: bool) {
    if old == new {
        return;
    }
    // The flag of the current row is a role of each row: Qt gets the old row and the new row.
    for row in [old, new] {
        if announce_rows && row >= 0 && (row as usize) < host.rows().len() {
            host.rows_changed(row as usize, row as usize);
        }
    }
    host.current_index_changed();
}

/// Apply the player update: the current song, the current row, the shuffle switch, and the repeat mode.
/// A value takes effect only when the core changed it since its last update (see `QueueState`).
/// With `announce_rows` the rows of the old and the new current row get `dataChanged`. Inside a reset they do not (the reset gives all rows).
fn apply_player<H: QueueHost>(host: &mut H, state: &PlayerState, announce_rows: bool) {
    let old_entry_id = host.queue_state().current_entry_id;
    let index = state.queue_index.map_or(-1, |row| row as i32);
    let old_index = host.queue_state().current_index;
    let old_shuffle = host.queue_state().shuffle;
    let old_repeat = host.queue_state().repeat;
    {
        let q = host.queue_state_mut();
        apply_core_value(
            &mut q.entry_id_sent,
            &mut q.current_entry_id,
            &mut q.core_entry_id,
            state.current_entry_id,
        );
        apply_core_value(
            &mut q.index_sent,
            &mut q.current_index,
            &mut q.core_index,
            index,
        );
        apply_core_value(
            &mut q.shuffle_sent,
            &mut q.shuffle,
            &mut q.core_shuffle,
            state.shuffle,
        );
        apply_core_value(
            &mut q.repeat_sent,
            &mut q.repeat,
            &mut q.core_repeat,
            state.repeat,
        );
    }
    if host.queue_state().current_entry_id != old_entry_id {
        host.current_song_changed();
    }
    let new_index = host.queue_state().current_index;
    announce_index_change(host, old_index, new_index, announce_rows);
    if host.queue_state().shuffle != old_shuffle {
        host.shuffle_changed();
    }
    if host.queue_state().repeat != old_repeat {
        host.repeat_changed();
    }
}

fn apply_command_done<H: QueueHost>(host: &mut H, done_id: CommandId) {
    let old_entry_id = host.queue_state().current_entry_id;
    let old_index = host.queue_state().current_index;
    let old_shuffle = host.queue_state().shuffle;
    let old_repeat = host.queue_state().repeat;
    {
        let q = host.queue_state_mut();
        ack_sent(
            &mut q.entry_id_sent,
            &mut q.current_entry_id,
            q.core_entry_id,
            done_id,
        );
        ack_sent(
            &mut q.index_sent,
            &mut q.current_index,
            q.core_index,
            done_id,
        );
        ack_sent(&mut q.shuffle_sent, &mut q.shuffle, q.core_shuffle, done_id);
        ack_sent(&mut q.repeat_sent, &mut q.repeat, q.core_repeat, done_id);
    }
    if host.queue_state().current_entry_id != old_entry_id {
        host.current_song_changed();
    }
    let new_index = host.queue_state().current_index;
    announce_index_change(host, old_index, new_index, true);
    if host.queue_state().shuffle != old_shuffle {
        host.shuffle_changed();
    }
    if host.queue_state().repeat != old_repeat {
        host.repeat_changed();
    }
}

/// Compute the target `(row, entry_id)` for an immediate Next (`forward = true`) or Previous step.
///
/// With shuffle enabled, uses `play_order` from the core once the core is in shuffle mode. If the user
/// just turned shuffle on optimistically (`!state.core_shuffle`), returns `None` until the core's
/// shuffle order arrives. Respects `RepeatMode` and entry playability in both shuffle and row order.
pub fn step_target(rows: &[QueueEntry], state: &QueueState, forward: bool) -> Option<(usize, u64)> {
    if state.shuffle {
        if !state.core_shuffle {
            return None;
        }
        let position = state
            .play_order
            .iter()
            .position(|entry| entry.id == state.current_entry_id)?;
        let (next_pos, _) = step_in_order(
            state.play_order.len(),
            position,
            forward,
            state.repeat,
            |idx| state.play_order[idx].playable,
        );
        let target_id = state.play_order[next_pos?].id;
        let target_row = rows.iter().position(|entry| entry.id == target_id)?;
        return Some((target_row, target_id));
    }

    let position = usize::try_from(state.current_index)
        .ok()
        .filter(|&row| row < rows.len())?;
    let is_playable = |row: usize| {
        let id = rows[row].id;
        state
            .play_order
            .iter()
            .find(|entry| entry.id == id)
            .is_none_or(|entry| entry.playable)
    };
    let (target_row, _) = step_in_order(rows.len(), position, forward, state.repeat, is_playable);
    let target_row = target_row?;
    Some((target_row, rows[target_row].id))
}

/// Advance or rewind the queue view optimistically at once and return the new current song, if any.
pub fn show_step_at_once<H: QueueHost>(
    host: &mut H,
    forward: bool,
    cmd_id: Option<CommandId>,
) -> Option<Song> {
    let (target_row, target_id) = step_target(&host.rows().items, host.queue_state(), forward)?;
    let song = host.rows().get(target_row).map(|entry| entry.song.clone());
    let old_index = host.queue_state().current_index;
    let old_entry_id = host.queue_state().current_entry_id;
    let new_index = target_row as i32;
    if old_index != new_index || old_entry_id != target_id {
        {
            let state = host.queue_state_mut();
            state.current_index = new_index;
            state.current_entry_id = target_id;
            state.index_sent.push(SentCommand::new(cmd_id, new_index));
            state
                .entry_id_sent
                .push(SentCommand::new(cmd_id, target_id));
        }
        if old_entry_id != target_id {
            host.current_song_changed();
        }
        announce_index_change(host, old_index, new_index, true);
    }
    song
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
            song: flutterplay_types::Song {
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

    #[test]
    fn command_done_reconciles_repeat_shuffle_index_and_clear_pending() {
        let mut host = Recorder::default();
        apply_feeds(
            &mut host,
            vec![
                QueueFeed::Queue(ListDiff::Reset(vec![entry(1), entry(2)])),
                QueueFeed::Player(player(1, Some(0))),
            ],
        );
        host.state.repeat = RepeatMode::All;
        host.state
            .repeat_sent
            .push(SentCommand::new(Some(CommandId(1)), RepeatMode::All));
        host.state.shuffle = true;
        host.state
            .shuffle_sent
            .push(SentCommand::new(Some(CommandId(2)), true));
        host.state.current_index = 1;
        host.state
            .index_sent
            .push(SentCommand::new(Some(CommandId(3)), 1));
        clear_at_once(&mut host, Some(CommandId(4)));
        assert!(host.state.clear_pending);
        host.log.clear();

        // Commands 1..=3 complete before clear (4) is acknowledged; clear_pending still drops them until 4 finishes.
        // Command 4 completes. It was rejected or it was already empty. Then clear_pending clears, and repeat, shuffle, and index reconcile.
        apply_feeds(&mut host, vec![QueueFeed::CommandDone(CommandId(4))]);
        assert!(!host.state.clear_pending);
        assert!(host.state.repeat_sent.is_empty());
        assert_eq!(host.state.repeat, RepeatMode::Off);
        assert!(host.state.shuffle_sent.is_empty());
        assert!(!host.state.shuffle);
        assert!(host.state.index_sent.is_empty());
        assert_eq!(host.state.current_index, 0);
        assert!(host.log.iter().any(|e| e == "repeat"));
        assert!(host.log.iter().any(|e| e == "shuffle"));
        assert!(host.log.iter().any(|e| e == "index"));

        // Subsequent queue updates are no longer dropped after clear_pending clears.
        apply_feeds(
            &mut host,
            vec![QueueFeed::Queue(ListDiff::Reset(vec![entry(10)]))],
        );
        assert_eq!(host.rows.len(), 1);
    }

    #[test]
    fn shuffle_step_advances_rewinds_wraps_skips_unplayable_and_reconciles() {
        let mut host = Recorder::default();
        // Queue rows: 0=id(10), 1=id(20), 2=id(30), 3=id(40)
        // Shuffle play order: [30(row2), 10(row0), 40(row3, unplayable), 20(row1)]
        let order = vec![
            PlayOrderEntry {
                id: 30,
                playable: true,
            },
            PlayOrderEntry {
                id: 10,
                playable: true,
            },
            PlayOrderEntry {
                id: 40,
                playable: false,
            },
            PlayOrderEntry {
                id: 20,
                playable: true,
            },
        ];
        apply_feeds(
            &mut host,
            vec![
                QueueFeed::Queue(ListDiff::Reset(vec![
                    entry(10),
                    entry(20),
                    entry(30),
                    entry(40),
                ])),
                QueueFeed::Player(PlayerState {
                    current_entry_id: 30,
                    queue_index: Some(2),
                    shuffle: true,
                    repeat: RepeatMode::Off,
                    ..Default::default()
                }),
                QueueFeed::PlayOrder(order),
            ],
        );
        host.log.clear();

        // Rapid Next x2: row 2 (id 30) -> row 0 (id 10) -> skips unplayable id 40 -> row 1 (id 20).
        let first = show_step_at_once(&mut host, true, Some(CommandId(1))).expect("first next");
        assert_eq!(first.id, "10");
        assert_eq!(host.state.current_index, 0);
        assert_eq!(host.state.current_entry_id, 10);

        let second = show_step_at_once(&mut host, true, Some(CommandId(2))).expect("second next");
        assert_eq!(second.id, "20");
        assert_eq!(host.state.current_index, 1);
        assert_eq!(host.state.current_entry_id, 20);

        // At end of shuffle order with RepeatOff: Next does nothing.
        assert_eq!(show_step_at_once(&mut host, true, Some(CommandId(3))), None);
        assert_eq!(host.state.current_index, 1);

        // Previous rewinds back over id 40 (unplayable) to row 0 (id 10).
        let back = show_step_at_once(&mut host, false, Some(CommandId(4))).expect("previous");
        assert_eq!(back.id, "10");
        assert_eq!(host.state.current_index, 0);
        assert_eq!(host.state.current_entry_id, 10);

        // Intermediate core update from cmd 1 (row 0, id 10) arrives while cmd 2 (row 1) and cmd 4 (row 0) are still pending.
        // Wait: test cmd 1 + cmd 2 where cmd 1 arrives while cmd 2 is still in flight.
        host.state.index_sent.clear();
        host.state.entry_id_sent.clear();
        let _ = show_step_at_once(&mut host, true, Some(CommandId(10))); // row 1 (id 20)
        // Reset back to row 0 via core-like state and step twice forward:
        apply_feeds(
            &mut host,
            vec![
                QueueFeed::Player(PlayerState {
                    current_entry_id: 30,
                    queue_index: Some(2),
                    shuffle: true,
                    repeat: RepeatMode::All,
                    ..Default::default()
                }),
                QueueFeed::CommandDone(CommandId(10)),
            ],
        );
        assert_eq!(host.state.current_index, 2);
        assert_eq!(host.state.current_entry_id, 30);

        // With RepeatAll, Previous from first entry in shuffle order (id 30) wraps to last playable (row 1, id 20).
        let wrapped_prev =
            show_step_at_once(&mut host, false, Some(CommandId(11))).expect("wrapped prev");
        assert_eq!(wrapped_prev.id, "20");
        assert_eq!(host.state.current_index, 1);
        assert_eq!(host.state.current_entry_id, 20);

        // Next from row 1 (id 20) wraps back to row 2 (id 30).
        let wrapped_next =
            show_step_at_once(&mut host, true, Some(CommandId(12))).expect("wrapped next");
        assert_eq!(wrapped_next.id, "30");
        assert_eq!(host.state.current_index, 2);
        assert_eq!(host.state.current_entry_id, 30);

        // If core rejects/no-ops cmd 12 at row 1, CommandDone reconciles cleanly.
        apply_feeds(
            &mut host,
            vec![QueueFeed::Player(PlayerState {
                current_entry_id: 20,
                queue_index: Some(1),
                shuffle: true,
                repeat: RepeatMode::All,
                ..Default::default()
            })],
        );
        // cmd 12 is still pending so optimistic row 2 stays until CommandDone(12).
        assert_eq!(host.state.current_index, 2);
        apply_feeds(&mut host, vec![QueueFeed::CommandDone(CommandId(12))]);
        assert_eq!(host.state.current_index, 1);
        assert_eq!(host.state.current_entry_id, 20);
        assert!(host.state.index_sent.is_empty());
        assert!(host.state.entry_id_sent.is_empty());
    }

    #[test]
    fn default_queue_state_starts_with_no_current_row_and_ignores_empty_player() {
        let mut host = Recorder::default();
        assert_eq!(host.state.current_index, -1);
        assert_eq!(host.state.core_index, -1);

        apply_feeds(&mut host, vec![QueueFeed::Player(PlayerState::default())]);
        assert_eq!(host.state.current_index, -1);
        assert!(host.log.is_empty());
    }

    #[test]
    fn shuffle_just_toggled_on_optimistically_waits_for_core_order() {
        let mut host = Recorder::default();
        apply_feeds(
            &mut host,
            vec![
                QueueFeed::Queue(ListDiff::Reset(vec![entry(10), entry(20), entry(30)])),
                QueueFeed::Player(PlayerState {
                    current_entry_id: 10,
                    queue_index: Some(0),
                    shuffle: false,
                    ..Default::default()
                }),
                QueueFeed::PlayOrder(vec![
                    PlayOrderEntry {
                        id: 10,
                        playable: true,
                    },
                    PlayOrderEntry {
                        id: 20,
                        playable: true,
                    },
                    PlayOrderEntry {
                        id: 30,
                        playable: true,
                    },
                ]),
            ],
        );
        // Optimistic shuffle toggle before core generates shuffled PlayOrder.
        host.state.shuffle = true;
        host.state
            .shuffle_sent
            .push(SentCommand::new(Some(CommandId(1)), true));
        assert_eq!(show_step_at_once(&mut host, true, Some(CommandId(2))), None);
        assert_eq!(host.state.current_index, 0);
    }
}
