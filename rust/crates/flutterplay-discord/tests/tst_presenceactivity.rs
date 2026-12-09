// SPDX-License-Identifier: GPL-3.0-or-later
//! The port of tst_presenceactivity.cpp.
use flutterplay_discord::{
    PresenceSettings, PresenceState, PresenceStateKind, PresenceStatusText, PresenceTimer,
    TrackInfo, build_activity,
};
use serde_json::Value;

type Kind = PresenceStateKind;

const NOW: i64 = 1_700_000_000_000; // Unix time in milliseconds, a whole second.

fn settings() -> PresenceSettings {
    PresenceSettings {
        enabled: true,
        application_id: "700000000000000001".into(),
        ..PresenceSettings::default()
    }
}

fn state(kind: Kind, position_ms: i64, speed: f64) -> PresenceState {
    PresenceState {
        kind,
        track: TrackInfo {
            title: "Song One".into(),
            artist: "Artist One".into(),
            album: "Album One".into(),
            duration_ms: 240_000,
            ..TrackInfo::default()
        },
        position_ms,
        speed,
        cover_art_url: None,
    }
}

fn playing(position_ms: i64) -> PresenceState {
    state(Kind::Playing, position_ms, 1.0)
}

#[test]
fn defaults_are_off_and_empty() {
    let defaults = PresenceSettings::default();
    assert!(!defaults.enabled);
    assert!(defaults.application_id.is_empty());
    assert!(!defaults.can_enable());
    assert_eq!(defaults.large_image_key, "flutterplay");
    assert!(defaults.small_image_key.is_empty());
    assert!(defaults.show_cover_art);
}

#[test]
fn application_id_needs_digits_only() {
    assert!(!PresenceSettings::is_valid_application_id(""));
    assert!(!PresenceSettings::is_valid_application_id("12345"));
    assert!(!PresenceSettings::is_valid_application_id(
        "70000000000000000a"
    ));
    assert!(!PresenceSettings::is_valid_application_id(
        "700000000000000001 "
    ));
    assert!(!PresenceSettings::is_valid_application_id(
        "700000000000000001700"
    ));
    assert!(PresenceSettings::is_valid_application_id(
        "700000000000000001"
    ));
}

#[test]
fn stopped_clears_the_activity() {
    assert!(build_activity(&settings(), &state(Kind::Stopped, 0, 1.0), NOW).is_none());
}

#[test]
fn playing_uses_the_playing_templates() {
    let activity = build_activity(&settings(), &playing(0), NOW).unwrap();
    assert_eq!(activity.details, "Song One");
    assert_eq!(activity.state, "Artist One");
    assert_eq!(activity.large_image, "flutterplay");
    assert_eq!(activity.large_text, "Album One");
    assert!(activity.small_image.is_empty());
}

#[test]
fn paused_uses_the_paused_templates_and_has_no_timer() {
    let paused = PresenceSettings {
        small_image_key: "pause".into(),
        ..settings()
    };
    let activity = build_activity(&paused, &state(Kind::Paused, 30_000, 1.0), NOW).unwrap();
    assert_eq!(activity.state, "Paused \u{00B7} Artist One");
    assert_eq!(activity.small_image, "pause");
    assert_eq!(activity.small_text, "Paused");
    assert!(activity.start.is_none());
    assert!(activity.end.is_none());
    assert!(!activity.to_json().contains_key("timestamps"));
}

#[test]
fn small_image_only_while_paused() {
    let with_small = PresenceSettings {
        small_image_key: "pause".into(),
        ..settings()
    };
    assert!(
        build_activity(&with_small, &playing(0), NOW)
            .unwrap()
            .small_image
            .is_empty()
    );
    // Without a key no small image and no small text go out, also while paused.
    let no_key = build_activity(&settings(), &state(Kind::Paused, 0, 1.0), NOW).unwrap();
    assert!(no_key.small_image.is_empty());
    assert!(no_key.small_text.is_empty());
    let json = no_key.to_json();
    let assets = json
        .get("assets")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    assert!(!assets.contains_key("small_text"));
}

#[test]
fn empty_template_omits_the_field() {
    let mut custom = settings();
    custom.playing.state = "{genre}".into(); // The song has no genre.
    let json = build_activity(&custom, &playing(0), NOW).unwrap().to_json();
    assert!(!json.contains_key("state"));
    assert!(json.contains_key("details"));
}

#[test]
fn empty_large_image_key_omits_the_image_and_its_text() {
    let custom = PresenceSettings {
        large_image_key: String::new(),
        ..settings()
    };
    let activity = build_activity(&custom, &playing(0), NOW).unwrap();
    assert!(activity.large_image.is_empty());
    assert!(activity.large_text.is_empty());
    assert!(!activity.to_json().contains_key("assets"));
}

#[test]
fn image_key_that_is_an_address_is_never_sent() {
    for key in [
        "https://example.test/cover.png",
        "mp:external/abc",
        "a/b",
        "http://192.0.2.5:4533/rest/getCoverArt",
        "key with space",
    ] {
        let custom = PresenceSettings {
            large_image_key: key.into(),
            small_image_key: key.into(),
            ..settings()
        };
        let playing = build_activity(&custom, &playing(0), NOW).unwrap();
        let paused = build_activity(&custom, &state(Kind::Paused, 0, 1.0), NOW).unwrap();
        assert!(playing.large_image.is_empty(), "{key}");
        assert!(paused.small_image.is_empty(), "{key}");
    }
}

#[test]
fn activity_json_has_type_listening_and_no_address() {
    let custom = PresenceSettings {
        small_image_key: "pause".into(),
        ..settings()
    };
    let text = Value::Object(
        build_activity(&custom, &state(Kind::Paused, 0, 1.0), NOW)
            .unwrap()
            .to_json(),
    )
    .to_string();
    assert_eq!(
        build_activity(&custom, &playing(0), NOW).unwrap().to_json()["type"].as_i64(),
        Some(2)
    );
    assert!(!text.contains("http"));
    assert!(!text.contains("://"));
}

#[test]
fn status_text_is_sent_only_when_it_is_not_the_default() {
    let mut custom = settings();
    assert!(
        !build_activity(&custom, &playing(0), NOW)
            .unwrap()
            .to_json()
            .contains_key("status_display_type")
    );
    custom.status_text = PresenceStatusText::Details;
    assert_eq!(
        build_activity(&custom, &playing(0), NOW).unwrap().to_json()["status_display_type"]
            .as_i64(),
        Some(2)
    );
    custom.status_text = PresenceStatusText::State;
    assert_eq!(
        build_activity(&custom, &playing(0), NOW).unwrap().to_json()["status_display_type"]
            .as_i64(),
        Some(1)
    );
}

#[test]
fn elapsed_timer_starts_where_position_was_zero() {
    let activity = build_activity(&settings(), &playing(65_000), NOW).unwrap();
    assert_eq!(activity.start, Some(NOW / 1000 - 65));
    assert!(activity.end.is_none());
}

#[test]
fn remaining_timer_ends_where_the_song_ends() {
    let custom = PresenceSettings {
        timer: PresenceTimer::Remaining,
        ..settings()
    };
    let activity = build_activity(&custom, &playing(65_000), NOW).unwrap();
    assert_eq!(activity.end, Some(NOW / 1000 + 175));
    assert!(activity.start.is_none());
}

#[test]
fn bar_timer_has_both_times() {
    let custom = PresenceSettings {
        timer: PresenceTimer::Bar,
        ..settings()
    };
    let activity = build_activity(&custom, &playing(65_000), NOW).unwrap();
    assert_eq!(activity.start, Some(NOW / 1000 - 65));
    assert_eq!(activity.end, Some(NOW / 1000 + 175));
}

#[test]
fn double_speed_halves_the_real_time() {
    let custom = PresenceSettings {
        timer: PresenceTimer::Bar,
        ..settings()
    };
    // At 2x the position 80 s needs 40 s of real time. The remaining 160 s need 80 s.
    let activity = build_activity(&custom, &state(Kind::Playing, 80_000, 2.0), NOW).unwrap();
    assert_eq!(activity.start, Some(NOW / 1000 - 40));
    assert_eq!(activity.end, Some(NOW / 1000 + 80));
}

#[test]
fn slow_speed_stretches_the_real_time() {
    let custom = PresenceSettings {
        timer: PresenceTimer::Bar,
        ..settings()
    };
    let activity = build_activity(&custom, &state(Kind::Playing, 20_000, 0.5), NOW).unwrap();
    assert_eq!(activity.start, Some(NOW / 1000 - 40));
    assert_eq!(activity.end, Some(NOW / 1000 + 440));
}

#[test]
fn seek_moves_the_timestamps() {
    let before = build_activity(&settings(), &playing(10_000), NOW).unwrap();
    let after = build_activity(&settings(), &playing(100_000), NOW).unwrap();
    assert_eq!(before.start.unwrap() - after.start.unwrap(), 90);
}

#[test]
fn timer_can_be_switched_off() {
    let custom = PresenceSettings {
        show_timer: false,
        ..settings()
    };
    let activity = build_activity(&custom, &playing(10_000), NOW).unwrap();
    assert!(activity.start.is_none());
    assert!(activity.end.is_none());
    assert!(!activity.to_json().contains_key("timestamps"));
}

#[test]
fn unknown_duration_has_no_end() {
    let mut no_length = playing(10_000);
    no_length.track.duration_ms = 0;
    let mut custom = PresenceSettings {
        timer: PresenceTimer::Remaining,
        ..settings()
    };
    assert!(
        build_activity(&custom, &no_length, NOW)
            .unwrap()
            .end
            .is_none()
    );
    custom.timer = PresenceTimer::Bar;
    let bar = build_activity(&custom, &no_length, NOW).unwrap();
    assert!(bar.start.is_some());
    assert!(bar.end.is_none());
}

#[test]
fn position_after_the_end_gives_end_now() {
    let custom = PresenceSettings {
        timer: PresenceTimer::Remaining,
        ..settings()
    };
    let activity = build_activity(&custom, &playing(999_000), NOW).unwrap();
    assert_eq!(activity.end, Some(NOW / 1000));
}

#[test]
fn timestamps_are_seconds_not_milliseconds() {
    let activity = build_activity(&settings(), &playing(0), NOW).unwrap();
    assert!(activity.start.unwrap() < 10_000_000_000);
}

#[test]
fn speed_placeholder_uses_the_speed_of_the_state() {
    let mut custom = settings();
    custom.playing.state = "{speed}".into();
    assert_eq!(
        build_activity(&custom, &state(Kind::Playing, 0, 1.5), NOW)
            .unwrap()
            .state,
        "1.5x"
    );
}

#[test]
fn cover_art_url_overrides_large_image_key_when_valid_and_enabled() {
    let url = "https://coverartarchive.org/release-group/b1392450-e666-3926-a536-22c65f834433/front-500";
    let mut s = playing(0);
    s.cover_art_url = Some(url.into());

    let activity = build_activity(&settings(), &s, NOW).unwrap();
    assert_eq!(activity.large_image, url);
    assert_eq!(activity.large_text, "Album One");

    // Disabled show_cover_art falls back to large_image_key.
    let disabled = PresenceSettings {
        show_cover_art: false,
        ..settings()
    };
    let fallback = build_activity(&disabled, &s, NOW).unwrap();
    assert_eq!(fallback.large_image, "flutterplay");
}

#[test]
fn invalid_cover_art_url_falls_back_to_large_image_key() {
    let too_long = format!("https://coverartarchive.org/{}", "a".repeat(250));
    for bad in [
        "http://coverartarchive.org/release-group/1/front-500",
        "https://coverartarchive.org/has space/front-500",
        "https://coverartarchive.org/has\nnewline",
        "https://nohost",
        "not-a-url",
        too_long.as_str(),
    ] {
        let mut s = playing(0);
        s.cover_art_url = Some(bad.into());
        let activity = build_activity(&settings(), &s, NOW).unwrap();
        assert_eq!(activity.large_image, "flutterplay", "bad url: {bad}");
    }
}
