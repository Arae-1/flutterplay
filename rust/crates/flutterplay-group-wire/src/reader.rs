// SPDX-License-Identifier: GPL-3.0-or-later
//! The reader of the control messages (the class `Reader` of `sessionwire.cpp`).

use crate::error::{DecodeError, Reason};
use crate::name::sanitize_group_name;
use crate::qt::{Status, Stream, Text};
use crate::state::{
    MemberInfo, ProbeSample, QueueItem, SongInfo, Suggestion, limits::MAX_GROUP_NAME_UNITS,
    limits::MAX_NAME_UNITS, limits::MAX_SONG_DURATION_MS, limits::MAX_SONG_ID_CHARS,
    limits::MAX_TEXT_CHARS,
};

/// An enum with a byte on the wire.
pub(crate) trait WireEnum: Sized + Default {
    fn from_wire(value: u8) -> Option<Self>;
}

/// The check at the end of a body that only reads fields (the function `readFields` of the C++ code):
/// no read went wrong, and no byte is left.
pub(crate) fn finish_fields(stream: &Stream<'_>) -> Result<(), DecodeError> {
    if stream.status() != Status::Ok {
        return Err(DecodeError::Truncated {
            size: stream.size(),
        });
    }
    if !stream.at_end() {
        return Err(DecodeError::TrailingBytes {
            count: stream.size() - stream.position(),
        });
    }
    Ok(())
}

/// The reader sets a failure at the first wrong field and goes on, as the C++ reader does.
/// The caller calls `finish` at the end. The reader reads on after a failure. So the error text is the same as in C++.
pub(crate) struct Reader<'a> {
    stream: Stream<'a>,
    failed: Option<(Reason, usize)>,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(payload: &'a [u8]) -> Self {
        Self {
            stream: Stream::new(payload),
            failed: None,
        }
    }

    fn fail(&mut self, reason: Reason) {
        if self.failed.is_none() {
            self.failed = Some((reason, self.stream.position()));
        }
    }

    pub(crate) fn u8(&mut self) -> u8 {
        self.stream.u8()
    }

    pub(crate) fn u32(&mut self) -> u32 {
        self.stream.u32()
    }

    pub(crate) fn u64(&mut self) -> u64 {
        self.stream.u64()
    }

    pub(crate) fn i64(&mut self) -> i64 {
        self.stream.i64()
    }

    /// A flag is one byte. Only 0 and 1 are valid.
    pub(crate) fn boolean(&mut self) -> bool {
        let value = self.u8();
        if value > 1 {
            self.fail(Reason::BadFlag);
        }
        value == 1
    }

    pub(crate) fn text(&mut self, max_units: usize) -> Text {
        let value = self.stream.text();
        if value.len() > max_units {
            self.fail(Reason::TextTooLong);
            return Text::null();
        }
        value
    }

    /// A name of a member.
    pub(crate) fn name(&mut self) -> Text {
        self.text(MAX_NAME_UNITS)
    }

    /// The name of the group. It shall be what `sanitize_group_name` gives.
    pub(crate) fn group_name(&mut self) -> Text {
        let value = self.text(MAX_GROUP_NAME_UNITS);
        if !sanitize_group_name(&value).same_text(&value) {
            self.fail(Reason::GroupName);
            return Text::null();
        }
        value
    }

    pub(crate) fn song(&mut self) -> SongInfo {
        let mut value = SongInfo {
            song_id: self.text(MAX_SONG_ID_CHARS),
            title: self.text(MAX_TEXT_CHARS),
            artist: self.text(MAX_TEXT_CHARS),
            album: self.text(MAX_TEXT_CHARS),
            duration_ms: self.i64(),
        };
        if !(0..=MAX_SONG_DURATION_MS).contains(&value.duration_ms) {
            self.fail(Reason::SongLength);
            value.duration_ms = 0;
        }
        value
    }

    pub(crate) fn probe_sample(&mut self) -> ProbeSample {
        ProbeSample {
            song_id: self.text(MAX_SONG_ID_CHARS),
            title: self.text(MAX_TEXT_CHARS),
            artist: self.text(MAX_TEXT_CHARS),
        }
    }

    pub(crate) fn item(&mut self) -> QueueItem {
        QueueItem {
            item_id: self.u64(),
            song: self.song(),
            added_by: self.name(),
        }
    }

    pub(crate) fn suggestion(&mut self) -> Suggestion {
        Suggestion {
            suggestion_id: self.u64(),
            member_id: self.u32(),
            member_name: self.name(),
            song: self.song(),
        }
    }

    pub(crate) fn member(&mut self) -> MemberInfo {
        MemberInfo {
            member_id: self.u32(),
            name: self.name(),
        }
    }

    /// Read the length of a list. A length above the limit makes the reader fail and gives 0.
    pub(crate) fn count(&mut self, limit: usize) -> usize {
        let value = self.u32() as usize;
        if value > limit {
            self.fail(Reason::ListTooLong);
            return 0;
        }
        value
    }

    /// Read a list. The loop ends at once when the length is wrong.
    pub(crate) fn list<T>(&mut self, limit: usize, mut read: impl FnMut(&mut Self) -> T) -> Vec<T> {
        let count = self.count(limit);
        let mut items = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            items.push(read(self));
        }
        items
    }

    /// A value outside the range makes the reader fail and gives the default.
    pub(crate) fn enumeration<E: WireEnum>(&mut self) -> E {
        let value = self.u8();
        E::from_wire(value).unwrap_or_else(|| {
            self.fail(Reason::EnumRange);
            E::default()
        })
    }

    /// Return the first problem, or nothing when no field was wrong, the data was complete, and no byte is left.
    pub(crate) fn finish(&self) -> Result<(), DecodeError> {
        if let Some((reason, position)) = self.failed {
            return Err(DecodeError::Field {
                reason,
                position,
                size: self.stream.size(),
            });
        }
        finish_fields(&self.stream)
    }
}
