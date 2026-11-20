// SPDX-License-Identifier: GPL-3.0-or-later
//! The sanitizer of the name of a group (`Discovery::sanitizeGroupName` of the C++ code). The snapshot
//! decoder uses it: it accepts a group name only when the sanitizer does not change it.

use crate::qt::Text;
use crate::unicode_tables::{REMOVED, SPACES};

/// The longest group name in bytes of UTF-8. A TXT entry has at most 255 bytes, and `name=` uses 5.
pub const MAX_NAME_BYTES: usize = 255 - 5;

fn is_removed(code: u32) -> bool {
    REMOVED
        .binary_search_by(|&(first, last)| {
            if code < first {
                std::cmp::Ordering::Greater
            } else if code > last {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

fn is_space(unit: u16) -> bool {
    SPACES.binary_search(&unit).is_ok()
}

/// The code points of UTF-16 units. An unpaired surrogate gives U+FFFD, as `QString::toUcs4` does.
fn code_points(units: &[u16]) -> impl Iterator<Item = u32> + '_ {
    char::decode_utf16(units.iter().copied())
        .map(|result| result.map_or(0xFFFD, |character| character as u32))
}

fn push_code_point(units: &mut Vec<u16>, code: u32) {
    // The code points come from `code_points`, so each one is a valid scalar value.
    let character = char::from_u32(code).unwrap_or('\u{FFFD}');
    let mut buffer = [0; 2];
    units.extend_from_slice(character.encode_utf16(&mut buffer));
}

fn utf8_size(code: u32) -> usize {
    match code {
        0..=0x7F => 1,
        0x80..=0x7FF => 2,
        0x800..=0xFFFF => 3,
        _ => 4,
    }
}

/// `QString::trimmed`: remove the units that `QChar::isSpace` accepts at both ends.
fn trimmed(units: &[u16]) -> &[u16] {
    let start = units.iter().position(|&unit| !is_space(unit));
    let Some(start) = start else {
        return &[];
    };
    let end = units
        .iter()
        .rposition(|&unit| !is_space(unit))
        .map_or(start, |last| last + 1);
    &units[start..end]
}

/// Remove control characters and format characters, trim white space, and cut the name to
/// `MAX_NAME_BYTES` bytes of UTF-8. The function never cuts a character in two.
/// The result is null when no character is left (a null `QString` in C++).
pub fn sanitize_group_name(name: &Text) -> Text {
    let mut clean = Vec::with_capacity(name.len());
    for code in code_points(name.units()) {
        if !is_removed(code) {
            push_code_point(&mut clean, code);
        }
    }
    let clean = trimmed(&clean);

    // The C++ result is null until the first character is appended.
    let mut result = Vec::with_capacity(clean.len());
    let mut appended = false;
    let mut bytes = 0;
    for code in code_points(clean) {
        let size = utf8_size(code);
        if bytes + size > MAX_NAME_BYTES {
            break;
        }
        bytes += size;
        push_code_point(&mut result, code);
        appended = true;
    }
    if appended {
        Text::from_units(trimmed(&result).to_vec())
    } else {
        Text::null()
    }
}
