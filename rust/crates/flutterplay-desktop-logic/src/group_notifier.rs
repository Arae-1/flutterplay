//! The rules of `GroupNotifier`, the object that shows the events of a group to the user. It is the Rust port of the rules of the C++
//! class `GroupNotifier` (`src/ui/glue/groupnotifier.cpp`).
//!
//! `Rules` turns the updates of the core into actions: which text goes out, and how (a limited report, a message in the window, or an
//! error notification). The texts themselves come from the shim (KDE i18n), so an action names its text with the enum `Text`.
//! `Limiter` is the rate limit of the reports. It has no clock. The object starts a timer when the limiter says so, and calls
//! `Limiter::expire` when the timer ends.
//!
//! Where a message goes (the same table as in the C++ class):
//!
//! | Event                                 | Way                                                   |
//! | ------------------------------------- | ----------------------------------------------------- |
//! | member joined or left                 | report (limited), only when the option is on          |
//! | suggestion (host only)                | report (limited), only when the option is on          |
//! | suggestion ended (suggester)          | report (limited), only when the option is on          |
//! | notice of a member                    | report (limited), only when the option is on          |
//! | mode changed (member only)            | report (limited), only when the option is on          |
//! | song cannot play here                 | report (limited), only when the option is on          |
//! | command refused, offline, suggested   | message in the window, always                         |
//! | group ended, removed, connection lost | error notification, always                            |
//! | join failed                           | error notification, but not while the join dialog is open |

use std::collections::BTreeMap;

use flutterplay_core::{GroupEvent, GroupRole, GroupState, SuggestionEnd};

/// The kinds of notification of a group (the values of `NotificationSender::Kind` of the C++ glue).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Member,
    Suggestion,
    Notice,
    Error,
}

impl Kind {
    /// The value of `NotificationSender::Kind` in the C++ glue.
    pub fn number(self) -> i32 {
        match self {
            Self::Member => 2,
            Self::Suggestion => 3,
            Self::Notice => 4,
            Self::Error => 5,
        }
    }
}

/// A text of the group. The shim makes the translated text. Numbers are the values of the enums of the group, as `GroupText` gets them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Text {
    MemberJoined(String),
    MemberLeft(String),
    SuggestionAdded { member: String, title: String },
    SuggestionAccepted(String),
    SuggestionRejected(String),
    Notice { action: i32, member: String },
    ModeSwitched(i32),
    CannotPlayHere(String),
    Refusal { result: i32, winner: String },
    Unavailable,
    SuggestedToGroup,
    Reconnected,
    Error(i32),
}

/// What the object does for an update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// An event that the option can turn off, and that the rate limit holds back.
    Report(Kind, Text),
    /// A message in the window, whether the window is active or not.
    Window(Text),
    /// A desktop notification of kind `Kind::Error`, at all times.
    Error(Text),
}

/// What the notifier knows about the group.
#[derive(Debug, Default)]
pub struct Rules {
    role: Option<GroupRole>,
    in_group: bool,
    mode: i32,
    /// The mode of the group that the user knows. None outside of a group.
    known_mode: Option<i32>,
}

/// The number of a group mode, as `GroupText::mode` gets it.
pub fn mode_number(state: &GroupState) -> i32 {
    state.mode as u8 as i32
}

impl Rules {
    /// The state of the group changed. A change of the mode of a group that the user knows is a report for a member.
    pub fn state(&mut self, state: &GroupState) -> Vec<Action> {
        let mode = mode_number(state);
        let was_in_group = self.in_group;
        let was_mode = self.mode;
        self.role = Some(state.role);
        self.in_group = state.in_group;
        self.mode = mode;
        if was_in_group != state.in_group {
            self.known_mode = state.in_group.then_some(mode);
            return Vec::new();
        }
        if was_mode == mode || !state.in_group {
            return Vec::new();
        }
        match self.known_mode {
            Some(known) if known != mode => {
                self.known_mode = Some(mode);
                // The host made the change, so only a member needs the text.
                if state.role == GroupRole::Member {
                    vec![Action::Report(Kind::Notice, Text::ModeSwitched(mode))]
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        }
    }

    /// An event of the group. The join dialog shows a failed join itself. So a failed join is no error notification while the dialog is open.
    pub fn event(&mut self, event: &GroupEvent, join_dialog_open: bool) -> Vec<Action> {
        match event {
            GroupEvent::MemberJoined(name) => {
                vec![Action::Report(
                    Kind::Member,
                    Text::MemberJoined(name.clone()),
                )]
            }
            GroupEvent::MemberLeft(name) => {
                vec![Action::Report(Kind::Member, Text::MemberLeft(name.clone()))]
            }
            // Only the host decides about suggestions. A member gets the same event, but needs no notification.
            GroupEvent::SuggestionAdded(suggestion) if self.role == Some(GroupRole::Host) => {
                vec![Action::Report(
                    Kind::Suggestion,
                    Text::SuggestionAdded {
                        member: suggestion.member_name.clone(),
                        title: suggestion.song.title.clone(),
                    },
                )]
            }
            GroupEvent::SuggestionResolved { suggestion, end } => {
                let title = suggestion.song.title.clone();
                match end {
                    SuggestionEnd::Accepted => {
                        vec![Action::Report(
                            Kind::Suggestion,
                            Text::SuggestionAccepted(title),
                        )]
                    }
                    SuggestionEnd::Rejected => {
                        vec![Action::Report(
                            Kind::Suggestion,
                            Text::SuggestionRejected(title),
                        )]
                    }
                    // The user did this.
                    SuggestionEnd::Withdrawn => Vec::new(),
                }
            }
            GroupEvent::MemberAction {
                member_name,
                action,
            } => vec![Action::Report(
                Kind::Notice,
                Text::Notice {
                    action: *action as u8 as i32,
                    member: member_name.clone(),
                },
            )],
            GroupEvent::SongSkippedLocally { title, .. } => {
                vec![Action::Report(
                    Kind::Notice,
                    Text::CannotPlayHere(title.clone()),
                )]
            }
            GroupEvent::CommandRefused {
                reason,
                winner_name,
            } => vec![Action::Window(Text::Refusal {
                result: *reason as u8 as i32,
                winner: winner_name.clone(),
            })],
            GroupEvent::Unavailable => vec![Action::Window(Text::Unavailable)],
            GroupEvent::Suggested(_) => vec![Action::Window(Text::SuggestedToGroup)],
            GroupEvent::Reconnected => vec![Action::Window(Text::Reconnected)],
            GroupEvent::SessionEnded(reason) => {
                vec![Action::Error(Text::Error(error_number(*reason)))]
            }
            GroupEvent::JoinFailed(reason) if !join_dialog_open => {
                vec![Action::Error(Text::Error(error_number(*reason)))]
            }
            _ => Vec::new(),
        }
    }
}

/// The number of a reason of the group, as `GroupText::error` gets it (the order of `GroupGuestTransport::Error`).
pub fn error_number(reason: flutterplay_core::GroupError) -> i32 {
    use flutterplay_core::GroupError as E;
    match reason {
        E::None => 0,
        E::WrongKey => 1,
        E::HostFull => 2,
        E::Kicked => 3,
        E::SessionEnded => 4,
        E::ConnectionLost => 5,
        E::HandshakeTimeout => 6,
        E::VersionMismatch => 7,
        E::HostBusy => 8,
        E::JoinClosed => 9,
        E::HandshakeFailed => 10,
        E::HostUnreachable => 11,
    }
}

/// What happened to a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reported {
    /// The interval of the kind runs. The report waits.
    Held,
    /// The report goes out now. The caller starts the timer of the kind.
    Deliver,
}

/// What a message of a kind is at the end of its interval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expired {
    /// No report waited. The kind is free again.
    Quiet,
    /// One report waited. It goes out as it is. The caller starts the timer again.
    One(String),
    /// More than one report waited. The count goes out in one message. The caller starts the timer again.
    More(i32),
}

#[derive(Debug, Default)]
struct Burst {
    active: bool,
    waiting: i32,
    last: String,
}

/// The rate limit of the reports: for each kind, the first report goes out at once. The reports of the same kind in the next interval wait.
/// At the end of the interval, one waiting report goes out as it is, and more go out as one message "N more group events". The next
/// interval starts then. Errors are not limited and do not use this type.
#[derive(Debug, Default)]
pub struct Limiter {
    bursts: BTreeMap<Kind, Burst>,
}

impl Limiter {
    pub fn report(&mut self, kind: Kind, text: &str) -> Reported {
        let burst = self.bursts.entry(kind).or_default();
        if burst.active {
            burst.waiting += 1;
            text.clone_into(&mut burst.last);
            Reported::Held
        } else {
            burst.active = true;
            Reported::Deliver
        }
    }

    /// The timer of a kind ended.
    pub fn expire(&mut self, kind: Kind) -> Expired {
        let Some(burst) = self.bursts.get_mut(&kind) else {
            return Expired::Quiet;
        };
        match burst.waiting {
            0 => {
                burst.active = false;
                Expired::Quiet
            }
            1 => {
                burst.waiting = 0;
                Expired::One(std::mem::take(&mut burst.last))
            }
            count => {
                burst.waiting = 0;
                Expired::More(count)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flutterplay_core::{
        GroupCommandResult, GroupError, GroupMemberAction, GroupMode, GroupSong, GroupSuggestion,
    };

    fn suggestion(member: &str, title: &str) -> GroupSuggestion {
        GroupSuggestion {
            suggestion_id: 1,
            member_id: 1,
            member_name: member.to_owned(),
            song: GroupSong {
                song_id: "s1".to_owned(),
                title: title.to_owned(),
                ..GroupSong::default()
            },
        }
    }

    fn group(role: GroupRole, in_group: bool, mode: GroupMode) -> GroupState {
        GroupState {
            role,
            in_group,
            mode,
            ..GroupState::default()
        }
    }

    #[test]
    fn a_member_event_is_a_report_of_the_kind_member() {
        let mut rules = Rules::default();
        assert_eq!(
            rules.event(&GroupEvent::MemberJoined("Sam".into()), false),
            vec![Action::Report(
                Kind::Member,
                Text::MemberJoined("Sam".into())
            )]
        );
        assert_eq!(
            rules.event(&GroupEvent::MemberLeft("Sam".into()), false),
            vec![Action::Report(Kind::Member, Text::MemberLeft("Sam".into()))]
        );
    }

    #[test]
    fn the_notice_of_each_action_has_the_number_of_the_action() {
        let mut rules = Rules::default();
        for (action, number) in [
            (GroupMemberAction::Next, 1),
            (GroupMemberAction::Previous, 2),
            (GroupMemberAction::Seek, 3),
            (GroupMemberAction::Pause, 4),
            (GroupMemberAction::Resume, 5),
            (GroupMemberAction::Clear, 6),
        ] {
            assert_eq!(
                rules.event(
                    &GroupEvent::MemberAction {
                        member_name: "Sam".into(),
                        action
                    },
                    false
                ),
                vec![Action::Report(
                    Kind::Notice,
                    Text::Notice {
                        action: number,
                        member: "Sam".into()
                    }
                )]
            );
        }
    }

    #[test]
    fn only_the_host_hears_a_suggestion() {
        let mut rules = Rules::default();
        let event = GroupEvent::SuggestionAdded(suggestion("Sam", "Blue"));
        assert!(rules.event(&event, false).is_empty());
        rules.state(&group(GroupRole::Member, true, GroupMode::Equal));
        assert!(rules.event(&event, false).is_empty());
        rules.state(&group(GroupRole::Host, true, GroupMode::HostControl));
        assert_eq!(
            rules.event(&event, false),
            vec![Action::Report(
                Kind::Suggestion,
                Text::SuggestionAdded {
                    member: "Sam".into(),
                    title: "Blue".into()
                }
            )]
        );
    }

    #[test]
    fn a_suggestion_that_ended_is_a_report_except_a_withdrawn_one() {
        let mut rules = Rules::default();
        let resolved = |end| GroupEvent::SuggestionResolved {
            suggestion: suggestion("Me", "Red"),
            end,
        };
        assert_eq!(
            rules.event(&resolved(SuggestionEnd::Accepted), false),
            vec![Action::Report(
                Kind::Suggestion,
                Text::SuggestionAccepted("Red".into())
            )]
        );
        assert_eq!(
            rules.event(&resolved(SuggestionEnd::Rejected), false),
            vec![Action::Report(
                Kind::Suggestion,
                Text::SuggestionRejected("Red".into())
            )]
        );
        assert!(
            rules
                .event(&resolved(SuggestionEnd::Withdrawn), false)
                .is_empty()
        );
    }

    #[test]
    fn the_answers_to_actions_of_the_user_are_messages_in_the_window() {
        let mut rules = Rules::default();
        assert_eq!(
            rules.event(
                &GroupEvent::CommandRefused {
                    reason: GroupCommandResult::Stale,
                    winner_name: "Sam".into()
                },
                false
            ),
            vec![Action::Window(Text::Refusal {
                result: 10,
                winner: "Sam".into()
            })]
        );
        assert_eq!(
            rules.event(&GroupEvent::Unavailable, false),
            vec![Action::Window(Text::Unavailable)]
        );
        assert_eq!(
            rules.event(&GroupEvent::Suggested(2), false),
            vec![Action::Window(Text::SuggestedToGroup)]
        );
        assert_eq!(
            rules.event(&GroupEvent::Reconnected, false),
            vec![Action::Window(Text::Reconnected)]
        );
    }

    #[test]
    fn a_song_that_cannot_play_is_a_report_of_the_kind_notice() {
        let mut rules = Rules::default();
        assert_eq!(
            rules.event(
                &GroupEvent::SongSkippedLocally {
                    song_id: "s1".into(),
                    title: "Blue".into(),
                    reason: "x".into()
                },
                false
            ),
            vec![Action::Report(
                Kind::Notice,
                Text::CannotPlayHere("Blue".into())
            )]
        );
    }

    #[test]
    fn the_end_of_a_group_is_an_error_and_a_failed_join_depends_on_the_dialog() {
        let mut rules = Rules::default();
        assert_eq!(
            rules.event(&GroupEvent::SessionEnded(GroupError::Kicked), true),
            vec![Action::Error(Text::Error(3))]
        );
        assert!(
            rules
                .event(&GroupEvent::JoinFailed(GroupError::WrongKey), true)
                .is_empty()
        );
        // The end of a group is an error also while the dialog is open.
        assert_eq!(
            rules.event(&GroupEvent::SessionEnded(GroupError::ConnectionLost), true),
            vec![Action::Error(Text::Error(5))]
        );
        assert_eq!(
            rules.event(&GroupEvent::JoinFailed(GroupError::WrongKey), false),
            vec![Action::Error(Text::Error(1))]
        );
    }

    #[test]
    fn the_numbers_of_the_errors_follow_the_order_of_the_transport() {
        assert_eq!(error_number(GroupError::None), 0);
        assert_eq!(error_number(GroupError::SessionEnded), 4);
        assert_eq!(error_number(GroupError::HandshakeFailed), 10);
        assert_eq!(error_number(GroupError::HostUnreachable), 11);
    }

    #[test]
    fn a_change_of_the_mode_is_a_report_for_a_member_only() {
        let mut rules = Rules::default();
        // The join sets the mode that the user knows. It gives no report.
        assert!(
            rules
                .state(&group(GroupRole::Member, true, GroupMode::Equal))
                .is_empty()
        );
        assert_eq!(
            rules.state(&group(GroupRole::Member, true, GroupMode::HostControl)),
            vec![Action::Report(Kind::Notice, Text::ModeSwitched(2))]
        );
        // The same mode again gives nothing.
        assert!(
            rules
                .state(&group(GroupRole::Member, true, GroupMode::HostControl))
                .is_empty()
        );
        // The host made the change itself.
        let mut host = Rules::default();
        host.state(&group(GroupRole::Host, true, GroupMode::Equal));
        assert!(
            host.state(&group(GroupRole::Host, true, GroupMode::HostControl))
                .is_empty()
        );
    }

    #[test]
    fn a_change_of_the_mode_outside_of_a_group_gives_nothing() {
        let mut rules = Rules::default();
        assert!(
            rules
                .state(&group(GroupRole::None, false, GroupMode::HostControl))
                .is_empty()
        );
        assert!(
            rules
                .state(&group(GroupRole::None, false, GroupMode::Equal))
                .is_empty()
        );
    }

    #[test]
    fn the_mode_that_the_user_knows_ends_with_the_group() {
        let mut rules = Rules::default();
        rules.state(&group(GroupRole::Member, true, GroupMode::Equal));
        rules.state(&group(GroupRole::None, false, GroupMode::Equal));
        // A new group starts with its own mode: no report.
        assert!(
            rules
                .state(&group(GroupRole::Member, true, GroupMode::HostControl))
                .is_empty()
        );
    }

    #[test]
    fn the_first_report_of_a_kind_goes_out_and_the_next_ones_wait() {
        let mut limiter = Limiter::default();
        assert_eq!(limiter.report(Kind::Member, "A"), Reported::Deliver);
        assert_eq!(limiter.report(Kind::Member, "B"), Reported::Held);
        assert_eq!(limiter.report(Kind::Member, "C"), Reported::Held);
        assert_eq!(limiter.report(Kind::Member, "D"), Reported::Held);
        // A different kind is not held.
        assert_eq!(limiter.report(Kind::Notice, "N"), Reported::Deliver);
        assert_eq!(limiter.expire(Kind::Member), Expired::More(3));
    }

    #[test]
    fn one_waiting_report_goes_out_as_it_is() {
        let mut limiter = Limiter::default();
        assert_eq!(limiter.report(Kind::Member, "A"), Reported::Deliver);
        assert_eq!(limiter.report(Kind::Member, "B"), Reported::Held);
        assert_eq!(limiter.report(Kind::Member, "E"), Reported::Held);
        assert_eq!(limiter.expire(Kind::Member), Expired::More(2));
        // The interval runs again after a report that waited.
        assert_eq!(limiter.report(Kind::Member, "F"), Reported::Held);
        assert_eq!(limiter.expire(Kind::Member), Expired::One("F".into()));
    }

    #[test]
    fn without_waiting_reports_the_kind_is_free_again() {
        let mut limiter = Limiter::default();
        assert_eq!(limiter.report(Kind::Member, "A"), Reported::Deliver);
        assert_eq!(limiter.expire(Kind::Member), Expired::Quiet);
        assert_eq!(limiter.report(Kind::Member, "B"), Reported::Deliver);
        assert_eq!(limiter.expire(Kind::Suggestion), Expired::Quiet);
    }

    #[test]
    fn the_numbers_of_the_kinds_are_those_of_the_glue() {
        assert_eq!(Kind::Member.number(), 2);
        assert_eq!(Kind::Suggestion.number(), 3);
        assert_eq!(Kind::Notice.number(), 4);
        assert_eq!(Kind::Error.number(), 5);
    }
}
