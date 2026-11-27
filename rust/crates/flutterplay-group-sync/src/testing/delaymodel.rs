// SPDX-License-Identifier: GPL-3.0-or-later
//! Model of the delay of one direction of a network link (`delaymodel.*` of the C++ code).

use super::random::{Mt19937_64, UniformIntDistribution};

/// The values of the model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DelayConfig {
    pub delay_ns: i64,
    pub jitter_ns: i64,
    pub seed: u64,
}

/// Model of the delay of one direction of a network link, for the tests and the sync test tool.
/// Each message gets a fixed delay plus a random delay from 0 to the jitter value.
/// A message never arrives before an earlier message, like on a TCP connection.
#[derive(Clone, Debug)]
pub struct DelayModel {
    config: DelayConfig,
    random: Mt19937_64,
    last_arrival_ns: i64,
}

impl DelayModel {
    pub fn new(config: DelayConfig) -> Self {
        Self {
            config,
            random: Mt19937_64::new(config.seed),
            last_arrival_ns: 0,
        }
    }

    /// Return the time at which a message that is sent at `send_time_ns` arrives.
    pub fn arrival_time_ns(&mut self, send_time_ns: i64) -> i64 {
        let mut delay_ns = self.config.delay_ns;
        if self.config.jitter_ns > 0 {
            delay_ns +=
                UniformIntDistribution::new(0, self.config.jitter_ns).sample(&mut self.random);
        }
        self.last_arrival_ns = self.last_arrival_ns.max(send_time_ns + delay_ns);
        self.last_arrival_ns
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = 1_000_000;

    fn config(delay_ns: i64, jitter_ns: i64, seed: u64) -> DelayConfig {
        DelayConfig {
            delay_ns,
            jitter_ns,
            seed,
        }
    }

    #[test]
    fn fixed_delay_without_jitter() {
        let mut model = DelayModel::new(config(20 * MS, 0, 1));
        assert_eq!(model.arrival_time_ns(0), 20 * MS);
        assert_eq!(model.arrival_time_ns(100 * MS), 120 * MS);
    }

    #[test]
    fn jitter_stays_in_range() {
        let mut model = DelayModel::new(config(20 * MS, 5 * MS, 7));
        let mut minimum = 100 * MS;
        let mut maximum = 0;
        for i in 0..1000 {
            let send_time = i * 100 * MS;
            let delay = model.arrival_time_ns(send_time) - send_time;
            minimum = minimum.min(delay);
            maximum = maximum.max(delay);
        }
        assert!(minimum >= 20 * MS);
        assert!(maximum <= 25 * MS);
        // The values use most of the range.
        assert!(minimum < 21 * MS);
        assert!(maximum > 24 * MS);
    }

    #[test]
    fn messages_never_overtake() {
        let mut model = DelayModel::new(config(0, 50 * MS, 3));
        let mut last = 0;
        for i in 0..1000 {
            let arrival = model.arrival_time_ns(i * MS);
            assert!(arrival >= last);
            last = arrival;
        }
    }

    #[test]
    fn same_seed_gives_same_delays() {
        let mut first = DelayModel::new(config(10 * MS, 10 * MS, 42));
        let mut second = DelayModel::new(config(10 * MS, 10 * MS, 42));
        let mut other = DelayModel::new(config(10 * MS, 10 * MS, 43));
        let mut differs = false;
        for i in 0..20 {
            let send_time = i * 100 * MS;
            let a = first.arrival_time_ns(send_time);
            assert_eq!(second.arrival_time_ns(send_time), a);
            differs = differs || other.arrival_time_ns(send_time) != a;
        }
        assert!(differs);
    }

    /// The arrival times of the C++ code (`golden/gen_golden.cpp`): the same seeds give the same delays.
    #[test]
    fn the_arrival_times_equal_the_times_of_the_cpp_code() {
        let mut checked = 0;
        for line in include_str!("../../golden/golden.txt").lines() {
            let Some(rest) = line.strip_prefix("delay ") else {
                continue;
            };
            let numbers: Vec<i64> = rest.split(' ').map(|n| n.parse().unwrap()).collect();
            let mut model = DelayModel::new(config(numbers[0], numbers[1], numbers[2] as u64));
            for (i, expected) in numbers[3..].iter().enumerate() {
                assert_eq!(
                    model.arrival_time_ns(i as i64 * 100 * MS),
                    *expected,
                    "{line}"
                );
            }
            checked += 1;
        }
        assert_eq!(checked, 12);
    }
}
