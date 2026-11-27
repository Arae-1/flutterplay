//! The rules of the model of the play history: the roles, the order of the rows, and the read of the plays.
//!
//! One row for each play. The roles are the property names of the C++ class `Song` and three more: "playedAt" (the time of the play in
//! milliseconds since 1 January 1970), "dayKey" (the local date of the play as "yyyy-MM-dd", for the day headings), and "entryId".

use std::path::Path;

use flutterplay_store::{
    LibraryStore, PlayHistoryEntry, PlayHistoryStore, SortContext, SortSpec, StoreResult,
    effective_sort, sort_field,
};

use crate::fields::{FieldValue, SONG_ROLES, role_value};

/// The first role of the model. It is the value of `Qt::UserRole`.
pub const FIRST_ROLE: i32 = 0x0100;
/// The roles after the roles of a song.
pub const EXTRA_ROLES: [&str; 3] = ["playedAt", "dayKey", "entryId"];

/// The names of all roles of a row, in the order of the numbers `FIRST_ROLE`, `FIRST_ROLE + 1`, and so on.
pub fn role_names() -> impl Iterator<Item = (i32, &'static str)> {
    SONG_ROLES
        .iter()
        .chain(EXTRA_ROLES.iter())
        .enumerate()
        .map(|(position, name)| (FIRST_ROLE + position as i32, *name))
}

/// The value of a role of a row.
#[derive(Debug, Clone, PartialEq)]
pub enum RowValue<'a> {
    /// A field of the song.
    Field(FieldValue<'a>),
    PlayedAt(i64),
    /// The role "dayKey". The local date needs the time zone of Qt, so the caller makes the text from this time.
    DayOf(i64),
    EntryId(i64),
}

/// The value of a role of a row. `None` for a number that is no role, and for a field that the song has no value for.
pub fn row_value(entry: &PlayHistoryEntry, role: i32) -> Option<RowValue<'_>> {
    let position = usize::try_from(role - FIRST_ROLE).ok()?;
    if let Some(name) = SONG_ROLES.get(position) {
        return role_value(&entry.song, name).map(RowValue::Field);
    }
    match *EXTRA_ROLES.get(position - SONG_ROLES.len())? {
        "playedAt" => Some(RowValue::PlayedAt(entry.played_at_ms)),
        "dayKey" => Some(RowValue::DayOf(entry.played_at_ms)),
        _ => Some(RowValue::EntryId(entry.id)),
    }
}

/// An empty field, or a field that the history does not offer, gives the newest play first.
pub fn effective(sort: &SortSpec) -> SortSpec {
    effective_sort(SortContext::History, sort)
}

/// True while the rows are in the order of the time. Then the page groups them by day.
pub fn is_grouped(sort: &SortSpec) -> bool {
    effective(sort).field == sort_field::TIME
}

/// Read the plays on a connection of its own, in the order of `sort`.
pub fn read_entries(path: &Path, sort: &SortSpec) -> StoreResult<Vec<PlayHistoryEntry>> {
    let mut library = LibraryStore::new();
    library.open_read_only(path)?;
    PlayHistoryStore::new(&library).entries_with_library_songs(sort)
}

#[cfg(test)]
mod tests {
    use flutterplay_types::Song;

    use super::*;

    fn entry() -> PlayHistoryEntry {
        PlayHistoryEntry {
            id: 7,
            played_at_ms: 1_700_000_000_000,
            song: Song {
                id: "s1".into(),
                title: "Title".into(),
                ..Song::default()
            },
        }
    }

    #[test]
    fn the_roles_have_the_names_and_numbers_of_the_contract_file() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../src/ui/autotests/contracts/PlayHistoryModel.json"
        );
        let contract: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).expect("the contract file"))
                .expect("JSON");
        let in_file: std::collections::BTreeMap<String, i64> = contract["roles"]
            .as_object()
            .expect("the roles of the contract")
            .iter()
            .map(|(name, number)| (name.clone(), number.as_i64().expect("a number")))
            .collect();
        let in_code: std::collections::BTreeMap<String, i64> = role_names()
            .map(|(number, name)| (name.to_owned(), i64::from(number)))
            .collect();
        assert_eq!(in_code, in_file);
    }

    #[test]
    fn the_role_numbers_count_from_user_role() {
        let names: Vec<_> = role_names().collect();
        assert_eq!(names.len(), 27);
        assert_eq!(names[0], (0x0100, "id"));
        assert_eq!(names[24], (0x0100 + 24, "playedAt"));
        assert_eq!(names[26], (0x0100 + 26, "entryId"));
    }

    #[test]
    fn a_row_gives_the_song_fields_and_the_extra_roles() {
        let entry = entry();
        assert_eq!(
            row_value(&entry, FIRST_ROLE + 1),
            Some(RowValue::Field(FieldValue::Text("Title")))
        );
        assert_eq!(
            row_value(&entry, FIRST_ROLE + 24),
            Some(RowValue::PlayedAt(1_700_000_000_000))
        );
        assert_eq!(
            row_value(&entry, FIRST_ROLE + 25),
            Some(RowValue::DayOf(1_700_000_000_000))
        );
        assert_eq!(
            row_value(&entry, FIRST_ROLE + 26),
            Some(RowValue::EntryId(7))
        );
        assert_eq!(row_value(&entry, FIRST_ROLE + 27), None);
        assert_eq!(row_value(&entry, 0), None);
    }

    #[test]
    fn only_the_order_of_the_time_groups_the_rows() {
        assert!(is_grouped(&SortSpec::default()));
        assert!(!is_grouped(&SortSpec::new(
            sort_field::TITLE.to_owned(),
            false
        )));
    }
}
