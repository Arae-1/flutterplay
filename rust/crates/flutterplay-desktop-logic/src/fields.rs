//! The names and the values of the fields of a song, an album, and an artist, as the QML pages and the C++ glue know them.
//!
//! The names are the property names of the C++ gadgets `Song`, `Album`, and `Artist` (`src/core/api/records.h`). The test of the C++ side
//! (`tst_rustprobe`) compares the names with the meta objects of the gadgets.

use flutterplay_types::{Album, Artist, Genre, Playlist, Song};

/// The roles of a song row, in the order of the properties of the C++ class `Song` (see `records.h`).
/// The number of a role is `Qt::UserRole + index`.
pub const SONG_ROLES: [&str; 24] = [
    "id",
    "title",
    "albumId",
    "albumName",
    "artistId",
    "artistName",
    "trackNumber",
    "discNumber",
    "durationMs",
    "year",
    "genre",
    "suffix",
    "bitRate",
    "size",
    "path",
    "coverArtId",
    "starredAt",
    "starred",
    "rating",
    "playCount",
    "coverArtKey",
    "updatedAt",
    "streamUrl",
    "radio",
];

/// The first role number. The role of a property is `Qt::UserRole` plus the index of the property in the C++ gadget.
pub const FIRST_ROLE: i32 = 256;

/// The roles of an album row, in the order of the properties of the C++ class `Album` (see `records.h`).
pub const ALBUM_ROLES: [&str; 14] = [
    "id",
    "name",
    "sortName",
    "artistId",
    "artistName",
    "year",
    "genre",
    "songCount",
    "durationMs",
    "coverArtId",
    "createdAt",
    "starredAt",
    "starred",
    "rating",
];

/// The roles of an artist row, in the order of the properties of the C++ class `Artist`.
pub const ARTIST_ROLES: [&str; 8] = [
    "id",
    "name",
    "sortName",
    "albumCount",
    "coverArtId",
    "starredAt",
    "starred",
    "rating",
];

/// The roles of a genre row, in the order of the properties of the C++ class `Genre`.
pub const GENRE_ROLES: [&str; 3] = ["name", "songCount", "albumCount"];

/// The roles of a playlist row, in the order of the properties of the C++ class `Playlist`.
pub const PLAYLIST_ROLES: [&str; 12] = [
    "id",
    "name",
    "owner",
    "isPublic",
    "songCount",
    "durationMs",
    "updatedAt",
    "coverArtId",
    "isSmart",
    "comment",
    "rulesJson",
    "isTracksEditable",
];

/// All fields of a genre under the names of the C++ class `Genre`.
pub fn genre_fields(genre: &Genre) -> Vec<(&'static str, FieldValue<'_>)> {
    use FieldValue::{Int, Text};
    vec![
        ("name", Text(&genre.name)),
        ("songCount", Int(genre.song_count)),
        ("albumCount", Int(genre.album_count)),
    ]
}

/// All fields of a playlist under the names of the C++ class `Playlist`.
pub fn playlist_fields(playlist: &Playlist) -> Vec<(&'static str, FieldValue<'_>)> {
    use FieldValue::{Bool, Int, Long, Text};
    vec![
        ("id", Text(&playlist.id)),
        ("name", Text(&playlist.name)),
        ("owner", Text(&playlist.owner)),
        ("isPublic", Bool(playlist.is_public)),
        ("songCount", Int(playlist.song_count)),
        ("durationMs", Long(playlist.duration_ms)),
        ("updatedAt", Text(&playlist.updated_at)),
        ("coverArtId", Text(&playlist.cover_art_id)),
        ("isSmart", Bool(playlist.is_smart)),
        ("comment", Text(&playlist.comment)),
        ("rulesJson", Text(&playlist.rules_json)),
        ("isTracksEditable", Bool(playlist.is_tracks_editable())),
    ]
}

/// The roles of a row of each entity of the library model, by the entity name of the page ("album", "artist", "song", "genre",
/// "playlist"). The numbers are `FIRST_ROLE` plus the index in the list.
pub fn roles_of(entity: &str) -> Option<&'static [&'static str]> {
    Some(match entity {
        "album" => &ALBUM_ROLES,
        "artist" => &ARTIST_ROLES,
        "song" => &SONG_ROLES,
        "genre" => &GENRE_ROLES,
        "playlist" => &PLAYLIST_ROLES,
        _ => return None,
    })
}

/// The value of a field of a song.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue<'a> {
    Text(&'a str),
    Int(i32),
    Long(i64),
    Real(f64),
    Bool(bool),
}

/// The value of a role of a song. `None` for a name that is not a role of a song.
pub fn role_value<'a>(song: &'a Song, role: &str) -> Option<FieldValue<'a>> {
    use FieldValue::{Bool, Int, Long, Text};
    Some(match role {
        "id" => Text(&song.id),
        "title" => Text(&song.title),
        "albumId" => Text(&song.album_id),
        "albumName" => Text(&song.album_name),
        "artistId" => Text(&song.artist_id),
        "artistName" => Text(&song.artist_name),
        "trackNumber" => Int(song.track_number),
        "discNumber" => Int(song.disc_number),
        "durationMs" => Long(song.duration_ms),
        "year" => Int(song.year),
        "genre" => Text(&song.genre),
        "suffix" => Text(&song.suffix),
        "bitRate" => Int(song.bit_rate),
        "size" => Long(song.size),
        "path" => Text(&song.path),
        "coverArtId" => Text(&song.cover_art_id),
        "starredAt" => Text(&song.starred_at),
        "starred" => Bool(song.is_starred()),
        "rating" => Int(song.rating),
        "playCount" => Long(song.play_count),
        "coverArtKey" => Text(song.cover_art_key()),
        "updatedAt" => Text(&song.updated_at),
        "streamUrl" => Text(&song.stream_url),
        "radio" => Bool(song.is_radio()),
        _ => return None,
    })
}

/// The members of the C++ class `Song` that are no roles (the ReplayGain values), with their values.
pub fn replay_gain_fields(song: &Song) -> [(&'static str, f64); 6] {
    [
        ("replayGainTrackGain", song.replay_gain_track_gain),
        ("replayGainAlbumGain", song.replay_gain_album_gain),
        ("replayGainTrackPeak", song.replay_gain_track_peak),
        ("replayGainAlbumPeak", song.replay_gain_album_peak),
        ("replayGainBaseGain", song.replay_gain_base_gain),
        ("replayGainFallbackGain", song.replay_gain_fallback_gain),
    ]
}

/// All fields of a song under the C++ names: the roles, then the ReplayGain values.
pub fn song_fields(song: &Song) -> Vec<(&'static str, FieldValue<'_>)> {
    let mut fields: Vec<(&'static str, FieldValue<'_>)> = SONG_ROLES
        .iter()
        .filter_map(|&role| role_value(song, role).map(|value| (role, value)))
        .collect();
    fields.extend(
        replay_gain_fields(song)
            .into_iter()
            .map(|(name, value)| (name, FieldValue::Real(value))),
    );
    fields
}

/// All fields of an album under the names of the C++ class `Album`.
pub fn album_fields(album: &Album) -> Vec<(&'static str, FieldValue<'_>)> {
    use FieldValue::{Bool, Int, Long, Text};
    vec![
        ("id", Text(&album.id)),
        ("name", Text(&album.name)),
        ("sortName", Text(&album.sort_name)),
        ("artistId", Text(&album.artist_id)),
        ("artistName", Text(&album.artist_name)),
        ("year", Int(album.year)),
        ("genre", Text(&album.genre)),
        ("songCount", Int(album.song_count)),
        ("durationMs", Long(album.duration_ms)),
        ("coverArtId", Text(&album.cover_art_id)),
        ("createdAt", Text(&album.created_at)),
        ("starredAt", Text(&album.starred_at)),
        ("starred", Bool(album.is_starred())),
        ("rating", Int(album.rating)),
    ]
}

/// All fields of an artist under the names of the C++ class `Artist`.
pub fn artist_fields(artist: &Artist) -> Vec<(&'static str, FieldValue<'_>)> {
    use FieldValue::{Bool, Int, Text};
    vec![
        ("id", Text(&artist.id)),
        ("name", Text(&artist.name)),
        ("sortName", Text(&artist.sort_name)),
        ("albumCount", Int(artist.album_count)),
        ("coverArtId", Text(&artist.cover_art_id)),
        ("starredAt", Text(&artist.starred_at)),
        ("starred", Bool(artist.is_starred())),
        ("rating", Int(artist.rating)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_has_the_roles_and_the_six_replay_gain_values() {
        let song = Song::default();
        let fields = song_fields(&song);
        let names: Vec<&str> = fields.iter().map(|(name, _)| *name).collect();
        assert_eq!(names.len(), 30);
        assert_eq!(&names[..24], &SONG_ROLES);
        assert_eq!(names[24], "replayGainTrackGain");
        assert_eq!(names[29], "replayGainFallbackGain");
    }

    #[test]
    fn the_derived_fields_follow_the_data() {
        let song = Song {
            starred_at: "2026-01-01T00:00:00Z".into(),
            stream_url: "http://radio.example/a".into(),
            ..Song::default()
        };
        assert_eq!(role_value(&song, "starred"), Some(FieldValue::Bool(true)));
        assert_eq!(role_value(&song, "radio"), Some(FieldValue::Bool(true)));
        assert_eq!(role_value(&song, "no such role"), None);
    }

    #[test]
    fn an_album_and_an_artist_have_the_names_of_the_cpp_classes() {
        let album_value = Album::default();
        let album: Vec<&str> = album_fields(&album_value)
            .iter()
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(album.len(), 14);
        assert!(album.contains(&"createdAt") && album.contains(&"starred"));
        let artist_value = Artist::default();
        let artist: Vec<&str> = artist_fields(&artist_value)
            .iter()
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(artist.len(), 8);
        assert!(artist.contains(&"albumCount") && artist.contains(&"sortName"));
    }
}

#[cfg(test)]
mod role_table_tests {
    use super::*;

    /// The contract of the library model (the C++ class) has the role numbers of each entity. The Rust tables must have the same.
    #[test]
    fn the_role_tables_have_the_names_and_numbers_of_the_contract_file() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../src/ui/autotests/contracts/LibraryModel.json"
        );
        let text = std::fs::read_to_string(path).expect("the contract file of LibraryModel");
        let contract: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
        let by_entity = contract["rolesBy"].as_object().expect("rolesBy");
        assert_eq!(by_entity.len(), 5);
        for (entity, expected) in by_entity {
            let roles = roles_of(entity).unwrap_or_else(|| panic!("no table for {entity}"));
            let expected = expected.as_object().expect("roles of an entity");
            assert_eq!(
                expected.len(),
                roles.len(),
                "the number of roles of {entity}"
            );
            for (index, name) in roles.iter().enumerate() {
                let number = FIRST_ROLE + index as i32;
                assert_eq!(
                    expected.get(*name).and_then(|value| value.as_i64()),
                    Some(i64::from(number)),
                    "the role {name} of {entity}"
                );
            }
        }
    }
}
