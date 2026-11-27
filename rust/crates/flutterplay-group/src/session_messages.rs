// SPDX-License-Identifier: GPL-3.0-or-later
//! Control message types and logged wire decoding (`sessionmessages.h` and `sessionwire.cpp`).

use flutterplay_group_wire::DecodeError;

use crate::log::group_warn;

pub use flutterplay_group_wire::session::{
    Command, CommandKind, CommandMessage, CommandResult, Hello, Members, ModeChanged, Notice,
    NoticeAction, Placement, Playback, Probe, QueueClear, QueueInsert, QueueMove, QueueRemove,
    ResultMessage, Snapshot, SuggestionAdded, SuggestionEnd, SuggestionRemoved, decode_command,
    decode_hello, decode_members, decode_mode_changed, decode_notice, decode_playback,
    decode_probe, decode_queue_clear, decode_queue_insert, decode_queue_move, decode_queue_remove,
    decode_result, decode_snapshot, decode_suggestion_added, decode_suggestion_removed,
    encode_command, encode_hello, encode_members, encode_mode_changed, encode_notice,
    encode_playback, encode_probe, encode_queue_clear, encode_queue_insert, encode_queue_move,
    encode_queue_remove, encode_result, encode_snapshot, encode_suggestion_added,
    encode_suggestion_removed,
};

/// Decode one control message and log a warning on failure.
pub fn decode_logged<T>(
    kind: &str,
    payload: &[u8],
    decoder: impl FnOnce(&[u8]) -> Result<T, DecodeError>,
) -> Option<T> {
    match decoder(payload) {
        Ok(value) => Some(value),
        Err(err) => {
            group_warn(&format!(
                "A message of the kind {kind} cannot be read: {err}"
            ));
            None
        }
    }
}
