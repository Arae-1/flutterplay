// SPDX-License-Identifier: GPL-3.0-or-later
//! A change of a list, with the same row rules as the Qt list models.

use flutterplay_queue::{QueueDiff, QueueEntry};

/// One change of a list. The UI applies it in order.
#[derive(Debug, Clone, PartialEq)]
pub enum ListDiff<T> {
    /// Replace the whole list.
    Reset(Vec<T>),
    Insert {
        at: usize,
        items: Vec<T>,
    },
    Remove {
        at: usize,
        count: usize,
    },
    /// Move `count` rows from `from`. The first moved row ends at `to`. This is the rule of `QList::move`.
    Move {
        from: usize,
        to: usize,
        count: usize,
    },
    Change {
        at: usize,
        item: T,
    },
}

impl<T> ListDiff<T> {
    /// Apply the change to a copy of the list. The function ignores a change outside the list.
    pub fn apply(self, list: &mut Vec<T>) {
        match self {
            Self::Reset(items) => *list = items,
            Self::Insert { at, items } if at <= list.len() => {
                list.splice(at..at, items);
            }
            Self::Remove { at, count } if at + count <= list.len() => {
                list.drain(at..at + count);
            }
            Self::Move { from, to, count } if from + count <= list.len() => {
                let moved: Vec<T> = list.drain(from..from + count).collect();
                if to <= list.len() {
                    list.splice(to..to, moved);
                }
            }
            Self::Change { at, item } if at < list.len() => list[at] = item,
            _ => {}
        }
    }
}

impl ListDiff<QueueEntry> {
    /// Return the list diff of a queue change. A change of the current flag has no list diff. The player state names the current entry.
    pub fn from_queue(diff: QueueDiff) -> Option<Self> {
        Some(match diff {
            QueueDiff::Reset(entries) => Self::Reset(entries),
            QueueDiff::Insert { at, entries } => Self::Insert { at, items: entries },
            QueueDiff::Remove { at, count } => Self::Remove { at, count },
            QueueDiff::Move { from, to, count } => Self::Move { from, to, count },
            QueueDiff::EntryChanged { at, entry } => Self::Change { at, item: *entry },
            QueueDiff::CurrentFlagChanged { .. } => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply_all(list: &mut Vec<i32>, diffs: Vec<ListDiff<i32>>) {
        for diff in diffs {
            diff.apply(list);
        }
    }

    #[test]
    fn insert_remove_and_change_follow_the_row_rules() {
        let mut list = vec![1, 2, 3];
        apply_all(
            &mut list,
            vec![
                ListDiff::Insert {
                    at: 1,
                    items: vec![8, 9],
                },
                ListDiff::Remove { at: 0, count: 1 },
                ListDiff::Change { at: 0, item: 7 },
            ],
        );
        assert_eq!(list, vec![7, 9, 2, 3]);
    }

    #[test]
    fn move_puts_the_first_row_at_the_final_index() {
        let mut list = vec![1, 2, 3, 4, 5];
        ListDiff::Move {
            from: 0,
            to: 3,
            count: 2,
        }
        .apply(&mut list);
        assert_eq!(list, vec![3, 4, 5, 1, 2]);
    }

    #[test]
    fn a_change_outside_the_list_does_nothing() {
        let mut list = vec![1];
        apply_all(
            &mut list,
            vec![
                ListDiff::Remove { at: 1, count: 1 },
                ListDiff::Change { at: 5, item: 2 },
                ListDiff::Insert {
                    at: 4,
                    items: vec![3],
                },
            ],
        );
        assert_eq!(list, vec![1]);
    }
}
