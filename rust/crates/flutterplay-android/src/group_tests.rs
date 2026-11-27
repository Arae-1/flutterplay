// SPDX-License-Identifier: GPL-3.0-or-later
//! End-to-end tests for group listening through `CoreHandle`.

use crate::group::{GroupModeView, GroupRoleView};
use crate::test_support::{Fixture, wait_for};

#[test]
fn host_join_mode_mute_offset_and_leave_work_end_to_end() {
    let host = Fixture::start(Default::default());
    let member = Fixture::start(Default::default());

    host.handle.group_host(
        "Test group".to_owned(),
        "Host".to_owned(),
        GroupModeView::Equal,
        0,
    );
    wait_for("host in group", || {
        host.collector
            .last_group()
            .is_some_and(|g| g.in_group && g.port != 0 && !g.join_key.is_empty())
    });

    let host_state = host.collector.last_group().expect("host group state");
    assert_eq!(host_state.role, GroupRoleView::Host);
    assert_eq!(host_state.group_name, "Test group");
    assert_eq!(host_state.members.len(), 1);
    assert_eq!(host_state.host_address, None);

    member.handle.group_join(
        "127.0.0.1".to_owned(),
        host_state.port,
        host_state.join_key.clone(),
        "Guest".to_owned(),
    );
    wait_for("member in group", || {
        member
            .collector
            .last_group()
            .is_some_and(|g| g.in_group && g.members.len() == 2)
    });

    let member_state = member.collector.last_group().expect("member group state");
    assert_eq!(member_state.role, GroupRoleView::Member);
    assert!(member_state.can_control);
    assert_eq!(member_state.port, host_state.port);
    assert_eq!(member_state.host_address.as_deref(), Some("127.0.0.1"));

    host.handle.group_set_mode(GroupModeView::HostControl);
    wait_for("member sees host control mode", || {
        member
            .collector
            .last_group()
            .is_some_and(|g| g.mode == GroupModeView::HostControl && !g.can_control)
    });

    member.handle.group_set_mute(true);
    member.handle.group_set_latency_offset(125);
    wait_for("member mute and offset updated", || {
        member
            .collector
            .last_group()
            .is_some_and(|g| g.muted && g.latency_offset_ms == 125)
    });

    member.handle.group_leave();
    wait_for("member left group", || {
        member
            .collector
            .last_group()
            .is_some_and(|g| !g.in_group && g.role == GroupRoleView::None && g.port == 0 && g.host_address.is_none())
    });

    host.handle.group_leave();
    wait_for("host ended group", || {
        host.collector
            .last_group()
            .is_some_and(|g| !g.in_group && g.role == GroupRoleView::None)
    });
}
