// SPDX-License-Identifier: GPL-3.0-or-later
//! The text rules of the activity: the placeholders of a template and the limits of a text field of Discord.

/// The values that the placeholders of a template take.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub year: i32,
    pub track_number: i32,
    pub duration_ms: i64,
}

/// The limits of a text field of Discord, in UTF-16 code units (the "length" of a JavaScript string, which the check of Discord uses).
pub const MIN_FIELD_LENGTH: usize = 2;
pub const MAX_FIELD_LENGTH: usize = 128;

/// The names of the placeholders, without the braces: title, artist, album, year, track, duration, genre, speed.
pub fn placeholder_names() -> Vec<&'static str> {
    vec![
        "title", "artist", "album", "year", "track", "duration", "genre", "speed",
    ]
}

fn format_duration(duration_ms: i64) -> String {
    if duration_ms <= 0 {
        return String::new();
    }
    let seconds = duration_ms / 1000;
    let hours = seconds / 3600;
    let minutes = (seconds / 60) % 60;
    let rest = seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{rest:02}")
    } else {
        format!("{minutes}:{rest:02}")
    }
}

fn format_speed(speed: f64) -> String {
    // At most two decimals, with no trailing zeros. The text does not depend on the locale.
    let mut text = format!("{:.2}", (speed * 100.0).round() / 100.0);
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text.push('x');
    text
}

fn value(name: &str, track: &TrackInfo, speed: f64) -> Option<String> {
    Some(match name {
        "title" => track.title.clone(),
        "artist" => track.artist.clone(),
        "album" => track.album.clone(),
        "genre" => track.genre.clone(),
        "year" if track.year > 0 => track.year.to_string(),
        "track" if track.track_number > 0 => track.track_number.to_string(),
        "year" | "track" => String::new(),
        "duration" => format_duration(track.duration_ms),
        "speed" => format_speed(speed),
        _ => return None,
    })
}

/// Replace each placeholder of the template, written as {name}, with its value. A name that is not a placeholder stays as it is, with its braces.
/// A value that is not known (a year or a track number of 0, an empty text) gives an empty text.
/// The duration is "m:ss", or "h:mm:ss" from one hour. The speed is "1x", "1.5x", or "0.25x".
pub fn expand_template(text: &str, track: &TrackInfo, speed: f64) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut result = String::new();
    let mut i = 0;
    while i < characters.len() {
        if characters[i] != '{' {
            result.push(characters[i]);
            i += 1;
            continue;
        }
        let close = characters[i + 1..]
            .iter()
            .position(|&c| c == '}')
            .map(|offset| i + 1 + offset);
        let replacement = close.and_then(|close| {
            let name: String = characters[i + 1..close].iter().collect();
            // A "{" inside the name means that the first "{" is plain text: the name starts at the last one.
            if name.contains('{') {
                None
            } else {
                value(&name, track, speed).map(|text| (text, close))
            }
        });
        match replacement {
            Some((text, close)) => {
                result.push_str(&text);
                i = close + 1;
            }
            None => {
                result.push(characters[i]);
                i += 1;
            }
        }
    }
    result
}

/// Make a text fit a text field of Discord. Return `None` when nothing is left after the removal of the spaces at the ends: the field is not sent.
/// Control characters become spaces. A text that is longer than `MAX_FIELD_LENGTH` is cut and ends with "…" (no pair of surrogates is split).
/// A text of one character gets a no-break space at its end, because Discord needs at least `MIN_FIELD_LENGTH` characters.
pub fn fit_field_text(text: &str) -> Option<String> {
    let replaced: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let mut clean = replaced.trim().to_owned();
    if clean.is_empty() {
        return None;
    }
    let units: Vec<u16> = clean.encode_utf16().collect();
    if units.len() > MAX_FIELD_LENGTH {
        let mut end = MAX_FIELD_LENGTH - 1;
        // Do not cut between the two halves of a surrogate pair.
        if (0xD800..0xDC00).contains(&units[end - 1]) {
            end -= 1;
        }
        clean = String::from_utf16_lossy(&units[..end]).trim().to_owned();
        clean.push('\u{2026}');
    }
    if clean.encode_utf16().count() < MIN_FIELD_LENGTH {
        clean.push('\u{00A0}');
    }
    Some(clean)
}

/// `expand_template()` and then `fit_field_text()`.
pub fn render_field(text: &str, track: &TrackInfo, speed: f64) -> Option<String> {
    fit_field_text(&expand_template(text, track, speed))
}
