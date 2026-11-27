// SPDX-License-Identifier: GPL-3.0-or-later
//! Decide how a member keeps its playback position equal to the position of the host (`driftcontroller.*` of
//! the C++ code).

/// The values of the controller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriftConfig {
    /// Below this error the speed is normal.
    pub tolerance_ns: i64,
    /// Above this error the member seeks.
    pub seek_threshold_ns: i64,
    /// Speed change = error / `gain_period_ns`.
    pub gain_period_ns: i64,
    pub max_speed_change: f64,
    pub evaluation_interval_ns: i64,
    pub seek_cooldown_ns: i64,
}

impl Default for DriftConfig {
    fn default() -> Self {
        Self {
            tolerance_ns: 5_000_000,
            seek_threshold_ns: 150_000_000,
            gain_period_ns: 2_000_000_000,
            max_speed_change: 0.02,
            evaluation_interval_ns: 500_000_000,
            seek_cooldown_ns: 1_000_000_000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    SetSpeed,
    Seek,
}

/// What the member shall do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Action {
    pub kind: ActionKind,
    /// Factor for the speed of the host. For a seek, the factor is 1.0.
    pub speed_factor: f64,
}

/// Decide how a member keeps its playback position equal to the position of the host.
///
/// The input is the position error: the actual position minus the target position.
/// A positive error means that the member is ahead of the host.
#[derive(Clone, Debug)]
pub struct DriftController {
    config: DriftConfig,
    speed_factor: f64,
    last_evaluation_ns: Option<i64>,
    last_seek_ns: Option<i64>,
}

impl Default for DriftController {
    fn default() -> Self {
        Self::new(DriftConfig::default())
    }
}

/// `qFuzzyCompare` of Qt 6 for `double`.
fn fuzzy_compare(a: f64, b: f64) -> bool {
    (a - b).abs() * 1_000_000_000_000.0 <= a.abs().min(b.abs())
}

/// `std::clamp`: the value is not cut when a bound is not a number.
fn clamp(value: f64, low: f64, high: f64) -> f64 {
    if value < low {
        low
    } else if high < value {
        high
    } else {
        value
    }
}

impl DriftController {
    pub fn new(config: DriftConfig) -> Self {
        Self {
            config,
            speed_factor: 1.0,
            last_evaluation_ns: None,
            last_seek_ns: None,
        }
    }

    /// Give the error that was measured at `now_ns`.
    /// `can_seek` is false when the player cannot seek to the target now.
    /// That is the case for a stream that the player has not read up to the target.
    /// A large error then gets the largest change of the speed, and no seek.
    /// The result is the action to do, or no value when nothing changes.
    pub fn update(&mut self, now_ns: i64, error_ns: i64, can_seek: bool) -> Option<Action> {
        let error_abs = error_ns.unsigned_abs();
        let seek_limit = self.config.seek_threshold_ns.max(0) as u64;
        if can_seek && error_abs > seek_limit {
            if let Some(last_seek) = self.last_seek_ns
                && now_ns.wrapping_sub(last_seek) < self.config.seek_cooldown_ns
            {
                return None;
            }
            self.last_seek_ns = Some(now_ns);
            self.last_evaluation_ns = Some(now_ns);
            self.speed_factor = 1.0;
            return Some(Action {
                kind: ActionKind::Seek,
                speed_factor: 1.0,
            });
        }

        if let Some(last_evaluation) = self.last_evaluation_ns
            && now_ns.wrapping_sub(last_evaluation) < self.config.evaluation_interval_ns
        {
            return None;
        }
        self.last_evaluation_ns = Some(now_ns);

        let mut factor = 1.0;
        let tolerance_limit = self.config.tolerance_ns.max(0) as u64;
        if error_abs >= tolerance_limit {
            let change = error_ns as f64 / self.config.gain_period_ns as f64;
            factor = 1.0
                - clamp(
                    change,
                    -self.config.max_speed_change,
                    self.config.max_speed_change,
                );
        }
        if fuzzy_compare(factor, self.speed_factor) {
            return None;
        }
        self.speed_factor = factor;
        Some(Action {
            kind: ActionKind::SetSpeed,
            speed_factor: factor,
        })
    }

    /// Forget the state. Call it when the playback starts again.
    pub fn reset(&mut self) {
        self.speed_factor = 1.0;
        self.last_evaluation_ns = None;
        self.last_seek_ns = None;
    }

    /// The speed factor that the last action set.
    pub fn speed_factor(&self) -> f64 {
        self.speed_factor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = 1_000_000;
    const SECOND: i64 = 1_000_000_000;

    fn fuzzy(a: f64, b: f64) -> bool {
        fuzzy_compare(a, b)
    }

    fn update(controller: &mut DriftController, now: i64, error: i64) -> Option<Action> {
        controller.update(now, error, true)
    }

    #[test]
    fn does_nothing_inside_tolerance() {
        let mut controller = DriftController::default();
        assert!(update(&mut controller, 0, 4 * MS).is_none());
        assert!(update(&mut controller, SECOND, -4 * MS).is_none());
    }

    #[test]
    fn slows_down_member_that_is_ahead() {
        let mut controller = DriftController::default();
        let action = update(&mut controller, 0, 20 * MS).unwrap();
        assert_eq!(action.kind, ActionKind::SetSpeed);
        assert!(fuzzy(action.speed_factor, 0.99));
    }

    #[test]
    fn speeds_up_member_that_is_behind() {
        let mut controller = DriftController::default();
        let action = update(&mut controller, 0, -20 * MS).unwrap();
        assert_eq!(action.kind, ActionKind::SetSpeed);
        assert!(fuzzy(action.speed_factor, 1.01));
    }

    #[test]
    fn limits_speed_change() {
        let mut controller = DriftController::default();
        let action = update(&mut controller, 0, 100 * MS).unwrap();
        assert!(fuzzy(action.speed_factor, 0.98));
        let other = update(&mut DriftController::default(), 0, -149 * MS).unwrap();
        assert!(fuzzy(other.speed_factor, 1.02));
    }

    #[test]
    fn evaluates_only_at_the_interval() {
        let mut controller = DriftController::default();
        assert!(update(&mut controller, 0, 20 * MS).is_some());
        assert!(update(&mut controller, 400 * MS, 40 * MS).is_none());
        let action = update(&mut controller, 500 * MS, 40 * MS).unwrap();
        assert!(fuzzy(action.speed_factor, 0.98));
    }

    #[test]
    fn does_not_repeat_same_speed() {
        let mut controller = DriftController::default();
        assert!(update(&mut controller, 0, 20 * MS).is_some());
        assert!(update(&mut controller, SECOND, 20 * MS).is_none());
    }

    #[test]
    fn returns_to_normal_speed() {
        let mut controller = DriftController::default();
        assert!(update(&mut controller, 0, 20 * MS).is_some());
        let action = update(&mut controller, SECOND, MS).unwrap();
        assert_eq!(action.kind, ActionKind::SetSpeed);
        assert_eq!(action.speed_factor, 1.0);
        assert_eq!(controller.speed_factor(), 1.0);
    }

    #[test]
    fn seeks_on_large_error() {
        let mut controller = DriftController::default();
        let action = update(&mut controller, 0, 151 * MS).unwrap();
        assert_eq!(action.kind, ActionKind::Seek);
        assert_eq!(action.speed_factor, 1.0);
    }

    #[test]
    fn seeks_when_behind() {
        let mut controller = DriftController::default();
        let action = update(&mut controller, 0, -500 * MS).unwrap();
        assert_eq!(action.kind, ActionKind::Seek);
    }

    #[test]
    fn waits_after_seek() {
        let mut controller = DriftController::default();
        assert!(update(&mut controller, 0, 300 * MS).is_some());
        assert!(update(&mut controller, 900 * MS, 300 * MS).is_none());
        let action = update(&mut controller, SECOND, 300 * MS).unwrap();
        assert_eq!(action.kind, ActionKind::Seek);
    }

    #[test]
    fn seek_resets_speed() {
        let mut controller = DriftController::default();
        assert!(update(&mut controller, 0, 20 * MS).is_some());
        assert_eq!(
            update(&mut controller, SECOND, 300 * MS).unwrap().kind,
            ActionKind::Seek
        );
        assert_eq!(controller.speed_factor(), 1.0);
        // The speed is already normal, so a small error after the seek needs no new action.
        assert!(update(&mut controller, 2 * SECOND, MS).is_none());
    }

    #[test]
    fn reset_forgets_state() {
        let mut controller = DriftController::default();
        assert!(update(&mut controller, 0, 300 * MS).is_some());
        controller.reset();
        assert!(update(&mut controller, 100 * MS, 300 * MS).is_some());
    }

    /// The `canSeek` argument is not in the C++ tests of the drift controller. `tst_syncguest` uses it.
    #[test]
    fn a_large_error_without_seek_gets_the_largest_speed_change() {
        let mut controller = DriftController::default();
        let action = controller.update(0, -3 * SECOND, false).unwrap();
        assert_eq!(action.kind, ActionKind::SetSpeed);
        assert!(fuzzy(action.speed_factor, 1.02));
    }

    #[test]
    fn i64_min_error_seeks_or_maxes_speed_change() {
        let mut seeking = DriftController::default();
        let seek = seeking.update(0, i64::MIN, true).unwrap();
        assert_eq!(seek.kind, ActionKind::Seek);

        let mut speed_only = DriftController::default();
        let speed = speed_only.update(0, i64::MIN, false).unwrap();
        assert_eq!(speed.kind, ActionKind::SetSpeed);
        assert!(fuzzy(speed.speed_factor, 1.02));
    }
}
