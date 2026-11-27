// SPDX-License-Identifier: GPL-3.0-or-later

use flutterplay_playback::redact_url_queries;

#[test]
fn removes_the_query_of_an_address() {
    let cases = [
        (
            "plain",
            "Opening http://host:4533/rest/stream?u=ann&t=abc&s=def&id=1",
            "Opening http://host:4533/rest/stream?<redacted>",
        ),
        (
            "quoted",
            "failed to open \"https://host/rest/stream?t=abc\" (error)",
            "failed to open \"https://host/rest/stream?<redacted>\" (error)",
        ),
        (
            "two",
            "http://a/x?t=1 and HTTPS://b/y?s=2",
            "http://a/x?<redacted> and HTTPS://b/y?<redacted>",
        ),
        (
            "no query",
            "http://host/rest/stream is down",
            "http://host/rest/stream is down",
        ),
        (
            "no address",
            "audio output failed: t=abc",
            "audio output failed: t=abc",
        ),
        (
            "file",
            "cannot open /tmp/a?b.wav",
            "cannot open /tmp/a?b.wav",
        ),
    ];

    for (name, text, expected) in cases {
        assert_eq!(redact_url_queries(text), expected, "case failed: {name}");
    }
}
