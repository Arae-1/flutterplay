// SPDX-License-Identifier: GPL-3.0-or-later
//! The data types of the session and their limits (`sessionstate.h` of the C++ code).
//! Only the types and the checks of the wire layer are here.
//! The state logic (insert, remove, move) belongs to the session crate.

use crate::qt::Text;

/// The limits of the session. The host and the codec both enforce them.
pub mod limits {
    pub const MAX_QUEUE_ITEMS: usize = 2_000;
    /// 64 guests and the host.
    pub const MAX_MEMBERS: usize = 65;
    pub const MAX_SUGGESTIONS_PER_MEMBER: usize = 100;
    pub const MAX_SUGGESTIONS: usize = 500;
    pub const MAX_SONG_ID_CHARS: usize = 512;
    /// Title, artist, album.
    pub const MAX_TEXT_CHARS: usize = 1000;
    pub const MAX_NAME_CHARS: usize = 32;
    /// The name of the group in UTF-16 units. The sanitizer also limits it to 250 bytes of UTF-8.
    pub const MAX_GROUP_NAME_UNITS: usize = 250;
    /// Songs in the server probe at the join.
    pub const MAX_PROBE_SAMPLES: usize = 5;
    /// The length of a song, in milliseconds.
    pub const MAX_SONG_DURATION_MS: i64 = 100 * 3600 * 1000;
    /// A name in UTF-16 units. The sanitizer limits code points, and one code point can use two units.
    pub const MAX_NAME_UNITS: usize = 2 * MAX_NAME_CHARS;
}

/// Define an enum with a byte on the wire. `FIRST` and `LAST` are the range that the decoder accepts.
macro_rules! wire_enum {
    ($(#[$meta:meta])* $name:ident, default $default:ident, { $($(#[$vmeta:meta])* $variant:ident = $value:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u8)]
        pub enum $name {
            $($(#[$vmeta])* $variant = $value),+
        }

        impl Default for $name {
            fn default() -> Self {
                Self::$default
            }
        }

        impl $name {
            /// The variant for a byte, or no value when the byte is outside the range.
            pub fn from_u8(value: u8) -> Option<Self> {
                match value {
                    $($value => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }

        impl crate::reader::WireEnum for $name {
            fn from_wire(value: u8) -> Option<Self> {
                Self::from_u8(value)
            }
        }
    };
}
pub(crate) use wire_enum;

wire_enum! {
    /// Who may change the queue and the transport.
    GroupMode, default Equal, {
        /// Every member can do everything.
        Equal = 1,
        /// Only the host does. A member sends suggestions.
        HostControl = 2,
    }
}

wire_enum! {
    RepeatMode, default Off, {
        Off = 0,
        All = 1,
        One = 2,
    }
}

/// The song data that the UI shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SongInfo {
    pub song_id: Text,
    pub title: Text,
    pub artist: Text,
    pub album: Text,
    /// The length of the song in milliseconds. 0 when it is not known.
    pub duration_ms: i64,
}

impl SongInfo {
    /// True when the id is not empty and all fields are inside the limits.
    pub fn is_valid(&self) -> bool {
        !self.song_id.is_empty()
            && self.song_id.len() <= limits::MAX_SONG_ID_CHARS
            && self.title.len() <= limits::MAX_TEXT_CHARS
            && self.artist.len() <= limits::MAX_TEXT_CHARS
            && self.album.len() <= limits::MAX_TEXT_CHARS
            && (0..=limits::MAX_SONG_DURATION_MS).contains(&self.duration_ms)
    }
}

/// A song that the host sends in the probe at the join.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProbeSample {
    pub song_id: Text,
    pub title: Text,
    pub artist: Text,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueueItem {
    pub item_id: u64,
    pub song: SongInfo,
    /// The name of the member that put the song in the queue.
    pub added_by: Text,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Suggestion {
    pub suggestion_id: u64,
    pub member_id: u32,
    pub member_name: Text,
    pub song: SongInfo,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemberInfo {
    pub member_id: u32,
    pub name: Text,
}

/// The id of the host in `MemberInfo` and as the sender of a command.
pub const HOST_MEMBER_ID: u32 = 0;

/// The state that the host owns and the members mirror. A late joiner gets all of it in one snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupState {
    /// The label of the group.
    pub group_name: Text,
    pub mode: GroupMode,
    pub version: u64,
    pub queue: Vec<QueueItem>,
    /// 0 when no item is current.
    pub current_item_id: u64,
    pub playing: bool,
    pub position_ns: i64,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    /// The item that follows the current item. 0 when nothing follows.
    pub upcoming_item_id: u64,
    /// True when the host made the current item current because the previous item ended.
    pub advanced: bool,
    /// The host is the first entry.
    pub members: Vec<MemberInfo>,
    pub suggestions: Vec<Suggestion>,
}
