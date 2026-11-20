//! The names of the fields of a song, as the QML pages and the C++ glue know them.

use araeplay_types::Song;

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
