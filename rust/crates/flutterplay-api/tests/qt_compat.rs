// SPDX-License-Identifier: GPL-3.0-or-later
//! Cases that the C++ code decides with Qt functions (QUrl, QString::toUInt).
//! The expected values come from a probe program of the C++ side (Qt 6.11.2). They do not come from the C++ tests.
//! The cases keep the Rust parsers equal to the C++ parsers for these inputs.

use flutterplay_api::JsonObject;
use flutterplay_api::htmltext::plain_text_from_html;
use flutterplay_api::subsonic_parser::parse_artist_info;
use serde_json::{Value, json};

fn last_fm_of(address: &str) -> String {
    let Value::Object(response) = json!({"artistInfo2": {"lastFmUrl": address}}) else {
        unreachable!("the value is an object");
    };
    parse_artist_info(&response).unwrap().last_fm_url
}

#[test]
fn last_fm_address_is_written_like_qurl() {
    // The rows: input, QUrl::toString(FullyEncoded). An empty text means that the parser leaves the address out.
    let rows = [
        (
            "https://www.last.fm/music/Band",
            "https://www.last.fm/music/Band",
        ),
        ("https://host", "https://host"),
        ("https://host/", "https://host/"),
        ("HTTPS://Host.COM/A b", "https://host.com/A%20b"),
        ("https://ex.com/p?q=1#f", "https://ex.com/p?q=1#f"),
        ("https://ex.com:8080/x", "https://ex.com:8080/x"),
        ("https://user:pw@ex.com/", "https://user:pw@ex.com/"),
        ("https://ex\u{e4}mple.com/x", "https://xn--exmple-cua.com/x"),
        ("https://ex.com/\u{e4}", "https://ex.com/%C3%A4"),
        (" https://x.com", "https://x.com"),
        ("http://[::1]/x", "http://[::1]/x"),
        ("https://a b/c", ""),
        ("javascript:void", ""),
        ("https://", ""),
    ];
    for (input, expected) in rows {
        assert_eq!(last_fm_of(input), expected, "{input:?}");
    }
}

#[test]
fn numeric_entities_read_numbers_like_qstring_to_uint() {
    // QString::toUInt allows white space around the number, a sign "+", and the prefix "0x" in base 16. It rejects "-".
    let rows = [
        ("a&#+65;b", "aAb"),
        ("a&# 65;b", "aAb"),
        ("a&#x41;b", "aAb"),
        ("a&#x0x41;b", "aAb"),
        ("a&#X41;b", "aAb"),
        ("a&#-65;b", "a\u{fffd}b"),
        ("a&#x;b", "a\u{fffd}b"),
        ("a&#4294967295;b", "a&#4294967295;b"),
        ("a&#x110000;b", "a\u{fffd}b"),
        ("a&#xFFFE;b", "a\u{fffd}b"),
        ("a&#xFDD0;b", "a\u{fffd}b"),
    ];
    for (input, expected) in rows {
        assert_eq!(plain_text_from_html(input), expected, "{input:?}");
    }
}

#[test]
fn json_object_alias_is_the_parser_input() {
    // The parsers take the alias type, so a caller can build the input without a dependency on the JSON crate of the parsers.
    let empty = JsonObject::new();
    assert!(parse_artist_info(&empty).is_err());
}
