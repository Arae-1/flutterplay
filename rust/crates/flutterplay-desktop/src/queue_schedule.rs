//! `QueueSchedule`, the times of the play queue: the length of each song, the time that is left, and the clock time at which each
//! song starts. It is the Rust port of the C++ class `QueueSchedule` (`src/ui/glue/queueschedule.h`). The rules are in
//! `flutterplay_desktop_logic::queue_schedule`; the clock and the texts with the locale are in `src/ui/shim/queueschedule.cpp`.
//!
//! The object keeps its own copy of the queue. It takes the queue, the player, and the play order from the core updates, in their
//! order. A timer ticks each second while the queue has songs, so the texts of the start times move with the clock (the revision
//! changes at each tick).
//!
//! NAMES. The C++ class `QueueSchedule` is still in the program, so this class is in the namespace `Flutterplay::Rust`. The class is
//! anonymous in QML (owned by the playback object as `schedule`).

use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use flutterplay_core::{ListDiff, Update};
use flutterplay_desktop_logic::backend::format_duration;
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::queue_schedule::{
    Schedule, ScheduleInput, StartKind, compute, current_remaining_ms, format_long, start_kind,
};
use flutterplay_queue::QueueEntry;

use crate::qt_support::dispatcher::subscribe;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    // The clock and the texts of the object (src/ui/shim/queueschedule.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/queueschedule.h");
        #[rust_name = "now_epoch_ms"]
        fn queueNowEpochMs() -> i64;
        #[rust_name = "clock_text"]
        fn queueClockText(epoch_ms: i64) -> QString;
        #[rust_name = "now_text"]
        fn queueNowText() -> QString;
        #[rust_name = "widest_text"]
        fn queueWidestText() -> QString;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(i64, remaining_ms, READ = remaining_ms_value, NOTIFY = changed)]
        #[qproperty(i64, total_ms, READ = total_ms_value, NOTIFY = changed)]
        #[qproperty(bool, lengths_complete, READ = lengths_complete_value, NOTIFY = changed)]
        #[qproperty(QString, remaining_text, READ = remaining_text_value, NOTIFY = changed)]
        #[qproperty(QString, total_text, READ = total_text_value, NOTIFY = changed)]
        #[qproperty(i32, revision, READ = revision_value, NOTIFY = changed)]
        #[qproperty(i32, content_revision, READ = content_revision_value, NOTIFY = content_changed)]
        #[qproperty(QString, widest_text, READ = widest_text_value, CONSTANT)]
        type QueueSchedule = super::QueueScheduleRust;

        #[qsignal]
        fn changed(self: Pin<&mut QueueSchedule>);
        #[qsignal]
        fn content_changed(self: Pin<&mut QueueSchedule>);

        /// The text of the length of the song in a row ("m:ss"), or an empty text when the length is not known.
        #[qinvokable]
        fn length_text(self: &QueueSchedule, row: i32) -> QString;
        /// The time until the song in a row starts, in milliseconds. 0 for the current song. -1 for a song that does not play again.
        #[qinvokable]
        fn start_offset_ms(self: &QueueSchedule, row: i32) -> i64;
        /// The clock time at which the song in a row starts. "now" for the current song. An empty text for a song that does not play again.
        #[qinvokable]
        fn start_text(self: &QueueSchedule, row: i32) -> QString;

        fn remaining_ms_value(self: &QueueSchedule) -> i64;
        fn total_ms_value(self: &QueueSchedule) -> i64;
        fn lengths_complete_value(self: &QueueSchedule) -> bool;
        fn remaining_text_value(self: &QueueSchedule) -> QString;
        fn total_text_value(self: &QueueSchedule) -> QString;
        fn revision_value(self: &QueueSchedule) -> i32;
        fn content_revision_value(self: &QueueSchedule) -> i32;
        fn widest_text_value(self: &QueueSchedule) -> QString;

        /// Use this time as the current time, in milliseconds since the epoch. For the tests of the object. A negative value
        /// takes the clock of the system again.
        fn set_clock_ms(self: Pin<&mut QueueSchedule>, epoch_ms: i64);
        /// Compute the texts again now. The timer does the same each second.
        fn tick(self: Pin<&mut QueueSchedule>);
    }

    impl cxx_qt::Threading for QueueSchedule {}
    impl cxx_qt::Initialize for QueueSchedule {}
}

pub use ffi::QueueSchedule;

/// The updates that the object takes: the queue, the player, and the play order.
#[derive(Debug, Clone, PartialEq)]
enum ScheduleFeed {
    Queue(Box<ListDiff<QueueEntry>>),
    Player(PlayerFacts),
    Order(Vec<u64>),
}

/// The values of the player that the times need.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct PlayerFacts {
    /// The length of the stream, or 0 before the player knows it.
    duration_ms: i64,
    position_ms: i64,
    queue_index: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct ScheduleDelta(Vec<ScheduleFeed>);

impl Delta for ScheduleDelta {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

fn schedule_delta(update: &Update) -> Option<ScheduleDelta> {
    let feed = match update {
        Update::Queue(diff) => ScheduleFeed::Queue(Box::new(diff.clone())),
        Update::QueueOrder(order) => ScheduleFeed::Order(order.clone()),
        Update::Player(state) => ScheduleFeed::Player(PlayerFacts {
            duration_ms: state.duration_ms,
            position_ms: state.position_ms,
            queue_index: state.queue_index,
        }),
        _ => return None,
    };
    Some(ScheduleDelta(vec![feed]))
}

/// The state of the object.
#[derive(Default)]
pub struct QueueScheduleRust {
    /// The songs of the queue, in the order of the rows.
    entries: Vec<QueueEntry>,
    player: PlayerFacts,
    /// The ids of the songs after the current song, in the play order.
    upcoming: Vec<u64>,
    schedule: Schedule,
    /// The test clock. None takes the clock of the system.
    clock_ms: Option<i64>,
    revision: i32,
    content_revision: i32,
    /// Set when the timer must stop (the queue is empty, or the object ends).
    ticker_stop: Option<Arc<AtomicBool>>,
    registration: Option<Registration>,
}

impl Drop for QueueScheduleRust {
    fn drop(&mut self) {
        self.stop_ticker();
    }
}

/// A text with a "+" at the end when a length is not known.
fn with_plus(text: String, complete: bool) -> String {
    if complete { text } else { format!("{text}+") }
}

impl QueueScheduleRust {
    fn stop_ticker(&mut self) {
        if let Some(stop) = self.ticker_stop.take() {
            stop.store(true, Ordering::SeqCst);
        }
    }
}

impl cxx_qt::Initialize for QueueSchedule {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(self.qt_thread(), schedule_delta, Self::apply_feeds);
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
        self.update();
    }
}

impl QueueSchedule {
    /// Apply the updates of the core, in their order. The function computes the texts once for the batch.
    fn apply_feeds(mut self: Pin<&mut Self>, delta: ScheduleDelta) {
        let mut content_changed = false;
        for feed in delta.0 {
            let state = self.as_mut().rust_mut().get_mut();
            match feed {
                ScheduleFeed::Queue(diff) => {
                    diff.apply(&mut state.entries);
                    state.content_revision += 1;
                    content_changed = true;
                }
                ScheduleFeed::Player(facts) => state.player = facts,
                ScheduleFeed::Order(order) => state.upcoming = order,
            }
        }
        if content_changed {
            self.as_mut().content_changed();
        }
        self.update();
    }

    /// Compute the times again, and tell the views. The timer runs while the queue has songs.
    fn update(mut self: Pin<&mut Self>) {
        let schedule = {
            let state = self.rust();
            let ids: Vec<u64> = state.entries.iter().map(|entry| entry.id).collect();
            let durations: Vec<i64> = state
                .entries
                .iter()
                .map(|entry| entry.song.duration_ms.max(0))
                .collect();
            let current = state
                .player
                .queue_index
                .filter(|row| *row < durations.len());
            let current_remaining = match current {
                Some(row) => current_remaining_ms(
                    state.player.duration_ms,
                    durations[row],
                    state.player.position_ms,
                ),
                None => 0,
            };
            compute(ScheduleInput {
                ids: &ids,
                durations: &durations,
                current,
                upcoming: &state.upcoming,
                current_remaining_ms: current_remaining,
            })
        };
        let has_songs = !self.as_ref().rust().entries.is_empty();
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.schedule = schedule;
            state.revision += 1;
        }
        self.as_mut().sync_ticker(has_songs);
        self.as_mut().changed();
    }

    /// Start the timer while the queue has songs, and stop it when the queue is empty.
    fn sync_ticker(mut self: Pin<&mut Self>, has_songs: bool) {
        let running = self.as_ref().rust().ticker_stop.is_some();
        if !has_songs {
            self.as_mut().rust_mut().get_mut().stop_ticker();
            return;
        }
        if running {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.as_mut().rust_mut().get_mut().ticker_stop = Some(Arc::clone(&stop));
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_secs(1));
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                if thread.queue(|object| object.tick()).is_err() {
                    break;
                }
            }
        });
    }

    fn tick(self: Pin<&mut Self>) {
        self.update();
    }

    fn set_clock_ms(mut self: Pin<&mut Self>, epoch_ms: i64) {
        self.as_mut().rust_mut().get_mut().clock_ms = (epoch_ms >= 0).then_some(epoch_ms);
        self.update();
    }

    fn now_ms(&self) -> i64 {
        self.rust().clock_ms.unwrap_or_else(ffi::now_epoch_ms)
    }

    fn remaining_ms_value(&self) -> i64 {
        self.rust().schedule.remaining_ms
    }

    fn total_ms_value(&self) -> i64 {
        self.rust().schedule.total_ms
    }

    fn lengths_complete_value(&self) -> bool {
        self.rust().schedule.lengths_complete
    }

    fn remaining_text_value(&self) -> QString {
        let state = self.rust();
        let text = with_plus(
            format_long(state.schedule.remaining_ms),
            state.schedule.lengths_complete,
        );
        QString::from(text.as_str())
    }

    fn total_text_value(&self) -> QString {
        let state = self.rust();
        let text = with_plus(
            format_long(state.schedule.total_ms),
            state.schedule.lengths_complete,
        );
        QString::from(text.as_str())
    }

    fn revision_value(&self) -> i32 {
        self.rust().revision
    }

    fn content_revision_value(&self) -> i32 {
        self.rust().content_revision
    }

    fn widest_text_value(&self) -> QString {
        ffi::widest_text()
    }

    fn length_text(&self, row: i32) -> QString {
        let state = self.rust();
        let length = usize::try_from(row)
            .ok()
            .and_then(|row| state.entries.get(row))
            .map_or(0, |entry| entry.song.duration_ms.max(0));
        let text = if length > 0 {
            format_duration(length)
        } else {
            String::new()
        };
        QString::from(text.as_str())
    }

    fn start_offset_ms(&self, row: i32) -> i64 {
        usize::try_from(row)
            .ok()
            .and_then(|row| self.rust().schedule.start_offsets.get(row).copied())
            .unwrap_or(-1)
    }

    fn start_text(&self, row: i32) -> QString {
        let offset = self.start_offset_ms(row);
        match start_kind(offset) {
            StartKind::Empty => QString::default(),
            StartKind::Now => ffi::now_text(),
            StartKind::Clock(after) => ffi::clock_text(self.now_ms() + after),
        }
    }
}
