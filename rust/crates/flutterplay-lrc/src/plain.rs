// SPDX-License-Identifier: GPL-3.0-or-later
use crate::LyricLine;

/// Split a text on "\r\n", "\r", and "\n".
pub(crate) fn split_lines(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => {
                parts.push(&text[start..i]);
                i += 1;
                start = i;
            }
            b'\r' => {
                parts.push(&text[start..i]);
                i += if bytes.get(i + 1) == Some(&b'\n') {
                    2
                } else {
                    1
                };
                start = i;
            }
            _ => i += 1,
        }
    }
    parts.push(&text[start..]);
    parts
}

/// Split plain text into lines of unsynced lyrics. Line breaks of all kinds count.
/// Empty lines stay as lines with empty text. The empty lines at the start and at the end are
/// removed. A text with only white space gives no lines.
pub fn split_plain_lyrics(text: &str) -> Vec<LyricLine> {
    let mut parts = split_lines(text);
    while parts.last().is_some_and(|p| p.trim().is_empty()) {
        parts.pop();
    }
    let first = parts
        .iter()
        .position(|p| !p.trim().is_empty())
        .unwrap_or(parts.len());
    parts[first..]
        .iter()
        .map(|part| LyricLine {
            start_ms: 0,
            text: part.trim().to_owned(),
            cues: Vec::new(),
        })
        .collect()
}
