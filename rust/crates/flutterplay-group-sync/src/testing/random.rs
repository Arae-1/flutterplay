// SPDX-License-Identifier: GPL-3.0-or-later
//! The random numbers of the C++ tests.
//! They are `std::mt19937_64` and the three distributions that the sync tests use.
//! The algorithms are those of libstdc++ (GCC 16).
//! A test of this crate compares the numbers with the golden file of the C++ program (`golden/gen_golden.cpp`).
//! So a seed gives the same delays here as in the C++ tests.

const STATE_SIZE: usize = 312;
const MIDDLE: usize = 156;

/// `std::mt19937_64`.
#[derive(Clone, Debug)]
pub struct Mt19937_64 {
    state: [u64; STATE_SIZE],
    index: usize,
}

impl Mt19937_64 {
    pub fn new(seed: u64) -> Self {
        let mut state = [0u64; STATE_SIZE];
        state[0] = seed;
        for i in 1..STATE_SIZE {
            let previous = state[i - 1];
            state[i] = 6364136223846793005u64
                .wrapping_mul(previous ^ (previous >> 62))
                .wrapping_add(i as u64);
        }
        Self {
            state,
            index: STATE_SIZE,
        }
    }

    /// The next value. The range is the whole `u64`.
    pub fn next_u64(&mut self) -> u64 {
        if self.index >= STATE_SIZE {
            self.twist();
        }
        let mut value = self.state[self.index];
        self.index += 1;
        value ^= (value >> 29) & 0x5555_5555_5555_5555;
        value ^= (value << 17) & 0x71D6_7FFF_EDA6_0000;
        value ^= (value << 37) & 0xFFF7_EEE0_0000_0000;
        value ^ (value >> 43)
    }

    fn twist(&mut self) {
        const UPPER: u64 = 0xFFFF_FFFF_8000_0000;
        const LOWER: u64 = 0x0000_0000_7FFF_FFFF;
        for i in 0..STATE_SIZE {
            let x = (self.state[i] & UPPER) | (self.state[(i + 1) % STATE_SIZE] & LOWER);
            let mut next = x >> 1;
            if x & 1 != 0 {
                next ^= 0xB502_6F5A_A966_19E9;
            }
            self.state[i] = self.state[(i + MIDDLE) % STATE_SIZE] ^ next;
        }
        self.index = 0;
    }
}

/// `std::uniform_int_distribution<qint64>(low, high)` (the algorithm of Lemire in libstdc++).
#[derive(Clone, Copy, Debug)]
pub struct UniformIntDistribution {
    low: i64,
    high: i64,
}

impl UniformIntDistribution {
    pub fn new(low: i64, high: i64) -> Self {
        Self { low, high }
    }

    pub fn sample(&self, random: &mut Mt19937_64) -> i64 {
        let range = (self.high as u64).wrapping_sub(self.low as u64);
        let value = if range == u64::MAX {
            random.next_u64()
        } else {
            let range = range + 1;
            let mut product = u128::from(random.next_u64()) * u128::from(range);
            let mut low = product as u64;
            if low < range {
                let threshold = range.wrapping_neg() % range;
                while low < threshold {
                    product = u128::from(random.next_u64()) * u128::from(range);
                    low = product as u64;
                }
            }
            (product >> 64) as u64
        };
        value.wrapping_add(self.low as u64) as i64
    }
}

/// `std::generate_canonical<double, 53>` for a generator with 64 bits: a value in [0, 1).
fn canonical(random: &mut Mt19937_64) -> f64 {
    loop {
        let value = random.next_u64() as f64 / 18_446_744_073_709_551_616.0;
        if value < 1.0 {
            return value;
        }
    }
}

/// `std::uniform_real_distribution<double>(low, high)`.
#[derive(Clone, Copy, Debug)]
pub struct UniformRealDistribution {
    low: f64,
    high: f64,
}

impl UniformRealDistribution {
    pub fn new(low: f64, high: f64) -> Self {
        Self { low, high }
    }

    pub fn sample(&self, random: &mut Mt19937_64) -> f64 {
        canonical(random) * (self.high - self.low) + self.low
    }
}

/// `std::normal_distribution<double>(mean, stddev)`: the polar method of libstdc++, which keeps the second value.
#[derive(Clone, Copy, Debug)]
pub struct NormalDistribution {
    mean: f64,
    stddev: f64,
    saved: Option<f64>,
}

impl NormalDistribution {
    pub fn new(mean: f64, stddev: f64) -> Self {
        Self {
            mean,
            stddev,
            saved: None,
        }
    }

    pub fn sample(&mut self, random: &mut Mt19937_64) -> f64 {
        let value = if let Some(saved) = self.saved.take() {
            saved
        } else {
            let (x, y, r2) = loop {
                let x = 2.0 * canonical(random) - 1.0;
                let y = 2.0 * canonical(random) - 1.0;
                let r2 = x * x + y * y;
                if !(r2 > 1.0 || r2 == 0.0) {
                    break (x, y, r2);
                }
            };
            let multiplier = (-2.0 * r2.ln() / r2).sqrt();
            self.saved = Some(x * multiplier);
            y * multiplier
        };
        value * self.stddev + self.mean
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(line: &str) -> Vec<&str> {
        line.split(' ').collect()
    }

    fn hex_f64(text: &str) -> f64 {
        f64::from_bits(u64::from_str_radix(text, 16).unwrap())
    }

    #[test]
    fn the_engine_has_the_value_of_the_standard() {
        // [rand.predef]: the 10000th value of a default constructed mt19937_64 (seed 5489).
        let mut random = Mt19937_64::new(5489);
        for _ in 0..9999 {
            random.next_u64();
        }
        assert_eq!(random.next_u64(), 9981545732273789042);
    }

    #[test]
    fn the_numbers_equal_the_numbers_of_libstdcxx() {
        let mut counts = [0; 4];
        for line in include_str!("../../golden/golden.txt").lines() {
            let (kind, rest) = line.split_once(' ').unwrap();
            let fields = numbers(rest);
            match kind {
                "mt" => {
                    let seed: u64 = fields[0].parse().unwrap();
                    let mut random = Mt19937_64::new(seed);
                    let first: Vec<u64> = (0..3).map(|_| random.next_u64()).collect();
                    for _ in 3..9999 {
                        random.next_u64();
                    }
                    let last = random.next_u64();
                    let expected: Vec<u64> =
                        fields[1..].iter().map(|n| n.parse().unwrap()).collect();
                    assert_eq!(
                        [first[0], first[1], first[2], last].to_vec(),
                        expected,
                        "seed {seed}"
                    );
                    counts[0] += 1;
                }
                "real" => {
                    let mut random = Mt19937_64::new(fields[0].parse().unwrap());
                    let distribution = UniformRealDistribution::new(-20.0, 20.0);
                    for expected in &fields[1..] {
                        assert_eq!(
                            distribution.sample(&mut random).to_bits(),
                            hex_f64(expected).to_bits(),
                            "{line}"
                        );
                    }
                    counts[1] += 1;
                }
                "normal" => {
                    let mut random = Mt19937_64::new(fields[0].parse().unwrap());
                    let mut distribution = NormalDistribution::new(0.0, 20.0);
                    for expected in &fields[1..] {
                        assert_eq!(
                            distribution.sample(&mut random).to_bits(),
                            hex_f64(expected).to_bits(),
                            "{line}"
                        );
                    }
                    counts[2] += 1;
                }
                "int" => {
                    // "int 11 LOW HIGH V1..V8": the seed is 11.
                    let mut random = Mt19937_64::new(fields[0].parse().unwrap());
                    let distribution = UniformIntDistribution::new(
                        fields[1].parse().unwrap(),
                        fields[2].parse().unwrap(),
                    );
                    for expected in &fields[3..] {
                        assert_eq!(
                            distribution.sample(&mut random),
                            expected.parse::<i64>().unwrap(),
                            "{line}"
                        );
                    }
                    counts[3] += 1;
                }
                _ => {}
            }
        }
        assert_eq!(counts, [8, 3, 3, 6]);
    }
}
