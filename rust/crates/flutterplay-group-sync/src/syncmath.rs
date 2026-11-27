// SPDX-License-Identifier: GPL-3.0-or-later
//! The position maths of the sync (`syncmath.h` of the C++ code).
//!
//! The values come from the network. The arithmetic wraps.
//! A float that does not fit in an `i64` is cut to the nearest `i64`.
//! The functions never panic.

use flutterplay_group_wire::sync::StateMessage;

/// Return the position that a member shall have now, in nanoseconds.
/// A negative value means that the track has not started yet.
/// `state` is the last state of the host. `host_now_ns` is the present time on the clock of the host.
/// `latency_offset_ns` is the manual offset of the member for its audio device.
pub fn target_position_ns(state: &StateMessage, host_now_ns: i64, latency_offset_ns: i64) -> i64 {
    state
        .position_ns
        .wrapping_add((host_now_ns.wrapping_sub(state.host_time_ns) as f64 * state.speed) as i64)
        .wrapping_add(latency_offset_ns)
}

/// One reading of the audio position of one player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionReading {
    pub position_ns: i64,
    /// Time of the reading on a clock that all readings share.
    pub read_at_ns: i64,
    pub speed: f64,
}

impl Default for PositionReading {
    fn default() -> Self {
        Self {
            position_ns: 0,
            read_at_ns: 0,
            speed: 1.0,
        }
    }
}

/// Return how far `other` is ahead of `reference`, in nanoseconds.
/// The two readings are not made at the same time. The function moves `other` to the time of `reference`.
pub fn offset_between(reference: &PositionReading, other: &PositionReading) -> i64 {
    let other_at_reference = other.position_ns.wrapping_add(
        (reference.read_at_ns.wrapping_sub(other.read_at_ns) as f64 * other.speed) as i64,
    );
    other_at_reference.wrapping_sub(reference.position_ns)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = 1_000_000;
    const SECOND: i64 = 1_000_000_000;

    fn make_state(position_ns: i64, host_time_ns: i64, speed: f64) -> StateMessage {
        StateMessage {
            position_ns,
            host_time_ns,
            playing: true,
            speed,
            ..StateMessage::default()
        }
    }

    #[test]
    fn target_moves_with_host_time() {
        let state = make_state(10 * SECOND, 100 * SECOND, 1.0);
        assert_eq!(target_position_ns(&state, 100 * SECOND, 0), 10 * SECOND);
        assert_eq!(target_position_ns(&state, 103 * SECOND, 0), 13 * SECOND);
    }

    #[test]
    fn target_before_start_is_negative() {
        let state = make_state(0, 100 * SECOND, 1.0);
        assert_eq!(target_position_ns(&state, 99 * SECOND, 0), -SECOND);
    }

    #[test]
    fn target_uses_speed() {
        let state = make_state(0, 0, 2.0);
        assert_eq!(target_position_ns(&state, 3 * SECOND, 0), 6 * SECOND);
    }

    #[test]
    fn target_adds_latency_offset() {
        let state = make_state(0, 0, 1.0);
        assert_eq!(
            target_position_ns(&state, SECOND, 120 * MS),
            SECOND + 120 * MS
        );
        assert_eq!(
            target_position_ns(&state, SECOND, -30 * MS),
            SECOND - 30 * MS
        );
    }

    #[test]
    fn offset_of_readings_at_the_same_time() {
        let reference = PositionReading {
            position_ns: 10 * SECOND,
            read_at_ns: 50 * SECOND,
            speed: 1.0,
        };
        let other = PositionReading {
            position_ns: 10 * SECOND + 7 * MS,
            read_at_ns: 50 * SECOND,
            speed: 1.0,
        };
        assert_eq!(offset_between(&reference, &other), 7 * MS);
    }

    #[test]
    fn offset_moves_later_reading_back() {
        // The other reading is 2 ms later. At the time of the reference it showed 2 ms less.
        let reference = PositionReading {
            position_ns: 10 * SECOND,
            read_at_ns: 50 * SECOND,
            speed: 1.0,
        };
        let other = PositionReading {
            position_ns: 10 * SECOND + 2 * MS,
            read_at_ns: 50 * SECOND + 2 * MS,
            speed: 1.0,
        };
        assert_eq!(offset_between(&reference, &other), 0);
    }

    #[test]
    fn offset_moves_earlier_reading_forward() {
        let reference = PositionReading {
            position_ns: 10 * SECOND,
            read_at_ns: 50 * SECOND + 4 * MS,
            speed: 1.0,
        };
        let other = PositionReading {
            position_ns: 10 * SECOND,
            read_at_ns: 50 * SECOND,
            speed: 1.0,
        };
        assert_eq!(offset_between(&reference, &other), 4 * MS);
    }

    #[test]
    fn offset_uses_speed_of_other_reading() {
        let reference = PositionReading {
            position_ns: 10 * SECOND,
            read_at_ns: 50 * SECOND,
            speed: 1.0,
        };
        let other = PositionReading {
            position_ns: 10 * SECOND + 4 * MS,
            read_at_ns: 50 * SECOND + 2 * MS,
            speed: 2.0,
        };
        assert_eq!(offset_between(&reference, &other), 0);
    }

    #[test]
    fn extreme_values_from_the_network_do_not_panic() {
        for speed in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300, 0.0] {
            let state = make_state(i64::MAX, i64::MIN, speed);
            let _ = target_position_ns(&state, i64::MAX, i64::MAX);
        }
    }
}
