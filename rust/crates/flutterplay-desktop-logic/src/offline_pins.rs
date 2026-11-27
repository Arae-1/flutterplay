// SPDX-License-Identifier: GPL-3.0-or-later
//! The rules of the pin list (QML role names `kind`, `itemId`, `name`, ...). The C++ class is `OfflinePinsModel`
//! (`src/ui/glue/offlinepinsmodel.cpp`). The rules keep the rows of the list and give the operations that the
//! desktop model runs in order: a removal, an insertion, or a change with the list of the changed roles.
//!
//! The order of the rows is the name without regard to the case, then the kind, then the id. It never depends on
//! the state, so a row does not move while the user aims at its button.

use flutterplay_offline::offline_store::{OfflinePin, PinKind};

use crate::offline::{Controller, ItemState, StateTip};

/// The roles of the rows. The numbers are the numbers of the C++ model (`Qt::UserRole + 1` and on).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Kind = 257,
    ItemId = 258,
    Name = 259,
    CoverArtId = 260,
    SongCount = 261,
    PlayableCount = 262,
    PendingCount = 263,
    FailedCount = 264,
    MissingCount = 265,
    ChangedCount = 266,
    Bytes = 267,
    SizeText = 268,
    ItemState = 269,
    Detail = 270,
}

impl Role {
    /// The role of a number, or `None` for a number that is not a role of the list.
    pub fn from_number(number: i32) -> Option<Role> {
        ROLES
            .iter()
            .map(|&(role, _)| role)
            .find(|&role| role as i32 == number)
    }

    /// The name that QML uses for the role.
    pub fn name(self) -> &'static str {
        ROLES
            .iter()
            .find(|&&(role, _)| role == self)
            .map_or("", |&(_, name)| name)
    }
}

/// The roles and their QML names, in the order of the numbers.
pub const ROLES: [(Role, &str); 14] = [
    (Role::Kind, "kind"),
    (Role::ItemId, "itemId"),
    (Role::Name, "name"),
    (Role::CoverArtId, "coverArtId"),
    (Role::SongCount, "songCount"),
    (Role::PlayableCount, "playableCount"),
    (Role::PendingCount, "pendingCount"),
    (Role::FailedCount, "failedCount"),
    (Role::MissingCount, "missingCount"),
    (Role::ChangedCount, "changedCount"),
    (Role::Bytes, "bytes"),
    (Role::SizeText, "sizeText"),
    (Role::ItemState, "itemState"),
    (Role::Detail, "detail"),
];

/// One part of the detail text of a row. The desktop shim translates each part and joins them with " · ".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailPart {
    /// The kind of the item: "Song", "Album", or "Playlist".
    Kind(PinKind),
    /// The size of the file of a song that is ready. The value is in bytes.
    SongSize(i64),
    /// The state of a song that is not ready. It carries what the tooltip text needs: for a failed song, the reason of the failure.
    /// A new reason is a new part, so the row changes the role `Detail`.
    SongState(StateTip),
    /// All songs of the item are ready: the count and the size.
    Songs(i32),
    Size(i64),
    /// Some songs are ready: the ready count of the all count.
    ReadyOf {
        playable: i32,
        all: i32,
    },
    Failed(i32),
    Missing(i32),
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub pin: OfflinePin,
    pub state: ItemState,
    pub detail: Vec<DetailPart>,
}

/// One operation of the model, in the order it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Remove {
        row: usize,
    },
    Insert {
        row: usize,
        data: Row,
    },
    Change {
        row: usize,
        roles: Vec<Role>,
        data: Row,
    },
}

/// The rows of the list.
#[derive(Debug, Clone, Default)]
pub struct PinList {
    rows: Vec<Row>,
}

impl PinList {
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Replace the pins. The operations keep the rows that stay and change only the rows that changed.
    pub fn set_pins(&mut self, pins: &[OfflinePin], controller: &Controller) -> Vec<Op> {
        let mut ops = Vec::new();
        let mut sorted = pins.to_vec();
        sorted.sort_by(order);

        // The rows of pins that are gone leave first.
        let keep: Vec<String> = sorted.iter().map(key).collect();
        for index in (0..self.rows.len()).rev() {
            if !keep.contains(&key(&self.rows[index].pin)) {
                self.rows.remove(index);
                ops.push(Op::Remove { row: index });
            }
        }

        for (index, pin) in sorted.iter().enumerate() {
            let pin_key = key(pin);
            if index < self.rows.len() && key(&self.rows[index].pin) == pin_key {
                let row = make_row(controller, pin);
                let roles = changed_roles(&self.rows[index], &row);
                if !roles.is_empty() {
                    self.rows[index] = row.clone();
                    ops.push(Op::Change {
                        row: index,
                        roles,
                        data: row,
                    });
                }
                continue;
            }
            // A pin with another name has another place: its old row leaves and a new row comes.
            if let Some(later) =
                (index + 1..self.rows.len()).find(|&later| key(&self.rows[later].pin) == pin_key)
            {
                self.rows.remove(later);
                ops.push(Op::Remove { row: later });
            }
            let row = make_row(controller, pin);
            self.rows.insert(index, row.clone());
            ops.push(Op::Insert {
                row: index,
                data: row,
            });
        }
        ops
    }

    /// Read the state and the texts of the rows again. The pins stay as they are.
    pub fn refresh(&mut self, controller: &Controller) -> Vec<Op> {
        let pins: Vec<OfflinePin> = self.rows.iter().map(|row| row.pin.clone()).collect();
        self.set_pins(&pins, controller)
    }
}

fn key(pin: &OfflinePin) -> String {
    crate::offline::key_of(pin.kind, &pin.item_id)
}

/// The order of the rows: the name without regard to the case, then the kind, then the id.
fn order(left: &OfflinePin, right: &OfflinePin) -> std::cmp::Ordering {
    left.name
        .to_lowercase()
        .cmp(&right.name.to_lowercase())
        .then((left.kind as i32).cmp(&(right.kind as i32)))
        .then(left.item_id.cmp(&right.item_id))
}

/// The row of a pin. The state and the detail come from the controller.
pub fn make_row(controller: &Controller, pin: &OfflinePin) -> Row {
    let state = controller.state_of_pin(pin);
    let mut detail = vec![DetailPart::Kind(pin.kind)];
    if pin.kind == PinKind::Song {
        if state == ItemState::Ready {
            detail.push(DetailPart::SongSize(pin.bytes));
        } else {
            detail.push(DetailPart::SongState(
                controller.state_tip(state, &pin.item_id),
            ));
        }
    } else if pin.playable_count == pin.song_count {
        detail.push(DetailPart::Songs(pin.song_count));
        detail.push(DetailPart::Size(pin.bytes));
    } else {
        detail.push(DetailPart::ReadyOf {
            playable: pin.playable_count,
            all: pin.song_count,
        });
    }
    if pin.failed_count > 0 {
        detail.push(DetailPart::Failed(pin.failed_count));
    }
    if pin.missing_count > 0 {
        detail.push(DetailPart::Missing(pin.missing_count));
    }
    Row {
        pin: pin.clone(),
        state,
        detail,
    }
}

/// The roles that differ between two rows, in the order of the C++ model.
pub fn changed_roles(before: &Row, after: &Row) -> Vec<Role> {
    let (a, b) = (&before.pin, &after.pin);
    let mut roles = Vec::new();
    if a.name != b.name {
        roles.push(Role::Name);
    }
    if a.cover_art_id != b.cover_art_id {
        roles.push(Role::CoverArtId);
    }
    if a.song_count != b.song_count {
        roles.push(Role::SongCount);
    }
    if a.playable_count != b.playable_count {
        roles.push(Role::PlayableCount);
    }
    if a.pending_count != b.pending_count {
        roles.push(Role::PendingCount);
    }
    if a.failed_count != b.failed_count {
        roles.push(Role::FailedCount);
    }
    if a.missing_count != b.missing_count {
        roles.push(Role::MissingCount);
    }
    if a.changed_count != b.changed_count {
        roles.push(Role::ChangedCount);
    }
    if a.bytes != b.bytes {
        roles.push(Role::Bytes);
        roles.push(Role::SizeText);
    }
    if before.state != after.state {
        roles.push(Role::ItemState);
    }
    if before.detail != after.detail {
        roles.push(Role::Detail);
    }
    roles
}

#[cfg(test)]
mod tests {
    use super::*;
    use flutterplay_offline::offline_store::{FileState, NeededSong};
    use flutterplay_offline::{OfflineError, OfflineErrorCode};
    use std::collections::HashMap;

    fn pin(kind: PinKind, id: &str, name: &str, songs: i32) -> OfflinePin {
        OfflinePin {
            kind,
            item_id: id.to_owned(),
            name: name.to_owned(),
            song_count: songs,
            playable_count: songs,
            ..OfflinePin::default()
        }
    }

    fn controller() -> Controller {
        Controller::new("/data/offline")
    }

    #[test]
    fn the_role_numbers_are_the_numbers_of_the_contract() {
        assert_eq!(Role::Kind as i32, 257);
        assert_eq!(Role::Name as i32, 259);
        assert_eq!(Role::SizeText as i32, 268);
        assert_eq!(Role::Detail as i32, 270);
    }

    #[test]
    fn every_role_has_its_qml_name_and_a_number_that_maps_back() {
        let names: Vec<&str> = ROLES.iter().map(|&(_, name)| name).collect();
        assert_eq!(names.len(), 14);
        for (index, &(role, name)) in ROLES.iter().enumerate() {
            assert_eq!(role as i32, 257 + i32::try_from(index).unwrap());
            assert_eq!(role.name(), name);
            assert_eq!(Role::from_number(role as i32), Some(role));
        }
        assert_eq!(Role::from_number(256), None);
        assert_eq!(Role::from_number(271), None);
    }

    #[test]
    fn the_rows_sort_by_name_without_case_then_kind_then_id() {
        let mut list = PinList::default();
        let pins = vec![
            pin(PinKind::Album, "al2", "beta", 1),
            pin(PinKind::Album, "al1", "Alpha", 1),
            pin(PinKind::Song, "s1", "ALPHA", 1),
        ];
        list.set_pins(&pins, &controller());
        let names: Vec<&str> = list
            .rows()
            .iter()
            .map(|row| row.pin.name.as_str())
            .collect();
        // Equal names: the kind decides, and a song (kind 0) comes before an album (kind 1).
        assert_eq!(names, ["ALPHA", "Alpha", "beta"]);
        assert_eq!(list.rows()[0].pin.kind, PinKind::Song);
        assert_eq!(list.rows()[1].pin.kind, PinKind::Album);
    }

    #[test]
    fn a_new_pin_is_one_insert_and_nothing_else() {
        let mut list = PinList::default();
        let controller = controller();
        let first = pin(PinKind::Album, "al1", "Blue", 3);
        let ops = list.set_pins(std::slice::from_ref(&first), &controller);
        assert_eq!(ops.len(), 1);
        assert!(matches!(ops[0], Op::Insert { row: 0, .. }));

        let second = pin(PinKind::Album, "al2", "Other", 3);
        let ops = list.set_pins(&[first.clone(), second], &controller);
        assert_eq!(ops.len(), 1);
        assert!(matches!(ops[0], Op::Insert { row: 1, .. }));
    }

    #[test]
    fn a_finished_file_changes_only_the_roles_that_moved() {
        let mut list = PinList::default();
        let controller = controller();
        let mut first = pin(PinKind::Album, "al1", "Blue", 3);
        list.set_pins(std::slice::from_ref(&first), &controller);
        first.playable_count = 2;
        first.bytes = 10;
        let ops = list.set_pins(std::slice::from_ref(&first), &controller);
        assert_eq!(ops.len(), 1);
        match &ops[0] {
            Op::Change { row, roles, .. } => {
                assert_eq!(*row, 0);
                // The state changes too: all songs ready (Ready) becomes two of three (Waiting).
                assert_eq!(
                    roles,
                    &[
                        Role::PlayableCount,
                        Role::Bytes,
                        Role::SizeText,
                        Role::ItemState,
                        Role::Detail
                    ]
                );
            }
            other => panic!("expected a change, got {other:?}"),
        }
    }

    #[test]
    fn a_pin_that_leaves_is_one_remove_at_its_row() {
        let mut list = PinList::default();
        let controller = controller();
        let first = pin(PinKind::Album, "al1", "Blue", 3);
        let second = pin(PinKind::Album, "al2", "Other", 3);
        list.set_pins(&[first.clone(), second.clone()], &controller);
        let ops = list.set_pins(std::slice::from_ref(&second), &controller);
        assert_eq!(ops, vec![Op::Remove { row: 0 }]);
    }

    #[test]
    fn an_unchanged_list_gives_no_operation() {
        let mut list = PinList::default();
        let controller = controller();
        let pins = vec![pin(PinKind::Album, "al1", "Blue", 3)];
        list.set_pins(&pins, &controller);
        assert!(list.set_pins(&pins, &controller).is_empty());
        assert!(list.refresh(&controller).is_empty());
    }

    #[test]
    fn a_renamed_pin_leaves_its_old_row_and_gets_a_new_one() {
        let mut list = PinList::default();
        let controller = controller();
        list.set_pins(
            &[
                pin(PinKind::Album, "al1", "Blue", 3),
                pin(PinKind::Album, "al2", "Zed", 3),
            ],
            &controller,
        );
        let renamed = pin(PinKind::Album, "al1", "Zeta", 3);
        let ops = list.set_pins(
            &[pin(PinKind::Album, "al2", "Zed", 3), renamed],
            &controller,
        );
        // The key is the kind and the id, so the rename is a change in place. The row of "Zed" moves to the top first.
        assert_eq!(ops.len(), 3);
        assert_eq!(ops[0], Op::Remove { row: 1 });
        assert!(matches!(ops[1], Op::Insert { row: 0, .. }));
        match &ops[2] {
            Op::Change { row, roles, .. } => {
                assert_eq!(*row, 1);
                assert_eq!(roles, &[Role::Name]);
            }
            other => panic!("expected a change, got {other:?}"),
        }
        assert_eq!(list.rows()[1].pin.name, "Zeta");
    }

    #[test]
    fn a_song_row_has_its_size_when_ready_and_its_state_otherwise() {
        let controller = controller();
        let song = OfflinePin {
            kind: PinKind::Song,
            item_id: "s1".to_owned(),
            name: "One".to_owned(),
            bytes: 2048,
            ..OfflinePin::default()
        };
        let row = make_row(&controller, &song);
        assert_eq!(row.state, ItemState::NotPinned);
        assert_eq!(
            row.detail,
            [
                DetailPart::Kind(PinKind::Song),
                DetailPart::SongState(StateTip::None)
            ]
        );
    }

    fn failed_song(reason: OfflineError) -> HashMap<String, NeededSong> {
        let mut songs = HashMap::new();
        songs.insert(
            "s1".to_owned(),
            NeededSong {
                state: FileState::Failed,
                has_file: false,
                error: reason,
            },
        );
        songs
    }

    #[test]
    fn a_failed_song_row_carries_its_reason_and_a_new_reason_changes_the_detail_role() {
        let mut list = PinList::default();
        let mut controller = controller();
        let song = OfflinePin {
            kind: PinKind::Song,
            item_id: "s1".to_owned(),
            name: "One".to_owned(),
            ..OfflinePin::default()
        };
        let disk_full = OfflineError::with_code(OfflineErrorCode::DiskFull);
        controller.apply_snapshot(vec![song.clone()], failed_song(disk_full));
        list.set_pins(std::slice::from_ref(&song), &controller);
        assert_eq!(
            list.rows()[0].detail[1],
            DetailPart::SongState(StateTip::Failed {
                reason: Some(disk_full)
            })
        );
        // The state stays Failed and the pin stays the same. Only the reason changes.
        let network = OfflineError::with_code(OfflineErrorCode::Network);
        controller.apply_snapshot(vec![song.clone()], failed_song(network));
        let ops = list.set_pins(std::slice::from_ref(&song), &controller);
        assert_eq!(ops.len(), 1);
        match &ops[0] {
            Op::Change { row, roles, .. } => {
                assert_eq!(*row, 0);
                assert_eq!(roles, &[Role::Detail]);
            }
            other => panic!("expected a change, got {other:?}"),
        }
        // The same reason again changes nothing.
        controller.apply_snapshot(vec![song.clone()], failed_song(network));
        assert!(
            list.set_pins(std::slice::from_ref(&song), &controller)
                .is_empty()
        );
    }

    #[test]
    fn a_failed_song_without_a_reason_has_no_reason_in_its_row() {
        let mut controller = controller();
        let song = OfflinePin {
            kind: PinKind::Song,
            item_id: "s1".to_owned(),
            name: "One".to_owned(),
            ..OfflinePin::default()
        };
        controller.apply_snapshot(vec![song.clone()], failed_song(OfflineError::none()));
        let row = make_row(&controller, &song);
        assert_eq!(
            row.detail[1],
            DetailPart::SongState(StateTip::Failed { reason: None })
        );
    }

    #[test]
    fn an_album_detail_names_the_ready_songs_and_the_problems() {
        let controller = controller();
        let mut album = pin(PinKind::Album, "al1", "Blue", 3);
        album.playable_count = 1;
        album.failed_count = 2;
        album.missing_count = 1;
        let row = make_row(&controller, &album);
        assert_eq!(
            row.detail,
            [
                DetailPart::Kind(PinKind::Album),
                DetailPart::ReadyOf {
                    playable: 1,
                    all: 3
                },
                DetailPart::Failed(2),
                DetailPart::Missing(1),
            ]
        );
    }

    #[test]
    fn the_state_of_a_row_is_the_state_of_its_pin() {
        let mut controller = controller();
        let mut album = pin(PinKind::Album, "al1", "Blue", 3);
        album.playable_count = 3;
        controller.apply_snapshot(vec![album.clone()], HashMap::new());
        let row = make_row(&controller, &album);
        assert_eq!(row.state, ItemState::Ready);
    }
}
