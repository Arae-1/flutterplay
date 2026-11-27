// SPDX-License-Identifier: GPL-3.0-or-later
//! The playback side of a member (`syncguest.*` of the C++ code).
//!
//! The machine measures the clock offset to the host.
//! It keeps its player in step with the host.
//! It does not know how the messages travel.
//! The owner sends each `Ping` of the output to the host.
//! The owner passes each answer to `handle_pong`, and each state to `handle_state`.

use flutterplay_group_wire::Text;
use flutterplay_group_wire::sync::{PingMessage, PongMessage, StateMessage};

use crate::clock::Clock;
use crate::clocksync::{ClockSample, ClockSyncConfig, ClockSyncEstimator};
use crate::driftcontroller::{ActionKind, DriftConfig, DriftController};
use crate::syncmath::target_position_ns;
use crate::syncplayer::SyncPlayer;
use crate::timer::{TimerCommand, start_command};

/// The values of a member.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyncGuestConfig {
    pub burst_count: i32,
    pub burst_interval_ms: i32,
    pub ping_interval_ms: i32,
    pub control_interval_ms: i32,
    /// Time between two tries to seek, while the player has not read the target position yet.
    pub wait_interval_ms: i32,
    /// The longest time that a member waits for data before it plays from the position that the player has.
    pub wait_limit_ns: i64,
    /// Manual offset for the audio device of this member. It is added to the target position.
    pub latency_offset_ns: i64,
    /// A member that seeks to a position holds the player there and starts a little later.
    pub seek_lead_ns: i64,
    /// A stream that the player shall load again at the target needs time to start.
    /// This is the case for the output of a transcoder (see `SyncPlayer::reload_start`).
    /// The member holds such a stream a little ahead of the target.
    /// This is the start value. The member learns the value from the loads that it makes, between the minimum and the maximum.
    pub reload_lead_ns: i64,
    pub reload_lead_min_ns: i64,
    pub reload_lead_max_ns: i64,
    /// The control loop loads the stream again only for an error above this value.
    /// It does not load more often than the cooldown.
    /// A load again stops the audio, starts the transcoder, and reads the stream again.
    /// For a smaller error, the speed change of 2 % is the better tool.
    /// (1.5 s need 75 s, so a larger error is faster with a new load).
    pub reload_threshold_ns: i64,
    pub reload_cooldown_ns: i64,
    pub clock_sync: ClockSyncConfig,
    pub drift: DriftConfig,
}

impl Default for SyncGuestConfig {
    fn default() -> Self {
        Self {
            burst_count: 16,
            burst_interval_ms: 50,
            ping_interval_ms: 2000,
            control_interval_ms: 250,
            wait_interval_ms: 250,
            wait_limit_ns: 3_000_000_000,
            latency_offset_ns: 0,
            seek_lead_ns: 100_000_000,
            reload_lead_ns: 2_000_000_000,
            reload_lead_min_ns: 1_000_000_000,
            reload_lead_max_ns: 6_000_000_000,
            reload_threshold_ns: 1_500_000_000,
            reload_cooldown_ns: 10_000_000_000,
            clock_sync: ClockSyncConfig::default(),
            drift: DriftConfig::default(),
        }
    }
}

/// The timers of a member. The owner runs them (see `TimerCommand`) and calls `SyncGuest::on_timer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuestTimer {
    /// Repeating. The interval is the burst interval, and after the burst the ping interval.
    Ping,
    /// Repeating. The control of the position.
    Control,
    /// Single shot. Starts the player at the planned time.
    Start,
    /// Single shot. Tries to seek again.
    Wait,
}

/// An item of the output of a member. The owner takes the items with `take_output` after each call and handles them
/// in the order of the list.
#[derive(Clone, Debug, PartialEq)]
pub enum GuestOutput {
    /// Send this ping to the host (`pingReady` of the C++ code).
    Ping(PingMessage),
    Timer(TimerCommand<GuestTimer>),
    /// The member changed its phase. The owner logs it. The names are the names of the phases.
    Phase {
        from: &'static str,
        to: &'static str,
    },
    /// The member loads the stream of this track. The owner logs the id. The stream address is not in the output.
    Track {
        id: String,
    },
}

/// What the control of the position did since the object exists. A seek can break the audio, a change of the speed
/// does not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncGuestStats {
    /// Seeks of the control loop, for an error above the threshold.
    pub seeks: i32,
    /// Changes of the speed of the control loop.
    pub speed_changes: i32,
    /// Times that a seek had to wait because the player could not seek to the position.
    pub waits: i32,
    /// New streams that start at a position, for a seek that a stream of a transcoder cannot do.
    pub reloads: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// No state received yet, or waiting for the clock sync.
    Idle,
    /// Waiting until the track is loaded and ready.
    Loading,
    /// The player cannot seek to the position yet (a stream that the player has not read to there): wait for data.
    Waiting,
    /// The player is held paused and a seek is running.
    Seeking,
    /// The player is held paused until the start time.
    Starting,
    /// The player plays and the controller keeps it in step.
    Following,
    /// The host pauses: the player is held paused at the position of the host.
    Paused,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Phase::Idle => "idle",
            Phase::Loading => "loading",
            Phase::Waiting => "waiting",
            Phase::Seeking => "seeking",
            Phase::Starting => "starting",
            Phase::Following => "following",
            Phase::Paused => "paused",
        }
    }
}

/// The function that makes the stream address of a track from its id.
pub type UrlResolver = Box<dyn Fn(&Text) -> String + Send>;

/// The playback side of a member. It measures the clock offset to the host and keeps its player in step with the
/// host.
pub struct SyncGuest<C: Clock, P: SyncPlayer> {
    clock: C,
    player: P,
    config: SyncGuestConfig,
    resolve_url: UrlResolver,
    clock_sync: ClockSyncEstimator,
    drift: DriftController,
    output: Vec<GuestOutput>,
    phase: Phase,
    burst_sent: i32,
    /// The last state of the host. It is meaningful when `has_state` is true.
    state: StateMessage,
    has_state: bool,
    loaded_track: Text,
    /// The seq of the last state that was applied.
    applied_seq: Option<u64>,
    /// The player started the next track by itself. The next new track of the host is that track.
    adopt: bool,
    held_position_ns: i64,
    /// The time when the last load of a stream at a position began, until the player is ready.
    reload_begin_ns: Option<i64>,
    /// The time of the last load at a position, for the cooldown.
    last_reload_ns: Option<i64>,
    reload_lead_ns: i64,
    wait_start_ns: i64,
    applied_speed: f64,
    last_error_ns: Option<i64>,
    stats: SyncGuestStats,
}

/// `std::clamp` for integers.
fn clamp(value: i64, low: i64, high: i64) -> i64 {
    if value < low {
        low
    } else if high < value {
        high
    } else {
        value
    }
}

impl<C: Clock, P: SyncPlayer> SyncGuest<C, P> {
    fn set_phase(&mut self, phase: Phase) {
        if self.phase != phase {
            self.output.push(GuestOutput::Phase {
                from: self.phase.name(),
                to: phase.name(),
            });
            self.phase = phase;
        }
    }

    /// `clock` is the clock of this member. `player` is the player of this member. The default of the function that
    /// makes the address of a track is the track id as it is.
    pub fn new(clock: C, player: P, config: SyncGuestConfig) -> Self {
        Self {
            clock,
            player,
            resolve_url: Box::new(|track_id| track_id.to_string_lossy()),
            clock_sync: ClockSyncEstimator::new(config.clock_sync),
            drift: DriftController::new(config.drift),
            reload_lead_ns: config.reload_lead_ns,
            config,
            output: Vec::new(),
            phase: Phase::Idle,
            burst_sent: 0,
            state: StateMessage::default(),
            has_state: false,
            loaded_track: Text::null(),
            applied_seq: None,
            adopt: false,
            held_position_ns: 0,
            reload_begin_ns: None,
            last_reload_ns: None,
            wait_start_ns: 0,
            applied_speed: 1.0,
            last_error_ns: None,
            stats: SyncGuestStats::default(),
        }
    }

    pub fn player(&self) -> &P {
        &self.player
    }

    pub fn player_mut(&mut self) -> &mut P {
        &mut self.player
    }

    /// Take the output that the calls made since the last call of this function.
    pub fn take_output(&mut self) -> Vec<GuestOutput> {
        std::mem::take(&mut self.output)
    }

    /// Start the clock sync. The member applies the first state when the clock sync has settled.
    pub fn start(&mut self) {
        self.burst_sent = 0;
        let interval = i64::from(self.config.burst_interval_ms);
        self.output.push(GuestOutput::Timer(start_command(
            GuestTimer::Ping,
            interval,
            false,
        )));
        self.send_ping();
    }

    /// The player of this member went on with the next track by itself, without a gap.
    /// The member waits for the state of the host that names this track.
    /// It takes the playing track as that track, without a load.
    /// The control of the position stops until then.
    pub fn expect_advance(&mut self) {
        self.adopt = true;
        self.stop_timer(GuestTimer::Control);
        self.stop_timer(GuestTimer::Start);
        self.stop_timer(GuestTimer::Wait);
        self.set_phase(Phase::Idle);
    }

    /// There is no track any more. The owner stops the player.
    pub fn stop(&mut self) {
        self.adopt = false;
        self.stop_timer(GuestTimer::Control);
        self.stop_timer(GuestTimer::Start);
        self.stop_timer(GuestTimer::Wait);
        self.loaded_track = Text::null();
        self.applied_seq = None;
        self.set_phase(Phase::Idle);
    }

    /// Change the manual offset of the audio device while the member runs. The control loop applies it with its next
    /// reading.
    pub fn set_latency_offset_ns(&mut self, offset_ns: i64) {
        self.config.latency_offset_ns = offset_ns;
    }

    pub fn latency_offset_ns(&self) -> i64 {
        self.config.latency_offset_ns
    }

    pub fn handle_pong(&mut self, pong: &PongMessage) {
        let t4 = self.clock.now_ns();
        let was_settled = self.clock_sync.is_settled();
        let sample = ClockSample {
            t1: pong.t1,
            t2: pong.t2,
            t3: pong.t3,
            t4,
        };
        self.clock_sync.add_sample(sample);
        if !was_settled && self.clock_sync.is_settled() && self.has_state {
            let state = self.state.clone();
            self.handle_state(&state);
        }
    }

    pub fn handle_state(&mut self, state: &StateMessage) {
        self.state = state.clone();
        self.has_state = true;
        if !self.clock_sync.is_settled() {
            return;
        }
        if state.track_id.is_empty() {
            self.stop();
            return;
        }
        if self.adopt {
            // The heartbeat of the old track changes nothing. The new track is the track that plays already.
            if !state.track_id.same_text(&self.loaded_track) {
                self.adopt = false;
                self.loaded_track = state.track_id.clone();
                self.applied_seq = Some(state.seq);
                if state.playing {
                    self.unpause();
                } else {
                    self.begin();
                }
            }
            return;
        }
        // A state with the same seq is a heartbeat. The controller uses it. A new seq is a new event: a track, a
        // pause, or a seek.
        if !self.loaded_track.same_text(&state.track_id) || self.applied_seq != Some(state.seq) {
            self.apply_state();
        }
    }

    pub fn clock_sync(&self) -> &ClockSyncEstimator {
        &self.clock_sync
    }

    /// The last measured position error in nanoseconds, positive when the member is ahead of the host.
    pub fn last_error_ns(&self) -> Option<i64> {
        self.last_error_ns
    }

    pub fn stats(&self) -> &SyncGuestStats {
        &self.stats
    }

    /// The player gave the event `restarted`: mpv reports a restart after the load of the file and after each seek.
    pub fn on_restarted(&mut self) {
        if let Some(begin_ns) = self.reload_begin_ns
            && self.phase == Phase::Seeking
        {
            // The time of the start of a stream is the lead of the next one, with a margin.
            let took_ns = self.clock.now_ns().wrapping_sub(begin_ns);
            self.reload_lead_ns = clamp(
                took_ns.wrapping_add(500_000_000),
                self.config.reload_lead_min_ns,
                self.config.reload_lead_max_ns,
            );
            self.reload_begin_ns = None;
        }
        if self.phase == Phase::Loading {
            self.begin();
        } else if self.phase == Phase::Seeking {
            self.set_phase(Phase::Starting);
            self.schedule_start();
        }
    }

    /// A timer of the member ended.
    pub fn on_timer(&mut self, timer: GuestTimer) {
        match timer {
            GuestTimer::Ping => self.send_ping(),
            GuestTimer::Control => self.run_control(),
            GuestTimer::Start => self.unpause(),
            GuestTimer::Wait => self.retry_after_wait(),
        }
    }

    fn stop_timer(&mut self, timer: GuestTimer) {
        self.output
            .push(GuestOutput::Timer(TimerCommand::Stop(timer)));
    }

    fn send_ping(&mut self) {
        // Send a burst of pings first, then one ping at the normal interval.
        if self.burst_sent < self.config.burst_count {
            self.burst_sent += 1;
            if self.burst_sent == self.config.burst_count {
                // `QTimer::setInterval` on a timer that runs starts the timer again.
                let interval = i64::from(self.config.ping_interval_ms);
                self.output.push(GuestOutput::Timer(start_command(
                    GuestTimer::Ping,
                    interval,
                    false,
                )));
            }
        }
        let ping = PingMessage {
            t1: self.clock.now_ns(),
        };
        self.output.push(GuestOutput::Ping(ping));
    }

    fn target_at(&self, local_time_ns: i64) -> i64 {
        target_position_ns(
            &self.state,
            self.clock_sync.local_to_host(local_time_ns),
            self.config.latency_offset_ns,
        )
    }

    fn apply_state(&mut self) {
        self.stop_timer(GuestTimer::Control);
        self.stop_timer(GuestTimer::Start);
        self.stop_timer(GuestTimer::Wait);
        self.applied_seq = Some(self.state.seq);
        if !self.loaded_track.same_text(&self.state.track_id) {
            self.loaded_track = self.state.track_id.clone();
            self.set_phase(Phase::Loading);
            self.output.push(GuestOutput::Track {
                id: self.loaded_track.to_string_lossy(),
            });
            let url = (self.resolve_url)(&self.loaded_track);
            self.player.load(&url, true);
            return;
        }
        self.begin();
    }

    /// Count a new stream that starts at a position: the time of the start counts for the next lead, and not too soon
    /// again.
    fn note_reload(&mut self, now_ns: i64) {
        self.stats.reloads += 1;
        self.last_reload_ns = Some(now_ns);
        self.reload_begin_ns = Some(now_ns);
    }

    /// Bring a loaded track to the state of the host: hold it paused, or seek and start.
    fn begin(&mut self) {
        self.player.set_paused(true);
        if self.state.playing {
            self.begin_seek();
            return;
        }
        self.hold_paused();
    }

    /// Hold a loaded track paused at the position of the host.
    fn hold_paused(&mut self) {
        let mut position = self.state.position_ns as f64 / 1e9;
        if self.state.position_ns > self.config.reload_threshold_ns
            && let Some(start) = self.player.reload_start(position)
        {
            let now = self.clock.now_ns();
            self.note_reload(now);
            position = start; // A whole second. The next start of the playback seeks again.
            self.set_phase(Phase::Paused);
            self.player.seek(position);
            return;
        }
        if !self.player.can_seek_to(position) {
            self.wait_for_data();
            return;
        }
        self.set_phase(Phase::Paused);
        self.player.seek(position);
    }

    fn begin_seek(&mut self) {
        // Hold the player paused at a position that is a little ahead of the target, and start when the target
        // arrives.
        let now = self.clock.now_ns();
        let target = self.target_at(now);
        if target > self.config.reload_threshold_ns {
            // The player has not read the position: the stream starts there. The start takes time, so the position
            // is ahead by the lead.
            let ahead = target.wrapping_add(self.reload_lead_ns) as f64 / 1e9;
            if let Some(start) = self.player.reload_start(ahead) {
                self.held_position_ns = (start * 1e9) as i64;
                self.note_reload(now);
                self.set_phase(Phase::Seeking);
                self.player.seek(start);
                return;
            }
        }
        self.held_position_ns = if target <= 0 {
            0
        } else {
            target.wrapping_add(self.config.seek_lead_ns)
        };
        if !self.player.can_seek_to(self.held_position_ns as f64 / 1e9) {
            self.wait_for_data();
            return;
        }
        self.set_phase(Phase::Seeking);
        self.player.seek(self.held_position_ns as f64 / 1e9);
    }

    fn wait_for_data(&mut self) {
        // A seek to a position that the player has not read yet is dropped.
        // The player sends no event for such a seek. The member would wait for the event for ever.
        // So it seeks only when the player can, and the target moves on with the clock while it waits.
        if self.phase != Phase::Waiting {
            self.stats.waits += 1;
            self.wait_start_ns = self.clock.now_ns();
        }
        self.set_phase(Phase::Waiting);
        let interval = i64::from(self.config.wait_interval_ms);
        self.output.push(GuestOutput::Timer(start_command(
            GuestTimer::Wait,
            interval,
            true,
        )));
    }

    fn retry_after_wait(&mut self) {
        if self.phase != Phase::Waiting || !self.has_state {
            return;
        }
        if self.state.playing
            && self.clock.now_ns().wrapping_sub(self.wait_start_ns) > self.config.wait_limit_ns
        {
            // The stream does not come faster than the playback. So the target never gets into the part that the player has read.
            // A member that stays silent is worse than a member that plays a little behind.
            // The control loop seeks when the position is there.
            self.unpause();
            return;
        }
        if self.state.playing {
            self.begin_seek();
        } else {
            self.hold_paused();
        }
    }

    fn schedule_start(&mut self) {
        let ahead_ns = self
            .held_position_ns
            .wrapping_sub(self.target_at(self.clock.now_ns()));
        if ahead_ns <= 1_000_000 {
            self.unpause();
        } else {
            let wait_ms = (ahead_ns as f64 / self.state.speed) as i64 / 1_000_000;
            self.output.push(GuestOutput::Timer(start_command(
                GuestTimer::Start,
                wait_ms,
                true,
            )));
        }
    }

    fn unpause(&mut self) {
        self.set_phase(Phase::Following);
        self.applied_speed = self.state.speed;
        self.drift.reset();
        self.player.set_speed(self.applied_speed);
        self.player.set_paused(false);
        let interval = i64::from(self.config.control_interval_ms);
        self.output.push(GuestOutput::Timer(start_command(
            GuestTimer::Control,
            interval,
            false,
        )));
    }

    fn run_control(&mut self) {
        if self.phase != Phase::Following {
            return;
        }
        // Read the position first and the clock second, so that the two values belong to the same moment.
        let Some(pts) = self.player.audio_pts() else {
            return;
        };
        let now = self.clock.now_ns();
        let target = self.target_at(now);
        let error = ((pts * 1e9) as i64).wrapping_sub(target);
        self.last_error_ns = Some(error);

        // A seek that needs a new stream stops the audio and starts the transcoder.
        // It is only for a large error, and not often. A smaller error gets the speed.
        // The stream then starts at a position ahead, and the member starts it when the target comes there.
        let error_abs = error.unsigned_abs();
        let reload_threshold = self.config.reload_threshold_ns.max(0) as u64;
        let seek_threshold = self.config.drift.seek_threshold_ns.max(0) as u64;
        let cooldown_ok = self
            .last_reload_ns
            .is_none_or(|last| now.wrapping_sub(last) >= self.config.reload_cooldown_ns);
        let target_s = target as f64 / 1e9;
        if error_abs > reload_threshold
            && cooldown_ok
            && self.player.reload_start(target_s).is_some()
        {
            self.stop_timer(GuestTimer::Control);
            self.begin();
            return;
        }
        // A player that cannot seek to the target gets the large error by speed, as far as the speed limit allows.
        let can_seek = error_abs <= seek_threshold
            || (self.player.can_seek_to(target_s) && self.player.reload_start(target_s).is_none());
        let Some(action) = self.drift.update(now, error, can_seek) else {
            return;
        };
        if action.kind == ActionKind::Seek {
            self.stats.seeks += 1;
            self.player.seek(target as f64 / 1e9);
        } else {
            self.stats.speed_changes += 1;
        }
        self.applied_speed = self.state.speed * action.speed_factor;
        self.player.set_speed(self.applied_speed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::clock::ManualClock;
    use crate::testing::rig::GuestRig;
    use crate::testing::scripted::ScriptedPlayer;

    const SECOND: i64 = 1_000_000_000;

    /// The configuration of the C++ test: short times.
    fn quick_config() -> SyncGuestConfig {
        let mut config = SyncGuestConfig {
            burst_interval_ms: 1,
            ping_interval_ms: 20,
            control_interval_ms: 20,
            wait_interval_ms: 20,
            wait_limit_ns: 300_000_000,
            reload_lead_ns: 400_000_000,
            reload_lead_min_ns: 100_000_000,
            reload_lead_max_ns: 800_000_000,
            reload_cooldown_ns: 5_000_000_000,
            ..SyncGuestConfig::default()
        };
        config.drift.evaluation_interval_ns = 20_000_000;
        config.drift.seek_cooldown_ns = 100_000_000;
        config
    }

    fn playing_from(clock: &ManualClock, position_ns: i64) -> StateMessage {
        StateMessage {
            seq: 1,
            track_id: Text::from("track"),
            position_ns,
            host_time_ns: clock.now_ns(),
            playing: true,
            ..StateMessage::default()
        }
    }

    /// Settle the clock estimate, send the state, and let the load end.
    fn start_track(rig: &mut GuestRig, position_ns: i64) {
        assert!(rig.try_until(3000, |rig| rig.guest.clock_sync().is_settled()));
        let state = playing_from(&rig.clock, position_ns);
        rig.handle_state(&state);
        assert_eq!(rig.player.state().loads.len(), 1);
        rig.restarted(); // the load is ready
    }

    #[test]
    fn a_player_that_cannot_seek_yet_gets_no_seek_and_the_member_waits() {
        let mut rig = GuestRig::new(quick_config());
        rig.player.state_mut().seekable = false;
        start_track(&mut rig, 60 * SECOND);
        rig.wait(100);
        assert!(rig.player.state().seeks.is_empty());
        assert_eq!(rig.guest.stats().waits, 1);
        assert!(rig.player.state().paused);
    }

    #[test]
    fn the_member_seeks_and_starts_when_the_data_is_there() {
        let mut rig = GuestRig::new(quick_config());
        rig.player.state_mut().seekable = false;
        start_track(&mut rig, 60 * SECOND);
        rig.wait(100);
        assert!(rig.player.state().seeks.is_empty());

        rig.player.state_mut().seekable = true;
        assert!(rig.try_until(2000, |rig| rig.player.state().seeks.len() == 1));
        // The held position is ahead of the target. The target moved on while the member waited.
        let first = rig.player.state().seeks[0];
        assert!(first > 60.1, "{first}");
        assert!(rig.player.state().paused);
        rig.restarted(); // the seek is done
        assert!(rig.try_until(2000, |rig| !rig.player.state().paused));
    }

    #[test]
    fn the_member_waits_for_the_target_not_for_the_end_of_the_stream() {
        let mut rig = GuestRig::new(quick_config());
        // The player has read up to 60.05 s. The target is 60 s, so the held position is out of the range, and later
        // the range grows.
        rig.player.state_mut().seekable_until = Some(60.05);
        start_track(&mut rig, 60 * SECOND);
        rig.wait(60);
        assert!(rig.player.state().seeks.is_empty());
        rig.player.state_mut().seekable_until = Some(90.0);
        assert!(rig.try_until(2000, |rig| rig.player.state().seeks.len() == 1));
    }

    #[test]
    fn a_member_that_waits_too_long_plays_from_the_position_of_the_player() {
        let mut rig = GuestRig::new(quick_config());
        rig.player.state_mut().seekable = false;
        rig.player.set_pts(Some(0.0));
        start_track(&mut rig, 60 * SECOND);
        // After the limit the member plays, and it does not seek.
        assert!(rig.try_until(2000, |rig| !rig.player.state().paused));
        assert!(rig.player.state().seeks.is_empty());
        // The error is large and the player cannot seek: the member uses the largest change of the speed. It never
        // seeks.
        assert!(rig.try_until(2000, |rig| {
            rig.player
                .state()
                .speeds
                .last()
                .is_some_and(|speed| *speed > 1.019)
        }));
        rig.wait(300);
        assert!(rig.player.state().seeks.is_empty());
        assert_eq!(rig.guest.stats().seeks, 0);

        // When the data is there, the control loop seeks.
        rig.player.state_mut().seekable = true;
        assert!(rig.try_until(2000, |rig| !rig.player.state().seeks.is_empty()));
        assert_eq!(rig.guest.stats().seeks, 1);
    }

    #[test]
    fn a_paused_host_and_a_player_that_cannot_seek_waits_as_well() {
        let mut rig = GuestRig::new(quick_config());
        rig.player.state_mut().seekable = false;
        assert!(rig.try_until(3000, |rig| rig.guest.clock_sync().is_settled()));
        let mut state = playing_from(&rig.clock, 30 * SECOND);
        state.playing = false;
        rig.handle_state(&state);
        rig.restarted();
        rig.wait(100);
        assert!(rig.player.state().seeks.is_empty());
        assert_eq!(rig.guest.stats().waits, 1);
        // A paused member does not start to play after the limit.
        rig.wait(400);
        assert!(rig.player.state().paused);
        rig.player.state_mut().seekable = true;
        assert!(rig.try_until(2000, |rig| rig.player.state().seeks.len() == 1));
        assert_eq!(rig.player.state().seeks[0], 30.0);
    }

    #[test]
    fn a_small_error_is_a_speed_change_and_never_a_seek() {
        let mut rig = GuestRig::new(quick_config());
        let start = rig.clock.now_ns();
        // The player is 100 ms behind the host all the time.
        let clock = rig.clock.clone();
        rig.player
            .set_pts_fn(move || Some((clock.now_ns() - start - 100_000_000) as f64 / 1e9));
        let mut state = playing_from(&rig.clock, 0);
        state.host_time_ns = start;
        assert!(rig.try_until(3000, |rig| rig.guest.clock_sync().is_settled()));
        rig.handle_state(&state);
        rig.restarted();
        rig.restarted(); // the hold ends
        assert!(rig.try_until(2000, |rig| !rig.player.state().paused));
        rig.wait(500);
        assert!(!rig.player.state().speeds.is_empty());
        assert_eq!(rig.guest.stats().seeks, 0);
        assert!(rig.guest.stats().speed_changes >= 1);
    }

    #[test]
    fn a_late_start_on_a_transcoded_stream_loads_the_stream_at_a_whole_second_ahead_and_starts_there()
     {
        let mut rig = GuestRig::new(quick_config());
        rig.player.state_mut().seekable = false;
        rig.player.state_mut().transcoded = true;
        let start = rig.clock.now_ns();
        // The position of the player is the position in the song: the stream starts at the second that the member
        // gave.
        let clock = rig.clock.clone();
        let player = rig.player.clone();
        rig.player.set_pts_fn(move || {
            let seeks = player.state().seeks.clone();
            Some(seeks.last().map_or(0.0, |last| {
                *last + (clock.now_ns() - start) as f64 / 1e9 - 1.0
            }))
        });
        start_track(&mut rig, 60 * SECOND);
        let state_at = rig.clock.now_ns(); // the state has the position 60 s at about this time
        assert_eq!(rig.player.state().seeks.len(), 1);
        let held = rig.player.state().seeks[0];
        assert_eq!(held, held.floor());
        assert!((60.4..=61.5).contains(&held), "{held}");
        assert_eq!(rig.guest.stats().reloads, 1);
        assert_eq!(rig.guest.stats().waits, 0);
        // The stream is ready. The member holds it paused until the target comes to the held position.
        rig.restarted();
        assert!(rig.player.state().paused);
        assert!(rig.try_until(3000, |rig| !rig.player.state().paused));
        assert!(((rig.clock.now_ns() - state_at) as f64 / 1e9 + 60.0 - held).abs() < 0.1);
    }

    #[test]
    fn a_member_does_not_load_the_stream_again_for_a_small_error_or_too_soon() {
        let mut rig = GuestRig::new(quick_config());
        rig.player.state_mut().seekable = false;
        rig.player.state_mut().transcoded = true;
        let start = rig.clock.now_ns();
        let error_ns = std::rc::Rc::new(std::cell::Cell::new(0i64));
        let clock = rig.clock.clone();
        let error = error_ns.clone();
        rig.player.set_pts_fn(move || {
            Some((clock.now_ns() - start) as f64 / 1e9 + 60.0 + error.get() as f64 / 1e9)
        });
        start_track(&mut rig, 60 * SECOND);
        rig.restarted();
        assert!(rig.try_until(3000, |rig| !rig.player.state().paused));
        assert_eq!(rig.guest.stats().reloads, 1);

        // An error of 1 s is below the threshold: the speed is the tool.
        error_ns.set(-SECOND);
        rig.wait(300);
        assert_eq!(rig.guest.stats().reloads, 1);
        assert!(rig.guest.stats().speed_changes >= 1);
        assert_eq!(rig.guest.stats().seeks, 0);
        // An error of 3 s is above the threshold, but the last load was a moment ago: no new load, only the speed.
        error_ns.set(-3 * SECOND);
        rig.wait(500);
        assert_eq!(rig.guest.stats().reloads, 1);
        assert_eq!(rig.player.state().seeks.len(), 1);
        assert_eq!(rig.guest.stats().seeks, 0);
    }

    #[test]
    fn a_large_error_after_the_cooldown_loads_the_stream_again_at_the_target() {
        let mut config = quick_config();
        config.reload_cooldown_ns = 300_000_000;
        let mut rig = GuestRig::new(config);
        rig.player.state_mut().seekable = false;
        rig.player.state_mut().transcoded = true;
        let start = rig.clock.now_ns();
        let error_ns = std::rc::Rc::new(std::cell::Cell::new(0i64));
        let clock = rig.clock.clone();
        let error = error_ns.clone();
        rig.player.set_pts_fn(move || {
            Some((clock.now_ns() - start) as f64 / 1e9 + 60.0 + error.get() as f64 / 1e9)
        });
        start_track(&mut rig, 60 * SECOND);
        rig.restarted();
        assert!(rig.try_until(3000, |rig| !rig.player.state().paused));
        error_ns.set(-3 * SECOND);
        assert!(rig.try_until(3000, |rig| rig.guest.stats().reloads == 2));
        // The audio stops while the new stream loads, and the new position is ahead of the target by the lead.
        assert!(rig.player.state().paused);
        assert_eq!(rig.player.state().seeks.len(), 2);
        let last = *rig.player.state().seeks.last().unwrap();
        assert!(last > 60.0 + (rig.clock.now_ns() - start) as f64 / 1e9);
        assert_eq!(last, last.floor());
        assert_eq!(rig.guest.stats().seeks, 0);
    }

    #[test]
    fn a_stream_that_can_seek_gets_normal_seeks_and_no_new_stream() {
        let mut rig = GuestRig::new(quick_config());
        rig.player.state_mut().seekable = true; // direct play, or a transcode that is in the cache
        rig.player.state_mut().transcoded = true;
        rig.player.set_pts(Some(0.0));
        start_track(&mut rig, 60 * SECOND);
        assert!(rig.try_until(2000, |rig| rig.player.state().seeks.len() == 1));
        let first = rig.player.state().seeks[0];
        assert!(first > 60.0 && first < 60.5);
        assert_ne!(first, first.floor());
        assert_eq!(rig.guest.stats().reloads, 0);
    }

    #[test]
    fn a_track_that_the_player_started_by_itself_is_taken_without_a_load() {
        let mut rig = GuestRig::new(quick_config());
        start_track(&mut rig, 0);
        rig.guest.expect_advance();
        rig.take_output();
        // The heartbeat of the old track changes nothing.
        let old = playing_from(&rig.clock, 5 * SECOND);
        rig.handle_state(&old);
        assert_eq!(rig.player.state().loads.len(), 1);
        // The new track is the track that plays already.
        let mut next = playing_from(&rig.clock, 0);
        next.seq = 2;
        next.track_id = Text::from("next");
        rig.handle_state(&next);
        assert_eq!(rig.player.state().loads.len(), 1);
        assert!(!rig.player.state().paused);
    }

    #[test]
    fn an_empty_track_id_stops_the_member() {
        let mut rig = GuestRig::new(quick_config());
        start_track(&mut rig, 0);
        let state = StateMessage {
            seq: 2,
            ..StateMessage::default()
        };
        rig.handle_state(&state);
        // The same track loads again, because the member forgot it.
        let again = playing_from(&rig.clock, 0);
        rig.handle_state(&again);
        assert_eq!(rig.player.state().loads.len(), 2);
    }

    #[test]
    fn the_pings_go_in_a_burst_and_then_at_the_normal_interval() {
        let mut rig = GuestRig::new(SyncGuestConfig::default());
        rig.guest.start();
        let output = rig.guest.take_output();
        assert_eq!(
            output[0],
            GuestOutput::Timer(TimerCommand::Start {
                timer: GuestTimer::Ping,
                interval_ms: 50,
                single_shot: false
            })
        );
        assert!(matches!(output[1], GuestOutput::Ping(_)));
        for _ in 0..14 {
            rig.guest.on_timer(GuestTimer::Ping);
            assert_eq!(rig.guest.take_output().len(), 1);
        }
        // The 16th ping starts the timer again with the normal interval.
        rig.guest.on_timer(GuestTimer::Ping);
        let output = rig.guest.take_output();
        assert_eq!(
            output[0],
            GuestOutput::Timer(TimerCommand::Start {
                timer: GuestTimer::Ping,
                interval_ms: 2000,
                single_shot: false
            })
        );
        rig.guest.on_timer(GuestTimer::Ping);
        assert_eq!(rig.guest.take_output().len(), 1);
    }

    #[test]
    fn a_state_before_the_clock_sync_has_settled_waits() {
        let mut rig = GuestRig::new(quick_config());
        let state = playing_from(&rig.clock, 0);
        rig.handle_state(&state);
        assert!(rig.player.state().loads.is_empty());
        // The clock sync settles: the member applies the state.
        assert!(rig.try_until(3000, |rig| !rig.player.state().loads.is_empty()));
    }

    #[test]
    fn a_player_value_and_a_player_clone_are_the_same_player() {
        let player = ScriptedPlayer::default();
        let other = player.clone();
        other.state_mut().seekable = false;
        assert!(!player.state().seekable);
    }

    #[test]
    fn control_tick_checks_threshold_and_cooldown_before_reload_start() {
        use std::cell::Cell;
        use std::rc::Rc;

        struct CountingPlayer {
            inner: ScriptedPlayer,
            reload_calls: Rc<Cell<usize>>,
        }

        impl SyncPlayer for CountingPlayer {
            fn load(&mut self, url: &str, start_paused: bool) {
                self.inner.load(url, start_paused);
            }
            fn seek(&mut self, seconds: f64) {
                self.inner.seek(seconds);
            }
            fn set_paused(&mut self, paused: bool) {
                self.inner.set_paused(paused);
            }
            fn set_speed(&mut self, speed: f64) {
                self.inner.set_speed(speed);
            }
            fn audio_pts(&self) -> Option<f64> {
                self.inner.audio_pts()
            }
            fn can_seek_to(&self, seconds: f64) -> bool {
                self.inner.can_seek_to(seconds)
            }
            fn reload_start(&self, seconds: f64) -> Option<f64> {
                self.reload_calls.set(self.reload_calls.get() + 1);
                self.inner.reload_start(seconds)
            }
        }

        let reload_calls = Rc::new(Cell::new(0));
        let inner = ScriptedPlayer::default();
        inner.state_mut().seekable = false;
        inner.state_mut().transcoded = true;

        let clock = ManualClock::new();
        let clock_ref = clock.clone();
        let error_ns = Rc::new(Cell::new(0i64));
        let err_ref = error_ns.clone();
        let start_ns = clock.now_ns();
        inner.set_pts_fn(move || {
            Some((clock_ref.now_ns() - start_ns) as f64 / 1e9 + 60.0 + err_ref.get() as f64 / 1e9)
        });

        let mut guest = SyncGuest::new(
            clock.clone(),
            CountingPlayer {
                inner: inner.clone(),
                reload_calls: reload_calls.clone(),
            },
            quick_config(),
        );
        guest.start();
        for _ in 0..16 {
            let t1 = clock.now_ns();
            guest.handle_pong(&PongMessage { t1, t2: t1, t3: t1 });
            clock.advance_ns(50_000_000);
        }
        assert!(guest.clock_sync().is_settled());

        let state = playing_from(&clock, 60 * SECOND);
        guest.handle_state(&state);
        guest.on_restarted();
        guest.on_restarted();
        clock.advance_ns(SECOND);
        guest.on_timer(GuestTimer::Start);
        // Reset count after initial begin_seek reload.
        reload_calls.set(0);

        // Small error (50 ms <= seek_threshold 150 ms): reload_start must not be queried.
        error_ns.set(50_000_000);
        clock.advance_ns(20_000_000);
        guest.on_timer(GuestTimer::Control);
        assert_eq!(reload_calls.get(), 0);

        // Huge error (-3 s) while within cooldown (5 s): can_seek_to is false so reload_start is not queried.
        error_ns.set(-3 * SECOND);
        clock.advance_ns(20_000_000);
        guest.on_timer(GuestTimer::Control);
        assert_eq!(reload_calls.get(), 0);

        // After cooldown expires, reload_start IS queried (once in run_control, once in begin_seek).
        clock.advance_ns(5 * SECOND);
        guest.on_timer(GuestTimer::Control);
        assert_eq!(reload_calls.get(), 2);
        assert_eq!(guest.stats().reloads, 2);
    }
}
