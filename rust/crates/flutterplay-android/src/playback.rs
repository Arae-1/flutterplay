// SPDX-License-Identifier: GPL-3.0-or-later
//! The view of the player and of the queue that the Android UI reads. The core sends the full state of the player and the changes
//! of the queue as diffs. This module keeps what the screens show.

use flutterplay_core::{
    ListDiff, PlayerError, PlayerErrorCode, PlayerState, SleepTimerMode, SleepTimerState,
    StreamFormat,
};
use flutterplay_queue::{QueueEntry, RepeatMode, ShuffleStyle};
use flutterplay_types::{ItemKind, Song};

use crate::library::SongRow;

/// The repeat mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RepeatView {
    Off,
    All,
    One,
}

impl From<RepeatMode> for RepeatView {
    fn from(mode: RepeatMode) -> Self {
        match mode {
            RepeatMode::Off => Self::Off,
            RepeatMode::All => Self::All,
            RepeatMode::One => Self::One,
        }
    }
}

impl From<RepeatView> for RepeatMode {
    fn from(view: RepeatView) -> Self {
        match view {
            RepeatView::Off => Self::Off,
            RepeatView::All => Self::All,
            RepeatView::One => Self::One,
        }
    }
}

/// The way that the shuffle puts the songs in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ShuffleStyleView {
    /// Every song has the same chance.
    Random,
    /// The albums come in random order. The songs of an album keep the album order.
    ByAlbum,
    /// A song with a higher rating, and a song that played less, comes earlier on average.
    Weighted,
}

impl From<ShuffleStyle> for ShuffleStyleView {
    fn from(style: ShuffleStyle) -> Self {
        match style {
            ShuffleStyle::Random => Self::Random,
            ShuffleStyle::ByAlbum => Self::ByAlbum,
            ShuffleStyle::Weighted => Self::Weighted,
        }
    }
}

impl From<ShuffleStyleView> for ShuffleStyle {
    fn from(view: ShuffleStyleView) -> Self {
        match view {
            ShuffleStyleView::Random => Self::Random,
            ShuffleStyleView::ByAlbum => Self::ByAlbum,
            ShuffleStyleView::Weighted => Self::Weighted,
        }
    }
}

/// The format that the server transcodes the streams to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum StreamFormatView {
    ServerDefault,
    Mp3,
    Opus,
    Aac,
}

impl From<StreamFormatView> for StreamFormat {
    fn from(view: StreamFormatView) -> Self {
        match view {
            StreamFormatView::ServerDefault => Self::ServerDefault,
            StreamFormatView::Mp3 => Self::Mp3,
            StreamFormatView::Opus => Self::Opus,
            StreamFormatView::Aac => Self::Aac,
        }
    }
}

/// The kind of item that a favourite mark belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MarkKind {
    Song,
    Album,
    Artist,
}

impl From<MarkKind> for ItemKind {
    fn from(kind: MarkKind) -> Self {
        match kind {
            MarkKind::Song => Self::Song,
            MarkKind::Album => Self::Album,
            MarkKind::Artist => Self::Artist,
        }
    }
}

/// Why the song did not play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PlayerFailureKind {
    /// The audio engine reported an error.
    Engine,
    /// No song at the current row has a stream address.
    NoPlayableStream,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PlayerFailure {
    pub kind: PlayerFailureKind,
    /// The English text of the engine. The core removes the queries of the addresses.
    pub detail: String,
}

impl From<&PlayerError> for PlayerFailure {
    fn from(error: &PlayerError) -> Self {
        Self {
            kind: match error.code {
                PlayerErrorCode::Engine => PlayerFailureKind::Engine,
                PlayerErrorCode::NoPlayableStream => PlayerFailureKind::NoPlayableStream,
            },
            detail: error.detail.clone(),
        }
    }
}

/// The state of the player. The core sends it at most 20 times a second.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PlayerView {
    pub playing: bool,
    pub loading: bool,
    /// The id of the entry of the queue that plays. 0 when no entry plays.
    pub current_entry_id: u64,
    /// The row of the current entry in the queue.
    pub queue_index: Option<u32>,
    /// The position of the last sample and the reading of the clock at the same instant (0 when the player gave none).
    /// The clock is `SystemClock.elapsedRealtimeNanos()`. The UI extrapolates between the samples.
    pub position_ms: i64,
    pub position_clock_ns: i64,
    pub duration_ms: i64,
    pub speed: f64,
    pub has_next: bool,
    pub shuffle: bool,
    pub repeat: RepeatView,
    pub shuffle_style: ShuffleStyleView,
    /// The seconds of the crossfade between two songs. 0 means off.
    pub crossfade_seconds: i32,
    /// How many times the repeat mode "One" plays the song again. From 1 to 10.
    pub repeat_count: i32,
    /// The playback stops when the current song ends. The sleep timer mode "end of song" sets the same flag.
    pub stop_after_current: bool,
    /// When the queue ends, the core adds similar songs and goes on.
    pub auto_continue: bool,
    /// On: the pitch stays the same when the speed changes.
    pub pitch_correction: bool,
    pub error: Option<PlayerFailure>,
}

impl From<&PlayerState> for PlayerView {
    fn from(state: &PlayerState) -> Self {
        Self {
            playing: state.playing,
            loading: state.loading,
            current_entry_id: state.current_entry_id,
            queue_index: state
                .queue_index
                .and_then(|index| u32::try_from(index).ok()),
            position_ms: state.position_ms,
            position_clock_ns: state.position_clock_ns,
            duration_ms: state.duration_ms,
            speed: state.speed,
            has_next: state.has_next,
            shuffle: state.shuffle,
            repeat: state.repeat.into(),
            shuffle_style: state.shuffle_style.into(),
            crossfade_seconds: state.crossfade_seconds,
            repeat_count: state.repeat_count,
            stop_after_current: state.stop_after_current,
            auto_continue: state.auto_continue,
            pitch_correction: state.pitch_correction,
            error: state.error.as_ref().map(PlayerFailure::from),
        }
    }
}

/// A row of the queue: the song with what the player screens need.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct QueueRow {
    pub entry_id: u64,
    pub song: SongRow,
    pub rating: i32,
    /// The file type of the song on the server, for example `flac`. Empty when not known.
    pub suffix: String,
    /// The bit rate of the file in kilobits per second. 0 when not known.
    pub bit_rate: i32,
    pub year: i32,
}

impl From<&QueueEntry> for QueueRow {
    fn from(entry: &QueueEntry) -> Self {
        let song: &Song = &entry.song;
        Self {
            entry_id: entry.id,
            song: SongRow::from(song),
            rating: song.rating,
            suffix: song.suffix.clone(),
            bit_rate: song.bit_rate,
            year: song.year,
        }
    }
}

/// One change of the queue. The UI applies the changes in order.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum QueueChange {
    Reset {
        rows: Vec<QueueRow>,
    },
    Insert {
        at: u32,
        rows: Vec<QueueRow>,
    },
    Remove {
        at: u32,
        count: u32,
    },
    /// Move `count` rows from `from`. The first moved row ends at `to`.
    Move {
        from: u32,
        to: u32,
        count: u32,
    },
    /// Replace the rows from `at` with these rows (a change of one entry has one row).
    Replace {
        at: u32,
        rows: Vec<QueueRow>,
    },
}

fn index(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

impl From<ListDiff<QueueEntry>> for QueueChange {
    fn from(diff: ListDiff<QueueEntry>) -> Self {
        match diff {
            ListDiff::Reset(entries) => Self::Reset {
                rows: entries.iter().map(QueueRow::from).collect(),
            },
            ListDiff::Insert { at, items } => Self::Insert {
                at: index(at),
                rows: items.iter().map(QueueRow::from).collect(),
            },
            ListDiff::Remove { at, count } => Self::Remove {
                at: index(at),
                count: index(count),
            },
            ListDiff::Move { from, to, count } => Self::Move {
                from: index(from),
                to: index(to),
                count: index(count),
            },
            ListDiff::Change { at, item } => Self::Replace {
                at: index(at),
                rows: vec![QueueRow::from(&item)],
            },
        }
    }
}

/// What the sleep timer waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SleepModeView {
    Off,
    Time,
    EndOfSong,
    EndOfAlbum,
    EndOfQueue,
}

impl From<SleepTimerMode> for SleepModeView {
    fn from(mode: SleepTimerMode) -> Self {
        match mode {
            SleepTimerMode::Off => Self::Off,
            SleepTimerMode::Time => Self::Time,
            SleepTimerMode::EndOfSong => Self::EndOfSong,
            SleepTimerMode::EndOfAlbum => Self::EndOfAlbum,
            SleepTimerMode::EndOfQueue => Self::EndOfQueue,
        }
    }
}

impl From<SleepModeView> for SleepTimerMode {
    fn from(mode: SleepModeView) -> Self {
        match mode {
            SleepModeView::Off => Self::Off,
            SleepModeView::Time => Self::Time,
            SleepModeView::EndOfSong => Self::EndOfSong,
            SleepModeView::EndOfAlbum => Self::EndOfAlbum,
            SleepModeView::EndOfQueue => Self::EndOfQueue,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct SleepView {
    pub mode: SleepModeView,
    /// The seconds that are left in the mode `Time`. 0 in the other modes.
    pub remaining_seconds: i32,
}

impl From<&SleepTimerState> for SleepView {
    fn from(state: &SleepTimerState) -> Self {
        Self {
            mode: state.mode.into(),
            remaining_seconds: state.remaining_seconds,
        }
    }
}

/// What the player knows about the stream that plays. A value of 0 or an empty text means "not known".
#[derive(Debug, Clone, PartialEq, Eq, Default, uniffi::Record)]
pub struct StreamView {
    pub codec: String,
    pub bit_rate: i32,
    pub sample_rate: i32,
    pub channels: i32,
}

impl From<&flutterplay_platform::StreamInfo> for StreamView {
    fn from(info: &flutterplay_platform::StreamInfo) -> Self {
        Self {
            codec: info.codec.clone(),
            bit_rate: info.bit_rate,
            sample_rate: info.sample_rate,
            channels: info.channels,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64, title: &str) -> QueueEntry {
        QueueEntry {
            id,
            song: Song {
                id: format!("s{id}"),
                title: title.to_owned(),
                rating: 3,
                suffix: "flac".to_owned(),
                starred_at: "2026-11-26T10:00:00Z".to_owned(),
                ..Song::default()
            },
        }
    }

    #[test]
    fn a_queue_row_keeps_the_mark_and_the_format() {
        let row = QueueRow::from(&entry(4, "Orchard Lights"));
        assert_eq!(row.entry_id, 4);
        assert_eq!(row.song.title, "Orchard Lights");
        assert!(row.song.starred);
        assert_eq!(row.rating, 3);
        assert_eq!(row.suffix, "flac");
    }

    #[test]
    fn the_views_of_the_shuffle_style_map_to_the_styles_of_the_core() {
        for style in [
            ShuffleStyle::Random,
            ShuffleStyle::ByAlbum,
            ShuffleStyle::Weighted,
        ] {
            assert_eq!(ShuffleStyle::from(ShuffleStyleView::from(style)), style);
        }
    }

    #[test]
    fn each_diff_of_the_queue_has_a_change() {
        let reset = QueueChange::from(ListDiff::Reset(vec![entry(1, "A"), entry(2, "B")]));
        assert!(matches!(&reset, QueueChange::Reset { rows } if rows.len() == 2));
        let moved = QueueChange::from(ListDiff::Move {
            from: 0,
            to: 3,
            count: 2,
        });
        assert_eq!(
            moved,
            QueueChange::Move {
                from: 0,
                to: 3,
                count: 2
            }
        );
        let removed = QueueChange::from(ListDiff::Remove { at: 1, count: 1 });
        assert_eq!(removed, QueueChange::Remove { at: 1, count: 1 });
        let changed = QueueChange::from(ListDiff::Change {
            at: 2,
            item: entry(9, "C"),
        });
        assert!(matches!(changed, QueueChange::Replace { at: 2, rows } if rows[0].entry_id == 9));
    }

    #[test]
    fn the_player_view_keeps_the_modes() {
        let state = PlayerState {
            playing: true,
            shuffle: true,
            repeat: RepeatMode::All,
            queue_index: Some(3),
            error: Some(PlayerError {
                code: PlayerErrorCode::NoPlayableStream,
                detail: String::new(),
            }),
            ..PlayerState::default()
        };
        let view = PlayerView::from(&state);
        assert!(view.playing && view.shuffle);
        assert_eq!(view.repeat, RepeatView::All);
        assert_eq!(view.queue_index, Some(3));
        assert_eq!(
            view.error.map(|error| error.kind),
            Some(PlayerFailureKind::NoPlayableStream)
        );
        // The other modes keep the values of the core.
        let state = PlayerState {
            shuffle_style: ShuffleStyle::Weighted,
            repeat_count: 4,
            stop_after_current: true,
            auto_continue: true,
            pitch_correction: false,
            ..PlayerState::default()
        };
        let view = PlayerView::from(&state);
        assert_eq!(view.shuffle_style, ShuffleStyleView::Weighted);
        assert_eq!(view.repeat_count, 4);
        assert!(view.stop_after_current && view.auto_continue && !view.pitch_correction);
    }
}
