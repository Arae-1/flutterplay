//! The rules of the object `Playback` (QML name `Player`). It is the Rust port of the C++ class `Playback` (`src/ui/glue/playback.cpp`)
//! for the parts that need no Qt: the limits of the settings, the window of a list, the order of a shuffle play, the choice of the
//! notice text, the detail of a player error, and the decoding of a song from its gadget fields.
//!
//! The Qt object is `flutterplay_desktop/src/playback.rs`. It calls these functions and sends the commands of the core.

use flutterplay_core::{Notice, NoticeCode, PlayerError, PlayerErrorCode, PlayerState};
use flutterplay_queue::{ShuffleStyle, shuffled_order};
use flutterplay_types::Song;
use rand::Rng;

/// The most songs that one action puts into the queue.
pub const MAX_LIST_SONGS: i32 = 2000;
/// The most seconds of the crossfade.
pub const MAX_CROSSFADE_SECONDS: i32 = 12;
/// The values of maxStreamBitRate, in kilobits per second.
pub const STREAM_BIT_RATES: [i32; 7] = [0, 64, 96, 128, 192, 256, 320];
/// The values of queueWriteInterval, in seconds.
pub const QUEUE_WRITE_INTERVALS: [i32; 5] = [5, 10, 15, 30, 60];
/// The detail of the error of a queue whose songs have no stream.
pub const NO_PLAYABLE_STREAM_DETAIL: &str = "There is no song that can play.";

/// True for a value of `streamBitRates`.
pub fn is_stream_bit_rate(kbps: i32) -> bool {
    STREAM_BIT_RATES.contains(&kbps)
}

/// True for a value of `queueWriteIntervals`.
pub fn is_queue_write_interval(seconds: i32) -> bool {
    QUEUE_WRITE_INTERVALS.contains(&seconds)
}

/// The crossfade in the range from 0 to the maximum.
pub fn clamp_crossfade_seconds(seconds: i32) -> i32 {
    seconds.clamp(0, MAX_CROSSFADE_SECONDS)
}

/// The index that a command takes. A negative row is the first song.
pub fn start_index(row: i32) -> usize {
    usize::try_from(row).unwrap_or(0)
}

/// The window of a list that the library gives (C++ `useList`): the first row that is read, and the start row in the read songs.
/// A list with more songs than the queue holds gives the songs from the row on. Otherwise it gives the songs from the first one.
pub fn list_window(total: i32, row: i32) -> (i32, i32) {
    let first = if total > MAX_LIST_SONGS {
        row.max(0)
    } else {
        0
    };
    (first, row - first)
}

/// What a shuffle play sends (C++ `applySongs`, mode `ShufflePlay`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShufflePlan {
    /// The queue shuffles its own play order when it replaces. The songs keep their order, and the play starts at `start`.
    QueueShuffles { start: usize },
    /// The songs go into the queue in this order, and the play starts at the first one. The values are indexes of the list.
    Reordered(Vec<usize>),
}

/// The plan of a shuffle play. `queue_shuffles` is the shuffle switch of the queue (and no group).
pub fn shuffle_plan<R: Rng + ?Sized>(
    songs: &[Song],
    queue_shuffles: bool,
    style: ShuffleStyle,
    rng: &mut R,
) -> ShufflePlan {
    let order = shuffled_order(songs, style, rng);
    if queue_shuffles {
        ShufflePlan::QueueShuffles {
            start: order.first().copied().unwrap_or(0),
        }
    } else {
        ShufflePlan::Reordered(order)
    }
}

/// The songs of a song list (C++ `playSongList`). `is_song[i]` tells whether entry `i` is a song; the other entries are not in the queue.
/// The result holds the indexes of the songs and the start among them. A list with more songs than the queue holds gives the songs from
/// the row on, and the start is then the first of them.
pub fn song_list_window(is_song: &[bool], row: i32) -> (Vec<usize>, usize) {
    let mut kept = Vec::new();
    let mut start = 0;
    for (index, &song) in is_song.iter().enumerate() {
        if !song {
            continue;
        }
        if i64::try_from(index).ok() == Some(i64::from(row)) {
            start = kept.len();
        }
        kept.push(index);
    }
    if kept.len() > MAX_LIST_SONGS as usize {
        let rest: Vec<usize> = kept
            .into_iter()
            .skip(start)
            .take(MAX_LIST_SONGS as usize)
            .collect();
        return (rest, 0);
    }
    (kept, start)
}

/// The latest player state of the core, as the object `Playback` holds it. The list actions read the shuffle switch and the shuffle style
/// from it when they start, so they follow the core without a read of the Qt objects.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerMirror {
    state: PlayerState,
}

impl PlayerMirror {
    /// Keep the state of an update of the core. The newest state replaces the older one.
    pub fn update(&mut self, state: PlayerState) {
        self.state = state;
    }

    /// The shuffle switch of the queue.
    pub fn shuffle(&self) -> bool {
        self.state.shuffle
    }

    /// The shuffle style of the queue.
    pub fn shuffle_style(&self) -> ShuffleStyle {
        self.state.shuffle_style
    }
}

/// What the object shows for a notice of the core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeAction {
    /// The core skipped songs that are not ready offline. The count is in the notice.
    SongsSkipped(i32),
    /// No song of the queue can play offline.
    NoSongCanPlay,
    /// The server has no similar song.
    NoSimilarSongs,
    /// Similar songs are not possible in offline mode (`playSimilar`).
    NotAvailableOffline,
}

/// The action for a notice, or None for a notice that this object does not show.
pub fn notice_action(notice: &Notice) -> Option<NoticeAction> {
    match notice.code {
        NoticeCode::SongsSkipped => Some(NoticeAction::SongsSkipped(
            notice.detail.trim().parse().unwrap_or(0),
        )),
        NoticeCode::NoSongCanPlay => Some(NoticeAction::NoSongCanPlay),
        NoticeCode::NoSimilarSongs => Some(NoticeAction::NoSimilarSongs),
        NoticeCode::SimilarOffline => Some(NoticeAction::NotAvailableOffline),
        _ => None,
    }
}

/// The detail of the error text of a player error (C++ `errorOccurred`): the text of the engine, or the text of a queue without a stream.
pub fn error_detail(error: &PlayerError) -> &str {
    match error.code {
        PlayerErrorCode::Engine => &error.detail,
        PlayerErrorCode::NoPlayableStream => NO_PLAYABLE_STREAM_DETAIL,
    }
}

/// A field value of a gadget, as the object reads it from a `QVariantMap`.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldIn {
    Text(String),
    Int(i32),
    Long(i64),
    Real(f64),
    Bool(bool),
}

/// The song of a map of the gadget fields (the names of the C++ class `Song`). A missing field keeps its default. The values that the
/// class computes (`starred`, `radio`, `coverArtKey`) are not read.
pub fn song_from_fields(get: impl Fn(&str) -> Option<FieldIn>) -> Song {
    let mut song = Song::default();
    let text = |name: &str| match get(name) {
        Some(FieldIn::Text(value)) => Some(value),
        _ => None,
    };
    let int = |name: &str| match get(name) {
        Some(FieldIn::Int(value)) => Some(value),
        Some(FieldIn::Long(value)) => i32::try_from(value).ok(),
        _ => None,
    };
    let long = |name: &str| match get(name) {
        Some(FieldIn::Long(value)) => Some(value),
        Some(FieldIn::Int(value)) => Some(i64::from(value)),
        _ => None,
    };
    let real = |name: &str| match get(name) {
        Some(FieldIn::Real(value)) => Some(value),
        _ => None,
    };
    if let Some(value) = text("id") {
        song.id = value;
    }
    if let Some(value) = text("title") {
        song.title = value;
    }
    if let Some(value) = text("albumId") {
        song.album_id = value;
    }
    if let Some(value) = text("albumName") {
        song.album_name = value;
    }
    if let Some(value) = text("artistId") {
        song.artist_id = value;
    }
    if let Some(value) = text("artistName") {
        song.artist_name = value;
    }
    if let Some(value) = int("trackNumber") {
        song.track_number = value;
    }
    if let Some(value) = int("discNumber") {
        song.disc_number = value;
    }
    if let Some(value) = long("durationMs") {
        song.duration_ms = value;
    }
    if let Some(value) = int("year") {
        song.year = value;
    }
    if let Some(value) = text("genre") {
        song.genre = value;
    }
    if let Some(value) = text("suffix") {
        song.suffix = value;
    }
    if let Some(value) = int("bitRate") {
        song.bit_rate = value;
    }
    if let Some(value) = long("size") {
        song.size = value;
    }
    if let Some(value) = text("path") {
        song.path = value;
    }
    if let Some(value) = text("coverArtId") {
        song.cover_art_id = value;
    }
    if let Some(value) = text("starredAt") {
        song.starred_at = value;
    }
    if let Some(value) = int("rating") {
        song.rating = value;
    }
    if let Some(value) = long("playCount") {
        song.play_count = value;
    }
    if let Some(value) = text("updatedAt") {
        song.updated_at = value;
    }
    if let Some(value) = text("streamUrl") {
        song.stream_url = value;
    }
    if let Some(value) = real("replayGainTrackGain") {
        song.replay_gain_track_gain = value;
    }
    if let Some(value) = real("replayGainAlbumGain") {
        song.replay_gain_album_gain = value;
    }
    if let Some(value) = real("replayGainTrackPeak") {
        song.replay_gain_track_peak = value;
    }
    if let Some(value) = real("replayGainAlbumPeak") {
        song.replay_gain_album_peak = value;
    }
    if let Some(value) = real("replayGainBaseGain") {
        song.replay_gain_base_gain = value;
    }
    if let Some(value) = real("replayGainFallbackGain") {
        song.replay_gain_fallback_gain = value;
    }
    song
}

#[cfg(test)]
mod tests {
    use super::*;
    use flutterplay_core::{Notice, NoticeCode, PlayerError, PlayerErrorCode};
    use rand::SeedableRng;
    use rand::rngs::SmallRng;

    fn song(id: &str) -> Song {
        Song {
            id: id.to_owned(),
            ..Song::default()
        }
    }

    #[test]
    fn a_bit_rate_and_an_interval_are_valid_only_from_their_lists() {
        assert!(is_stream_bit_rate(0));
        assert!(is_stream_bit_rate(320));
        assert!(!is_stream_bit_rate(100));
        assert!(is_queue_write_interval(5));
        assert!(!is_queue_write_interval(20));
    }

    #[test]
    fn the_crossfade_is_clamped_to_the_range() {
        assert_eq!(clamp_crossfade_seconds(-3), 0);
        assert_eq!(clamp_crossfade_seconds(5), 5);
        assert_eq!(clamp_crossfade_seconds(99), MAX_CROSSFADE_SECONDS);
    }

    #[test]
    fn a_short_list_starts_at_its_first_song_and_the_row_is_the_start() {
        assert_eq!(list_window(10, 2), (0, 2));
        assert_eq!(list_window(10, -1), (0, -1));
    }

    #[test]
    fn a_long_list_gives_the_songs_from_the_row_on() {
        assert_eq!(list_window(2100, 2050), (2050, 0));
        assert_eq!(list_window(2100, -4), (0, -4));
    }

    #[test]
    fn a_queue_that_shuffles_keeps_the_list_and_starts_at_the_first_of_the_order() {
        let songs = vec![song("a"), song("b"), song("c")];
        let mut rng = SmallRng::seed_from_u64(7);
        let plan = shuffle_plan(&songs, true, ShuffleStyle::Random, &mut rng);
        let ShufflePlan::QueueShuffles { start } = plan else {
            panic!("the queue shuffles, so the list keeps its order");
        };
        assert!(start < songs.len());
    }

    #[test]
    fn a_queue_that_does_not_shuffle_gets_every_song_once_in_the_order() {
        let songs: Vec<Song> = (0..12).map(|n| song(&n.to_string())).collect();
        let mut rng = SmallRng::seed_from_u64(3);
        let ShufflePlan::Reordered(order) =
            shuffle_plan(&songs, false, ShuffleStyle::Random, &mut rng)
        else {
            panic!("the list is reordered");
        };
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..12).collect::<Vec<usize>>());
    }

    #[test]
    fn a_song_list_keeps_only_the_songs_and_the_start_counts_them() {
        // Entries 0 and 2 are songs, 1 is not. The row 2 is the second song.
        assert_eq!(
            song_list_window(&[true, false, true, true], 2),
            (vec![0, 2, 3], 1)
        );
        // A row that is not a song starts at the first song.
        assert_eq!(song_list_window(&[true, false, true], 1), (vec![0, 2], 0));
    }

    #[test]
    fn a_long_song_list_gives_the_songs_from_the_start_on() {
        // 2100 songs from the row 2050: the 50 songs from the row on are the list (C++ mid).
        let flags = vec![true; 2100];
        let (kept, start) = song_list_window(&flags, 2050);
        assert_eq!(kept.len(), 50);
        assert_eq!(kept[0], 2050);
        assert_eq!(start, 0);
        // 2100 songs from the row 0: the first 2000 songs.
        let (first, _) = song_list_window(&flags, 0);
        assert_eq!(first.len(), MAX_LIST_SONGS as usize);
    }

    #[test]
    fn the_notices_of_the_queue_and_the_similar_songs_map_to_their_actions() {
        let skipped = Notice {
            code: NoticeCode::SongsSkipped,
            detail: "3".to_owned(),
        };
        assert_eq!(notice_action(&skipped), Some(NoticeAction::SongsSkipped(3)));
        let none = Notice {
            code: NoticeCode::NoSongCanPlay,
            detail: String::new(),
        };
        assert_eq!(notice_action(&none), Some(NoticeAction::NoSongCanPlay));
        let similar = Notice {
            code: NoticeCode::NoSimilarSongs,
            detail: String::new(),
        };
        assert_eq!(notice_action(&similar), Some(NoticeAction::NoSimilarSongs));
        let offline = Notice {
            code: NoticeCode::SimilarOffline,
            detail: String::new(),
        };
        assert_eq!(
            notice_action(&offline),
            Some(NoticeAction::NotAvailableOffline)
        );
        // A pin, a bookmark, or a radio station offline does not show the similar-songs message.
        let pin = Notice {
            code: NoticeCode::OfflineNotPossible,
            detail: String::new(),
        };
        assert_eq!(notice_action(&pin), None);
        let other = Notice {
            code: NoticeCode::BookmarkSaved,
            detail: String::new(),
        };
        assert_eq!(notice_action(&other), None);
    }

    #[test]
    fn the_mirror_gives_the_shuffle_of_the_latest_state_at_once() {
        let mut mirror = PlayerMirror::default();
        assert!(!mirror.shuffle());
        assert_eq!(mirror.shuffle_style(), ShuffleStyle::Random);
        mirror.update(PlayerState {
            shuffle: true,
            shuffle_style: ShuffleStyle::Weighted,
            ..PlayerState::default()
        });
        assert!(mirror.shuffle());
        assert_eq!(mirror.shuffle_style(), ShuffleStyle::Weighted);
        mirror.update(PlayerState::default());
        assert!(!mirror.shuffle());
        assert_eq!(mirror.shuffle_style(), ShuffleStyle::Random);
    }

    #[test]
    fn the_detail_of_a_queue_without_a_stream_is_the_fixed_text() {
        let engine = PlayerError {
            code: PlayerErrorCode::Engine,
            detail: "decoder failed".to_owned(),
        };
        assert_eq!(error_detail(&engine), "decoder failed");
        let none = PlayerError {
            code: PlayerErrorCode::NoPlayableStream,
            detail: String::new(),
        };
        assert_eq!(error_detail(&none), NO_PLAYABLE_STREAM_DETAIL);
    }

    #[test]
    fn a_song_is_decoded_from_its_fields_and_a_missing_field_keeps_its_default() {
        let fields = |name: &str| match name {
            "id" => Some(FieldIn::Text("s1".to_owned())),
            "durationMs" => Some(FieldIn::Long(123_000)),
            "bitRate" => Some(FieldIn::Int(192)),
            "replayGainTrackGain" => Some(FieldIn::Real(-3.5)),
            _ => None,
        };
        let decoded = song_from_fields(fields);
        assert_eq!(decoded.id, "s1");
        assert_eq!(decoded.duration_ms, 123_000);
        assert_eq!(decoded.bit_rate, 192);
        assert_eq!(decoded.replay_gain_track_gain, -3.5);
        assert_eq!(decoded.title, "");
        assert_eq!(decoded.track_number, 0);
    }
}
