//! The rules of `Bookmarks` (the bookmarks of the user on the server) that need no Qt. It is the Rust port of the rules of the C++ class
//! `Bookmarks` (`src/ui/glue/bookmarks.cpp`).
//!
//! The roles of a row are the properties of a Song, then the fields of the bookmark (C++ `ExtraRole`). A write that the object refuses
//! does not reach the core: offline, the object shows the text of the offline mode; without a server, it does nothing.

use flutterplay_types::{Bookmark, Song};

use crate::fields::{FieldValue, SONG_ROLES, role_value};

/// The first role of a row. It is the role of the first property of a Song (Qt::UserRole).
pub const FIRST_ROLE: i32 = 256;

/// The roles after the properties of a Song, in the order of C++ `ExtraRole`.
pub const EXTRA_ROLES: [&str; 6] = [
    "entry",
    "positionMs",
    "comment",
    "username",
    "createdAt",
    "changedAt",
];

/// The names of all roles of a row, with their numbers.
pub fn role_names() -> impl Iterator<Item = (i32, &'static str)> {
    SONG_ROLES
        .iter()
        .chain(EXTRA_ROLES.iter())
        .enumerate()
        .map(|(position, name)| (FIRST_ROLE + position as i32, *name))
}

/// The value of a role of a row of the bookmarks.
#[derive(Debug, Clone, PartialEq)]
pub enum BookmarkValue<'a> {
    /// A property of the song of the bookmark.
    Field(FieldValue<'a>),
    /// The song itself, as a Song value (the role "entry").
    Entry,
    Text(&'a str),
    Position(i64),
}

/// The value of a role for a bookmark. None for a role that the row does not have.
pub fn bookmark_value(bookmark: &Bookmark, role: i32) -> Option<BookmarkValue<'_>> {
    let position = usize::try_from(role - FIRST_ROLE).ok()?;
    if let Some(name) = SONG_ROLES.get(position) {
        return role_value(&bookmark.entry, name).map(BookmarkValue::Field);
    }
    match *EXTRA_ROLES.get(position - SONG_ROLES.len())? {
        "entry" => Some(BookmarkValue::Entry),
        "positionMs" => Some(BookmarkValue::Position(bookmark.position_ms)),
        "comment" => Some(BookmarkValue::Text(&bookmark.comment)),
        "username" => Some(BookmarkValue::Text(&bookmark.username)),
        "createdAt" => Some(BookmarkValue::Text(&bookmark.created_at)),
        _ => Some(BookmarkValue::Text(&bookmark.changed_at)),
    }
}

/// Why the object does not send a write to the core.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteRefusal {
    /// There is no ready server. The object does nothing and shows nothing.
    NoServer,
    /// The device is in offline mode. The object shows the text of the offline mode and sends nothing.
    Offline,
}

/// The reason to refuse a write (create, delete, or refresh), or None when the write goes to the core.
pub fn write_refusal(ready: bool, offline: bool) -> Option<WriteRefusal> {
    if !ready {
        Some(WriteRefusal::NoServer)
    } else if offline {
        Some(WriteRefusal::Offline)
    } else {
        None
    }
}

/// True when the current song can get a bookmark. A radio station or no song cannot (C++ `bookmarkCurrent`).
pub fn can_bookmark_current(has_song: bool, song_id: &str, is_radio: bool) -> bool {
    has_song && !song_id.is_empty() && !is_radio
}

/// The rows of the bookmarks of one song, from the last row to the first. The object removes them in this order.
pub fn rows_of_song(bookmarks: &[Bookmark], song_id: &str) -> Vec<usize> {
    (0..bookmarks.len())
        .rev()
        .filter(|&row| bookmarks[row].entry.id == song_id)
        .collect()
}

/// The song of a row, or None for a row that does not exist.
pub fn song_at(bookmarks: &[Bookmark], row: i32) -> Option<&Song> {
    usize::try_from(row)
        .ok()
        .and_then(|row| bookmarks.get(row))
        .map(|bookmark| &bookmark.entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bookmark(id: &str, position: i64, comment: &str) -> Bookmark {
        Bookmark {
            entry: Song {
                id: id.to_owned(),
                ..Song::default()
            },
            position_ms: position,
            comment: comment.to_owned(),
            username: "me".to_owned(),
            created_at: "c".to_owned(),
            changed_at: "d".to_owned(),
        }
    }

    #[test]
    fn the_roles_are_the_song_properties_and_then_the_bookmark_fields() {
        let names: Vec<_> = role_names().collect();
        assert_eq!(names[0], (256, "id"));
        let first_extra = 256 + SONG_ROLES.len() as i32;
        assert_eq!(names[SONG_ROLES.len()], (first_extra, "entry"));
        assert_eq!(names.last().copied(), Some((first_extra + 5, "changedAt")));
    }

    #[test]
    fn a_row_gives_its_fields_and_its_bookmark_values() {
        let item = bookmark("s1", 42_000, "Bridge");
        let id_role = 256;
        assert_eq!(
            bookmark_value(&item, id_role),
            Some(BookmarkValue::Field(FieldValue::Text("s1")))
        );
        let first_extra = 256 + SONG_ROLES.len() as i32;
        assert_eq!(
            bookmark_value(&item, first_extra),
            Some(BookmarkValue::Entry)
        );
        assert_eq!(
            bookmark_value(&item, first_extra + 1),
            Some(BookmarkValue::Position(42_000))
        );
        assert_eq!(
            bookmark_value(&item, first_extra + 2),
            Some(BookmarkValue::Text("Bridge"))
        );
        assert_eq!(bookmark_value(&item, first_extra + 6), None);
    }

    #[test]
    fn an_offline_or_unready_write_is_refused_with_its_reason() {
        assert_eq!(write_refusal(true, false), None);
        assert_eq!(write_refusal(true, true), Some(WriteRefusal::Offline));
        assert_eq!(write_refusal(false, false), Some(WriteRefusal::NoServer));
        assert_eq!(write_refusal(false, true), Some(WriteRefusal::NoServer));
    }

    #[test]
    fn only_a_song_that_is_not_a_radio_station_can_be_bookmarked() {
        assert!(can_bookmark_current(true, "s1", false));
        assert!(!can_bookmark_current(false, "s1", false));
        assert!(!can_bookmark_current(true, "", false));
        assert!(!can_bookmark_current(true, "s1", true));
    }

    #[test]
    fn the_rows_of_a_song_are_removed_from_the_last_row() {
        let list = vec![
            bookmark("a", 1, ""),
            bookmark("b", 2, ""),
            bookmark("a", 3, ""),
        ];
        assert_eq!(rows_of_song(&list, "a"), vec![2, 0]);
        assert!(rows_of_song(&list, "zz").is_empty());
        assert_eq!(song_at(&list, 1).map(|s| s.id.as_str()), Some("b"));
        assert!(song_at(&list, -1).is_none());
        assert!(song_at(&list, 3).is_none());
    }
}
