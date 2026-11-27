// SPDX-License-Identifier: GPL-3.0-or-later
//! The speed and the pitch correction through the core: the choice of the user, and the lock of the group.

use super::*;

#[test]
fn the_pitch_correction_is_on_by_default_and_the_user_can_change_it() {
    let mut harness = Harness::connected(RecordingTransport::ok());
    harness.until("the default", |h| h.player.pitch_correction);
    assert!(!harness.player.speed_locked);
    harness.core.send(Command::SetPitchCorrection(false));
    harness.until("off", |h| !h.player.pitch_correction);
    harness.core.send(Command::SetPitchCorrection(true));
    harness.until("on", |h| h.player.pitch_correction);
}

#[test]
fn the_group_locks_the_speed_and_the_user_speed_returns_when_the_group_ends() {
    let clock = TestClock::new();
    let (mut host, _) = Harness::connected_group_timed(queue_of_two(), &clock, None, 1);
    let (mut member, _) = Harness::connected_group_timed(RecordingTransport::ok(), &clock, None, 1);
    member.core.send(Command::SetSpeed(2.0));
    member.core.send(Command::SetPitchCorrection(false));
    member.until("the speed of the user", |h| {
        h.player.speed == 2.0 && !h.player.pitch_correction
    });

    host.core.send(Command::GroupHost {
        group_name: "Group".to_owned(),
        display_name: "Host".to_owned(),
        mode: crate::GroupMode::Equal,
        port: 0,
    });
    host.until("the group of the host", |h| {
        h.group.in_group && h.group.port != 0 && !h.group.join_key.is_empty()
    });
    host.until("the speed of the host is locked", |h| h.player.speed_locked);
    member.core.send(Command::GroupJoin {
        address: "127.0.0.1".to_owned(),
        port: host.group.port,
        key: host.group.join_key.clone(),
        name: "Member".to_owned(),
    });
    member.until("the member in the group", |h| {
        h.group.in_group && h.group.members.len() == 2
    });
    member.until("the speed of the member is locked", |h| {
        h.player.speed_locked
    });

    // The user cannot change the speed while the group owns it. The commands run before the leave.
    member.core.send(Command::SetSpeed(3.0));
    member.core.send(Command::SetPitchCorrection(true));
    member.core.send(Command::GroupLeave);
    member.until("the lock ends", |h| !h.player.speed_locked);
    assert_eq!(member.player.speed, 2.0);
    assert!(!member.player.pitch_correction);

    host.core.send(Command::GroupLeave);
}
