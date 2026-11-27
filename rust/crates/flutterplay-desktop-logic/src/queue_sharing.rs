//! The rules of the queue sharing: the ids of a code, the songs in the order of the code, and the command of each mode.
//!
//! The rules are the rules of the C++ class `QueueSharing` (`src/ui/glue/queuesharing.cpp`). The object reads a code, asks the core
//! for the songs (`Core::share_lookup`), and sends the command of the mode. The texts are in the shim.

use std::collections::HashMap;

use flutterplay_core::Command;

/// The state of an import. The numbers are the numbers of the QML enum (`QueueSharing.State`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareState {
    Idle = 0,
    Resolving = 1,
    Ready = 2,
    Failed = 3,
}

/// What the import does with the songs. The numbers are the numbers of the QML enum (`QueueSharing.Mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareMode {
    Replace = 0,
    AddNext = 1,
    AddToEnd = 2,
}

impl ShareMode {
    /// The mode of a number of the QML enum, or `None` for a number that the enum does not have.
    pub fn from_number(number: i32) -> Option<Self> {
        match number {
            0 => Some(Self::Replace),
            1 => Some(Self::AddNext),
            2 => Some(Self::AddToEnd),
            _ => None,
        }
    }
}

/// The distinct ids of a code, in the order of their first use.
pub fn distinct_ids(entries: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    entries
        .iter()
        .filter(|id| seen.insert(id.as_str()))
        .cloned()
        .collect()
}

/// The songs of a code in the order of the code. An id that occurs twice gives its song twice. An id without a song gives nothing.
pub fn songs_in_order<T: Clone>(entries: &[String], known: &HashMap<String, T>) -> Vec<T> {
    entries
        .iter()
        .filter_map(|id| known.get(id).cloned())
        .collect()
}

/// The command that puts the songs of the ids into the queue, for a mode. `Replace` starts the first song.
pub fn command_for(mode: ShareMode, song_ids: Vec<String>) -> Command {
    match mode {
        ShareMode::Replace => Command::Play { song_ids, start: 0 },
        ShareMode::AddNext => Command::QueuePlayNext { song_ids },
        ShareMode::AddToEnd => Command::QueueAppend { song_ids },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn the_distinct_ids_keep_the_first_use() {
        let entries = ids(&["b", "a", "b", "c", "a"]);
        assert_eq!(distinct_ids(&entries), ids(&["b", "a", "c"]));
        assert!(distinct_ids(&[]).is_empty());
    }

    #[test]
    fn the_songs_keep_the_order_of_the_code_with_the_doubles() {
        let known: HashMap<String, u32> = [("a".to_owned(), 1), ("c".to_owned(), 3)].into();
        // "b" has no song, and "a" comes twice.
        let songs = songs_in_order(&ids(&["c", "b", "a", "a"]), &known);
        assert_eq!(songs, [3, 1, 1]);
    }

    #[test]
    fn the_modes_have_the_numbers_of_the_enum() {
        assert_eq!(ShareMode::from_number(0), Some(ShareMode::Replace));
        assert_eq!(ShareMode::from_number(1), Some(ShareMode::AddNext));
        assert_eq!(ShareMode::from_number(2), Some(ShareMode::AddToEnd));
        assert_eq!(ShareMode::from_number(3), None);
        assert_eq!(ShareState::Idle as i32, 0);
        assert_eq!(ShareState::Resolving as i32, 1);
        assert_eq!(ShareState::Ready as i32, 2);
        assert_eq!(ShareState::Failed as i32, 3);
    }

    #[test]
    fn each_mode_sends_its_own_command() {
        match command_for(ShareMode::Replace, ids(&["a"])) {
            Command::Play { song_ids, start } => {
                assert_eq!(song_ids, ids(&["a"]));
                assert_eq!(start, 0);
            }
            other => panic!("unexpected command: {other:?}"),
        }
        assert!(matches!(
            command_for(ShareMode::AddNext, ids(&["a"])),
            Command::QueuePlayNext { .. }
        ));
        assert!(matches!(
            command_for(ShareMode::AddToEnd, ids(&["a"])),
            Command::QueueAppend { .. }
        ));
    }
}
