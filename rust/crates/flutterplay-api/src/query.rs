// SPDX-License-Identifier: GPL-3.0-or-later
//! The query string of a request, with the encoding of `QUrlQuery` (`QUrl::FullyEncoded`).
//!
//! The encoding differs from `application/x-www-form-urlencoded` and from the `url` crate.
//! A space is `%20`.
//! These characters stay as they are: `! $ ' ( ) * + , / : ; ? @ [ ] ~`.
//! A "+" stays a "+". So a server that reads the query as a form reads a space.
//! This is the behavior of the C++ client. It is kept so that the requests are the same.

/// A list of query items in the order of `add`. A key can occur more than once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    items: Vec<(String, String)>,
}

impl Query {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add an item at the end.
    pub fn add(&mut self, key: impl Into<String>, value: impl Into<String>) -> &mut Self {
        self.items.push((key.into(), value.into()));
        self
    }

    pub fn items(&self) -> &[(String, String)] {
        &self.items
    }

    /// The first value of a key.
    pub fn value(&self, key: &str) -> Option<&str> {
        self.items
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// The text of the query: the items as "key=value" joined with "&", with the characters encoded.
    pub fn encoded(&self) -> String {
        let mut text = String::new();
        for (index, (key, value)) in self.items.iter().enumerate() {
            if index > 0 {
                text.push('&');
            }
            encode_into(&mut text, key);
            text.push('=');
            encode_into(&mut text, value);
        }
        text
    }
}

/// The bytes that `QUrlQuery` writes as "%XX". All bytes of a non-ASCII character are in this set too.
fn must_encode(byte: u8) -> bool {
    byte <= 0x20
        || byte >= 0x7f
        || matches!(
            byte,
            b'"' | b'#'
                | b'%'
                | b'&'
                | b'<'
                | b'='
                | b'>'
                | b'\\'
                | b'^'
                | b'`'
                | b'{'
                | b'|'
                | b'}'
        )
}

fn encode_into(text: &mut String, component: &str) {
    for &byte in component.as_bytes() {
        if must_encode(byte) {
            text.push('%');
            text.push(
                char::from_digit(u32::from(byte >> 4), 16)
                    .unwrap_or('0')
                    .to_ascii_uppercase(),
            );
            text.push(
                char::from_digit(u32::from(byte & 15), 16)
                    .unwrap_or('0')
                    .to_ascii_uppercase(),
            );
        } else {
            text.push(char::from(byte));
        }
    }
}

/// The text of a component with the "%XX" escapes decoded. A "+" stays a "+". A bad escape stays as it is.
/// Bytes that are not UTF-8 give the replacement character.
pub fn decode_component(component: &str) -> String {
    let bytes = component.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let (Some(high), Some(low)) =
                (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
        {
            decoded.push(high << 4 | low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    char::from(byte)
        .to_digit(16)
        .and_then(|digit| u8::try_from(digit).ok())
}

/// The items of an encoded query text, with the keys and values decoded. An item without "=" has an empty value.
/// Empty items are left out.
pub fn parse_query(text: &str) -> Vec<(String, String)> {
    text.split('&')
        .filter(|item| !item.is_empty())
        .map(|item| match item.split_once('=') {
            Some((key, value)) => (decode_component(key), decode_component(value)),
            None => (decode_component(item), String::new()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The encoding of every printable ASCII character, from a probe of the C++ code (Qt 6.11.2): the characters that become "%XX".
    #[test]
    fn encodes_the_same_characters_as_qurlquery() {
        let encoded: Vec<char> = (0x20u8..0x7f)
            .filter(|&b| must_encode(b))
            .map(char::from)
            .collect();
        assert_eq!(encoded.iter().collect::<String>(), " \"#%&<=>\\^`{|}");
        let mut query = Query::new();
        query.add("é", "é \u{1F3B5}");
        assert_eq!(query.encoded(), "%C3%A9=%C3%A9%20%F0%9F%8E%B5");
    }

    #[test]
    fn decodes_what_it_encodes() {
        let mut query = Query::new();
        query.add("a b", "x&y=z+1%");
        let parsed = parse_query(&query.encoded());
        assert_eq!(parsed, vec![("a b".to_owned(), "x&y=z+1%".to_owned())]);
    }
}
