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
    escape_text(text, false)
}

/// Encode a key. Like a value, and `=`, `[` and `]` become `\xNN`.
pub(crate) fn escape_key(text: &str) -> String {
    escape_text(text, true)
}

/// Encode a group name. `[` and `]` become `\xNN`. A space stays, also at the ends (KConfig writes it so).
pub(crate) fn escape_group(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '[' | ']' => push_hex_escape(&mut out, character as u8),
            ' ' => out.push(' '),
            other => push_plain_escape(&mut out, other),
        }
    }
    out
}

fn escape_text(text: &str, is_key: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let last = text.chars().count().saturating_sub(1);
    for (position, character) in text.chars().enumerate() {
        match character {
            ' ' if position == 0 || position == last => out.push_str("\\s"),
            '=' | '[' | ']' if is_key => push_hex_escape(&mut out, character as u8),
            other => push_plain_escape(&mut out, other),
        }
    }
    out
}

/// The escapes that do not depend on the place of the character: `\`, `\t`, `\n`, `\r`, and `\xNN` for other controls.
fn push_plain_escape(out: &mut String, character: char) {
    match character {
        '\\' => out.push_str("\\\\"),
        '\n' => out.push_str("\\n"),
        '\t' => out.push_str("\\t"),
        '\r' => out.push_str("\\r"),
        control if (control as u32) < 0x20 => push_hex_escape(out, control as u8),
        other => out.push(other),
    }
}

/// Trim the characters that KConfig trims from both ends of a line part: space, tab, CR, LF, VT, and FF.
/// Other white space, such as a no-break space, stays.
pub(crate) fn trim_kconfig(text: &str) -> &str {
    text.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\r' | '\n' | '\u{b}' | '\u{c}'))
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

/// Format a double like KConfig does (`QVariant` of a double): the shortest text that reads back to the same value.
/// The exponent form (`1e-05`, `1.5e+20`) is used only when it is shorter than the plain form. A tie gives the plain form.
pub(crate) fn format_double(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_owned();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_owned();
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    let sign = if value < 0.0 { "-" } else { "" };
    // LowerExp without a precision gives the shortest digits, for example `1.2345e-5`.
    let scientific = format!("{:e}", value.abs());
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("LowerExp writes an exponent");
    let exponent: i32 = exponent
        .parse()
        .expect("LowerExp writes an integer exponent");
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let plain = plain_form(&digits, exponent);
    let exponent_text = exponent_form(&digits, exponent);
    if plain.len() <= exponent_text.len() {
        format!("{sign}{plain}")
    } else {
        format!("{sign}{exponent_text}")
    }
}

fn plain_form(digits: &str, exponent: i32) -> String {
    if exponent >= 0 {
        let integer_length = exponent as usize + 1;
        if digits.len() <= integer_length {
            format!("{digits}{}", "0".repeat(integer_length - digits.len()))
        } else {
            format!(
                "{}.{}",
                &digits[..integer_length],
                &digits[integer_length..]
            )
        }
    } else {
        format!("0.{}{digits}", "0".repeat((-exponent - 1) as usize))
    }
}

fn exponent_form(digits: &str, exponent: i32) -> String {
    let (first, rest) = digits.split_at(1);
    let mantissa = if rest.is_empty() {
        first.to_owned()
    } else {
        format!("{first}.{rest}")
    };
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{mantissa}e{sign}{:02}", exponent.abs())
}
