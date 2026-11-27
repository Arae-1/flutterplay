// SPDX-License-Identifier: GPL-3.0-or-later
//! A group in virtual time: one host and members on simulated links. It replaces the real time and the real mpv
//! players of `tst_syncsession.cpp` and of the sync test tool (`tools/synctest.cpp`).
//!
//! All machines, links, and players run on one base clock (the true time).
//! Each member has its own `SkewedClock`.
//! The world runs the timers of the machines and the links.
//! It gives the events of the players to the machines.
//! It moves the messages between them.

use super::clock::{ManualClock, SkewedClock};
use super::delaymodel::DelayConfig;
use super::simplayer::{PlayerEvent, SimPlayer, SimPlayerConfig};
use super::simulatedlink::{LinkTimer, SimulatedLink};
use super::timers::VirtualTimers;
use crate::clock::Clock;
use crate::syncguest::{GuestOutput, GuestTimer, SyncGuest, SyncGuestConfig};
use crate::synchost::{HostOutput, HostTimer, SyncHost, SyncHostConfig};
use crate::syncmath::PositionReading;
use crate::syncplayer::SyncPlayer;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Host(HostTimer),
    Guest(usize, GuestTimer),
    Link(usize, LinkTimer),
}

/// One simulated device: a clock, a player, a member, and the link to the host.
pub struct Device {
    pub clock: SkewedClock<ManualClock>,
    pub player: SimPlayer,
    pub guest: SyncGuest<SkewedClock<ManualClock>, SimPlayer>,
    link: SimulatedLink<ManualClock>,
}

/// The time of the base clock at the start. A system clock has a late time too.
const START_NS: i64 = 1_000_000_000_000;

/// A host and its members.
pub struct World {
    pub clock: ManualClock,
    pub host_player: SimPlayer,
    pub host: SyncHost<ManualClock, SimPlayer>,
    pub devices: Vec<Device>,
    timers: VirtualTimers<Key>,
}

impl World {
    pub fn new(host_config: SyncHostConfig, player_config: SimPlayerConfig) -> Self {
        let clock = ManualClock::new();
        clock.set_now_ns(START_NS);
        let host_player = SimPlayer::new(clock.clone(), player_config);
        let host = SyncHost::new(clock.clone(), host_player.clone(), host_config);
        Self {
            clock,
            host_player,
            host,
            devices: Vec::new(),
            timers: VirtualTimers::new(),
        }
    }

    /// Add a member. Its clock shows `clock_offset_ns` when the base clock shows 0.
    /// It has a rate error of `drift_ppm`.
    /// The member does not start until the test calls `start_guest`.
    /// The host sends each state to all members at once, also to a member that has not started.
    /// The link holds it for the modelled delay.
    pub fn add_device(
        &mut self,
        clock_offset_ns: i64,
        drift_ppm: f64,
        to_host: DelayConfig,
        to_guest: DelayConfig,
        guest_config: SyncGuestConfig,
        player_config: SimPlayerConfig,
    ) -> usize {
        let clock = SkewedClock::new(self.clock.clone(), clock_offset_ns, drift_ppm);
        let player = SimPlayer::new(self.clock.clone(), player_config);
        let guest = SyncGuest::new(clock.clone(), player.clone(), guest_config);
        let link = SimulatedLink::new(self.clock.clone(), to_host, to_guest);
        self.devices.push(Device {
            clock,
            player,
            guest,
            link,
        });
        self.devices.len() - 1
    }

    /// Call a function of the host and handle the output.
    pub fn with_host<R>(
        &mut self,
        call: impl FnOnce(&mut SyncHost<ManualClock, SimPlayer>) -> R,
    ) -> R {
        let result = call(&mut self.host);
        self.drain();
        result
    }

    /// Call a function of a member and handle the output.
    pub fn with_guest<R>(
        &mut self,
        index: usize,
        call: impl FnOnce(&mut SyncGuest<SkewedClock<ManualClock>, SimPlayer>) -> R,
    ) -> R {
        let result = call(&mut self.devices[index].guest);
        self.drain();
        result
    }

    /// One reading of the audio position of a player, on the base clock.
    pub fn read(&self, player: &SimPlayer) -> Option<PositionReading> {
        let pts = player.audio_pts()?;
        Some(PositionReading {
            position_ns: (pts * 1e9) as i64,
            read_at_ns: self.clock.now_ns(),
            speed: player.speed(),
        })
    }

    /// Let `duration_ms` of virtual time pass (`QTest::qWait`).
    pub fn wait(&mut self, duration_ms: i64) {
        let end = self.clock.now_ns() + duration_ms * 1_000_000;
        while self.step(end) {}
        self.clock.set_now_ns(end);
    }

    /// Let virtual time pass until the condition is true, in steps of 50 ms, for at most `timeout_ms`
    /// (`QTRY_VERIFY_WITH_TIMEOUT`). The result tells whether the condition became true.
    pub fn try_until(&mut self, timeout_ms: i64, condition: impl Fn(&World) -> bool) -> bool {
        let mut passed = 0;
        loop {
            if condition(self) {
                return true;
            }
            if passed >= timeout_ms {
                return false;
            }
            self.wait(50);
            passed += 50;
        }
    }

    /// Run the next event that is due at or before `end_ns`. The result is false when there is none.
    fn step(&mut self, end_ns: i64) -> bool {
        // An event of a player comes first when it is at the same time as a timer.
        let mut player_event: Option<(i64, Option<usize>)> = None;
        let mut consider = |at: Option<i64>, owner: Option<usize>| {
            if let Some(at) = at
                && at <= end_ns
                && player_event.is_none_or(|(best, _)| at < best)
            {
                player_event = Some((at, owner));
            }
        };
        consider(self.host_player.next_event_ns(), None);
        for (index, device) in self.devices.iter().enumerate() {
            consider(device.player.next_event_ns(), Some(index));
        }
        let timer_at = self.timers.next_deadline_ns().filter(|at| *at <= end_ns);
        match (player_event, timer_at) {
            (Some((at, owner)), timer) if timer.is_none_or(|timer| at <= timer) => {
                self.clock.set_now_ns(at.max(self.clock.now_ns()));
                self.deliver_player_event(owner);
            }
            (_, Some(_)) => {
                if let Some((key, deadline)) = self.timers.pop_due(end_ns) {
                    self.clock.set_now_ns(deadline.max(self.clock.now_ns()));
                    self.fire(key);
                }
            }
            _ => return false,
        }
        self.drain();
        true
    }

    fn deliver_player_event(&mut self, owner: Option<usize>) {
        let now = self.clock.now_ns();
        match owner {
            None => {
                if let Some((_, event)) = self.host_player.pop_event(now) {
                    match event {
                        PlayerEvent::Loaded => self.host.on_loaded(),
                        PlayerEvent::Restarted => self.host.on_restarted(),
                    }
                }
            }
            Some(index) => {
                let device = &mut self.devices[index];
                if let Some((_, PlayerEvent::Restarted)) = device.player.pop_event(now) {
                    device.guest.on_restarted();
                }
            }
        }
    }

    fn fire(&mut self, key: Key) {
        match key {
            Key::Host(timer) => self.host.on_timer(timer),
            Key::Guest(index, timer) => self.devices[index].guest.on_timer(timer),
            Key::Link(index, timer) => {
                let device = &mut self.devices[index];
                let commands = device.link.on_timer(timer, &self.host, &mut device.guest);
                let now = self.clock.now_ns();
                for command in commands {
                    self.timers
                        .apply(now, |timer| Key::Link(index, timer), command);
                }
            }
        }
    }

    /// Handle the output of the host and the members until there is none: a state goes to all links, a ping goes to
    /// the link of its member, and a timer command goes to the timers.
    fn drain(&mut self) {
        loop {
            let mut quiet = true;
            let now = self.clock.now_ns();
            for item in self.host.take_output() {
                quiet = false;
                match item {
                    HostOutput::StateChanged(state) => {
                        for (index, device) in self.devices.iter_mut().enumerate() {
                            if let Some(command) = device.link.send_state(state.clone()) {
                                self.timers
                                    .apply(now, |timer| Key::Link(index, timer), command);
                            }
                        }
                    }
                    HostOutput::Timer(command) => self.timers.apply(now, Key::Host, command),
                }
            }
            for (index, device) in self.devices.iter_mut().enumerate() {
                for item in device.guest.take_output() {
                    quiet = false;
                    match item {
                        GuestOutput::Ping(ping) => {
                            if let Some(command) = device.link.send_ping(ping) {
                                self.timers
                                    .apply(now, |timer| Key::Link(index, timer), command);
                            }
                        }
                        GuestOutput::Phase { .. } | GuestOutput::Track { .. } => {}
                        GuestOutput::Timer(command) => {
                            self.timers
                                .apply(now, |timer| Key::Guest(index, timer), command);
                        }
                    }
                }
            }
            if quiet {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syncmath::offset_between;
    use flutterplay_group_wire::Text;

    const MS: i64 = 1_000_000;
    const SECOND: i64 = 1_000_000_000;

    fn delay(delay_ns: i64, jitter_ns: i64, seed: u64) -> DelayConfig {
        DelayConfig {
            delay_ns,
            jitter_ns,
            seed,
        }
    }

    /// The offset of the audio position of a member to the host. No value when a player has no position.
    fn ahead(world: &World, index: usize) -> Option<i64> {
        let reference = world.read(&world.host_player)?;
        let reading = world.read(&world.devices[index].player)?;
        Some(offset_between(&reference, &reading))
    }

    // membersStayWithin20MsOfTheHost
    #[test]
    fn members_stay_within_20_ms_of_the_host() {
        let mut world = World::new(SyncHostConfig::default(), SimPlayerConfig::default());
        for i in 0..2u64 {
            // Different start times and rate errors of +100 ppm and -100 ppm.
            world.add_device(
                (i as i64 + 1) * 37 * SECOND + 123_456_789,
                if i % 2 == 0 { 100.0 } else { -100.0 },
                delay(15 * MS, 5 * MS, 1 + 2 * i),
                delay(15 * MS, 5 * MS, 2 + 2 * i),
                SyncGuestConfig::default(),
                SimPlayerConfig::default(),
            );
        }
        for i in 0..2 {
            world.with_guest(i, |guest| guest.start());
        }
        world.with_host(|host| {
            host.start_track(&Text::from("track"), "clicks.wav", 1500 * MS, true)
        });

        // Wait until both members play, then let the controller settle.
        assert!(world.try_until(15_000, |world| {
            world
                .devices
                .iter()
                .all(|device| device.guest.last_error_ns().is_some())
        }));
        world.wait(3000);

        let mut worst = 0i64;
        for _ in 0..20 {
            for i in 0..2 {
                worst = worst.max(ahead(&world, i).expect("a reading").abs());
            }
            world.wait(100);
        }
        eprintln!("worst offset {:.3} ms", worst as f64 / 1e6);
        assert!(worst < 20 * MS, "worst offset {} ms", worst as f64 / 1e6);

        // The clock estimate of each member is close to the true offset between the clocks.
        for device in &world.devices {
            let true_offset = world.clock.now_ns() - device.clock.now_ns();
            let error = (device.guest.clock_sync().offset_ns() - true_offset).abs();
            eprintln!("clock error {:.3} ms", error as f64 / 1e6);
            assert!(error < 5 * MS, "clock error {} ms", error as f64 / 1e6);
        }
    }

    // theLatencyOffsetChangesWhileTheMemberPlays
    #[test]
    fn the_latency_offset_changes_while_the_member_plays() {
        let mut world = World::new(SyncHostConfig::default(), SimPlayerConfig::default());
        world.add_device(
            0,
            0.0,
            delay(5 * MS, MS, 1),
            delay(5 * MS, MS, 2),
            SyncGuestConfig::default(),
            SimPlayerConfig::default(),
        );
        world.with_guest(0, |guest| guest.start());
        world.with_host(|host| {
            host.start_track(&Text::from("track"), "clicks.wav", 1000 * MS, true)
        });
        assert!(world.try_until(15_000, |world| {
            world.devices[0].guest.last_error_ns().is_some()
        }));
        world.wait(1500);

        // A positive offset puts the member ahead of the host by this time. The member seeks, because the step is
        // above 150 ms.
        const OFFSET: i64 = 400 * MS;
        world.with_guest(0, |guest| guest.set_latency_offset_ns(OFFSET));
        assert_eq!(world.devices[0].guest.latency_offset_ns(), OFFSET);
        let near = |target: i64| {
            move |world: &World| (ahead(world, 0).unwrap_or(0) - target).abs() < 30 * MS
        };
        assert!(world.try_until(10_000, near(OFFSET)));
        // Back to 0: the member is in step with the host again.
        world.with_guest(0, |guest| guest.set_latency_offset_ns(0));
        assert!(world.try_until(10_000, near(0)));
    }

    // membersFollowPauseResumeAndSeek
    #[test]
    fn members_follow_pause_resume_and_seek() {
        let mut world = World::new(SyncHostConfig::default(), SimPlayerConfig::default());
        world.add_device(
            0,
            0.0,
            delay(5 * MS, MS, 1),
            delay(5 * MS, MS, 2),
            SyncGuestConfig::default(),
            SimPlayerConfig::default(),
        );
        world.with_guest(0, |guest| guest.start());
        world.with_host(|host| {
            host.start_track(&Text::from("track"), "clicks.wav", 1000 * MS, true)
        });
        assert!(world.try_until(15_000, |world| {
            world.devices[0].guest.last_error_ns().is_some()
        }));

        // Pause: both players stop, at the same position.
        world.with_host(|host| host.set_paused(true));
        assert!(world.try_until(5000, |world| world.devices[0].player.is_paused()));
        assert!(world.host_player.is_paused());
        assert!(world.host.current_state().position_ns > 0);
        assert!(!world.host.current_state().playing);
        world.wait(300);
        let guest_pts = world.devices[0].player.audio_pts().unwrap();
        let host_pts = world.host_player.audio_pts().unwrap();
        assert!((guest_pts - host_pts).abs() < 0.2);

        // Seek while paused: the member moves to the position and stays paused.
        world.with_host(|host| host.seek_to(30 * SECOND));
        assert!(world.try_until(5000, |world| {
            world.devices[0]
                .player
                .audio_pts()
                .is_some_and(|pts| (pts - 30.0).abs() < 0.5)
        }));
        assert!(world.devices[0].player.is_paused());

        // Resume and seek while playing: the member follows.
        world.with_host(|host| host.set_paused(false));
        assert!(world.try_until(5000, |world| !world.devices[0].player.is_paused()));
        world.with_host(|host| host.seek_to(10 * SECOND));
        assert!(world.try_until(5000, |world| {
            world
                .host_player
                .audio_pts()
                .is_some_and(|pts| (pts - 10.5).abs() < 1.0)
        }));
        world.wait(2500);
        let offset = ahead(&world, 0).expect("a reading");
        eprintln!("offset after the seek {:.3} ms", offset as f64 / 1e6);
        assert!(offset.abs() < 20 * MS, "{}", offset as f64 / 1e6);

        // No track: the member gets the empty track id.
        world.with_host(|host| host.stop_track());
        assert!(world.host.current_state().track_id.is_empty());
    }
}
