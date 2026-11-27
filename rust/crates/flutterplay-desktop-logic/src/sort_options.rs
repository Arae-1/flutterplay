// SPDX-License-Identifier: GPL-3.0-or-later
//! The rules of the sort orders of the pages: the fields of the menu, the texts of the fields, and the order that applies.
//!
//! It is the Rust port of the C++ class `SortOptions` (`src/ui/glue/sortoptions.cpp`). The rules of the orders are in the store
//! (`flutterplay_store::sort`). This file only maps the names of the pages and the texts. A name that is not a context gives an empty
//! answer, as in C++. The texts are translated by the shim `src/ui/shim/listtexts.cpp`: this file gives only the key of each text.

use flutterplay_store::{
    SortContext, SortSpec, effective_sort, sort_context_from_name, sort_field, sort_fields,
    sort_list_name, sort_list_of,
};

/// The key of a text of the menu. The values are the numbers of the shim `sortFieldText` (src/ui/shim/listtexts.cpp).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FieldText {
    AlbumOrder,
    PlaylistOrder,
    Name,
    Time,
    Title,
    Artist,
    Album,
    Year,
    DateAdded,
    PlayCount,
    Rating,
    AlbumCount,
    SongCount,
    Duration,
    DateChanged,
    BestMatch,
}

/// The context of a page name ("albums", "artistAlbums", and so on). `None` for a name that is not a context.
pub fn context_of(name: &str) -> Option<SortContext> {
    sort_context_from_name(name)
}

/// The fields of the menu of a context, in the order of the menu. Empty for a name that is not a context.
pub fn fields(name: &str) -> Vec<&'static str> {
    context_of(name)
        .map(|context| sort_fields(context).to_vec())
        .unwrap_or_default()
}

/// The kind of list of a context: "albums", "artists", "songs", or "playlists". Empty for a name that is not a context.
pub fn list_name(name: &str) -> &'static str {
    context_of(name)
        .map(|context| sort_list_name(sort_list_of(context)))
        .unwrap_or("")
}

/// The order that a list shows: the saved order when its field fits the context, else the default order.
/// An empty order for a name that is not a context.
pub fn effective(name: &str, saved: &SortSpec) -> SortSpec {
    context_of(name)
        .map(|context| effective_sort(context, saved))
        .unwrap_or_default()
}

/// The key of the text of a field in the menu of a context. The field "order" has its own text for the playlists. `None` for a field
/// that has no text. The caller then uses the field name itself.
pub fn field_text(name: &str, field: &str) -> Option<FieldText> {
    use sort_field as f;
    Some(match field {
        // The field "order" reads "Playlist order" in the playlists, else "Album order" (also for a name that is not a context).
        f::ORDER => {
            if name == "playlistSongs" {
                FieldText::PlaylistOrder
            } else {
                FieldText::AlbumOrder
            }
        }
        f::NAME => FieldText::Name,
        f::TIME => FieldText::Time,
        f::TITLE => FieldText::Title,
        f::ARTIST => FieldText::Artist,
        f::ALBUM => FieldText::Album,
        f::YEAR => FieldText::Year,
        f::ADDED => FieldText::DateAdded,
        f::PLAYS => FieldText::PlayCount,
        f::RATING => FieldText::Rating,
        f::ALBUMS => FieldText::AlbumCount,
        f::SONGS => FieldText::SongCount,
        f::DURATION => FieldText::Duration,
        f::CHANGED => FieldText::DateChanged,
        f::RELEVANCE => FieldText::BestMatch,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_context_gives_empty_answers() {
        assert!(fields("nope").is_empty());
        assert_eq!(list_name("nope"), "");
        assert_eq!(
            effective("nope", &SortSpec::new("name", true)),
            SortSpec::default()
        );
    }

    #[test]
    fn list_names_follow_the_context() {
        assert_eq!(list_name("albums"), "albums");
        assert_eq!(list_name("artistAlbums"), "albums");
        assert_eq!(list_name("albumSongs"), "songs");
        assert_eq!(list_name("playlists"), "playlists");
        assert_eq!(list_name("history"), "history");
    }

    #[test]
    fn effective_keeps_a_field_of_the_context_only() {
        let saved = SortSpec::new("year", true);
        assert_eq!(effective("albums", &saved), saved);
        assert_eq!(effective("artists", &saved), SortSpec::new("name", false));
    }

    #[test]
    fn order_text_depends_on_the_playlist_context_only() {
        assert_eq!(
            field_text("playlistSongs", "order"),
            Some(FieldText::PlaylistOrder)
        );
        assert_eq!(
            field_text("albumSongs", "order"),
            Some(FieldText::AlbumOrder)
        );
        assert_eq!(field_text("nope", "order"), Some(FieldText::AlbumOrder));
    }

    #[test]
    fn unknown_field_has_no_text() {
        assert_eq!(field_text("albums", "nope"), None);
        assert_eq!(field_text("albums", ""), None);
        assert_eq!(
            field_text("searchSongs", "relevance"),
            Some(FieldText::BestMatch)
        );
    }
}
