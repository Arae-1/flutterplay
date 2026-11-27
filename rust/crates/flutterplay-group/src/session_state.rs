// SPDX-License-Identifier: GPL-3.0-or-later
//! Session state logic and member name sanitizer (`sessionstate.*` of the C++ code).

use flutterplay_group_wire::Text;
use flutterplay_group_wire::name::sanitize_group_name;

pub use flutterplay_group_wire::state::{
    GroupMode, GroupState, HOST_MEMBER_ID, MemberInfo, ProbeSample, QueueItem, RepeatMode,
    SongInfo, Suggestion, limits,
};

/// Window in nanoseconds for conflicting transport commands from different members.
pub const TRANSPORT_DEBOUNCE_NS: i64 = 500_000_000;

/// Extension methods for [`GroupState`] queue and member operations.
pub trait GroupStateExt {
    /// Return the queue index of `item_id`, or `None`.
    fn index_of(&self, item_id: u64) -> Option<usize>;
    /// Return the queue item with `item_id`, or `None`.
    fn find_item(&self, item_id: u64) -> Option<&QueueItem>;
    /// Return the member with `member_id`, or `None`.
    fn find_member(&self, member_id: u32) -> Option<&MemberInfo>;
    /// Insert `item` after `after_item_id`. Id `0` inserts at the front.
    /// Return `false` when `after_item_id` is not in the queue.
    fn insert_after(&mut self, after_item_id: u64, item: QueueItem) -> bool;
    /// Remove `item_id` from the queue. Return `false` when the item is missing.
    fn remove_item(&mut self, item_id: u64) -> bool;
    /// Move `item_id` after `after_item_id`. Id `0` moves to the front.
    /// Return `false` when either item is missing.
    fn move_after(&mut self, item_id: u64, after_item_id: u64) -> bool;
}

impl GroupStateExt for GroupState {
    fn index_of(&self, item_id: u64) -> Option<usize> {
        self.queue.iter().position(|item| item.item_id == item_id)
    }

    fn find_item(&self, item_id: u64) -> Option<&QueueItem> {
        let index = self.index_of(item_id)?;
        self.queue.get(index)
    }

    fn find_member(&self, member_id: u32) -> Option<&MemberInfo> {
        self.members
            .iter()
            .find(|member| member.member_id == member_id)
    }

    fn insert_after(&mut self, after_item_id: u64, item: QueueItem) -> bool {
        let position = if after_item_id == 0 {
            0
        } else {
            let Some(index) = self.index_of(after_item_id) else {
                return false;
            };
            index + 1
        };
        self.queue.insert(position, item);
        true
    }

    fn remove_item(&mut self, item_id: u64) -> bool {
        let Some(index) = self.index_of(item_id) else {
            return false;
        };
        self.queue.remove(index);
        true
    }

    fn move_after(&mut self, item_id: u64, after_item_id: u64) -> bool {
        let Some(from) = self.index_of(item_id) else {
            return false;
        };
        if after_item_id != 0 && self.index_of(after_item_id).is_none() {
            return false;
        }
        if item_id == after_item_id {
            return true;
        }
        let item = self.queue.remove(from);
        let position = if after_item_id == 0 {
            0
        } else {
            self.index_of(after_item_id).map_or(0, |index| index + 1)
        };
        self.queue.insert(position, item);
        true
    }
}

/// Remove control characters, trim whitespace, and cap at `limits::MAX_NAME_CHARS` code points.
/// Return `fallback` when the result is empty.
pub fn sanitize_member_name(name: &Text, fallback: &str) -> Text {
    let clean = sanitize_group_name(name).to_string_lossy();
    let mut result = String::new();
    for (count, ch) in clean.chars().enumerate() {
        if count == limits::MAX_NAME_CHARS {
            break;
        }
        result.push(ch);
    }
    let trimmed = result.trim();
    if trimmed.is_empty() {
        Text::from(fallback)
    } else {
        Text::from(trimmed)
    }
}
