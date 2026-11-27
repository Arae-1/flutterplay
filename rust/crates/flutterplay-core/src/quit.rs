// SPDX-License-Identifier: GPL-3.0-or-later
//! The end of the program. It matches `Playback::shutdown` and `Scrobbler::shutdown` of the C++ code.
//!
//! The end has two steps, in this order.
//! (1) The queue sync writes the queue at once. The core waits for the write.
//! (2) The write queue stops its retries and its new sends. The core waits for the plays that are in flight.
//! Each wait ends after `QUIT_WAIT`. The actor cannot block, because the answers come in its own channel.
//! `QuitWait` is the state of the waits.

use std::time::Duration;

use tokio::sync::oneshot;

/// The longest time of each wait.
pub(crate) const QUIT_WAIT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QuitStage {
    /// The core waits for the write of the play queue.
    Queue,
    /// The core waits for the plays that the write queue has sent and not settled.
    Scrobbles,
}

/// What the actor does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QuitStep {
    /// Wait for the next message. `start_timer` is true when the actor must start the time limit of this wait.
    Wait {
        start_timer: bool,
    },
    /// The wait for the queue is over. The actor closes the write queue and asks again.
    CloseWrites,
    Done,
}

pub(crate) struct QuitWait {
    stage: QuitStage,
    timer_started: bool,
    exit_on_done: bool,
    waiters: Vec<oneshot::Sender<()>>,
}

impl QuitWait {
    pub(crate) fn new(done: oneshot::Sender<()>) -> Self {
        Self {
            stage: QuitStage::Queue,
            timer_started: false,
            exit_on_done: true,
            waiters: vec![done],
        }
    }

    /// A second call of the user waits for the same end.
    pub(crate) fn add_waiter(&mut self, done: oneshot::Sender<()>) {
        self.waiters.push(done);
    }

    /// Ensure the actor exits once the current quit sequence completes.
    pub(crate) fn mark_exit(&mut self) {
        self.exit_on_done = true;
    }

    /// Whether the actor exits when `QuitStep::Done` is reached.
    pub(crate) fn exit_on_done(&self) -> bool {
        self.exit_on_done
    }

    #[cfg(test)]
    pub(crate) fn stage(&self) -> QuitStage {
        self.stage
    }

    /// Decide the next step. `timed_out` is true when the time limit of the current wait has passed.
    pub(crate) fn step(
        &mut self,
        queue_saving: bool,
        scrobbles_in_flight: i32,
        timed_out: bool,
    ) -> QuitStep {
        let waiting = match self.stage {
            QuitStage::Queue => queue_saving,
            QuitStage::Scrobbles => scrobbles_in_flight > 0,
        };
        if waiting && !timed_out {
            let start_timer = !self.timer_started;
            self.timer_started = true;
            return QuitStep::Wait { start_timer };
        }
        match self.stage {
            QuitStage::Queue => {
                self.stage = QuitStage::Scrobbles;
                self.timer_started = false;
                QuitStep::CloseWrites
            }
            QuitStage::Scrobbles => QuitStep::Done,
        }
    }

    /// A wait for the plays in flight only. The queue of the play is not written (`Core::wait_for_scrobbles`).
    pub(crate) fn for_scrobbles(done: oneshot::Sender<()>) -> Self {
        Self {
            stage: QuitStage::Scrobbles,
            timer_started: false,
            exit_on_done: false,
            waiters: vec![done],
        }
    }

    /// Extract the waiting callers, so that the core notifies them after the cleanup completes.
    pub(crate) fn into_waiters(self) -> Vec<oneshot::Sender<()>> {
        self.waiters
    }

    /// Tell all callers that the end is ready.
    pub(crate) fn finish(self) {
        for waiter in self.waiters {
            let _ = waiter.send(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait() -> (QuitWait, oneshot::Receiver<()>) {
        let (sender, receiver) = oneshot::channel();
        (QuitWait::new(sender), receiver)
    }

    #[test]
    fn a_wait_for_the_scrobbles_starts_at_the_scrobbles_stage() {
        let (sender, mut done) = oneshot::channel();
        let mut quit = QuitWait::for_scrobbles(sender);
        assert_eq!(quit.stage(), QuitStage::Scrobbles);
        // The queue of the play is not waited for, even while it saves.
        assert_eq!(
            quit.step(true, 1, false),
            QuitStep::Wait { start_timer: true }
        );
        assert_eq!(quit.step(true, 0, false), QuitStep::Done);
        quit.finish();
        assert_eq!(done.try_recv(), Ok(()));
    }

    #[test]
    fn nothing_to_wait_for_ends_at_once() {
        let (mut quit, mut done) = wait();
        assert_eq!(quit.step(false, 0, false), QuitStep::CloseWrites);
        assert_eq!(quit.stage(), QuitStage::Scrobbles);
        assert_eq!(quit.step(false, 0, false), QuitStep::Done);
        quit.finish();
        assert_eq!(done.try_recv(), Ok(()));
    }

    #[test]
    fn a_running_write_of_the_queue_is_awaited_and_the_timer_starts_once() {
        let (mut quit, _done) = wait();
        assert_eq!(
            quit.step(true, 0, false),
            QuitStep::Wait { start_timer: true }
        );
        assert_eq!(
            quit.step(true, 0, false),
            QuitStep::Wait { start_timer: false }
        );
        assert_eq!(quit.step(false, 0, false), QuitStep::CloseWrites);
    }

    #[test]
    fn the_time_limit_ends_the_wait_of_the_queue_and_each_stage_has_its_own_limit() {
        let (mut quit, _done) = wait();
        assert_eq!(
            quit.step(true, 1, false),
            QuitStep::Wait { start_timer: true }
        );
        assert_eq!(quit.step(true, 1, true), QuitStep::CloseWrites);
        // The plays in flight start their own wait with their own timer.
        assert_eq!(
            quit.step(false, 1, false),
            QuitStep::Wait { start_timer: true }
        );
        assert_eq!(quit.step(false, 1, true), QuitStep::Done);
    }

    #[test]
    fn plays_in_flight_are_awaited_until_they_settle() {
        let (mut quit, _done) = wait();
        assert_eq!(quit.step(false, 2, false), QuitStep::CloseWrites);
        assert_eq!(
            quit.step(false, 2, false),
            QuitStep::Wait { start_timer: true }
        );
        assert_eq!(
            quit.step(false, 1, false),
            QuitStep::Wait { start_timer: false }
        );
        assert_eq!(quit.step(false, 0, false), QuitStep::Done);
    }

    #[test]
    fn every_caller_hears_the_end() {
        let (mut quit, mut first) = wait();
        let (sender, mut second) = oneshot::channel();
        quit.add_waiter(sender);
        quit.finish();
        assert_eq!(first.try_recv(), Ok(()));
        assert_eq!(second.try_recv(), Ok(()));
    }
}
