// SPDX-License-Identifier: GPL-3.0-or-later
//! Discovery TXT record encoding, decoding, and group name sanitization.

use std::collections::BTreeMap;

use flutterplay_group_wire::Text;

/// Service type of a group on mDNS without domain suffix.
pub const SERVICE_TYPE: &str = "_flutterplay._tcp";

/// Service type and local domain suffix used by mDNS-SD.
pub const MDNS_SERVICE_TYPE: &str = "_flutterplay._tcp.local.";

/// Version of the discovery TXT record format (value of the key `v`).
pub const RECORD_VERSION: i32 = 3;

/// Maximum byte length of one `key=value` TXT entry (RFC 6763 section 6.1).
pub const MAX_ENTRY_BYTES: usize = 255;

/// Longest group name in UTF-8 bytes after the `name=` prefix.
pub const MAX_NAME_BYTES: usize = MAX_ENTRY_BYTES - 5;

/// Map of discovery TXT keys to raw byte values.
pub type TxtMap = BTreeMap<String, Vec<u8>>;

/// Public group data announced over local discovery without secrets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupRecord {
    pub version: i32,
    pub name: String,
    /// Random group identifier used by a browser to ignore its own advertisement.
    pub group_id: Vec<u8>,
    pub member_count: i32,
    /// True when the join window is closed.
    pub locked: bool,
}

impl Default for GroupRecord {
    fn default() -> Self {
        Self {
            version: RECORD_VERSION,
            name: String::new(),
            group_id: Vec::new(),
            member_count: 0,
            locked: false,
        }
    }
}

/// Remove control and format characters, trim whitespace, and cap at `MAX_NAME_BYTES` UTF-8 bytes.
pub fn sanitize_group_name(name: &str) -> String {
    flutterplay_group_wire::name::sanitize_group_name(&Text::from(name)).to_string_lossy()
}

/// Encode `record` into discovery TXT entries.
///
/// Return `None` when any `key=value` entry exceeds `MAX_ENTRY_BYTES`.
pub fn to_txt(record: &GroupRecord) -> Option<TxtMap> {
    let mut txt = TxtMap::new();
    txt.insert("v".to_owned(), record.version.to_string().into_bytes());
    txt.insert(
        "name".to_owned(),
        sanitize_group_name(&record.name).into_bytes(),
    );
    txt.insert("id".to_owned(), encode_hex(&record.group_id).into_bytes());
    txt.insert("n".to_owned(), record.member_count.to_string().into_bytes());
    txt.insert(
        "locked".to_owned(),
        if record.locked { b"1" } else { b"0" }.to_vec(),
    );

    for (key, value) in &txt {
        if !fits_entry(key, value) {
            return None;
        }
    }
    Some(txt)
}

/// Decode a `GroupRecord` from discovery TXT entries.
///
/// When `v` equals `RECORD_VERSION`, all keys (`v`, `name`, `id`, `n`, `locked`) shall be present
/// and valid. Records of another version need only a valid non-negative `v`.
pub fn from_txt(txt: &TxtMap) -> Option<GroupRecord> {
    let version = read_int(txt, "v")?;
    let count = read_int(txt, "n");
    let locked = read_int(txt, "locked");
    let id = txt
        .get("id")
        .map(|bytes| from_hex(bytes))
        .unwrap_or_default();
    let raw_name = txt.get("name").map_or(&[][..], Vec::as_slice);
    let name = sanitize_group_name(&String::from_utf8_lossy(raw_name));

    let record = GroupRecord {
        version,
        name,
        group_id: id,
        member_count: count.unwrap_or(0),
        locked: locked.unwrap_or(0) != 0,
    };

    if record.version != RECORD_VERSION {
        return Some(record);
    }

    let complete = txt.contains_key("name")
        && count.is_some()
        && matches!(locked, Some(0 | 1))
        && !record.group_id.is_empty();

    complete.then_some(record)
}

fn fits_entry(key: &str, value: &[u8]) -> bool {
    key.len() + 1 + value.len() <= MAX_ENTRY_BYTES
}

/// Parse a non-negative `i32` from ASCII decimal bytes, matching `QByteArray::toInt`.
fn read_int(txt: &TxtMap, key: &str) -> Option<i32> {
    let raw = txt.get(key)?;
    let s = std::str::from_utf8(raw).ok()?;
    let trimmed = s.trim_matches(|c: char| c.is_ascii_whitespace());
    if trimmed.is_empty() {
        return None;
    }
    let value: i32 = trimmed.parse().ok()?;
    (value >= 0).then_some(value)
}

pub(crate) fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub(crate) fn encode_hex_prefix(bytes: &[u8], max_chars: usize) -> String {
    let full = encode_hex(bytes);
    full.chars().take(max_chars).collect()
}

/// Decode hex bytes with `QByteArray::fromHex` semantics: skip non-hex bytes and pad an odd nibble.
fn from_hex(bytes: &[u8]) -> Vec<u8> {
    let nibbles: Vec<u8> = bytes
        .iter()
        .filter_map(|&b| match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        })
        .collect();

    let mut out = Vec::with_capacity(nibbles.len().div_ceil(2));
    let mut idx = 0;
    if nibbles.len() % 2 == 1 {
        out.push(nibbles[0]);
        idx = 1;
    }
    while idx < nibbles.len() {
        out.push((nibbles[idx] << 4) | nibbles[idx + 1]);
        idx += 2;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_txt_rejects_negative_and_invalid_locked_on_current_version() {
        let mut base = TxtMap::new();
        base.insert("v".to_owned(), b"3".to_vec());
        base.insert("name".to_owned(), Vec::new());
        base.insert("id".to_owned(), b"0A0b".to_vec());
        base.insert("n".to_owned(), b" 1 ".to_vec());
        base.insert("locked".to_owned(), b"0".to_vec());

        let parsed = from_txt(&base).expect("empty name with key present is valid");
        assert_eq!(parsed.name, "");
        assert_eq!(parsed.group_id, vec![0x0a, 0x0b]);
        assert_eq!(parsed.member_count, 1);
        assert!(!parsed.locked);

        let mut bad_locked = base.clone();
        bad_locked.insert("locked".to_owned(), b"2".to_vec());
        assert!(from_txt(&bad_locked).is_none());

        let mut negative_n = base.clone();
        negative_n.insert("n".to_owned(), b"-1".to_vec());
        assert!(from_txt(&negative_n).is_none());

        let mut negative_v = base;
        negative_v.insert("v".to_owned(), b"-3".to_vec());
        assert!(from_txt(&negative_v).is_none());
    }

    #[test]
    fn from_txt_accepts_partial_fields_for_other_version() {
        let mut txt = TxtMap::new();
        txt.insert("v".to_owned(), b"4".to_vec());
        txt.insert("locked".to_owned(), b"2".to_vec());
        let parsed = from_txt(&txt).expect("other version accepts partial fields");
        assert_eq!(parsed.version, 4);
        assert!(parsed.locked);
        assert_eq!(parsed.member_count, 0);
    }
}
