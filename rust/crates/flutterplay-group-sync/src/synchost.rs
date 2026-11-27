// SPDX-License-Identifier: GPL-3.0-or-later
//! The playback side of the host (`synchost.*` of the C++ code).
//!
//! The host plays a track, answers clock pings, and tells the members the state.
//! The machine does not know how the messages travel.
//! The owner sends each `StateChanged` of the output to the members.
//! The owner passes each ping to `handle_ping`.

use flutterplay_group_wire::Text;
use flutterplay_group_wire::sync::{PingMessage, PongMessage, StateMessage};

use crate::clock::Clock;
use crate::syncplayer::SyncPlayer;
use crate::timer::{TimerCommand, start_command};

/// The lead of a resume before the track has started.
const RESUME_LEAD_NS: i64 = 200_000_000;
/// A position below this limit, right after a gapless switch, belongs to the new track.
const ADOPTED_POSITION_LIMIT_S: f64 = 3.0;
const ADOPT_MAX_TRIES: i32 = 20;
/// The interval of the timer that waits for the position of an adopted track.
const ADOPT_INTERVAL_MS: i64 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncHostConfig {
    pub heartbeat_interval_ms: i32,
}

impl Default for SyncHostConfig {
    fn default() -> Self {
        Self {
            heartbeat_interval_ms: 2000,
        }
    }
}

/// The timers of the host. The owner runs them (see `TimerCommand`) and calls `SyncHost::on_timer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostTimer {
    /// Repeating. Gives the state at each interval.
    Heartbeat,
    /// Single shot. Starts the playback at the planned time.
    Start,
    /// Repeating. Waits for the position of a track that started by itself.
    Adopt,
}

/// An item of the output of the host. The owner takes the items with `take_output` after each call and handles them
/// in the order of the list.
#[derive(Clone, Debug, PartialEq)]
pub enum HostOutput {
    /// The state changed, or the heartbeat timer ran (`stateChanged` of the C++ code).
    StateChanged(StateMessage),
    Timer(TimerCommand<HostTimer>),
}

/// The playback side of the host. It plays a track, answers clock pings, and tells the members the state.
pub struct SyncHost<C: Clock, P: SyncPlayer> {
    clock: C,
    player: P,
    config: SyncHostConfig,
    output: Vec<HostOutput>,
    track_id: Text,
    start_time_ns: i64,
    /// The file of the track is ready.
    loaded: bool,
    /// The player was unpaused for this track.
    started: bool,
    /// The wish: the track plays.
    playing: bool,
    /// The track started by itself. The position is not known yet.
    adopting: bool,
    publish_on_restart: bool,
    adopt_tries: i32,
    frozen_position_ns: i64,
    frozen_time_ns: i64,
    seq: u64,
}

impl<C: Clock, P: SyncPlayer> SyncHost<C, P> {
    /// `clock` is the clock of the host. It is the time reference of the group. `player` is the player of the host.
    pub fn new(clock: C, player: P, config: SyncHostConfig) -> Self {
        Self {
            clock,
            player,
            config,
            output: Vec::new(),
            track_id: Text::null(),
            start_time_ns: 0,
            loaded: false,
            started: false,
            playing: false,
            adopting: false,
            publish_on_restart: false,
            adopt_tries: 0,
            frozen_position_ns: 0,
            frozen_time_ns: 0,
            seq: 0,
        }
    }

    pub fn player(&self) -> &P {
        &self.player
    }

    pub fn player_mut(&mut self) -> &mut P {
        &mut self.player
    }

    /// Take the output that the calls made since the last call of this function.
    pub fn take_output(&mut self) -> Vec<HostOutput> {
        std::mem::take(&mut self.output)
    }

    /// Load a track. With `playing` the track starts `lead_ns` after the call, so that the members can load it
    /// first. Without it, the track is held paused at the start.
    pub fn start_track(&mut self, track_id: &Text, url: &str, lead_ns: i64, playing: bool) {
        self.track_id = track_id.clone();
        self.start_time_ns = self.clock.now_ns().wrapping_add(lead_ns);
        self.loaded = false;
        self.started = false;
        self.playing = playing;
        self.adopting = false;
        self.publish_on_restart = false;
        self.stop_timer(HostTimer::Adopt);
        self.stop_timer(HostTimer::Start);
        self.freeze(0);
        self.player.load(url, true);
        self.start_heartbeat();
        self.publish();
    }

    /// The player went on with the next track without a gap. The state goes out when the position of the new track
    /// is known.
    pub fn adopt_track(&mut self, track_id: &Text) {
        self.track_id = track_id.clone();
        self.loaded = true;
        self.started = true;
        self.playing = true;
        self.adopting = true;
        self.publish_on_restart = false;
        self.adopt_tries = 0;
        self.stop_timer(HostTimer::Start);
        self.start_heartbeat();
        self.output.push(HostOutput::Timer(start_command(
            HostTimer::Adopt,
            ADOPT_INTERVAL_MS,
            false,
        )));
    }

    /// Pause or resume the track. The members follow.
    pub fn set_paused(&mut self, paused: bool) {
        if self.track_id.is_empty() || self.playing == !paused {
            return;
        }
        if paused {
            // A track that did not start has the position 0.
            let pts = if self.started && !self.adopting {
                self.player.audio_pts()
            } else {
                None
            };
            self.freeze(pts.map_or(0, |pts| (pts * 1e9) as i64));
            self.stop_timer(HostTimer::Start);
            self.stop_timer(HostTimer::Adopt);
            self.adopting = false;
            self.playing = false;
            self.player.set_paused(true);
        } else {
            self.playing = true;
            if self.started {
                self.player.set_paused(false);
            } else {
                self.start_time_ns = self.clock.now_ns().wrapping_add(RESUME_LEAD_NS);
                if self.loaded {
                    self.on_loaded();
                }
            }
        }
        self.publish();
    }

    /// Move to a position in the track. The state goes out when the player has finished the seek.
    pub fn seek_to(&mut self, position_ns: i64) {
        if self.track_id.is_empty()
            || !self.loaded
            || self.adopting
            || (self.playing && !self.started)
        {
            return;
        }
        self.player.seek(position_ns as f64 / 1e9);
        if self.playing {
            // The audio position is known when the seek has finished.
            self.publish_on_restart = true;
        } else {
            self.freeze(position_ns);
            self.publish();
        }
    }

    /// There is no track any more. The state has an empty track id.
    pub fn stop_track(&mut self) {
        self.track_id = Text::null();
        self.loaded = false;
        self.started = false;
        self.playing = false;
        self.adopting = false;
        self.publish_on_restart = false;
        self.frozen_position_ns = 0;
        self.frozen_time_ns = 0;
        self.stop_timer(HostTimer::Heartbeat);
        self.stop_timer(HostTimer::Start);
        self.stop_timer(HostTimer::Adopt);
        self.publish();
    }

    /// Return the present state. A member that joins later asks for it.
    pub fn current_state(&self) -> StateMessage {
        let mut state = StateMessage {
            seq: self.seq,
            track_id: self.track_id.clone(),
            playing: self.playing,
            speed: 1.0,
            ..StateMessage::default()
        };
        if !self.playing {
            state.position_ns = self.frozen_position_ns;
            state.host_time_ns = self.frozen_time_ns;
            return state;
        }
        // Read the position first and the clock second, so that the two values belong to the same moment.
        let pts = if self.started && !self.adopting {
            self.player.audio_pts()
        } else {
            None
        };
        let now = self.clock.now_ns();
        if let Some(pts) = pts {
            state.position_ns = (pts * 1e9) as i64;
            state.host_time_ns = now;
        } else if self.adopting {
            state.position_ns = 0;
            state.host_time_ns = now;
        } else {
            state.position_ns = 0;
            state.host_time_ns = self.start_time_ns;
        }
        state
    }

    /// Answer a clock ping.
    pub fn handle_ping(&self, ping: &PingMessage) -> PongMessage {
        PongMessage {
            t1: ping.t1,
            t2: self.clock.now_ns(),
            t3: self.clock.now_ns(),
        }
    }

    /// The file of the player is ready (the event `loaded` of the player).
    pub fn on_loaded(&mut self) {
        self.loaded = true;
        if !self.playing {
            return;
        }
        // Start at the planned time. When the file loads late, start at once.
        let wait_ns = self.start_time_ns.wrapping_sub(self.clock.now_ns()).max(0);
        self.output.push(HostOutput::Timer(start_command(
            HostTimer::Start,
            wait_ns / 1_000_000,
            true,
        )));
    }

    /// A seek, or a start after a load, is finished (the event `restarted` of the player).
    pub fn on_restarted(&mut self) {
        if self.publish_on_restart {
            self.publish_on_restart = false;
            self.publish();
        }
    }

    /// A timer of the host ended.
    pub fn on_timer(&mut self, timer: HostTimer) {
        match timer {
            HostTimer::Heartbeat => {
                let state = self.current_state();
                self.output.push(HostOutput::StateChanged(state));
            }
            HostTimer::Start => {
                self.started = true;
                self.player.set_paused(false);
            }
            HostTimer::Adopt => self.try_publish_adopted(),
        }
    }

    fn start_heartbeat(&mut self) {
        let interval = i64::from(self.config.heartbeat_interval_ms);
        self.output.push(HostOutput::Timer(start_command(
            HostTimer::Heartbeat,
            interval,
            false,
        )));
    }

    fn stop_timer(&mut self, timer: HostTimer) {
        self.output
            .push(HostOutput::Timer(TimerCommand::Stop(timer)));
    }

    /// Remember the position and the time of a pause or a seek, for the state while the track does not play.
    fn freeze(&mut self, position_ns: i64) {
        self.frozen_position_ns = position_ns;
        self.frozen_time_ns = self.clock.now_ns();
    }

    fn publish(&mut self) {
        self.seq += 1;
        let state = self.current_state();
        self.output.push(HostOutput::StateChanged(state));
    }

    fn try_publish_adopted(&mut self) {
        // The audio position of the new track is small. The position of the old track is large, and the player may
        // report it for a moment.
        let pts = self.player.audio_pts();
        let known = pts.is_some_and(|pts| (0.0..ADOPTED_POSITION_LIMIT_S).contains(&pts));
        if !known {
            self.adopt_tries += 1;
            if self.adopt_tries < ADOPT_MAX_TRIES {
                return;
            }
        }
        self.stop_timer(HostTimer::Adopt);
        // Without a known position the state has the position 0 at the present time.
        self.adopting = !known;
        self.publish();
        self.adopting = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::clock::ManualClock;
    use crate::testing::scripted::ScriptedPlayer;

    const SECOND: i64 = 1_000_000_000;

    fn host() -> (
        SyncHost<ManualClock, ScriptedPlayer>,
        ManualClock,
        ScriptedPlayer,
    ) {
        let clock = ManualClock::new();
        clock.set_now_ns(100 * SECOND);
        let player = ScriptedPlayer::default();
        (
            SyncHost::new(clock.clone(), player.clone(), SyncHostConfig::default()),
            clock,
            player,
        )
    }

    fn states(output: &[HostOutput]) -> Vec<&StateMessage> {
        output
            .iter()
            .filter_map(|item| match item {
                HostOutput::StateChanged(state) => Some(state),
                HostOutput::Timer(_) => None,
            })
            .collect()
    }

    #[test]
    fn a_new_track_is_published_with_the_start_time_in_the_future() {
        let (mut host, _, player) = host();
        host.start_track(&Text::from("track"), "url", 1_500_000_000, true);
        let output = host.take_output();
        assert_eq!(player.state().loads, ["url"]);
        assert!(player.state().paused);
        let states = states(&output);
        assert_eq!(states.len(), 1);
        assert_eq!(states[0].seq, 1);
        assert!(states[0].playing);
        assert_eq!(states[0].position_ns, 0);
        assert_eq!(states[0].host_time_ns, 101_500_000_000);
        assert!(output.contains(&HostOutput::Timer(TimerCommand::Start {
            timer: HostTimer::Heartbeat,
            interval_ms: 2000,
            single_shot: false
        })));
    }

    #[test]
    fn the_playback_starts_at_the_planned_time() {
        let (mut host, clock, player) = host();
        host.start_track(&Text::from("track"), "url", 1_500_000_000, true);
        host.take_output();
        clock.advance_ns(200_000_000);
        host.on_loaded();
        assert_eq!(
            host.take_output(),
            [HostOutput::Timer(TimerCommand::Start {
                timer: HostTimer::Start,
                interval_ms: 1300,
                single_shot: true
            })]
        );
        host.on_timer(HostTimer::Start);
        assert!(!player.state().paused);
    }

    #[test]
    fn a_file_that_loads_late_starts_at_once() {
        let (mut host, clock, _) = host();
        host.start_track(&Text::from("track"), "url", 1_000_000_000, true);
        host.take_output();
        clock.advance_ns(5 * SECOND);
        host.on_loaded();
        assert_eq!(
            host.take_output(),
            [HostOutput::Timer(TimerCommand::Start {
                timer: HostTimer::Start,
                interval_ms: 0,
                single_shot: true
            })]
        );
    }

    #[test]
    fn a_pause_freezes_the_position_and_a_resume_plans_a_new_start() {
        let (mut host, clock, player) = host();
        host.start_track(&Text::from("track"), "url", 0, true);
        host.on_loaded();
        host.on_timer(HostTimer::Start);
        player.set_pts(Some(12.5));
        host.take_output();

        host.set_paused(true);
        let state = host.current_state();
        assert!(!state.playing);
        assert_eq!(state.position_ns, 12_500_000_000);
        assert_eq!(state.host_time_ns, clock.now_ns());
        assert!(player.state().paused);
        assert_eq!(state.seq, 2);

        // Pause again: nothing changes.
        host.take_output();
        host.set_paused(true);
        assert!(host.take_output().is_empty());

        host.set_paused(false);
        let state = host.current_state();
        assert!(state.playing);
        assert_eq!(state.seq, 3);
        assert!(!player.state().paused);
    }

    #[test]
    fn a_seek_while_playing_is_published_when_the_player_has_restarted() {
        let (mut host, _, player) = host();
        host.start_track(&Text::from("track"), "url", 0, true);
        host.on_loaded();
        host.on_timer(HostTimer::Start);
        player.set_pts(Some(30.0));
        host.take_output();
        host.seek_to(10 * SECOND);
        assert_eq!(player.state().seeks, [10.0]);
        assert!(host.take_output().is_empty());
        host.on_restarted();
        assert_eq!(states(&host.take_output()).len(), 1);
        host.on_restarted();
        assert!(host.take_output().is_empty());
    }

    #[test]
    fn a_track_that_starts_by_itself_is_published_with_its_position() {
        let (mut host, _, player) = host();
        host.adopt_track(&Text::from("next"));
        let output = host.take_output();
        assert!(output.contains(&HostOutput::Timer(TimerCommand::Start {
            timer: HostTimer::Adopt,
            interval_ms: 50,
            single_shot: false
        })));
        // The position of the old track is large: the host waits.
        player.set_pts(Some(200.0));
        host.on_timer(HostTimer::Adopt);
        assert!(states(&host.take_output()).is_empty());
        player.set_pts(Some(0.4));
        host.on_timer(HostTimer::Adopt);
        let output = host.take_output();
        let states = states(&output);
        assert_eq!(states.len(), 1);
        assert_eq!(states[0].position_ns, 400_000_000);
        assert_eq!(states[0].track_id, Text::from("next"));
    }

    #[test]
    fn a_track_that_gives_no_position_is_published_at_the_position_0_after_20_tries() {
        let (mut host, clock, player) = host();
        host.adopt_track(&Text::from("next"));
        host.take_output();
        player.set_pts(None);
        for _ in 0..19 {
            host.on_timer(HostTimer::Adopt);
            assert!(states(&host.take_output()).is_empty());
        }
        host.on_timer(HostTimer::Adopt);
        let output = host.take_output();
        let states = states(&output);
        assert_eq!(states.len(), 1);
        assert_eq!(states[0].position_ns, 0);
        assert_eq!(states[0].host_time_ns, clock.now_ns());
    }

    #[test]
    fn a_stopped_host_gives_an_empty_track_id() {
        let (mut host, clock, player) = host();
        host.start_track(&Text::from("track"), "url", 0, true);
        host.on_loaded();
        host.on_timer(HostTimer::Start);
        player.set_pts(Some(12.5));
        host.set_paused(true);
        assert_eq!(host.current_state().position_ns, 12_500_000_000);
        assert_eq!(host.current_state().host_time_ns, clock.now_ns());

        clock.advance_ns(5 * SECOND);
        host.take_output();
        host.stop_track();
        let output = host.take_output();
        let published = states(&output);
        assert_eq!(published.len(), 1);
        assert!(published[0].track_id.is_empty());
        assert!(!published[0].playing);
        assert_eq!(published[0].position_ns, 0);
        assert_eq!(published[0].host_time_ns, 0);
        assert!(host.current_state().track_id.is_empty());
        assert!(!host.current_state().playing);
        assert_eq!(host.current_state().position_ns, 0);
        assert_eq!(host.current_state().host_time_ns, 0);
        // No track: pause and seek do nothing.
        host.take_output();
        host.set_paused(true);
        host.seek_to(SECOND);
        assert!(host.take_output().is_empty());
    }

    #[test]
    fn the_heartbeat_repeats_the_state_with_the_same_seq() {
        let (mut host, _, _) = host();
        host.start_track(&Text::from("track"), "url", 0, false);
        host.take_output();
        host.on_timer(HostTimer::Heartbeat);
        let output = host.take_output();
        let states = states(&output);
        assert_eq!(states.len(), 1);
        assert_eq!(states[0].seq, 1);
        assert!(!states[0].playing);
    }

    #[test]
    fn a_ping_gets_the_times_of_the_host() {
        let (host, clock, _) = host();
        let pong = host.handle_ping(&PingMessage { t1: 77 });
        assert_eq!(
            pong,
            PongMessage {
                t1: 77,
                t2: clock.now_ns(),
                t3: clock.now_ns()
            }
        );
    }
}
