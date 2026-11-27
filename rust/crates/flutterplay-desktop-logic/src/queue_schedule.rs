//! The times of the play queue: the length of each song, the time that is left, and the start offset of each song.
//!
//! The rule is the rule of the C++ class `QueueSchedule` (`src/ui/glue/queueschedule.cpp`). The object gives the lengths, the ids, and
//! the play order; this module computes the sums and the offsets. The texts that need the locale (the clock time, "now") are in the shim.
//!
//! A song with a length of 0 has an unknown length. It adds 0 to the sums, so the sums are lower limits (`lengths_complete` is false).
//! A song before the current song in the play order does not play again: its offset is -1.

use std::collections::HashMap;

/// The input of one computation. `ids` and `durations` are the rows of the queue. `upcoming` holds the ids of the songs after the
/// current song, in the order in which they play.
#[derive(Debug, Clone, Copy)]
pub struct ScheduleInput<'a> {
    pub ids: &'a [u64],
    pub durations: &'a [i64],
    /// The row of the current song, or `None` when no song is current.
    pub current: Option<usize>,
    pub upcoming: &'a [u64],
    /// The time that is left of the current song, in milliseconds.
    pub current_remaining_ms: i64,
}

/// The result of one computation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Schedule {
    /// The time from the start of the current song to the start of each row, in milliseconds. -1 for a song that does not play again.
    pub start_offsets: Vec<i64>,
    /// The sum of the lengths of all songs.
    pub total_ms: i64,
    /// The time that is left: the rest of the current song and all later songs in the play order.
    pub remaining_ms: i64,
    /// False when a song has no known length.
    pub lengths_complete: bool,
}

/// What the text of a start time shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartKind {
    /// No text: the song does not play again, or the row is outside the queue.
    Empty,
    /// The current song.
    Now,
    /// A clock time, the given number of milliseconds after now.
    Clock(i64),
}

/// The time that is left of the current song. The player knows the length of the stream once it plays. The record of the song gives the
/// length before that (and in a group, where the stream has no length on every device). Never negative.
pub fn current_remaining_ms(
    player_duration_ms: i64,
    record_duration_ms: i64,
    position_ms: i64,
) -> i64 {
    let length = if player_duration_ms > 0 {
        player_duration_ms
    } else {
        record_duration_ms.max(0)
    };
    (length - position_ms).max(0)
}

/// Compute the offsets and the sums of the queue.
pub fn compute(input: ScheduleInput<'_>) -> Schedule {
    let rows = input.ids.len().min(input.durations.len());
    let duration = |row: usize| input.durations[row].max(0);
    let total_ms: i64 = (0..rows).map(duration).sum();
    let lengths_complete = (0..rows).all(|row| duration(row) > 0);
    let mut start_offsets = vec![-1_i64; rows];
    if let Some(current) = input.current.filter(|row| *row < rows) {
        start_offsets[current] = 0;
    }
    let rows_by_id: HashMap<u64, usize> = input
        .ids
        .iter()
        .take(rows)
        .enumerate()
        .map(|(row, id)| (*id, row))
        .collect();
    let mut remaining_ms = input.current_remaining_ms.max(0);
    for id in input.upcoming {
        let Some(&row) = rows_by_id.get(id) else {
            continue;
        };
        if start_offsets[row] < 0 {
            start_offsets[row] = remaining_ms;
        }
        remaining_ms += duration(row);
    }
    Schedule {
        start_offsets,
        total_ms,
        remaining_ms,
        lengths_complete,
    }
}

/// The start text of an offset: empty for -1, "now" for 0, else the clock time.
pub fn start_kind(offset_ms: i64) -> StartKind {
    match offset_ms {
        offset if offset < 0 => StartKind::Empty,
        0 => StartKind::Now,
        offset => StartKind::Clock(offset),
    }
}

/// A duration as "H:MM:SS" with the hours not padded. A length with an unknown part gets a "+" at the end (the caller adds it).
pub fn format_long(duration_ms: i64) -> String {
    let seconds = duration_ms.max(0) / 1000;
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        (seconds / 60) % 60,
        seconds % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(
        ids: &[u64],
        durations: &[i64],
        current: Option<usize>,
        upcoming: &[u64],
        remaining: i64,
    ) -> Schedule {
        compute(ScheduleInput {
            ids,
            durations,
            current,
            upcoming,
            current_remaining_ms: remaining,
        })
    }

    #[test]
    fn the_schedule_counts_the_rest_from_the_position() {
        // The songs of 200 s, 180 s and 60 s. The first song plays, at its start.
        let schedule = run(
            &[1, 2, 3],
            &[200_000, 180_000, 60_000],
            Some(0),
            &[2, 3],
            200_000,
        );
        assert_eq!(schedule.total_ms, 440_000);
        assert_eq!(schedule.remaining_ms, 440_000);
        assert!(schedule.lengths_complete);
        assert_eq!(schedule.start_offsets, [0, 200_000, 380_000]);
    }

    #[test]
    fn the_songs_before_the_current_song_do_not_play_again() {
        // The second song is current, with 60 s left of it.
        let schedule = run(
            &[1, 2, 3],
            &[200_000, 180_000, 60_000],
            Some(1),
            &[3],
            60_000,
        );
        assert_eq!(schedule.remaining_ms, 120_000);
        assert_eq!(schedule.start_offsets, [-1, 0, 60_000]);
        assert_eq!(start_kind(schedule.start_offsets[0]), StartKind::Empty);
    }

    #[test]
    fn rows_outside_the_queue_have_no_offset() {
        let schedule = run(&[1, 2], &[60_000, 60_000], Some(0), &[2], 60_000);
        assert_eq!(schedule.start_offsets.get(7), None);
        assert_eq!(start_kind(-1), StartKind::Empty);
        assert_eq!(start_kind(0), StartKind::Now);
        assert_eq!(start_kind(5), StartKind::Clock(5));
    }

    #[test]
    fn the_play_order_of_a_shuffle_gives_the_offsets() {
        // The shuffle plays row 3 first, then row 1, then row 2.
        let durations = [10_000, 20_000, 40_000, 80_000];
        let schedule = run(
            &[10, 11, 12, 13],
            &durations,
            Some(0),
            &[13, 11, 12],
            10_000,
        );
        assert_eq!(schedule.start_offsets[3], 10_000);
        assert_eq!(schedule.start_offsets[1], 90_000);
        assert_eq!(schedule.start_offsets[2], 110_000);
        assert_eq!(schedule.remaining_ms, 10_000 + 80_000 + 20_000 + 40_000);
    }

    #[test]
    fn a_song_without_length_makes_the_sums_lower_limits() {
        let schedule = run(&[1, 2], &[60_000, 0], Some(0), &[2], 60_000);
        assert!(!schedule.lengths_complete);
        assert_eq!(schedule.total_ms, 60_000);
        assert_eq!(schedule.remaining_ms, 60_000);
    }

    #[test]
    fn an_empty_queue_has_no_offsets() {
        let schedule = run(&[], &[], None, &[], 0);
        assert!(schedule.start_offsets.is_empty());
        assert_eq!(schedule.total_ms, 0);
        assert!(schedule.lengths_complete);
    }

    #[test]
    fn the_remaining_time_of_the_current_song_uses_the_player_first() {
        assert_eq!(current_remaining_ms(120_000, 200_000, 30_000), 90_000);
        // Before the player knows the length, the record gives it.
        assert_eq!(current_remaining_ms(0, 200_000, 30_000), 170_000);
        // A position past the end is not negative.
        assert_eq!(current_remaining_ms(0, 10_000, 30_000), 0);
    }

    #[test]
    fn the_long_format_has_hours_without_padding() {
        assert_eq!(format_long(0), "0:00:00");
        assert_eq!(format_long(440_000), "0:07:20");
        assert_eq!(format_long(3_725_000), "1:02:05");
        assert_eq!(format_long(-5), "0:00:00");
    }
}
