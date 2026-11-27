// SPDX-License-Identifier: GPL-3.0-or-later
//! Estimate of the offset between the clock of the host and the clock of a member (`clocksync.*` of the C++ code).
//!
//! The times come from the network, so any `i64` can arrive.
//! The arithmetic wraps, as the C++ code does on the tested platforms. The arithmetic never panics.

use std::collections::VecDeque;

use crate::stdsort;

/// One round trip of a ping and an answer, with the times of both clocks.
/// `t1` and `t4` are on the clock of the member. `t2` and `t3` are on the clock of the host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClockSample {
    pub t1: i64,
    pub t2: i64,
    pub t3: i64,
    pub t4: i64,
}

impl ClockSample {
    /// Time on the host clock minus time on the member clock, in nanoseconds (NTP method).
    pub fn offset_ns(&self) -> i64 {
        (self.t2.wrapping_sub(self.t1)).wrapping_add(self.t3.wrapping_sub(self.t4)) / 2
    }

    /// Time that the messages spent in the network, in nanoseconds.
    pub fn delay_ns(&self) -> i64 {
        (self.t4.wrapping_sub(self.t1)).wrapping_sub(self.t3.wrapping_sub(self.t2))
    }
}

/// The values of the estimator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClockSyncConfig {
    pub window_size: i32,
    /// The part of the samples with the lowest delay that the mean uses.
    pub keep_fraction: f64,
    /// The number of samples that make the estimate reliable.
    pub settle_count: i32,
    pub jump_limit_ns: i64,
    pub jump_confirmations: i32,
    /// The held samples shall be this close to each other.
    pub jump_agreement_ns: i64,
}

impl Default for ClockSyncConfig {
    fn default() -> Self {
        Self {
            window_size: 32,
            keep_fraction: 0.75,
            settle_count: 16,
            jump_limit_ns: 5_000_000,
            jump_confirmations: 3,
            jump_agreement_ns: 2_000_000,
        }
    }
}

/// Estimate of the offset between the clock of the host and the clock of the member.
///
/// The estimator keeps the latest samples.
/// The estimate is the mean offset of the samples with the lowest delay. The worst quarter is dropped.
/// The error of one sample is half of the difference of the two one-way delays.
/// This error has a mean of zero. So the mean of many samples is more exact than the best single sample.
/// The estimate is settled when the window has `settle_count` samples.
/// After that, a precise sample is held back when it is more than the jump limit away from the estimate.
/// A precise sample is one whose delay is not much larger than the best delay.
/// The estimate moves to the new value only when the last three held samples agree with each other.
#[derive(Clone, Debug, Default)]
pub struct ClockSyncEstimator {
    config: ClockSyncConfig,
    window: VecDeque<ClockSample>,
    held: VecDeque<ClockSample>,
    settled: bool,
    has_estimate: bool,
    offset_ns: i64,
    best_delay_ns: i64,
}

impl ClockSyncEstimator {
    pub fn new(config: ClockSyncConfig) -> Self {
        Self {
            config,
            ..Self::default()
        }
    }

    pub fn add_sample(&mut self, sample: ClockSample) {
        // A negative delay cannot happen with correct clocks. The sample is wrong.
        if sample.delay_ns() < 0 {
            return;
        }

        // A sample with a large delay can have a wrong offset, because of the network.
        // It cannot become the best sample while better samples are in the window.
        // So the jump check applies only to samples that are as good as the best.
        let precise = !self.has_estimate
            || sample.delay_ns() <= self.best_delay_ns.wrapping_add(self.config.jump_limit_ns);
        let near_estimate = u64::try_from(self.config.jump_limit_ns).is_ok_and(|limit| {
            sample
                .offset_ns()
                .wrapping_sub(self.offset_ns)
                .unsigned_abs()
                <= limit
        });
        if !self.settled || !precise || near_estimate {
            self.held.clear();
            self.accept_sample(sample);
            return;
        }

        self.held.push_back(sample);
        if self.held.len() as i64 > i64::from(self.config.jump_confirmations) {
            self.held.pop_front();
        }
        if self.held.len() as i64 == i64::from(self.config.jump_confirmations)
            && self.held_samples_agree()
        {
            // The clock of one side really jumped. Start again with the held samples.
            self.window = std::mem::take(&mut self.held);
            self.settled = false;
            self.update_estimate();
        }
    }

    /// True when the window was full once. The estimate is then reliable.
    pub fn is_settled(&self) -> bool {
        self.settled
    }

    pub fn has_estimate(&self) -> bool {
        self.has_estimate
    }

    /// Time on the host clock minus time on the member clock, in nanoseconds.
    pub fn offset_ns(&self) -> i64 {
        self.offset_ns
    }

    /// The delay of the sample that gave the best result, in nanoseconds.
    pub fn best_delay_ns(&self) -> i64 {
        self.best_delay_ns
    }

    pub fn host_to_local(&self, host_time_ns: i64) -> i64 {
        host_time_ns.wrapping_sub(self.offset_ns)
    }

    pub fn local_to_host(&self, local_time_ns: i64) -> i64 {
        local_time_ns.wrapping_add(self.offset_ns)
    }

    fn accept_sample(&mut self, sample: ClockSample) {
        self.window.push_back(sample);
        if self.window.len() as i64 > i64::from(self.config.window_size) {
            self.window.pop_front();
        }
        if self.window.len() as i64 >= i64::from(self.config.settle_count) {
            self.settled = true;
        }
        self.update_estimate();
    }

    fn held_samples_agree(&self) -> bool {
        let low = self.held.iter().map(ClockSample::offset_ns).min();
        let high = self.held.iter().map(ClockSample::offset_ns).max();
        match (low, high) {
            (Some(low), Some(high)) => high.wrapping_sub(low) <= self.config.jump_agreement_ns,
            _ => true,
        }
    }

    fn update_estimate(&mut self) {
        // The window is never empty here: `accept_sample` has just added a sample, and a jump gives the held samples.
        let samples: Vec<ClockSample> = self.window.iter().copied().collect();
        let delays: Vec<i64> = samples.iter().map(ClockSample::delay_ns).collect();
        let mut by_delay: Vec<usize> = (0..samples.len()).collect();
        stdsort::sort_by(&mut by_delay, |a, b| delays[*a] < delays[*b]);
        self.best_delay_ns = delays[by_delay[0]];

        let keep = ((samples.len() as f64 * self.config.keep_fraction + 0.5) as usize)
            .clamp(1, samples.len());
        let sum = by_delay[..keep].iter().fold(0i64, |sum, index| {
            sum.wrapping_add(samples[*index].offset_ns())
        });
        self.offset_ns = sum / keep as i64;
        self.has_estimate = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::random::{Mt19937_64, NormalDistribution, UniformRealDistribution};

    const MS: i64 = 1_000_000;

    /// A sample for a host clock that is `offset` ahead of the member clock.
    /// `to_host` and `to_member` are the delays of the two directions.
    fn make_sample(offset: i64, to_host: i64, to_member: i64) -> ClockSample {
        make_sample_at(offset, to_host, to_member, 1_000 * MS)
    }

    fn make_sample_at(offset: i64, to_host: i64, to_member: i64, t1: i64) -> ClockSample {
        let t2 = t1 + to_host + offset;
        let t3 = t2;
        let t4 = t3 - offset + to_member;
        ClockSample { t1, t2, t3, t4 }
    }

    /// Fill the estimator until it is settled, with samples of one offset and the delay 10 ms.
    fn settle(estimator: &mut ClockSyncEstimator, offset: i64) {
        for _ in 0..16 {
            estimator.add_sample(make_sample(offset, 5 * MS, 5 * MS));
        }
    }

    #[derive(Default, Debug, PartialEq)]
    struct ErrorStats {
        mean_ms: f64,
        p95_ms: f64,
        max_ms: f64,
    }

    /// Run the estimator over a link with the delay 80 ms plus a random jitter in each direction.
    /// A burst of 16 pings (50 ms apart) is followed by one ping every 2 s.
    /// The result is the error of the estimate when the burst is over and when all pings are done.
    /// The seeds are fixed. So the result is the same each time.
    fn simulate_link(
        true_offset: i64,
        normal_jitter: bool,
        seeds: u64,
    ) -> (ErrorStats, ErrorStats) {
        let mut burst_errors = Vec::new();
        let mut window_errors = Vec::new();
        for seed in 0..seeds {
            let mut random = Mt19937_64::new(seed);
            let uniform = UniformRealDistribution::new(-20.0, 20.0);
            let mut normal = NormalDistribution::new(0.0, 20.0);
            let mut delay = || {
                let jitter = if normal_jitter {
                    normal.sample(&mut random).clamp(-40.0, 40.0)
                } else {
                    uniform.sample(&mut random)
                };
                ((80.0 + jitter) * MS as f64) as i64
            };
            let mut samples = Vec::new();
            for i in 0..16 + 30 {
                let t1 = 1_000 * MS
                    + if i < 16 {
                        i * 50 * MS
                    } else {
                        750 * MS + (i - 15) * 2_000 * MS
                    };
                let t2 = t1 + delay() + true_offset;
                let t3 = t2;
                let t4 = t3 - true_offset + delay();
                samples.push(ClockSample { t1, t2, t3, t4 });
            }
            stdsort::sort_by(&mut samples, |a, b| a.t4 < b.t4);
            let mut estimator = ClockSyncEstimator::default();
            for (i, sample) in samples.iter().enumerate() {
                estimator.add_sample(*sample);
                if i == 15 {
                    burst_errors
                        .push(((estimator.offset_ns() - true_offset) as f64).abs() / MS as f64);
                }
            }
            window_errors.push(((estimator.offset_ns() - true_offset) as f64).abs() / MS as f64);
        }
        let stats = |errors: &mut Vec<f64>| {
            errors.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let sum: f64 = errors.iter().sum();
            ErrorStats {
                mean_ms: sum / errors.len() as f64,
                p95_ms: errors[errors.len() * 95 / 100],
                max_ms: *errors.last().unwrap(),
            }
        };
        (stats(&mut burst_errors), stats(&mut window_errors))
    }

    #[test]
    fn sample_math() {
        let sample = make_sample(1000 * MS, 10 * MS, 10 * MS);
        assert_eq!(sample.offset_ns(), 1000 * MS);
        assert_eq!(sample.delay_ns(), 20 * MS);
    }

    #[test]
    fn sample_math_ignores_host_processing_time() {
        let mut sample = make_sample(500 * MS, 10 * MS, 10 * MS);
        sample.t3 += 3 * MS; // the host waited 3 ms before it answered
        sample.t4 += 3 * MS;
        assert_eq!(sample.offset_ns(), 500 * MS);
        assert_eq!(sample.delay_ns(), 20 * MS);
    }

    #[test]
    fn asymmetric_delay_causes_half_the_difference_as_error() {
        let sample = make_sample(0, 30 * MS, 10 * MS);
        assert_eq!(sample.offset_ns(), 10 * MS);
    }

    #[test]
    fn has_no_estimate_at_first() {
        let estimator = ClockSyncEstimator::default();
        assert!(!estimator.has_estimate());
        assert!(!estimator.is_settled());
    }

    #[test]
    fn first_sample_gives_estimate() {
        let mut estimator = ClockSyncEstimator::default();
        estimator.add_sample(make_sample(-37_000 * MS, 5 * MS, 5 * MS));
        assert!(estimator.has_estimate());
        assert_eq!(estimator.offset_ns(), -37_000 * MS);
        assert_eq!(estimator.best_delay_ns(), 10 * MS);
    }

    #[test]
    fn settles_when_enough_samples_arrived() {
        let mut estimator = ClockSyncEstimator::default();
        for _ in 0..15 {
            estimator.add_sample(make_sample(100 * MS, 5 * MS, 5 * MS));
            assert!(!estimator.is_settled());
        }
        estimator.add_sample(make_sample(100 * MS, 5 * MS, 5 * MS));
        assert!(estimator.is_settled());
    }

    #[test]
    fn drops_samples_with_highest_delay() {
        let mut estimator = ClockSyncEstimator::default();
        // The sample with the delay 100 ms has a wrong offset. The others have the true offset.
        estimator.add_sample(make_sample(100 * MS, 5 * MS, 5 * MS));
        estimator.add_sample(make_sample(100 * MS, 90 * MS, 10 * MS));
        estimator.add_sample(make_sample(100 * MS, 5 * MS, 5 * MS));
        estimator.add_sample(make_sample(100 * MS, 5 * MS, 5 * MS));
        assert_eq!(estimator.offset_ns(), 100 * MS);
        assert_eq!(estimator.best_delay_ns(), 10 * MS);
    }

    #[test]
    fn averages_the_offsets_of_the_samples() {
        let mut estimator = ClockSyncEstimator::default();
        // The errors of the two samples are +4 ms and -4 ms. The mean has no error.
        estimator.add_sample(make_sample(100 * MS, 14 * MS, 6 * MS));
        estimator.add_sample(make_sample(100 * MS, 6 * MS, 14 * MS));
        assert_eq!(estimator.offset_ns(), 100 * MS);
    }

    #[test]
    fn moves_in_small_steps_after_settling() {
        let mut estimator = ClockSyncEstimator::default();
        settle(&mut estimator, 100 * MS);
        assert_eq!(estimator.offset_ns(), 100 * MS);

        // One sample, 3 ms away, changes the mean by less than 0.3 ms.
        estimator.add_sample(make_sample(103 * MS, 5 * MS, 5 * MS));
        assert!(estimator.offset_ns() > 100 * MS);
        assert!(estimator.offset_ns() < 100 * MS + 300_000);
    }

    #[test]
    fn holds_back_jump_until_three_samples_agree() {
        let mut estimator = ClockSyncEstimator::default();
        settle(&mut estimator, 100 * MS);

        estimator.add_sample(make_sample(200 * MS, 5 * MS, 5 * MS));
        estimator.add_sample(make_sample(200 * MS, 5 * MS, 5 * MS));
        assert_eq!(estimator.offset_ns(), 100 * MS);
        assert!(estimator.is_settled());

        estimator.add_sample(make_sample(200 * MS, 5 * MS, 5 * MS));
        assert_eq!(estimator.offset_ns(), 200 * MS);
        assert!(!estimator.is_settled());
    }

    #[test]
    fn ignores_jump_when_samples_disagree() {
        let mut estimator = ClockSyncEstimator::default();
        settle(&mut estimator, 100 * MS);
        for i in 0..12 {
            // Deviant values that are 10 ms apart from each other.
            estimator.add_sample(make_sample(200 * MS + (i % 2) * 10 * MS, 5 * MS, 5 * MS));
        }
        assert_eq!(estimator.offset_ns(), 100 * MS);
    }

    #[test]
    fn normal_sample_clears_held_samples() {
        let mut estimator = ClockSyncEstimator::default();
        settle(&mut estimator, 100 * MS);
        estimator.add_sample(make_sample(200 * MS, 5 * MS, 5 * MS));
        estimator.add_sample(make_sample(200 * MS, 5 * MS, 5 * MS));
        estimator.add_sample(make_sample(100 * MS, 5 * MS, 5 * MS)); // back to normal
        estimator.add_sample(make_sample(200 * MS, 5 * MS, 5 * MS));
        estimator.add_sample(make_sample(200 * MS, 5 * MS, 5 * MS));
        assert_eq!(estimator.offset_ns(), 100 * MS);
    }

    #[test]
    fn sample_with_large_delay_is_not_held_back() {
        let mut estimator = ClockSyncEstimator::default();
        settle(&mut estimator, 100 * MS);
        // The delay is 200 ms. The offset is far off, but the sample cannot win against the others.
        estimator.add_sample(make_sample(100 * MS, 190 * MS, 10 * MS));
        assert_eq!(estimator.offset_ns(), 100 * MS);
        assert!(estimator.is_settled());
    }

    #[test]
    fn every_sample_counts_before_settling() {
        let mut estimator = ClockSyncEstimator::default();
        // Big jitter at the start: offsets differ by more than the jump limit.
        estimator.add_sample(make_sample(0, 40 * MS, 2 * MS));
        estimator.add_sample(make_sample(0, 2 * MS, 40 * MS));
        for _ in 0..14 {
            estimator.add_sample(make_sample(0, 3 * MS, 3 * MS));
        }
        assert!(estimator.is_settled());
        assert_eq!(estimator.offset_ns(), 0);
    }

    #[test]
    fn error_on_jittery_link_stays_small() {
        // The rows of the data table of the C++ test.
        let rows = [
            ("uniform, offset 0", 0, false),
            ("uniform, offset 5 s", 5_000 * MS, false),
            ("normal, offset 0", 0, true),
            ("normal, offset 5 s", 5_000 * MS, true),
        ];
        for (name, true_offset, normal_jitter) in rows {
            let (burst, window) = simulate_link(true_offset, normal_jitter, 500);
            eprintln!(
                "{name}: after the burst: mean {:.2} ms, p95 {:.2} ms, max {:.2} ms",
                burst.mean_ms, burst.p95_ms, burst.max_ms
            );
            eprintln!(
                "{name}: after the window: mean {:.2} ms, p95 {:.2} ms, max {:.2} ms",
                window.mean_ms, window.p95_ms, window.max_ms
            );
            // The budget of the whole sync is 20 ms.
            assert!(burst.p95_ms < 9.0, "{name}");
            assert!(burst.max_ms < 18.0, "{name}");
            assert!(window.p95_ms < 7.0, "{name}");
            assert!(window.max_ms < 13.0, "{name}");
        }
    }

    #[test]
    fn ignores_negative_delay() {
        let mut estimator = ClockSyncEstimator::default();
        let mut bad = make_sample(0, 5 * MS, 5 * MS);
        bad.t4 = bad.t1 - 1;
        estimator.add_sample(bad);
        assert!(!estimator.has_estimate());
    }

    #[test]
    fn converts_times() {
        let mut estimator = ClockSyncEstimator::default();
        estimator.add_sample(make_sample(1000 * MS, 5 * MS, 5 * MS));
        assert_eq!(estimator.host_to_local(5000 * MS), 4000 * MS);
        assert_eq!(estimator.local_to_host(4000 * MS), 5000 * MS);
    }

    #[test]
    fn extreme_times_from_the_network_do_not_panic() {
        let mut estimator = ClockSyncEstimator::default();
        for t in [i64::MIN, i64::MAX, 0, -1, 1] {
            estimator.add_sample(ClockSample {
                t1: t,
                t2: i64::MAX,
                t3: i64::MIN,
                t4: t,
            });
            let _ = estimator.host_to_local(t);
            let _ = estimator.local_to_host(t);
        }
    }

    fn hex_f64(text: &str) -> f64 {
        f64::from_bits(u64::from_str_radix(text, 16).unwrap())
    }

    /// The four simulation rows give the same numbers, to the last bit, as the C++ program of
    /// `golden/gen_golden.cpp` (libstdc++ random numbers and `std::sort`).
    #[test]
    fn the_simulation_matches_the_cpp_numbers_exactly() {
        let mut rows = 0;
        for line in include_str!("../golden/golden.txt").lines() {
            let Some(rest) = line.strip_prefix("sim ") else {
                continue;
            };
            let fields: Vec<&str> = rest.split(' ').collect();
            let true_offset: i64 = fields[0].parse().unwrap();
            let normal_jitter = fields[1] == "1";
            let expected: Vec<f64> = fields[2..].iter().map(|f| hex_f64(f)).collect();
            let (burst, window) = simulate_link(true_offset, normal_jitter, 500);
            let actual = [
                burst.mean_ms,
                burst.p95_ms,
                burst.max_ms,
                window.mean_ms,
                window.p95_ms,
                window.max_ms,
            ];
            for (a, e) in actual.iter().zip(&expected) {
                assert_eq!(a.to_bits(), e.to_bits(), "row {line}: {a} against {e}");
            }
            rows += 1;
        }
        assert_eq!(rows, 4);
    }

    /// A scripted run with jumps, noise, held samples, and bad samples. The offset, the best delay, and the flags
    /// after each sample equal the values of the C++ code.
    #[test]
    fn the_estimator_follows_the_cpp_code_sample_by_sample() {
        struct Lcg(u64);
        impl Lcg {
            fn next(&mut self) -> u64 {
                self.0 = self
                    .0
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                self.0 >> 33
            }
        }
        let mut expected = std::collections::HashMap::new();
        for line in include_str!("../golden/golden.txt").lines() {
            if let Some(rest) = line.strip_prefix("trace ") {
                let f: Vec<i64> = rest.split(' ').map(|n| n.parse().unwrap()).collect();
                expected.insert((f[0], f[1]), (f[2], f[3], f[4] == 1, f[5] == 1));
            }
        }
        assert_eq!(expected.len(), 900);
        for seed in [1u64, 2, 3] {
            let mut random = Lcg(seed);
            let mut estimator = ClockSyncEstimator::default();
            let mut offset = 250 * MS;
            let mut t1 = 1_000 * MS;
            for step in 0..300i64 {
                if random.next().is_multiple_of(40) {
                    offset += (random.next() % 60) as i64 * MS - 30 * MS;
                }
                let to_host = (3 + random.next() % if step % 50 == 0 { 60 } else { 8 }) as i64 * MS;
                let to_member =
                    (3 + random.next() % if step % 37 == 0 { 60 } else { 8 }) as i64 * MS;
                let hold = (random.next() % 3) as i64 * MS;
                let t2 = t1 + to_host + offset;
                let t3 = t2 + hold;
                let t4 = t3 - offset + to_member;
                estimator.add_sample(ClockSample { t1, t2, t3, t4 });
                t1 += 50 * MS;
                let actual = (
                    estimator.offset_ns(),
                    estimator.best_delay_ns(),
                    estimator.is_settled(),
                    estimator.has_estimate(),
                );
                assert_eq!(
                    expected[&(seed as i64, step)],
                    actual,
                    "seed {seed} step {step}"
                );
            }
        }
    }

    #[test]
    fn i64_min_offset_difference_is_held_back_as_a_jump() {
        let mut estimator = ClockSyncEstimator::default();
        settle(&mut estimator, 0);
        estimator.offset_ns = i64::MAX;
        // (-1).wrapping_sub(i64::MAX) == i64::MIN; unsigned_abs() must treat this as a jump, not <= jump_limit_ns.
        let sample = ClockSample {
            t1: 0,
            t2: -1,
            t3: -1,
            t4: 0,
        };
        assert_eq!(sample.delay_ns(), 0);
        assert_eq!(sample.offset_ns(), -1);
        assert_eq!(
            sample.offset_ns().wrapping_sub(estimator.offset_ns()),
            i64::MIN
        );
        estimator.add_sample(sample);
        assert_eq!(estimator.offset_ns(), i64::MAX);
        assert_eq!(estimator.held.len(), 1);
    }
}
