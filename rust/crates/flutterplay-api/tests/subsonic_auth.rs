// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_subsonicauth.cpp.

use std::collections::HashSet;

use flutterplay_api::subsonic_auth::{make_salt, make_token};

#[test]
fn token_matches_the_specification_example() {
    // The example of the Subsonic API documentation: password "sesame" and salt "c19b2d".
    assert_eq!(
        make_token("sesame", "c19b2d"),
        "26719a1196d2a940705a59634eb18eab"
    );
}

#[test]
fn token_uses_utf8() {
    let token = make_token("p\u{e4}ssw\u{f6}rd", "abc");
    assert_eq!(token.len(), 32);
    assert_ne!(token, make_token("passwoerd", "abc"));
}

#[test]
fn salt_is_random_hexadecimal() {
    let mut salts = HashSet::new();
    for _ in 0..50 {
        let salt = make_salt();
        assert!(
            salt.len() == 16
                && salt
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "{salt}"
        );
        salts.insert(salt);
    }
    assert_eq!(salts.len(), 50);
}
