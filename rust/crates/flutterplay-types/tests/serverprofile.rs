// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_serverprofile.cpp.

use flutterplay_types::ServerProfile;

#[test]
fn validity() {
    // The rows of validity_data(): url, user, valid, plain http.
    let rows = [
        ("https", "https://music.example.org", "ann", true, false),
        ("http", "http://192.0.2.5:4533", "ann", true, true),
        ("no user", "https://music.example.org", "", false, false),
        ("no host", "https://", "ann", false, false),
        (
            "other scheme",
            "ftp://music.example.org",
            "ann",
            false,
            false,
        ),
    ];
    for (row, url, user, valid, plain_http) in rows {
        let profile = ServerProfile::new(url, user);
        assert_eq!(profile.is_valid(), valid, "{row}");
        assert_eq!(profile.uses_plain_http(), plain_http, "{row}");
    }
}

#[test]
fn plain_http_needs_confirmation_until_confirmed() {
    let mut profile = ServerProfile::new("http://192.0.2.5:4533", "ann");
    assert!(profile.needs_plain_http_confirmation());
    profile.confirm_plain_http();
    assert!(!profile.needs_plain_http_confirmation());
}

#[test]
fn changed_address_resets_confirmation() {
    let mut profile = ServerProfile::new("http://192.0.2.5:4533", "ann");
    profile.confirm_plain_http();
    profile.base_url = "http://192.0.2.6:4533".to_owned();
    assert!(profile.needs_plain_http_confirmation());
    profile.base_url = "http://192.0.2.5:4533".to_owned();
    assert!(!profile.needs_plain_http_confirmation());
}

#[test]
fn encrypted_address_needs_no_confirmation() {
    let profile = ServerProfile::new("https://music.example.org", "ann");
    assert!(!profile.needs_plain_http_confirmation());
}

#[test]
fn display_name_is_the_name_then_the_host_then_the_address() {
    let mut profile = ServerProfile::new("https://music.example.org/navidrome", "ann");
    assert_eq!(profile.display_name(), "music.example.org");
    profile.name = "Home".to_owned();
    assert_eq!(profile.display_name(), "Home");
    let no_host = ServerProfile::new("not an address", "ann");
    assert_eq!(no_host.display_name(), "not an address");
}
