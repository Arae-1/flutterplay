// SPDX-License-Identifier: GPL-3.0-or-later
//! Timers in virtual time. They run the `TimerCommand` values of the state machines with the rules of `QTimer`.

use crate::timer::TimerCommand;

#[derive(Clone, Debug)]
struct Entry<K> {
    key: K,
    deadline_ns: i64,
    interval_ns: i64,
    single_shot: bool,
    /// The order of the start. Timers with the same deadline end in this order.
    order: u64,
}

/// A set of timers. The key says which timer it is. The set has no clock: the caller gives the time.
#[derive(Clone, Debug)]
pub struct VirtualTimers<K: Copy + PartialEq> {
    entries: Vec<Entry<K>>,
    next_order: u64,
}

impl<K: Copy + PartialEq> Default for VirtualTimers<K> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            next_order: 0,
        }
    }
}

impl<K: Copy + PartialEq> VirtualTimers<K> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start a timer, or start it again when it runs.
    pub fn start(&mut self, now_ns: i64, key: K, interval_ms: u64, single_shot: bool) {
        self.stop(key);
        let interval_ns = i64::try_from(interval_ms)
            .unwrap_or(i64::MAX)
            .saturating_mul(1_000_000);
        self.entries.push(Entry {
            key,
            deadline_ns: now_ns.saturating_add(interval_ns),
            interval_ns,
            single_shot,
            order: self.next_order,
        });
        self.next_order += 1;
    }

    pub fn stop(&mut self, key: K) {
        self.entries.retain(|entry| entry.key != key);
    }

    pub fn is_active(&self, key: K) -> bool {
        self.entries.iter().any(|entry| entry.key == key)
    }

    /// Run a command of a state machine. `key` makes the key of the timer from the timer of the command.
    pub fn apply<T>(&mut self, now_ns: i64, key: impl Fn(T) -> K, command: TimerCommand<T>) {
        match command {
            TimerCommand::Start {
                timer,
                interval_ms,
                single_shot,
            } => self.start(now_ns, key(timer), interval_ms, single_shot),
            TimerCommand::Stop(timer) => self.stop(key(timer)),
        }
    }

    /// The time of the next timer.
    pub fn next_deadline_ns(&self) -> Option<i64> {
        self.entries.iter().map(|entry| entry.deadline_ns).min()
    }

    /// Take the next timer that ends at or before `limit_ns`. A timer that repeats goes on from its deadline. The
    /// result is the key and the deadline: the owner sets its clock to the deadline before it calls the machine.
    pub fn pop_due(&mut self, limit_ns: i64) -> Option<(K, i64)> {
        let index = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.deadline_ns <= limit_ns)
            .min_by_key(|(_, entry)| (entry.deadline_ns, entry.order))
            .map(|(index, _)| index)?;
        let deadline_ns = self.entries[index].deadline_ns;
        let key = self.entries[index].key;
        if self.entries[index].single_shot {
            self.entries.remove(index);
        } else {
            let order = self.next_order;
            self.next_order += 1;
            let entry = &mut self.entries[index];
            entry.deadline_ns = deadline_ns.saturating_add(entry.interval_ns);
            entry.order = order;
        }
        Some((key, deadline_ns))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_shot_timer_ends_once() {
        let mut timers = VirtualTimers::new();
        timers.start(0, 1, 10, true);
        assert_eq!(timers.next_deadline_ns(), Some(10_000_000));
        assert_eq!(timers.pop_due(9_999_999), None);
        assert_eq!(timers.pop_due(10_000_000), Some((1, 10_000_000)));
        assert_eq!(timers.pop_due(1_000_000_000), None);
    }

    #[test]
    fn a_repeating_timer_goes_on_and_a_new_start_restarts_it() {
        let mut timers = VirtualTimers::new();
        timers.start(0, 1, 10, false);
        assert_eq!(timers.pop_due(25_000_000), Some((1, 10_000_000)));
        assert_eq!(timers.pop_due(25_000_000), Some((1, 20_000_000)));
        assert_eq!(timers.pop_due(25_000_000), None);
        timers.start(25_000_000, 1, 100, false);
        assert_eq!(timers.next_deadline_ns(), Some(125_000_000));
        timers.stop(1);
        assert!(!timers.is_active(1));
    }

    #[test]
    fn timers_with_the_same_deadline_end_in_the_order_of_the_start() {
        let mut timers = VirtualTimers::new();
        timers.start(0, 2, 10, true);
        timers.start(0, 1, 10, true);
        assert_eq!(timers.pop_due(10_000_000), Some((2, 10_000_000)));
        assert_eq!(timers.pop_due(10_000_000), Some((1, 10_000_000)));
    }
}
