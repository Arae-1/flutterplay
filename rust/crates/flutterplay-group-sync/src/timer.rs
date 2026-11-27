// SPDX-License-Identifier: GPL-3.0-or-later
//! The timer commands of the state machines.

/// The state machines have no timer of their own. A machine gives a command in its output.
/// The owner runs the timer with the rules of `QTimer`.
/// `Start` starts the timer, or starts it again when it runs. The interval counts from the time of the command.
/// A timer that is not single shot repeats with the interval.
/// When the timer ends, the owner calls `on_timer` of the machine.
/// `Stop` ends the timer. A timer event that is still on its way shall not reach the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerCommand<T> {
    Start {
        timer: T,
        interval_ms: u64,
        single_shot: bool,
    },
    Stop(T),
}

/// The longest interval of a timer: `QTimer` has an `int` for the milliseconds.
const LONGEST_INTERVAL_MS: i64 = i32::MAX as i64;

/// A `Start` command for the interval in milliseconds.
/// A negative interval gives a `Stop`, because `QTimer` does not start a timer with a negative interval.
/// An interval above the longest interval is cut to it.
pub(crate) fn start_command<T>(timer: T, interval_ms: i64, single_shot: bool) -> TimerCommand<T> {
    if interval_ms < 0 {
        return TimerCommand::Stop(timer);
    }
    TimerCommand::Start {
        timer,
        interval_ms: interval_ms.min(LONGEST_INTERVAL_MS) as u64,
        single_shot,
    }
}
