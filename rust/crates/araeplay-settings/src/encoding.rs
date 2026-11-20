//! The text encodings of KConfig: the escapes of values, keys, and group names, the string lists, and the numbers.

const HEX: &[u8; 16] = b"0123456789abcdef";

fn push_hex_escape(out: &mut String, byte: u8) {
    out.push_str("\\x");
    out.push(HEX[usize::from(byte >> 4)] as char);
    out.push(HEX[usize::from(byte & 15)] as char);
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Decode the escapes of a value, a key, or a group name (`\s \t \n \r \\ \xNN`).
/// An unknown escape stays as it is, with its backslash. The list escapes `\,` stay too.
pub(crate) fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte != b'\\' || index + 1 >= bytes.len() {
            out.push(byte);
            index += 1;
            continue;
        }
        let next = bytes[index + 1];
        index += 2;
        match next {
            b's' => out.push(b' '),
            b't' => out.push(b'\t'),
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b'\\' => out.push(b'\\'),
            b'x' => {
                let high = bytes.get(index).copied().and_then(hex_value);
                let low = bytes.get(index + 1).copied().and_then(hex_value);
                if let (Some(high), Some(low)) = (high, low) {
                    out.push(high << 4 | low);
                    index += 2;
                } else {
                    out.extend_from_slice(b"\\x");
                }
            }
            other => {
                out.push(b'\\');
                out.push(other);
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Encode a value for the file. A space at the start or at the end becomes `\s`.
pub(crate) fn escape_value(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let last = text.chars().count().saturating_sub(1);
    for (position, character) in text.chars().enumerate() {
        match character {
            ' ' if position == 0 || position == last => out.push_str("\\s"),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            control if (control as u32) < 0x20 => push_hex_escape(&mut out, control as u8),
            other => out.push(other),
        }
    }
    out
}

/// Encode a key or a group name. The characters that the file syntax uses become `\xNN`.
pub(crate) fn escape_name(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let last = text.chars().count().saturating_sub(1);
    for (position, character) in text.chars().enumerate() {
        match character {
            '[' | ']' | '=' | '\\' => push_hex_escape(&mut out, character as u8),
            ' ' if position == 0 || position == last => push_hex_escape(&mut out, b' '),
            control if (control as u32) < 0x20 => push_hex_escape(&mut out, control as u8),
            other => out.push(other),
        }
    }
    out
}

/// Join a list for one entry. Every `\` and `,` of an item gets a backslash. `\0` marks an empty list.
pub(crate) fn encode_list(items: &[String]) -> String {
    let joined = items
        .iter()
        .map(|item| item.replace('\\', "\\\\").replace(',', "\\,"))
        .collect::<Vec<_>>()
        .join(",");
    if items.is_empty() {
        String::new()
    } else if joined.is_empty() {
        "\\0".to_owned()
    } else {
        joined
    }
}

/// Split the (already unescaped) text of a list entry at the commas without a backslash.
pub(crate) fn decode_list(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    if text == "\\0" {
        return vec![String::new()];
    }
    let mut items = Vec::new();
    let mut current = String::new();
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => match characters.next() {
                Some(escaped @ ('\\' | ',')) => current.push(escaped),
                Some(other) => {
                    current.push('\\');
                    current.push(other);
                }
                None => current.push('\\'),
            },
            ',' => items.push(std::mem::take(&mut current)),
            other => current.push(other),
        }
    }
    items.push(current);
    items
}

pub(crate) fn parse_bool(text: &str) -> Option<bool> {
    let lower = text.trim().to_ascii_lowercase();
    match lower.as_str() {
        "true" | "on" | "yes" => Some(true),
        "false" | "off" | "no" => Some(false),
        other => other.parse::<i64>().ok().map(|number| number != 0),
    }
}

/// Format a double like `QString::number(value, 'g', 12)`.
pub(crate) fn format_double(value: f64) -> String {
    const PRECISION: i32 = 12;
    if value.is_nan() {
        return "nan".to_owned();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_owned();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }
    let scientific = format!("{:.*e}", (PRECISION - 1) as usize, value);
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if !(-4..PRECISION).contains(&exponent) {
        let mantissa = strip_zeros(mantissa);
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{mantissa}e{sign}{:02}", exponent.abs());
    }
    let digits = (PRECISION - 1 - exponent) as usize;
    strip_zeros(&format!("{value:.digits$}")).to_owned()
}

fn strip_zeros(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}
