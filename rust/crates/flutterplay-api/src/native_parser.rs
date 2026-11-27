// SPDX-License-Identifier: GPL-3.0-or-later
//! Parse the items of the Navidrome native API.

use flutterplay_types::Song;

use crate::json::{self, Object};

/// Parse one item of the "song" list of the Navidrome native API.
/// The native API gives no cover art id. The field `cover_art_id` stays empty.
pub fn parse_song(object: &Object) -> Song {
    let string = |key: &str| json::string(json::get(object, key));
    let int = |key: &str| json::int(json::get(object, key));
    let integer = |key: &str| json::integer(json::get(object, key));
    let optional_number =
        |key: &str| json::optional_double(json::get(object, key)).unwrap_or(f64::NAN);
    Song {
        id: string("id"),
        title: string("title"),
        album_id: string("albumId"),
        album_name: string("album"),
        artist_id: string("artistId"),
        artist_name: string("artist"),
        track_number: int("trackNumber"),
        disc_number: int("discNumber"),
        duration_ms: (json::double(json::get(object, "duration")) * 1000.0 + 0.5) as i64,
        year: int("year"),
        genre: string("genre"),
        suffix: string("suffix"),
        bit_rate: int("bitRate"),
        size: integer("size"),
        path: string("path"),
        starred_at: string("starredAt"),
        rating: int("rating"),
        play_count: integer("playCount"),
        updated_at: string("updatedAt"),
        replay_gain_track_gain: optional_number("rgTrackGain"),
        replay_gain_album_gain: optional_number("rgAlbumGain"),
        replay_gain_track_peak: optional_number("rgTrackPeak"),
        replay_gain_album_peak: optional_number("rgAlbumPeak"),
        ..Song::default()
    }
}
