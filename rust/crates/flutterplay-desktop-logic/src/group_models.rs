//! The roles and the values of the three list models of a group: the members, the queue, and the suggestions. They are the Rust port of
//! the rules of the C++ classes `GroupMembersModel`, `GroupQueueModel`, and `GroupSuggestionsModel` (`src/group/groupmodels.cpp`).
//!
//! Each model shows the lists of the state of the group (`Update::Group`). Like the C++ classes, a model resets when its list, or a value
//! that the roles use (the own member id, the current item, or the upcoming item), changed. It does not reset for another change.

use flutterplay_core::{GroupMember, GroupQueueItem, GroupState, GroupSuggestion};

/// The number of the first role of a row (`Qt::UserRole + 1`).
pub const FIRST_ROLE: i32 = 257;

/// The id of the host as a member of the group.
pub const HOST_MEMBER_ID: u32 = 0;

/// The roles of the members, in the order of the C++ enum `Role`.
pub const MEMBER_ROLES: [&str; 4] = ["memberId", "name", "isHost", "isSelf"];
/// The roles of the queue, in the order of the C++ enum `Role`.
pub const QUEUE_ROLES: [&str; 9] = [
    "itemId",
    "songId",
    "title",
    "artist",
    "album",
    "addedBy",
    "isCurrent",
    "isUpcoming",
    "durationMs",
];
/// The roles of the suggestions, in the order of the C++ enum `Role`.
pub const SUGGESTION_ROLES: [&str; 7] = [
    "suggestionId",
    "memberName",
    "songId",
    "title",
    "artist",
    "album",
    "isOwn",
];

/// The names of the roles of a list, with their numbers.
pub fn role_names(roles: &'static [&'static str]) -> impl Iterator<Item = (i32, &'static str)> {
    roles
        .iter()
        .enumerate()
        .map(|(position, name)| (FIRST_ROLE + position as i32, *name))
}

/// The value of a role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value<'a> {
    Text(&'a str),
    /// An unsigned 32-bit number (the member id).
    Member(u32),
    /// An unsigned 64-bit number (an item id, a suggestion id).
    Id(u64),
    /// A signed 64-bit number (the length in milliseconds).
    Long(i64),
    Bool(bool),
}

fn role_name(roles: &'static [&'static str], role: i32) -> Option<&'static str> {
    let position = usize::try_from(role - FIRST_ROLE).ok()?;
    roles.get(position).copied()
}

/// The value of a role for a member. `self_id` is the member id of this device.
pub fn member_value(member: &GroupMember, self_id: u32, role: i32) -> Option<Value<'_>> {
    Some(match role_name(&MEMBER_ROLES, role)? {
        "memberId" => Value::Member(member.member_id),
        "name" => Value::Text(&member.name),
        "isHost" => Value::Bool(member.member_id == HOST_MEMBER_ID),
        _ => Value::Bool(member.member_id == self_id),
    })
}

/// The value of a role for an item of the queue. 0 is no item for `current` and `upcoming`.
pub fn queue_value(
    item: &GroupQueueItem,
    current: u64,
    upcoming: u64,
    role: i32,
) -> Option<Value<'_>> {
    Some(match role_name(&QUEUE_ROLES, role)? {
        "itemId" => Value::Id(item.item_id),
        "songId" => Value::Text(&item.song.song_id),
        "title" => Value::Text(&item.song.title),
        "artist" => Value::Text(&item.song.artist),
        "album" => Value::Text(&item.song.album),
        "addedBy" => Value::Text(&item.added_by),
        "isCurrent" => Value::Bool(item.item_id == current),
        "isUpcoming" => Value::Bool(item.item_id == upcoming),
        _ => Value::Long(item.song.duration_ms),
    })
}

/// The value of a role for a suggestion. `self_id` is the member id of this device.
pub fn suggestion_value(
    suggestion: &GroupSuggestion,
    self_id: u32,
    role: i32,
) -> Option<Value<'_>> {
    Some(match role_name(&SUGGESTION_ROLES, role)? {
        "suggestionId" => Value::Id(suggestion.suggestion_id),
        "memberName" => Value::Text(&suggestion.member_name),
        "songId" => Value::Text(&suggestion.song.song_id),
        "title" => Value::Text(&suggestion.song.title),
        "artist" => Value::Text(&suggestion.song.artist),
        "album" => Value::Text(&suggestion.song.album),
        _ => Value::Bool(suggestion.member_id == self_id),
    })
}

/// What the members model shows: the members and the member id of this device.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MembersView {
    pub members: Vec<GroupMember>,
    pub self_id: u32,
}

/// What the queue model shows: the items, the current item, and the upcoming item.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueueView {
    pub items: Vec<GroupQueueItem>,
    pub current: u64,
    pub upcoming: u64,
}

/// What the suggestions model shows: the suggestions and the member id of this device.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SuggestionsView {
    pub suggestions: Vec<GroupSuggestion>,
    pub self_id: u32,
}

impl MembersView {
    pub fn of(state: &GroupState) -> Self {
        Self {
            members: state.members.clone(),
            self_id: state.self_id,
        }
    }
}

impl QueueView {
    pub fn of(state: &GroupState) -> Self {
        Self {
            items: state.queue.clone(),
            current: state.current_item_id,
            upcoming: state.upcoming_item_id,
        }
    }

    /// The id of the item in a row. 0 for a row that does not exist.
    pub fn item_id_at(&self, row: i32) -> u64 {
        usize::try_from(row)
            .ok()
            .and_then(|row| self.items.get(row))
            .map_or(0, |item| item.item_id)
    }
}

impl SuggestionsView {
    pub fn of(state: &GroupState) -> Self {
        Self {
            suggestions: state.suggestions.clone(),
            self_id: state.self_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flutterplay_core::GroupSong;

    fn song(id: &str) -> GroupSong {
        GroupSong {
            song_id: id.to_owned(),
            title: format!("Title {id}"),
            artist: "Artist".to_owned(),
            album: "Album".to_owned(),
            duration_ms: 180_000,
        }
    }

    fn state() -> GroupState {
        GroupState {
            self_id: 2,
            current_item_id: 11,
            upcoming_item_id: 12,
            members: vec![
                GroupMember {
                    member_id: 0,
                    name: "Host".into(),
                },
                GroupMember {
                    member_id: 2,
                    name: "Sam".into(),
                },
            ],
            queue: vec![
                GroupQueueItem {
                    item_id: 11,
                    song: song("a"),
                    added_by: "Host".into(),
                },
                GroupQueueItem {
                    item_id: 12,
                    song: song("b"),
                    added_by: "Sam".into(),
                },
            ],
            suggestions: vec![
                GroupSuggestion {
                    suggestion_id: 5,
                    member_id: 2,
                    member_name: "Sam".into(),
                    song: song("c"),
                },
                GroupSuggestion {
                    suggestion_id: 6,
                    member_id: 3,
                    member_name: "Kim".into(),
                    song: song("d"),
                },
            ],
            ..GroupState::default()
        }
    }

    #[test]
    fn the_roles_have_the_numbers_of_the_contract() {
        let members: Vec<_> = role_names(&MEMBER_ROLES).collect();
        assert_eq!(
            members,
            vec![
                (257, "memberId"),
                (258, "name"),
                (259, "isHost"),
                (260, "isSelf")
            ]
        );
        let queue: Vec<_> = role_names(&QUEUE_ROLES).collect();
        assert_eq!(queue[0], (257, "itemId"));
        assert_eq!(queue[5], (262, "addedBy"));
        assert_eq!(queue[8], (265, "durationMs"));
        let suggestions: Vec<_> = role_names(&SUGGESTION_ROLES).collect();
        assert_eq!(suggestions[0], (257, "suggestionId"));
        assert_eq!(suggestions[6], (263, "isOwn"));
    }

    #[test]
    fn a_member_knows_the_host_and_itself() {
        let view = MembersView::of(&state());
        assert_eq!(view.self_id, 2);
        let host = &view.members[0];
        let sam = &view.members[1];
        assert_eq!(member_value(host, 2, 257), Some(Value::Member(0)));
        assert_eq!(member_value(host, 2, 258), Some(Value::Text("Host")));
        assert_eq!(member_value(host, 2, 259), Some(Value::Bool(true)));
        assert_eq!(member_value(host, 2, 260), Some(Value::Bool(false)));
        assert_eq!(member_value(sam, 2, 259), Some(Value::Bool(false)));
        assert_eq!(member_value(sam, 2, 260), Some(Value::Bool(true)));
        assert_eq!(member_value(sam, 2, 261), None);
        assert_eq!(member_value(sam, 2, 0), None);
    }

    #[test]
    fn an_item_of_the_queue_knows_the_current_and_the_upcoming_item() {
        let view = QueueView::of(&state());
        let first = &view.items[0];
        let second = &view.items[1];
        let value = |item, role| queue_value(item, view.current, view.upcoming, role);
        assert_eq!(value(first, 257), Some(Value::Id(11)));
        assert_eq!(value(first, 258), Some(Value::Text("a")));
        assert_eq!(value(first, 259), Some(Value::Text("Title a")));
        assert_eq!(value(first, 260), Some(Value::Text("Artist")));
        assert_eq!(value(first, 261), Some(Value::Text("Album")));
        assert_eq!(value(second, 262), Some(Value::Text("Sam")));
        assert_eq!(value(first, 263), Some(Value::Bool(true)));
        assert_eq!(value(second, 263), Some(Value::Bool(false)));
        assert_eq!(value(first, 264), Some(Value::Bool(false)));
        assert_eq!(value(second, 264), Some(Value::Bool(true)));
        assert_eq!(value(first, 265), Some(Value::Long(180_000)));
        assert_eq!(value(first, 266), None);
    }

    #[test]
    fn the_item_id_of_a_row_is_0_outside_of_the_queue() {
        let view = QueueView::of(&state());
        assert_eq!(view.item_id_at(0), 11);
        assert_eq!(view.item_id_at(1), 12);
        assert_eq!(view.item_id_at(2), 0);
        assert_eq!(view.item_id_at(-1), 0);
    }

    #[test]
    fn a_suggestion_knows_its_own_member() {
        let view = SuggestionsView::of(&state());
        let own = &view.suggestions[0];
        let other = &view.suggestions[1];
        assert_eq!(suggestion_value(own, 2, 257), Some(Value::Id(5)));
        assert_eq!(suggestion_value(own, 2, 258), Some(Value::Text("Sam")));
        assert_eq!(suggestion_value(own, 2, 259), Some(Value::Text("c")));
        assert_eq!(suggestion_value(own, 2, 260), Some(Value::Text("Title c")));
        assert_eq!(suggestion_value(own, 2, 263), Some(Value::Bool(true)));
        assert_eq!(suggestion_value(other, 2, 263), Some(Value::Bool(false)));
        assert_eq!(suggestion_value(other, 2, 264), None);
    }

    #[test]
    fn a_view_is_equal_when_nothing_that_a_role_shows_changed() {
        let first = state();
        let mut second = state();
        second.playing = true;
        second.shuffle = true;
        second.group_name = "Other".into();
        assert_eq!(MembersView::of(&first), MembersView::of(&second));
        assert_eq!(QueueView::of(&first), QueueView::of(&second));
        assert_eq!(SuggestionsView::of(&first), SuggestionsView::of(&second));
        second.current_item_id = 12;
        assert_ne!(QueueView::of(&first), QueueView::of(&second));
        second.self_id = 3;
        assert_ne!(MembersView::of(&first), MembersView::of(&second));
        assert_ne!(SuggestionsView::of(&first), SuggestionsView::of(&second));
    }
}
