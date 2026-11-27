//! The rules of `ListeningStats`, the statistics of the plays of a period. It is the Rust port of the rules of the C++ class
//! `ListeningStats` (`src/ui/glue/listeningstats.cpp`) that need no Qt. The Qt object is in the crate `flutterplay_desktop` (module
//! `listening_stats`). The start of a period at local midnight is made by the C++ shim (`src/ui/shim/liststats.cpp`), because it needs
//! the local time zone.

use flutterplay_store::{DailyPlayCount, TopAlbumStat, TopArtistStat, TopSongStat};

use crate::fields::FieldValue;

/// The periods of the page, in the order of the C++ enum (AllTime, Last7Days, Last30Days, Last365Days).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Period {
    #[default]
    AllTime,
    Last7Days,
    Last30Days,
    Last365Days,
}

impl Period {
    /// The number of days of a period. `None` for all time, which has no start.
    pub fn days(self) -> Option<i32> {
        match self {
            Self::AllTime => None,
            Self::Last7Days => Some(7),
            Self::Last30Days => Some(30),
            Self::Last365Days => Some(365),
        }
    }
}

/// The fields of a top artist, as the C++ gadget `TopArtistStat` has them.
pub fn top_artist_fields(stat: &TopArtistStat) -> Vec<(&'static str, FieldValue<'_>)> {
    vec![
        ("artistId", FieldValue::Text(&stat.artist_id)),
        ("artistName", FieldValue::Text(&stat.artist_name)),
        ("playCount", FieldValue::Int(stat.play_count)),
        ("totalDurationMs", FieldValue::Long(stat.total_duration_ms)),
    ]
}

/// The fields of a top album, as the C++ gadget `TopAlbumStat` has them.
pub fn top_album_fields(stat: &TopAlbumStat) -> Vec<(&'static str, FieldValue<'_>)> {
    vec![
        ("albumId", FieldValue::Text(&stat.album_id)),
        ("albumName", FieldValue::Text(&stat.album_name)),
        ("artistId", FieldValue::Text(&stat.artist_id)),
        ("artistName", FieldValue::Text(&stat.artist_name)),
        ("coverArtId", FieldValue::Text(&stat.cover_art_id)),
        ("playCount", FieldValue::Int(stat.play_count)),
        ("totalDurationMs", FieldValue::Long(stat.total_duration_ms)),
    ]
}

/// The fields of a top song, as the C++ gadget `TopSongStat` has them. The song itself is not a field: the maker sets it.
pub fn top_song_fields(stat: &TopSongStat) -> Vec<(&'static str, FieldValue<'_>)> {
    vec![
        ("songId", FieldValue::Text(&stat.song_id)),
        ("title", FieldValue::Text(&stat.title)),
        ("albumId", FieldValue::Text(&stat.album_id)),
        ("albumName", FieldValue::Text(&stat.album_name)),
        ("artistId", FieldValue::Text(&stat.artist_id)),
        ("artistName", FieldValue::Text(&stat.artist_name)),
        ("coverArtId", FieldValue::Text(&stat.cover_art_id)),
        ("durationMs", FieldValue::Long(stat.duration_ms)),
        ("playCount", FieldValue::Int(stat.play_count)),
    ]
}

/// The fields of a day of the daily plays, as the C++ gadget `DailyPlayCount` has them.
pub fn daily_play_fields(day: &DailyPlayCount) -> Vec<(&'static str, FieldValue<'_>)> {
    vec![
        ("date", FieldValue::Text(&day.date)),
        ("playCount", FieldValue::Int(day.play_count)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_period_has_its_days_and_all_time_has_none() {
        assert_eq!(Period::AllTime.days(), None);
        assert_eq!(Period::Last7Days.days(), Some(7));
        assert_eq!(Period::Last30Days.days(), Some(30));
        assert_eq!(Period::Last365Days.days(), Some(365));
        assert_eq!(Period::default(), Period::AllTime);
    }

    #[test]
    fn the_daily_fields_have_the_names_of_the_gadget() {
        let day = DailyPlayCount {
            date: "2026-11-19".to_string(),
            play_count: 2,
        };
        let names: Vec<&str> = daily_play_fields(&day)
            .iter()
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(names, ["date", "playCount"]);
    }
}
