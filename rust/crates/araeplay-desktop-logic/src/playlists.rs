//! The rules of `Playlists` (the playlists of the server and the actions that change them) that need no Qt. It is the Rust port of
//! the rules of the C++ class `Playlists` (`src/ui/glue/playlists.cpp`).

use araeplay_queue::QueueCodeError;
use araeplay_types::Playlist;

/// True when the active user owns the playlist. A playlist without an owner counts as owned (C++ `isOwnedPlaylist`).
pub fn is_owned(playlist: &Playlist, user_name: &str) -> bool {
    playlist.owner.is_empty() || playlist.owner == user_name
}

/// The playlists of the active user, in the order of the cache, and the number of the playlists of other users.
pub fn split_owned(playlists: Vec<Playlist>, user_name: &str) -> (Vec<Playlist>, usize) {
    let mut owned = Vec::new();
    let mut shared = 0;
    for playlist in playlists {
        if is_owned(&playlist, user_name) {
            owned.push(playlist);
        } else {
            shared += 1;
        }
    }
    (owned, shared)
}

/// The name for a text of an event: the stored name, or the name that the object had when the stored name is empty.
pub fn name_or_fallback(stored: &str, fallback: &str) -> String {
    if stored.is_empty() {
        fallback.to_owned()
    } else {
        stored.to_owned()
    }
}

/// The number that the text of an export error takes (see `shim::queueCodeErrorText`).
pub fn queue_code_error_number(error: QueueCodeError) -> i32 {
    match error {
        QueueCodeError::NotACode => 0,
        QueueCodeError::NewerVersion => 1,
        QueueCodeError::Damaged => 2,
        QueueCodeError::TooLarge => 3,
        QueueCodeError::NoSongs => 4,
        QueueCodeError::InvalidId => 5,
        QueueCodeError::Unreadable => 6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playlist(id: &str, owner: &str) -> Playlist {
        Playlist {
            id: id.to_owned(),
            owner: owner.to_owned(),
            ..Playlist::default()
        }
    }

    #[test]
    fn a_playlist_without_an_owner_or_of_the_user_is_owned() {
        assert!(is_owned(&playlist("a", ""), "me"));
        assert!(is_owned(&playlist("b", "me"), "me"));
        assert!(!is_owned(&playlist("c", "bob"), "me"));
    }

    #[test]
    fn the_split_keeps_the_order_and_counts_the_shared_ones() {
        let (owned, shared) = split_owned(
            vec![
                playlist("p1", "me"),
                playlist("s1", "bob"),
                playlist("p2", ""),
                playlist("s2", "carol"),
            ],
            "me",
        );
        assert_eq!(
            owned.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            ["p1", "p2"]
        );
        assert_eq!(shared, 2);
    }

    #[test]
    fn an_empty_stored_name_takes_the_fallback() {
        assert_eq!(name_or_fallback("", "Old"), "Old");
        assert_eq!(name_or_fallback("New", "Old"), "New");
    }

    #[test]
    fn every_queue_code_error_has_its_own_number() {
        let numbers = [
            QueueCodeError::NotACode,
            QueueCodeError::NewerVersion,
            QueueCodeError::Damaged,
            QueueCodeError::TooLarge,
            QueueCodeError::NoSongs,
            QueueCodeError::InvalidId,
            QueueCodeError::Unreadable,
        ]
        .map(queue_code_error_number);
        assert_eq!(numbers, [0, 1, 2, 3, 4, 5, 6]);
    }
}
