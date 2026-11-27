// SPDX-License-Identifier: GPL-3.0-or-later
//! The plain text of a piece of HTML that a server sends, for example the biography of an artist.

/// The tags that end a line: the start and the end of a block, and a line break.
fn breaks_line(name: &str) -> bool {
    matches!(
        name,
        "br" | "p"
            | "div"
            | "li"
            | "ul"
            | "ol"
            | "tr"
            | "blockquote"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
    )
}

/// A character of the Basic Multilingual Plane. The C++ code reads UTF-16 units.
/// So a character outside the plane is never a letter.
fn is_bmp(character: char) -> bool {
    character.len_utf16() == 1
}

fn is_letter(character: char) -> bool {
    is_bmp(character) && character.is_alphabetic()
}

fn is_letter_or_number(character: char) -> bool {
    is_bmp(character) && character.is_alphanumeric()
}

/// A number as `QString::toUInt` reads it.
/// White space around it is allowed. A sign "+" is allowed. The prefix "0x" is allowed in base 16.
/// The value shall fit in 32 bit.
fn parse_unsigned(text: &str, base: u32) -> Option<u32> {
    let text = text.trim();
    let text = text.strip_prefix('+').unwrap_or(text);
    let text = if base == 16 {
        text.strip_prefix("0x")
            .or_else(|| text.strip_prefix("0X"))
            .unwrap_or(text)
    } else {
        text
    };
    if text.is_empty() || !text.chars().all(|c| c.is_digit(base)) {
        return None;
    }
    u32::from_str_radix(text, base).ok()
}

/// A character that is not a character of text. Examples are U+FDD0 to U+FDEF.
/// Another example is the last two code points of each plane.
fn is_non_character(code: u32) -> bool {
    (0xFDD0..=0xFDEF).contains(&code) || (code & 0xFFFE) == 0xFFFE
}

/// The character of an entity without its "&" and ";", or `None` when the name is not known.
fn entity_text(name: &str) -> Option<String> {
    let named = match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{00A0}'),
        _ => None,
    };
    if let Some(character) = named {
        return Some(character.to_string());
    }
    if name.chars().count() > 1 && name.starts_with('#') {
        let hex = name[1..].starts_with(['x', 'X']);
        let digits = if hex { &name[2..] } else { &name[1..] };
        let code = parse_unsigned(digits, if hex { 16 } else { 10 });
        // A character that is not valid (zero, a surrogate, or beyond Unicode) is replaced.
        let character = code
            .filter(|&code| {
                code > 0
                    && code <= 0x10FFFF
                    && !(0xD800..=0xDFFF).contains(&code)
                    && !is_non_character(code)
            })
            .and_then(char::from_u32);
        return Some(character.unwrap_or('\u{FFFD}').to_string());
    }
    None
}

/// The name of a tag in lower case, without "/" and without attributes. "<br/>" gives "br".
fn tag_name(tag: &[char]) -> String {
    let start = usize::from(tag.first() == Some(&'/'));
    let end = tag[start..]
        .iter()
        .position(|&c| !is_letter_or_number(c))
        .map_or(tag.len(), |length| start + length);
    tag[start..end]
        .iter()
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// The position of the first "</name" at or after `from`, compared without case.
fn find_end_tag(html: &[char], from: usize, name: &str) -> Option<usize> {
    let pattern: Vec<char> = format!("</{name}").chars().collect();
    (from..html.len().saturating_sub(pattern.len() - 1)).find(|&start| {
        html[start..start + pattern.len()]
            .iter()
            .zip(&pattern)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    })
}

/// The plain text of a piece of HTML that a server sends, for example the biography of an artist.
///
/// The tags are removed. The text of a link stays.
/// A line break (`<br>`) gives a line break. The end of a paragraph or of a list item also gives a line break.
/// The content of `<script>` and `<style>` is removed.
/// The entities (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`, `&nbsp;`, and the numeric ones) give their characters.
/// A "<" that does not start a tag stays as it is.
/// White space inside a line is not changed.
/// More than one empty line becomes one empty line.
/// The lines at the start and at the end go away.
///
/// The function is for text that the user reads. The result is never HTML again, so a tag in it is text.
pub fn plain_text_from_html(html: &str) -> String {
    let html: Vec<char> = html.chars().collect();
    let mut text = String::with_capacity(html.len());
    let mut index = 0;
    while index < html.len() {
        let character = html[index];
        if character == '<' && index + 1 < html.len() {
            let next = html[index + 1];
            if (is_letter(next) || matches!(next, '/' | '!' | '?'))
                && let Some(close) = html[index + 1..]
                    .iter()
                    .position(|&c| c == '>')
                    .map(|offset| index + 1 + offset)
            {
                let inside = &html[index + 1..close];
                let name = tag_name(inside);
                let closing = inside.first() == Some(&'/');
                index = close + 1;
                if !closing && (name == "script" || name == "style") {
                    // The content of these elements is not text. Skip to the end tag, or to the end of the input.
                    let end_close = find_end_tag(&html, index, &name).and_then(|end| {
                        html[end..]
                            .iter()
                            .position(|&c| c == '>')
                            .map(|offset| end + offset)
                    });
                    index = end_close.map_or(html.len(), |position| position + 1);
                } else if breaks_line(&name) {
                    text.push('\n');
                }
                continue;
            }
        }
        if character == '&' {
            let semicolon = html[index + 1..]
                .iter()
                .position(|&c| c == ';')
                .map(|offset| index + 1 + offset);
            // The longest name is short. A longer distance means that this "&" is a plain character.
            if let Some(semicolon) =
                semicolon.filter(|&semicolon| semicolon > index + 1 && semicolon - index <= 10)
            {
                let name: String = html[index + 1..semicolon].iter().collect();
                if let Some(replacement) = entity_text(&name) {
                    text.push_str(&replacement);
                    index = semicolon + 1;
                    continue;
                }
            }
        }
        text.push(character);
        index += 1;
    }

    // One empty line at most, and no line break at the start or at the end. The spaces at the ends of a line go away.
    let mut result: Vec<&str> = Vec::new();
    for line in text.split('\n').map(str::trim) {
        if line.is_empty() && result.last().is_none_or(|last| last.is_empty()) {
            continue;
        }
        result.push(line);
    }
    while result.last().is_some_and(|last| last.is_empty()) {
        result.pop();
    }
    result.join("\n")
}
