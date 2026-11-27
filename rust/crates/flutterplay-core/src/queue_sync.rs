// SPDX-License-Identifier: GPL-3.0-or-later
//! The timers of the play queue sync. The state machine of `flutterplay_queue` only names them. The actor starts them here.

use std::time::Duration;

use flutterplay_queue::SyncTimer;
use tokio::runtime::Handle;
use tokio::task::JoinHandle;

#[derive(Default)]
struct Slot {
    /// Changes at each start and stop. A tick of an old start does nothing.
    generation: u64,
    task: Option<JoinHandle<()>>,
}

#[derive(Default)]
pub(crate) struct SyncTimers {
    save: Slot,
    position: Slot,
}

impl SyncTimers {
    fn slot(&mut self, timer: SyncTimer) -> &mut Slot {
        match timer {
            SyncTimer::Save => &mut self.save,
            SyncTimer::Position => &mut self.position,
        }
    }

    /// Start a timer again. `tick` gets the generation of this start. A single-shot timer ticks once.
    pub(crate) fn start(
        &mut self,
        handle: &Handle,
        timer: SyncTimer,
        interval: Duration,
        single_shot: bool,
        tick: impl Fn(u64) + Send + 'static,
    ) {
        self.stop(timer);
        let slot = self.slot(timer);
        let generation = slot.generation;
        slot.task = Some(handle.spawn(async move {
            loop {
                tokio::time::sleep(interval).await;
                tick(generation);
                if single_shot {
                    return;
                }
            }
        }));
    }

    pub(crate) fn stop(&mut self, timer: SyncTimer) {
        let slot = self.slot(timer);
        slot.generation += 1;
        if let Some(task) = slot.task.take() {
            task.abort();
        }
    }

    pub(crate) fn stop_all(&mut self) {
        self.stop(SyncTimer::Save);
        self.stop(SyncTimer::Position);
    }

    /// True when the tick comes from the last start of the timer.
    pub(crate) fn is_current(&mut self, timer: SyncTimer, generation: u64) -> bool {
        self.slot(timer).generation == generation
    }
}
