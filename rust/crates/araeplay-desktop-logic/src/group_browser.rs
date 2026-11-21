//! The rules of `GroupBrowser`, the list of the groups on the local network. It is the Rust port of the rules of the C++ class
//! `GroupBrowser` (`src/group/groupbrowser.cpp`).
//!
//! The core sends the whole list each time it changes (`Update::GroupsFound`). The model must not reset for each change, because a view
//! would lose its selection. So `diff_groups` turns two lists into the small changes that the C++ class made: an insert at the end for a
//! new group, a removal for a group that went away, and a change of the row for a group with new data. The key of a group names the row.

use araeplay_core::{FoundGroup, FoundGroupStatus, ListDiff};

/// The number of the first role of a row (`Qt::UserRole + 1`).
pub const FIRST_ROLE: i32 = 257;

/// The roles of a row after the roles of Qt, in the order of the C++ enum `Role`.
pub const ROLES: [&str; 8] = [
    "groupName",
    "hostName",
    "addresses",
    "port",
    "memberCount",
    "protocolVersion",
    "availability",
    "joinable",
];

/// The roles of Qt that every model has (`Qt::DisplayRole` and the next five), with their numbers.
const QT_ROLES: [(i32, &str); 6] = [
    (0, "display"),
    (1, "decoration"),
    (2, "edit"),
    (3, "toolTip"),
    (4, "statusTip"),
    (5, "whatsThis"),
];

/// The names of all roles of a row, with their numbers.
pub fn role_names() -> impl Iterator<Item = (i32, &'static str)> {
    QT_ROLES.into_iter().chain(
        ROLES
            .iter()
            .enumerate()
            .map(|(position, name)| (FIRST_ROLE + position as i32, *name)),
    )
}

/// The value of a role of a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupValue {
    Text(String),
    Texts(Vec<String>),
    Int(i32),
    Bool(bool),
    /// The reason why a group can or cannot be joined (the role "availability").
    Availability(FoundGroupStatus),
}

/// The value of a role for a group. None for a role that the row does not have.
pub fn group_value(group: &FoundGroup, role: i32) -> Option<GroupValue> {
    // The display role is the name of the group, as in C++.
    if role == 0 {
        return Some(GroupValue::Text(group.name.clone()));
    }
    let position = usize::try_from(role - FIRST_ROLE).ok()?;
    match *ROLES.get(position)? {
        "groupName" => Some(GroupValue::Text(group.name.clone())),
        "hostName" => Some(GroupValue::Text(group.host_name.clone())),
        "addresses" => Some(GroupValue::Texts(
            group
                .addresses
                .iter()
                .map(std::string::ToString::to_string)
                .collect(),
        )),
        "port" => Some(GroupValue::Int(i32::from(group.port))),
        "memberCount" => Some(GroupValue::Int(group.member_count)),
        "protocolVersion" => Some(GroupValue::Int(group.protocol_version)),
        "availability" => Some(GroupValue::Availability(group.status)),
        _ => Some(GroupValue::Bool(group.status == FoundGroupStatus::Joinable)),
    }
}

/// The changes that turn the list `old` into the list `new`, in the order to apply them. A group is the same row when its key is the same.
///
/// 1. A group of `old` that `new` lacks goes away (the rows from the last to the first, so that the numbers stay right).
/// 2. Then each row of `new` is checked in order. A new group is inserted. A group that is in a row after its place is moved. A group
///    with other data is changed.
///
/// Groups that stay in the same order give no move. A list that does not change gives no change.
pub fn diff_groups(old: &[FoundGroup], new: &[FoundGroup]) -> Vec<ListDiff<FoundGroup>> {
    let mut changes = Vec::new();
    let mut current: Vec<&FoundGroup> = old.iter().collect();
    for row in (0..current.len()).rev() {
        if !new.iter().any(|group| group.key == current[row].key) {
            changes.push(ListDiff::Remove { at: row, count: 1 });
            current.remove(row);
        }
    }
    for (row, group) in new.iter().enumerate() {
        match current.iter().position(|item| item.key == group.key) {
            None => {
                changes.push(ListDiff::Insert {
                    at: row,
                    items: vec![group.clone()],
                });
                current.insert(row, group);
            }
            Some(found) => {
                if found != row {
                    changes.push(ListDiff::Move {
                        from: found,
                        to: row,
                        count: 1,
                    });
                    let item = current.remove(found);
                    current.insert(row, item);
                }
                if *current[row] != *group {
                    changes.push(ListDiff::Change {
                        at: row,
                        item: group.clone(),
                    });
                    current[row] = group;
                }
            }
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(key: &str, members: i32) -> FoundGroup {
        FoundGroup {
            key: key.to_owned(),
            name: format!("Group {key}"),
            addresses: vec!["192.168.1.5".parse().unwrap(), "fe80::1".parse().unwrap()],
            port: 4000,
            member_count: members,
            status: FoundGroupStatus::Joinable,
            host_name: format!("host-{key}"),
            protocol_version: 1,
        }
    }

    /// Apply the changes to a copy of the list, as the model does.
    fn applied(old: &[FoundGroup], changes: Vec<ListDiff<FoundGroup>>) -> Vec<FoundGroup> {
        let mut list = old.to_vec();
        for change in changes {
            change.apply(&mut list);
        }
        list
    }

    fn check(old: &[FoundGroup], new: &[FoundGroup]) -> Vec<ListDiff<FoundGroup>> {
        let changes = diff_groups(old, new);
        assert_eq!(applied(old, changes.clone()), new);
        changes
    }

    #[test]
    fn an_equal_list_gives_no_change() {
        let list = vec![group("a", 1), group("b", 2)];
        assert!(check(&list, &list).is_empty());
        assert!(check(&[], &[]).is_empty());
    }

    #[test]
    fn a_new_group_is_an_insert_at_the_end() {
        let old = vec![group("a", 1)];
        let new = vec![group("a", 1), group("b", 2)];
        assert_eq!(
            check(&old, &new),
            vec![ListDiff::Insert {
                at: 1,
                items: vec![group("b", 2)]
            }]
        );
    }

    #[test]
    fn a_group_that_went_away_is_a_removal() {
        let old = vec![group("a", 1), group("b", 2), group("c", 3)];
        let new = vec![group("a", 1), group("c", 3)];
        assert_eq!(
            check(&old, &new),
            vec![ListDiff::Remove { at: 1, count: 1 }]
        );
    }

    #[test]
    fn removals_go_from_the_last_row_to_the_first() {
        let old = vec![group("a", 1), group("b", 2), group("c", 3)];
        let new = vec![group("b", 2)];
        assert_eq!(
            check(&old, &new),
            vec![
                ListDiff::Remove { at: 2, count: 1 },
                ListDiff::Remove { at: 0, count: 1 }
            ]
        );
    }

    #[test]
    fn a_group_with_new_data_is_a_change_of_its_row() {
        let old = vec![group("a", 1), group("b", 2)];
        let new = vec![group("a", 1), group("b", 3)];
        assert_eq!(
            check(&old, &new),
            vec![ListDiff::Change {
                at: 1,
                item: group("b", 3)
            }]
        );
    }

    #[test]
    fn a_change_of_the_status_is_a_change() {
        let old = vec![group("a", 1)];
        let mut locked = group("a", 1);
        locked.status = FoundGroupStatus::Locked;
        let changes = check(&old, std::slice::from_ref(&locked));
        assert_eq!(changes.len(), 1);
    }

    #[test]
    fn a_new_order_is_moves() {
        let old = vec![group("a", 1), group("b", 2), group("c", 3)];
        let new = vec![group("c", 3), group("a", 1), group("b", 2)];
        let changes = check(&old, &new);
        assert_eq!(
            changes,
            vec![ListDiff::Move {
                from: 2,
                to: 0,
                count: 1
            }]
        );
    }

    #[test]
    fn a_mix_of_all_changes_gives_the_new_list() {
        let old = vec![group("a", 1), group("b", 2), group("c", 3), group("d", 4)];
        let new = vec![
            group("e", 5),
            group("d", 9),
            group("a", 1),
            group("f", 6),
            group("c", 3),
        ];
        check(&old, &new);
        check(&new, &old);
        check(&old, &[]);
        check(&[], &new);
    }

    #[test]
    fn the_roles_have_the_numbers_of_the_contract() {
        let names: Vec<_> = role_names().collect();
        assert!(names.contains(&(257, "groupName")));
        assert!(names.contains(&(258, "hostName")));
        assert!(names.contains(&(259, "addresses")));
        assert!(names.contains(&(260, "port")));
        assert!(names.contains(&(261, "memberCount")));
        assert!(names.contains(&(262, "protocolVersion")));
        assert!(names.contains(&(263, "availability")));
        assert!(names.contains(&(264, "joinable")));
        assert_eq!(names.len(), 14);
    }

    #[test]
    fn the_values_of_a_row() {
        let mut found = group("a", 3);
        assert_eq!(
            group_value(&found, 257),
            Some(GroupValue::Text("Group a".into()))
        );
        assert_eq!(group_value(&found, 0), group_value(&found, 257));
        assert_eq!(
            group_value(&found, 258),
            Some(GroupValue::Text("host-a".into()))
        );
        assert_eq!(
            group_value(&found, 259),
            Some(GroupValue::Texts(vec![
                "192.168.1.5".into(),
                "fe80::1".into()
            ]))
        );
        assert_eq!(group_value(&found, 260), Some(GroupValue::Int(4000)));
        assert_eq!(group_value(&found, 261), Some(GroupValue::Int(3)));
        assert_eq!(group_value(&found, 262), Some(GroupValue::Int(1)));
        assert_eq!(
            group_value(&found, 263),
            Some(GroupValue::Availability(FoundGroupStatus::Joinable))
        );
        assert_eq!(group_value(&found, 264), Some(GroupValue::Bool(true)));
        found.status = FoundGroupStatus::VersionMismatch;
        assert_eq!(
            group_value(&found, 263),
            Some(GroupValue::Availability(FoundGroupStatus::VersionMismatch))
        );
        assert_eq!(group_value(&found, 264), Some(GroupValue::Bool(false)));
        found.status = FoundGroupStatus::Locked;
        assert_eq!(
            group_value(&found, 263),
            Some(GroupValue::Availability(FoundGroupStatus::Locked))
        );
        assert_eq!(group_value(&found, 264), Some(GroupValue::Bool(false)));
        assert_eq!(group_value(&found, 265), None);
        assert_eq!(group_value(&found, 1), None);
    }
}
