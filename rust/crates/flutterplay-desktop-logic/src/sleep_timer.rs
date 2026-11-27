//! The rules of `SleepTimer` (the sleep timer of the playback) that need no Qt. It is the Rust port of the rules of the C++ class
//! `SleepTimer` (`src/ui/glue/sleeptimer.cpp`). The core runs the timer. The object shows the state that the core sends.
//!
//! The texts that a user reads are translated in the shim `src/ui/shim/sleeptimer.cpp`. This module gives the numbers and the
//! kind of each text.

use flutterplay_core::{SleepTimerMode, SleepTimerState};

/// The time that is left as "m:ss", or as "h:mm:ss" from one hour. Empty when no time timer runs.
pub fn remaining_text(state: &SleepTimerState) -> String {
    if state.mode != SleepTimerMode::Time {
        return String::new();
    }
    let seconds = state.remaining_seconds;
    let hours = seconds / 3600;
    let minutes = (seconds / 60) % 60;
    let rest = seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{rest:02}")
    } else {
        format!("{minutes}:{rest:02}")
    }
}

/// A short form of the time that is left, for a small badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Badge {
    /// Hours and minutes, for example "1h05". The minutes are rounded up.
    HoursAndMinutes { hours: i32, minutes: i32 },
    /// Whole minutes, rounded up, for example "23m".
    Minutes(i32),
    /// Seconds, for example "45s".
    Seconds(i32),
}

/// The badge of the time that is left. None when no time timer runs.
pub fn badge(state: &SleepTimerState) -> Option<Badge> {
    if state.mode != SleepTimerMode::Time {
        return None;
    }
    let seconds = state.remaining_seconds;
    Some(if seconds >= 3600 {
        let minutes = (seconds % 3600 + 59) / 60;
        Badge::HoursAndMinutes {
            hours: seconds / 3600 + minutes / 60,
            minutes: minutes % 60,
        }
    } else if seconds >= 60 {
        Badge::Minutes((seconds + 59) / 60)
    } else {
        Badge::Seconds(seconds)
    })
}

/// What the timer waits for. It is the kind of the status line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// No timer runs. The status line is empty.
    Off,
    /// A time timer runs. The text is the time that is left.
    TimeLeft(String),
    EndOfSong,
    EndOfAlbum,
    EndOfQueue,
}

/// The status of the timer.
pub fn status(state: &SleepTimerState) -> Status {
    match state.mode {
        SleepTimerMode::Off => Status::Off,
        SleepTimerMode::Time => Status::TimeLeft(remaining_text(state)),
        SleepTimerMode::EndOfSong => Status::EndOfSong,
        SleepTimerMode::EndOfAlbum => Status::EndOfAlbum,
        SleepTimerMode::EndOfQueue => Status::EndOfQueue,
    }
}

/// True when the mode waits for the end of a song, of an album, or of the queue. Only these modes start with `startAtEnd`.
pub fn starts_at_end(mode: SleepTimerMode) -> bool {
    matches!(
        mode,
        SleepTimerMode::EndOfSong | SleepTimerMode::EndOfAlbum | SleepTimerMode::EndOfQueue
    )
}

#[cfg(test)]
mod tests {
    use super::{Badge, Status, badge, remaining_text, starts_at_end, status};
    use flutterplay_core::{SleepTimerMode, SleepTimerState};

    fn state(mode: SleepTimerMode, remaining_seconds: i32) -> SleepTimerState {
        SleepTimerState {
            mode,
            remaining_seconds,
            fading: false,
            last_minutes: 30,
            time_available: true,
            end_available: true,
        }
    }

    #[test]
    fn the_remaining_time_has_minutes_and_seconds_and_hours_from_one_hour() {
        assert_eq!(
            remaining_text(&state(SleepTimerMode::Time, 3900)),
            "1:05:00"
        );
        assert_eq!(remaining_text(&state(SleepTimerMode::Time, 3599)), "59:59");
        assert_eq!(remaining_text(&state(SleepTimerMode::Time, 90)), "1:30");
        assert_eq!(remaining_text(&state(SleepTimerMode::Time, 45)), "0:45");
        assert_eq!(remaining_text(&state(SleepTimerMode::Time, 0)), "0:00");
    }

    #[test]
    fn the_remaining_time_is_empty_for_the_modes_at_the_end() {
        assert_eq!(remaining_text(&state(SleepTimerMode::Off, 0)), "");
        assert_eq!(remaining_text(&state(SleepTimerMode::EndOfSong, 0)), "");
        assert_eq!(remaining_text(&state(SleepTimerMode::EndOfQueue, 0)), "");
    }

    #[test]
    fn the_badge_shows_hours_minutes_and_seconds() {
        assert_eq!(
            badge(&state(SleepTimerMode::Time, 3900)),
            Some(Badge::HoursAndMinutes {
                hours: 1,
                minutes: 5
            })
        );
        assert_eq!(
            badge(&state(SleepTimerMode::Time, 7170)),
            Some(Badge::HoursAndMinutes {
                hours: 2,
                minutes: 0
            })
        );
        assert_eq!(
            badge(&state(SleepTimerMode::Time, 90)),
            Some(Badge::Minutes(2))
        );
        assert_eq!(
            badge(&state(SleepTimerMode::Time, 60)),
            Some(Badge::Minutes(1))
        );
        assert_eq!(
            badge(&state(SleepTimerMode::Time, 45)),
            Some(Badge::Seconds(45))
        );
    }

    #[test]
    fn the_badge_is_empty_for_the_modes_at_the_end() {
        assert_eq!(badge(&state(SleepTimerMode::Off, 0)), None);
        assert_eq!(badge(&state(SleepTimerMode::EndOfAlbum, 0)), None);
    }

    #[test]
    fn the_status_names_the_wait() {
        assert_eq!(status(&state(SleepTimerMode::Off, 0)), Status::Off);
        assert_eq!(
            status(&state(SleepTimerMode::Time, 65)),
            Status::TimeLeft("1:05".to_owned())
        );
        assert_eq!(
            status(&state(SleepTimerMode::EndOfSong, 0)),
            Status::EndOfSong
        );
        assert_eq!(
            status(&state(SleepTimerMode::EndOfAlbum, 0)),
            Status::EndOfAlbum
        );
        assert_eq!(
            status(&state(SleepTimerMode::EndOfQueue, 0)),
            Status::EndOfQueue
        );
    }

    #[test]
    fn only_the_three_end_modes_start_at_the_end() {
        assert!(starts_at_end(SleepTimerMode::EndOfSong));
        assert!(starts_at_end(SleepTimerMode::EndOfAlbum));
        assert!(starts_at_end(SleepTimerMode::EndOfQueue));
        assert!(!starts_at_end(SleepTimerMode::Off));
        assert!(!starts_at_end(SleepTimerMode::Time));
    }
}
