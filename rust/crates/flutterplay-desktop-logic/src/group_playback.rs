//! The rules of `GroupPlayback`, the object of the group for the UI. It is the Rust port of the rules of the C++ class `GroupPlayback`
//! (`src/group/groupplayback.h`) that the object keeps for the UI. The group itself lives in the core.
//!
//! The object shows the state of the group (`Update::Group`) as properties. `changes` tells which notify signals the object emits for a new
//! state, with the rules of the C++ class: the signal of the members and of the suggestions follow the count, and the signal of the playback
//! state follows the switch of the shuffle and the repeat mode.

use flutterplay_core::{GroupRole, GroupState};

/// The lowest offset of the audio device of a member, in milliseconds.
pub const MIN_LATENCY_OFFSET_MS: i32 = -500;
/// The highest offset of the audio device of a member, in milliseconds.
pub const MAX_LATENCY_OFFSET_MS: i32 = 500;

/// A value out of range gives the nearest limit.
pub fn clamp_latency_offset(offset_ms: i32) -> i32 {
    offset_ms.clamp(MIN_LATENCY_OFFSET_MS, MAX_LATENCY_OFFSET_MS)
}

/// True when the text is a join key: 6 characters from 0-9, A-Z, and a-z.
pub fn is_valid_join_key(text: &str) -> bool {
    flutterplay_group_crypto::join_key::is_valid(text)
}

/// True when the probe at the join says that the group may use another server: fewer than half of the checked songs matched.
pub fn suggests_other_server(matched: i32, checked: i32) -> bool {
    checked > 0 && 2 * matched < checked
}

/// A notify signal of the object for a property that comes from the state of the group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    InGroup,
    Joining,
    Available,
    Reconnecting,
    Role,
    Mode,
    CanControl,
    GroupName,
    JoinKey,
    Port,
    HostAddress,
    PlaybackState,
    Mute,
    Members,
    Suggestions,
    LatencyOffset,
    OtherServerSuspected,
}

/// The notify signals for the change from `old` to `new`, in a fixed order.
pub fn changes(old: &GroupState, new: &GroupState) -> Vec<Change> {
    let mut result = Vec::new();
    let mut check = |changed: bool, change: Change| {
        if changed {
            result.push(change);
        }
    };
    check(old.in_group != new.in_group, Change::InGroup);
    check(old.joining != new.joining, Change::Joining);
    check(old.available != new.available, Change::Available);
    check(old.reconnecting != new.reconnecting, Change::Reconnecting);
    check(old.role != new.role, Change::Role);
    check(old.mode != new.mode, Change::Mode);
    check(old.can_control != new.can_control, Change::CanControl);
    check(old.group_name != new.group_name, Change::GroupName);
    check(old.join_key != new.join_key, Change::JoinKey);
    check(old.port != new.port, Change::Port);
    check(old.host_address != new.host_address, Change::HostAddress);
    check(
        old.shuffle != new.shuffle || old.repeat != new.repeat,
        Change::PlaybackState,
    );
    check(old.muted != new.muted, Change::Mute);
    check(old.members.len() != new.members.len(), Change::Members);
    check(
        old.suggestions.len() != new.suggestions.len(),
        Change::Suggestions,
    );
    check(
        old.latency_offset_ms != new.latency_offset_ms,
        Change::LatencyOffset,
    );
    check(
        old.other_server_suspected != new.other_server_suspected,
        Change::OtherServerSuspected,
    );
    result
}

/// The command for a mute of this device goes out only when the value changed, as the C++ setter does.
pub fn mute_changed(current: bool, wanted: bool) -> bool {
    current != wanted
}

/// Format the group address shown in the UI: `<local_ip>:<port>` when hosting, `<host_address>:<port>` when a member.
pub fn display_address(state: &GroupState, local_ip: Option<&str>) -> String {
    if !state.in_group || state.port == 0 {
        return String::new();
    }
    match state.role {
        GroupRole::Host => {
            let ip = local_ip.filter(|s| !s.is_empty()).unwrap_or("127.0.0.1");
            format!("{ip}:{}", state.port)
        }
        GroupRole::Member => match state.host_address.as_deref().filter(|s| !s.is_empty()) {
            Some(addr) => format!("{addr}:{}", state.port),
            None => String::new(),
        },
        GroupRole::None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flutterplay_core::{GroupMember, GroupMode, GroupRole, GroupSuggestion};
    use flutterplay_queue::RepeatMode;

    #[test]
    fn the_offset_has_limits() {
        assert_eq!(clamp_latency_offset(0), 0);
        assert_eq!(clamp_latency_offset(-600), -500);
        assert_eq!(clamp_latency_offset(501), 500);
        assert_eq!(clamp_latency_offset(-500), -500);
    }

    #[test]
    fn a_join_key_has_six_letters_or_digits() {
        assert!(is_valid_join_key("AbC123"));
        assert!(!is_valid_join_key("AbC12"));
        assert!(!is_valid_join_key("AbC1234"));
        assert!(!is_valid_join_key("AbC12-"));
        assert!(!is_valid_join_key(""));
    }

    #[test]
    fn the_other_server_is_suspected_when_less_than_half_matched() {
        assert!(!suggests_other_server(0, 0));
        assert!(suggests_other_server(0, 1));
        assert!(!suggests_other_server(1, 2));
        assert!(suggests_other_server(1, 3));
        assert!(!suggests_other_server(2, 3));
        assert!(!suggests_other_server(5, 5));
    }

    #[test]
    fn the_same_state_gives_no_change() {
        let state = GroupState::default();
        assert!(changes(&state, &state.clone()).is_empty());
    }

    #[test]
    fn a_join_gives_the_signals_of_the_group() {
        let old = GroupState::default();
        let new = GroupState {
            in_group: true,
            role: GroupRole::Member,
            can_control: false,
            mode: GroupMode::HostControl,
            group_name: "Room".into(),
            members: vec![GroupMember {
                member_id: 0,
                name: "Host".into(),
            }],
            ..GroupState::default()
        };
        assert_eq!(
            changes(&old, &new),
            vec![
                Change::InGroup,
                Change::Role,
                Change::Mode,
                Change::CanControl,
                Change::GroupName,
                Change::Members
            ]
        );
    }

    #[test]
    fn the_shuffle_and_the_repeat_mode_share_one_signal() {
        let old = GroupState::default();
        let shuffled = GroupState {
            shuffle: true,
            ..GroupState::default()
        };
        let repeated = GroupState {
            repeat: RepeatMode::One,
            ..GroupState::default()
        };
        let both = GroupState {
            shuffle: true,
            repeat: RepeatMode::All,
            ..GroupState::default()
        };
        assert_eq!(changes(&old, &shuffled), vec![Change::PlaybackState]);
        assert_eq!(changes(&old, &repeated), vec![Change::PlaybackState]);
        assert_eq!(changes(&old, &both), vec![Change::PlaybackState]);
        assert_eq!(changes(&shuffled, &both), vec![Change::PlaybackState]);
    }

    #[test]
    fn the_members_and_the_suggestions_follow_the_count() {
        let old = GroupState::default();
        let suggestion = GroupSuggestion {
            suggestion_id: 1,
            member_id: 1,
            member_name: "Sam".into(),
            song: flutterplay_core::GroupSong::default(),
        };
        let one = GroupState {
            suggestions: vec![suggestion.clone()],
            ..GroupState::default()
        };
        let other = GroupState {
            suggestions: vec![GroupSuggestion {
                suggestion_id: 2,
                ..suggestion
            }],
            ..GroupState::default()
        };
        assert_eq!(changes(&old, &one), vec![Change::Suggestions]);
        // Another suggestion with the same count is no change of the count.
        assert!(changes(&one, &other).is_empty());
    }

    #[test]
    fn the_mute_the_offset_and_the_suspicion_have_their_own_signals() {
        let old = GroupState::default();
        let new = GroupState {
            muted: true,
            latency_offset_ms: 40,
            other_server_suspected: true,
            joining: true,
            reconnecting: true,
            available: false,
            join_key: "AbC123".into(),
            ..GroupState::default()
        };
        assert_eq!(
            changes(&old, &new),
            vec![
                Change::Joining,
                Change::Available,
                Change::Reconnecting,
                Change::JoinKey,
                Change::Mute,
                Change::LatencyOffset,
                Change::OtherServerSuspected
            ]
        );
        assert!(mute_changed(false, true));
        assert!(!mute_changed(true, true));
    }

    #[test]
    fn display_address_formats_host_and_member_addresses() {
        let mut state = GroupState::default();
        assert_eq!(display_address(&state, Some("192.168.1.42")), "");

        state.in_group = true;
        state.role = GroupRole::Host;
        state.port = 4567;
        assert_eq!(display_address(&state, Some("192.168.1.42")), "192.168.1.42:4567");
        assert_eq!(display_address(&state, None), "127.0.0.1:4567");

        state.role = GroupRole::Member;
        state.host_address = Some("10.0.0.5".into());
        assert_eq!(display_address(&state, Some("192.168.1.42")), "10.0.0.5:4567");

        state.host_address = None;
        assert_eq!(display_address(&state, Some("192.168.1.42")), "");
    }
}
