// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_offlinesettings.cpp.

use flutterplay_offline::{OfflineQuality, OfflineSettings};

#[test]
fn the_default_quality_is_the_original_file() {
    let quality = OfflineQuality::default();
    assert!(quality.is_original());
    assert_eq!(quality.bit_rate_kbps(), 0);
    assert!(quality.format().is_empty());
    assert_eq!(quality.key(), "original");
}

#[test]
fn a_transcode_needs_an_allowed_bit_rate_and_format() {
    let quality = OfflineQuality::transcoded(192, "mp3").expect("valid transcode");
    assert!(!quality.is_original());
    assert_eq!(quality.key(), "mp3@192");

    assert!(OfflineQuality::transcoded(0, "mp3").is_none());
    assert!(OfflineQuality::transcoded(100, "mp3").is_none());
    assert!(OfflineQuality::transcoded(192, "flac").is_none());
    assert!(OfflineQuality::transcoded(192, "").is_none());

    for &bit_rate in OfflineQuality::allowed_bit_rates() {
        for &format in OfflineQuality::allowed_formats() {
            assert!(OfflineQuality::transcoded(bit_rate, format).is_some());
        }
    }
}

#[test]
fn a_key_gives_the_same_quality_back() {
    assert!(OfflineQuality::from_key("original").unwrap().is_original());
    for &bit_rate in OfflineQuality::allowed_bit_rates() {
        for &format in OfflineQuality::allowed_formats() {
            let quality = OfflineQuality::transcoded(bit_rate, format).unwrap();
            assert_eq!(OfflineQuality::from_key(&quality.key()), Some(quality));
        }
    }
}

#[test]
fn a_key_that_is_not_valid_gives_nothing() {
    for key in [
        "",
        "Original",
        "mp3",
        "mp3@",
        "@192",
        "mp3@abc",
        "mp3@0192",
        "mp3@100",
        "wav@192",
        "mp3@192 ",
        "mp3@192@192",
    ] {
        assert!(OfflineQuality::from_key(key).is_none(), "key={key:?}");
    }
}

#[test]
fn the_default_directory_is_in_the_data_directory() {
    assert_eq!(
        OfflineSettings::default_directory("/home/u/.local/share/flutterplay"),
        "/home/u/.local/share/flutterplay/offline"
    );
    let settings = OfflineSettings::default();
    assert_eq!(settings.effective_directory("/data"), "/data/offline");
    assert!(!settings.storage_chosen);
}

#[test]
fn a_chosen_directory_is_used_as_it_is() {
    let settings = OfflineSettings {
        storage_directory: "/mnt/music/offline".to_owned(),
        ..OfflineSettings::default()
    };
    assert_eq!(settings.effective_directory("/data"), "/mnt/music/offline");
}

#[test]
fn a_directory_is_cleaned() {
    assert_eq!(OfflineSettings::clean_directory("/a/b/"), "/a/b");
    assert_eq!(OfflineSettings::clean_directory("/a/./b/../c"), "/a/c");
    assert_eq!(OfflineSettings::clean_directory("  /a  "), "/a");
    assert!(OfflineSettings::clean_directory("").is_empty());
    assert!(OfflineSettings::clean_directory("relative/path").is_empty());
    assert!(OfflineSettings::clean_directory("   ").is_empty());
}

#[test]
fn stored_values_that_are_not_valid_give_the_defaults() {
    let bad = OfflineSettings::from_stored("relative", "nonsense", true);
    assert!(bad.storage_directory.is_empty());
    assert!(bad.quality.is_original());
    assert!(bad.storage_chosen);

    let good = OfflineSettings::from_stored("/x/y/", "opus@96", false);
    assert_eq!(good.storage_directory, "/x/y");
    assert_eq!(good.quality.key(), "opus@96");
    assert!(!good.storage_chosen);
}
