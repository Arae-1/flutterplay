// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_redaction.cpp.

use flutterplay_api::query::parse_query;
use flutterplay_api::redaction::{redact_text, redact_url};
use url::Url;

#[test]
fn text_keeps_the_keys_and_hides_the_values() {
    // The rows of textKeepsTheKeysAndHidesTheValues_data(): name, text, expected.
    let rows = [
        (
            "request",
            "Error transferring http://host:4533/rest/ping?u=ann&t=abc123&s=def456&v=1.16.1&c=flutterplay&f=json - server replied: Not Found",
            "Error transferring http://host:4533/rest/ping?u=***&t=***&s=***&v=***&c=***&f=json - server replied: Not Found",
        ),
        (
            "first key",
            "http://h/rest/x?t=abc&id=7",
            "http://h/rest/x?t=***&id=7",
        ),
        (
            "password",
            "http://h/rest/x?id=7&p=enc:70617373",
            "http://h/rest/x?id=7&p=***",
        ),
        (
            "api key",
            "GET https://h/rest/x?apiKey=k%2Fey%3D&id=7 failed",
            "GET https://h/rest/x?apiKey=***&id=7 failed",
        ),
        (
            "encoded value",
            "http://h/x?u=an%20n%26x&t=a%2Bb",
            "http://h/x?u=***&t=***",
        ),
        (
            "quoted",
            "cannot open \"http://h/x?t=abc&s=def\" now",
            "cannot open \"http://h/x?t=***&s=***\" now",
        ),
        ("fragment", "http://h/x?t=abc#top", "http://h/x?t=***#top"),
        (
            "two addresses",
            "http://a/x?t=1 then http://b/y?s=2&t=3",
            "http://a/x?t=*** then http://b/y?s=***&t=***",
        ),
        (
            "user information",
            "http://ann:secret@h/x?id=1",
            "http://ann:***@h/x?id=1",
        ),
        (
            "no secret",
            "http://h/rest/x?id=7&size=64",
            "http://h/rest/x?id=7&size=64",
        ),
        (
            "longer key",
            "http://h/x?title=abc&sort=name",
            "http://h/x?title=abc&sort=name",
        ),
        (
            "no address",
            "The server cannot be reached.",
            "The server cannot be reached.",
        ),
    ];
    for (name, text, expected) in rows {
        assert_eq!(redact_text(text), expected, "{name}");
    }
}

#[test]
fn url_hides_the_values_and_keeps_the_others() {
    let url = Url::parse("http://ann:secret@host:4533/rest/stream?u=ann&t=a%2Bb&s=def&id=7&apiKey=key&c=flutterplay&v=1.16.1&p=enc%3A70").unwrap();
    let result = redact_url(&url);
    let text = result.to_string();
    assert!(!text.contains("secret"), "{text}");
    assert!(!text.contains("def"), "{text}");
    assert!(!text.contains("a%2Bb"), "{text}");
    let query = parse_query(result.query().unwrap());
    for key in ["u", "t", "s", "p", "apiKey", "c", "v"] {
        let item = query.iter().find(|(k, _)| k == key);
        assert_eq!(item.map(|(_, v)| v.as_str()), Some("***"), "{key}");
    }
    assert_eq!(
        query
            .iter()
            .find(|(k, _)| k == "id")
            .map(|(_, v)| v.as_str()),
        Some("7")
    );
    assert_eq!(result.host_str(), Some("host"));
    assert_eq!(result.path(), "/rest/stream");
}

#[test]
fn url_without_query_stays_the_same() {
    let url = Url::parse("http://host/rest/stream").unwrap();
    assert_eq!(redact_url(&url), url);
}
