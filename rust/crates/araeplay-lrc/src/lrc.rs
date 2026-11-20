// SPDX-License-Identifier: GPL-3.0-or-later
use crate::plain::split_lines;
use crate::{LyricCue, LyricLine};

/// One metadata tag of an LRC text, for example `[ar:Name]` gives key "ar" and value "Name".
/// The key is in lower case. The value has no white space at the start and at the end.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LrcTag {
    pub key: String,
    pub value: String,
}

/// The result of `parse_lrc_document`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LrcDocument {
    /// The lines, sorted by start. The offset is already applied.
    pub lines: Vec<LyricLine>,
    /// The value of the last `[offset:+ms]` tag, or 0. A positive value makes all lines appear sooner.
    /// It is already applied to `lines`.
    pub offset_ms: i64,
    /// The other tag lines, in the order of the text. The offset tag is not in this list.
    pub tags: Vec<LrcTag>,
}

/// Parse synchronised lyrics in LRC format and give the lines.
///
/// A line has one or more time stamps like `[mm:ss.xx]`, `[mm:ss.xxx]`, or `[mm:ss]` and then
/// the text. Inline word time stamps like `<mm:ss.xx>`, `<mm:ss.xxx>`, or `<mm:ss>` fill
/// `cues` and are removed from `text`. A line with a time stamp and no text is a line with empty
/// text (a gap). Tag lines like `[ar:Name]` give no line. The tag `[offset:+ms]` makes all
/// lines and cues appear sooner when it is positive, so the offset is subtracted from each start
/// and end. A time never goes below 0. The result is sorted by time. A text without time stamps
/// gives no lines.
pub fn parse_lrc(text: &str) -> Vec<LyricLine> {
    parse_lrc_document(text).lines
}

/// Parse synchronised lyrics like `parse_lrc`, and give the offset and the metadata tags too.
pub fn parse_lrc_document(text: &str) -> LrcDocument {
    let mut raw_lines: Vec<RawLine> = Vec::new();
    let mut offset_ms = 0;
    let mut tags = Vec::new();

    for raw_line in split_lines(text) {
        let trimmed = raw_line.trim();
        if let Some(value) = match_offset(trimmed) {
            offset_ms = value;
            continue;
        }
        let Some((stamps, body_start)) = match_line_stamps(trimmed) else {
            if let Some(tag) = match_tag(trimmed) {
                tags.push(tag);
            }
            continue;
        };
        let raw_body = trimmed[body_start..].trim();
        for start_ms in stamps {
            let (text, cues) = parse_inline_cues(raw_body, start_ms);
            raw_lines.push(RawLine {
                start_ms,
                text,
                cues,
            });
        }
    }

    for line in &mut raw_lines {
        line.start_ms = apply_offset(line.start_ms, offset_ms);
        for cue in &mut line.cues {
            cue.start_ms = apply_offset(cue.start_ms, offset_ms);
            if cue.has_end {
                cue.end_ms = apply_offset(cue.end_ms, offset_ms);
            }
        }
        line.cues.sort_by_key(|cue| cue.start_ms);
    }
    raw_lines.sort_by_key(|line| line.start_ms);

    let next_starts: Vec<Option<i64>> = (0..raw_lines.len())
        .map(|i| raw_lines.get(i + 1).map(|next| next.start_ms))
        .collect();
    let lines = raw_lines
        .into_iter()
        .zip(next_starts)
        .map(|(line, next_line_start)| {
            let cue_starts: Vec<i64> = line.cues.iter().map(|cue| cue.start_ms).collect();
            let cues = line
                .cues
                .into_iter()
                .enumerate()
                .map(|(j, cue)| {
                    let mut end_ms = cue.end_ms;
                    if !cue.has_end {
                        if let Some(next_cue_start) = cue_starts.get(j + 1) {
                            end_ms = *next_cue_start;
                        } else if let Some(next) = next_line_start {
                            end_ms = cue.start_ms.max(next);
                        }
                    }
                    LyricCue {
                        start_ms: cue.start_ms,
                        end_ms,
                        text: cue.text,
                    }
                })
                .collect();
            LyricLine {
                start_ms: line.start_ms,
                text: line.text,
                cues,
            }
        })
        .collect();

    LrcDocument {
        lines,
        offset_ms,
        tags,
    }
}

struct RawCue {
    start_ms: i64,
    end_ms: i64,
    has_end: bool,
    text: String,
}

struct RawLine {
    start_ms: i64,
    text: String,
    cues: Vec<RawCue>,
}

fn apply_offset(time_ms: i64, offset_ms: i64) -> i64 {
    time_ms.saturating_sub(offset_ms).max(0)
}

/// Read a decimal number from ASCII digits. A number that does not fit gives 0, like
/// `QString::toLongLong` in the C++ code.
fn digits_to_i64(digits: &str) -> i64 {
    digits.parse::<i64>().unwrap_or(0)
}

fn count_digits(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|b| b.is_ascii_digit()).count()
}

/// Match a time stamp at the start of `s`: open, minutes, ":", two digits of seconds, an optional
/// fraction of one to three digits after "." or ":", and close. Give the time in milliseconds and
/// the length of the match in bytes.
fn match_stamp(s: &str, open: u8, close: u8) -> Option<(i64, usize)> {
    let bytes = s.as_bytes();
    if bytes.first() != Some(&open) {
        return None;
    }
    let mut pos = 1;
    let minute_digits = count_digits(&bytes[pos..]);
    if minute_digits == 0 {
        return None;
    }
    let minutes = digits_to_i64(&s[pos..pos + minute_digits]);
    pos += minute_digits;
    if bytes.get(pos) != Some(&b':') {
        return None;
    }
    pos += 1;
    if count_digits(&bytes[pos..]) < 2 {
        return None;
    }
    let seconds = digits_to_i64(&s[pos..pos + 2]);
    pos += 2;
    let mut milliseconds = 0;
    if matches!(bytes.get(pos), Some(b'.' | b':')) {
        let fraction_digits = count_digits(&bytes[pos + 1..]).min(3);
        if fraction_digits > 0 && bytes.get(pos + 1 + fraction_digits) == Some(&close) {
            let fraction = &s[pos + 1..pos + 1 + fraction_digits];
            // One digit is tenths, two digits are hundredths, three digits are milliseconds.
            milliseconds = digits_to_i64(fraction)
                * match fraction_digits {
                    1 => 100,
                    2 => 10,
                    _ => 1,
                };
            pos += 1 + fraction_digits;
        }
    }
    if bytes.get(pos) != Some(&close) {
        return None;
    }
    pos += 1;
    let total = minutes
        .saturating_mul(60)
        .saturating_add(seconds)
        .saturating_mul(1000)
        .saturating_add(milliseconds);
    Some((total, pos))
}

/// Match one or more `[mm:ss.xx]` stamps at the start of a line. Give the times and the byte
/// index where the text starts.
fn match_line_stamps(line: &str) -> Option<(Vec<i64>, usize)> {
    let mut stamps = Vec::new();
    let mut pos = 0;
    while let Some((ms, len)) = match_stamp(&line[pos..], b'[', b']') {
        stamps.push(ms);
        pos += len;
    }
    if stamps.is_empty() {
        None
    } else {
        Some((stamps, pos))
    }
}

/// Match `[offset:+ms]` (case-insensitive, white space allowed inside). The line is trimmed.
fn match_offset(line: &str) -> Option<i64> {
    const PREFIX: &str = "[offset:";
    let head = line.get(..PREFIX.len())?;
    if !head.eq_ignore_ascii_case(PREFIX) {
        return None;
    }
    let is_space = |c: char| matches!(c, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r');
    let inner = line[PREFIX.len()..].strip_suffix(']')?;
    let inner = inner.trim_matches(is_space);
    let digits = inner.strip_prefix(['+', '-']).unwrap_or(inner);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let value = digits_to_i64(digits);
    Some(if inner.starts_with('-') {
        -value
    } else {
        value
    })
}

/// Match a metadata tag like `[ar:Name]`. The key has only ASCII letters.
fn match_tag(line: &str) -> Option<LrcTag> {
    let inner = line.strip_prefix('[')?.strip_suffix(']')?;
    let (key, value) = inner.split_once(':')?;
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    Some(LrcTag {
        key: key.to_ascii_lowercase(),
        value: value.trim().to_owned(),
    })
}

/// Find the inline stamps `<mm:ss.xx>` of a body. Give (start, end, time) for each, in order.
fn find_inline_stamps(body: &str) -> Vec<(usize, usize, i64)> {
    let mut found = Vec::new();
    let mut pos = 0;
    while let Some(offset) = body[pos..].find('<') {
        let start = pos + offset;
        if let Some((ms, len)) = match_stamp(&body[start..], b'<', b'>') {
            found.push((start, start + len, ms));
            pos = start + len;
        } else {
            pos = start + 1;
        }
    }
    found
}

fn parse_inline_cues(raw_body: &str, line_start_ms: i64) -> (String, Vec<RawCue>) {
    let matches = find_inline_stamps(raw_body);
    let Some(&(first_start, _, _)) = matches.first() else {
        return (raw_body.to_owned(), Vec::new());
    };

    let mut cues: Vec<RawCue> = Vec::new();
    let leading = &raw_body[..first_start];
    if !leading.is_empty() {
        cues.push(RawCue {
            start_ms: line_start_ms,
            end_ms: 0,
            has_end: false,
            text: leading.to_owned(),
        });
    }

    for (i, &(_, stamp_end, stamp_ms)) in matches.iter().enumerate() {
        let segment_end = matches.get(i + 1).map_or(raw_body.len(), |next| next.0);
        let segment = &raw_body[stamp_end..segment_end];
        if let Some(last) = cues.last_mut()
            && !last.has_end
        {
            last.end_ms = stamp_ms;
            last.has_end = true;
        }
        if !segment.is_empty() {
            cues.push(RawCue {
                start_ms: stamp_ms,
                end_ms: 0,
                has_end: false,
                text: segment.to_owned(),
            });
        }
    }

    if matches.last().is_some_and(|m| m.1 == raw_body.len())
        && let Some(last) = cues.last_mut()
    {
        let kept = last.text.trim_end().len();
        last.text.truncate(kept);
        if last.text.is_empty() {
            cues.pop();
        }
    }

    let mut stripped = String::with_capacity(raw_body.len());
    let mut cursor = 0;
    for &(start, end, _) in &matches {
        stripped.push_str(&raw_body[cursor..start]);
        cursor = end;
    }
    stripped.push_str(&raw_body[cursor..]);
    (stripped.trim().to_owned(), cues)
}
