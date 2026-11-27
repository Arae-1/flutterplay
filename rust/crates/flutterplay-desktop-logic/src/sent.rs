//! Shared helpers for optimistic UI values waiting on core command acknowledgement.

use flutterplay_core::CommandId;

/// An optimistic value that the view showed immediately when sending a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SentCommand<T> {
    /// Core command id, or `None` when sent without a live core (such as tests using synthetic feeds).
    pub id: Option<CommandId>,
    pub value: T,
}

impl<T> SentCommand<T> {
    pub const fn new(id: Option<CommandId>, value: T) -> Self {
        Self { id, value }
    }
}

/// Update `core` and `shown` from an incoming authoritative core value.
/// Clears answered or overtaken entries from `sent`.
pub fn apply_core_value<T: PartialEq + Copy>(
    sent: &mut Vec<SentCommand<T>>,
    shown: &mut T,
    core: &mut T,
    incoming: T,
) {
    if incoming != *core {
        *core = incoming;
        let answered = match sent.iter().position(|item| item.value == incoming) {
            Some(position) => {
                sent.drain(..=position);
                sent.is_empty()
            }
            None => {
                sent.clear();
                true
            }
        };
        if answered {
            *shown = incoming;
        }
    } else if sent.last().is_some_and(|item| item.value == incoming) {
        // The core stayed at the newest sent value; older sent values cannot arrive any more.
        sent.clear();
    }
}

/// Reconcile `sent` when the core finishes processing `done_id`.
/// Removes all entries at or before `done_id`. When `sent` becomes empty, reconciles `shown` to `core`.
pub fn ack_sent<T: PartialEq + Copy>(
    sent: &mut Vec<SentCommand<T>>,
    shown: &mut T,
    core: T,
    done_id: CommandId,
) {
    let had_entries = !sent.is_empty();
    sent.retain(|item| !item.id.is_some_and(|id| id <= done_id));
    if had_entries && sent.is_empty() {
        *shown = core;
    }
}

/// Return `true` and clear `pending` when `done_id` completes that command or a later one.
pub fn ack_cmd(pending: &mut Option<CommandId>, done_id: CommandId) -> bool {
    if pending.is_some_and(|id| id <= done_id) {
        *pending = None;
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ack_clears_noop_and_reconciles_to_core() {
        let mut sent = vec![SentCommand::new(Some(CommandId(4)), true)];
        let mut shown = true;
        let core = false;
        ack_sent(&mut sent, &mut shown, core, CommandId(4));
        assert!(sent.is_empty());
        assert!(!shown);
    }

    #[test]
    fn ack_for_older_command_keeps_newer_optimistic_value() {
        let mut sent = vec![
            SentCommand::new(Some(CommandId(4)), 60),
            SentCommand::new(Some(CommandId(5)), 80),
        ];
        let mut shown = 80;
        ack_sent(&mut sent, &mut shown, 50, CommandId(4));
        assert_eq!(sent, vec![SentCommand::new(Some(CommandId(5)), 80)]);
        assert_eq!(shown, 80);

        ack_sent(&mut sent, &mut shown, 50, CommandId(5));
        assert!(sent.is_empty());
        assert_eq!(shown, 50);
    }

    #[test]
    fn synthetic_entries_without_id_are_not_cleared_by_ack() {
        let mut sent = vec![SentCommand::new(None, 60)];
        let mut shown = 60;
        let mut core = 50;
        ack_sent(&mut sent, &mut shown, core, CommandId(10));
        assert_eq!(sent.len(), 1);
        assert_eq!(shown, 60);

        apply_core_value(&mut sent, &mut shown, &mut core, 60);
        assert!(sent.is_empty());
        assert_eq!(shown, 60);
    }
}
