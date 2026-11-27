// SPDX-License-Identifier: GPL-3.0-or-later
//! The subset of `QDataStream` with the version `Qt_6_0` that the group protocol uses.
//!
//! Integers are big-endian. A `bool` is one byte. A `double` is eight bytes (IEEE 754, big-endian).
//! A `QString` is a `u32` byte count, then UTF-16 big-endian.
//! A `QByteArray` is a `u32` byte count, then the bytes.
//! The count 0xFFFFFFFF marks a null `QString` or a null `QByteArray`.
//! With the version `Qt_6_0`, all other counts are plain 32-bit counts.

/// A `QString`: a list of UTF-16 units, or null.
/// The C++ code accepts unpaired surrogates, and it counts the limits in UTF-16 units.
/// So the type does not use `String`.
/// A null text and an empty text have different bytes. `==` tells them apart.
/// `same_text` is the comparison of `QString`. A null text equals an empty text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text(Option<Vec<u16>>);

impl Text {
    /// The null text. It is the default of a `QString` in C++.
    pub fn null() -> Self {
        Self(None)
    }

    /// The empty text that is not null.
    pub fn empty() -> Self {
        Self(Some(Vec::new()))
    }

    pub fn from_units(units: Vec<u16>) -> Self {
        Self(Some(units))
    }

    pub fn is_null(&self) -> bool {
        self.0.is_none()
    }

    /// The UTF-16 units. A null text gives an empty slice.
    pub fn units(&self) -> &[u16] {
        self.0.as_deref().unwrap_or(&[])
    }

    /// The number of UTF-16 units.
    pub fn len(&self) -> usize {
        self.units().len()
    }

    pub fn is_empty(&self) -> bool {
        self.units().is_empty()
    }

    /// Compare as `QString::operator==` does: a null text equals an empty text.
    pub fn same_text(&self, other: &Self) -> bool {
        self.units() == other.units()
    }

    /// Make a `String`. An unpaired surrogate becomes U+FFFD.
    pub fn to_string_lossy(&self) -> String {
        String::from_utf16_lossy(self.units())
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self(Some(text.encode_utf16().collect()))
    }
}

/// A `QByteArray`: bytes, or null. A null array and an empty array have different bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Blob(Option<Vec<u8>>);

impl Blob {
    /// The null array. It is the default of a `QByteArray` in C++.
    pub fn null() -> Self {
        Self(None)
    }

    pub fn is_null(&self) -> bool {
        self.0.is_none()
    }

    /// The bytes. A null array gives an empty slice.
    pub fn bytes(&self) -> &[u8] {
        self.0.as_deref().unwrap_or(&[])
    }

    /// Compare as `QByteArray::operator==` does: a null array equals an empty array.
    pub fn same_bytes(&self, other: &Self) -> bool {
        self.bytes() == other.bytes()
    }
}

impl From<&[u8]> for Blob {
    fn from(bytes: &[u8]) -> Self {
        Self(Some(bytes.to_vec()))
    }
}

impl From<Vec<u8>> for Blob {
    fn from(bytes: Vec<u8>) -> Self {
        Self(Some(bytes))
    }
}

/// The first error of a stream. A later error does not replace it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Ok,
    ReadPastEnd,
    ReadCorruptData,
}

const NULL_COUNT: u32 = 0xFFFF_FFFF;

/// A reader with the behavior of `QDataStream` on a `QBuffer`:
/// - A read that finds too few bytes takes all bytes that are left, sets `ReadPastEnd`, and gives 0.
/// - A text with an odd byte count sets `ReadCorruptData` and gives a null text. It takes only the count.
/// - A read after an error still reads bytes. The first error stays.
pub(crate) struct Stream<'a> {
    data: &'a [u8],
    position: usize,
    status: Status,
}

impl<'a> Stream<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            position: 0,
            status: Status::Ok,
        }
    }

    pub(crate) fn status(&self) -> Status {
        self.status
    }

    pub(crate) fn position(&self) -> usize {
        self.position
    }

    pub(crate) fn size(&self) -> usize {
        self.data.len()
    }

    pub(crate) fn at_end(&self) -> bool {
        self.position >= self.data.len()
    }

    fn set_status(&mut self, status: Status) {
        if self.status == Status::Ok {
            self.status = status;
        }
    }

    /// Take `count` bytes. When fewer are left, take all that are left and set the error.
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let left = self.data.len() - self.position;
        if left < count {
            self.position = self.data.len();
            self.set_status(Status::ReadPastEnd);
            return None;
        }
        let bytes = &self.data[self.position..self.position + count];
        self.position += count;
        Some(bytes)
    }

    fn array<const N: usize>(&mut self) -> [u8; N] {
        let mut out = [0; N];
        if let Some(bytes) = self.take(N) {
            out.copy_from_slice(bytes);
        }
        out
    }

    pub(crate) fn u8(&mut self) -> u8 {
        u8::from_be_bytes(self.array())
    }

    pub(crate) fn u32(&mut self) -> u32 {
        u32::from_be_bytes(self.array())
    }

    pub(crate) fn u64(&mut self) -> u64 {
        u64::from_be_bytes(self.array())
    }

    pub(crate) fn i64(&mut self) -> i64 {
        i64::from_be_bytes(self.array())
    }

    pub(crate) fn f64(&mut self) -> f64 {
        f64::from_be_bytes(self.array())
    }

    /// `QDataStream >> bool`: every byte that is not 0 is true.
    pub(crate) fn bool(&mut self) -> bool {
        self.u8() != 0
    }

    pub(crate) fn text(&mut self) -> Text {
        let count = self.u32();
        if count == NULL_COUNT {
            return Text::null();
        }
        if !count.is_multiple_of(2) {
            self.set_status(Status::ReadCorruptData);
            return Text::null();
        }
        if count == 0 {
            return Text::empty();
        }
        // The count is checked against the bytes that are left before the text is allocated.
        match self.take(count as usize) {
            Some(bytes) => Text::from_units(
                bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u16::from_be_bytes(*pair))
                    .collect(),
            ),
            None => Text::null(),
        }
    }

    pub(crate) fn blob(&mut self) -> Blob {
        let count = self.u32();
        if count == NULL_COUNT {
            return Blob::null();
        }
        if count == 0 {
            return Blob::from(Vec::new());
        }
        match self.take(count as usize) {
            Some(bytes) => Blob::from(bytes),
            None => Blob::null(),
        }
    }
}

/// A writer with the behavior of `QDataStream` on a `QByteArray`.
///
/// The writer does not check limits, as the C++ code does not.
/// A text or a list that is longer than 2^32 bytes is not possible in a message. The largest message is 1 MiB.
#[derive(Default)]
pub(crate) struct Writer {
    out: Vec<u8>,
}

impl Writer {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn finish(self) -> Vec<u8> {
        self.out
    }

    pub(crate) fn u8(&mut self, value: u8) -> &mut Self {
        self.out.push(value);
        self
    }

    pub(crate) fn u32(&mut self, value: u32) -> &mut Self {
        self.out.extend_from_slice(&value.to_be_bytes());
        self
    }

    pub(crate) fn u64(&mut self, value: u64) -> &mut Self {
        self.out.extend_from_slice(&value.to_be_bytes());
        self
    }

    pub(crate) fn i64(&mut self, value: i64) -> &mut Self {
        self.out.extend_from_slice(&value.to_be_bytes());
        self
    }

    pub(crate) fn f64(&mut self, value: f64) -> &mut Self {
        self.out.extend_from_slice(&value.to_be_bytes());
        self
    }

    pub(crate) fn bool(&mut self, value: bool) -> &mut Self {
        self.u8(u8::from(value))
    }

    /// The length of a list.
    pub(crate) fn count(&mut self, value: usize) -> &mut Self {
        self.u32(value as u32)
    }

    pub(crate) fn text(&mut self, value: &Text) -> &mut Self {
        match &value.0 {
            None => self.u32(NULL_COUNT),
            Some(units) => {
                self.u32((units.len() * 2) as u32);
                for unit in units {
                    self.out.extend_from_slice(&unit.to_be_bytes());
                }
                self
            }
        }
    }

    pub(crate) fn blob(&mut self, value: &Blob) -> &mut Self {
        match &value.0 {
            None => self.u32(NULL_COUNT),
            Some(bytes) => {
                self.u32(bytes.len() as u32);
                self.out.extend_from_slice(bytes);
                self
            }
        }
    }
}
