// SPDX-License-Identifier: GPL-3.0-or-later
//! The port of tst_presencetext.cpp.
use flutterplay_discord::{
    MAX_FIELD_LENGTH, TrackInfo, expand_template, fit_field_text, placeholder_names, render_field,
};

fn sample() -> TrackInfo {
    TrackInfo {
        title: "Song One".into(),
        artist: "Artist One".into(),
        album: "Album One".into(),
        genre: "Electronic".into(),
        year: 2011,
        track_number: 3,
        duration_ms: 243_000,
    }
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

#[test]
fn every_placeholder_takes_its_value() {
    let track = sample();
    assert_eq!(expand_template("{title}", &track, 1.0), "Song One");
    assert_eq!(expand_template("{artist}", &track, 1.0), "Artist One");
    assert_eq!(expand_template("{album}", &track, 1.0), "Album One");
    assert_eq!(expand_template("{year}", &track, 1.0), "2011");
    assert_eq!(expand_template("{track}", &track, 1.0), "3");
    assert_eq!(expand_template("{duration}", &track, 1.0), "4:03");
    assert_eq!(expand_template("{genre}", &track, 1.0), "Electronic");
    assert_eq!(expand_template("{speed}", &track, 1.5), "1.5x");
}

#[test]
fn placeholder_list_matches_the_function() {
    // Each name in the list expands to something (the sample has a value for each).
    for name in placeholder_names() {
        assert!(
            !expand_template(&format!("{{{name}}}"), &sample(), 1.0).contains('{'),
            "{name}"
        );
    }
    assert_eq!(placeholder_names().len(), 8);
}

#[test]
fn several_placeholders_and_plain_text() {
    assert_eq!(
        expand_template("{artist} - {album} ({year}) #{track}", &sample(), 1.0),
        "Artist One - Album One (2011) #3"
    );
}

#[test]
fn unknown_placeholders_stay_as_text() {
    assert_eq!(
        expand_template("{nope} {title}", &sample(), 1.0),
        "{nope} Song One"
    );
    assert_eq!(expand_template("{Title}", &sample(), 1.0), "{Title}"); // The names are case sensitive.
    assert_eq!(expand_template("{}", &sample(), 1.0), "{}");
    assert_eq!(expand_template("{title", &sample(), 1.0), "{title");
    assert_eq!(expand_template("title}", &sample(), 1.0), "title}");
    assert_eq!(expand_template("{{title}}", &sample(), 1.0), "{Song One}");
}

#[test]
fn values_that_are_not_known_give_nothing() {
    let track = TrackInfo {
        year: 0,
        track_number: 0,
        duration_ms: 0,
        genre: String::new(),
        ..sample()
    };
    assert_eq!(
        expand_template("[{year}{track}{duration}{genre}]", &track, 1.0),
        "[]"
    );
}

#[test]
fn duration_format() {
    let mut track = TrackInfo {
        duration_ms: 59_999,
        ..TrackInfo::default()
    };
    assert_eq!(expand_template("{duration}", &track, 1.0), "0:59");
    track.duration_ms = 3_600_000;
    assert_eq!(expand_template("{duration}", &track, 1.0), "1:00:00");
    track.duration_ms = 3_725_000;
    assert_eq!(expand_template("{duration}", &track, 1.0), "1:02:05");
}

#[test]
fn speed_format() {
    let track = TrackInfo::default();
    assert_eq!(expand_template("{speed}", &track, 1.0), "1x");
    assert_eq!(expand_template("{speed}", &track, 0.25), "0.25x");
    assert_eq!(expand_template("{speed}", &track, 4.0), "4x");
    assert_eq!(expand_template("{speed}", &track, 1.05), "1.05x");
}

#[test]
fn empty_result_is_not_sent() {
    let track = TrackInfo::default();
    assert!(render_field("{title}", &track, 1.0).is_none());
    assert!(render_field("", &sample(), 1.0).is_none());
    assert!(render_field("   {album}  ", &track, 1.0).is_none());
}

#[test]
fn text_is_trimmed() {
    assert_eq!(
        render_field("  {title}  ", &sample(), 1.0).unwrap(),
        "Song One"
    );
}

#[test]
fn control_characters_become_spaces() {
    assert_eq!(fit_field_text("a\nb\tc").unwrap(), "a b c");
    assert!(fit_field_text("\n\r\t").is_none());
}

#[test]
fn one_character_gets_padded() {
    let padded = fit_field_text("A").unwrap();
    assert_eq!(utf16_len(&padded), 2);
    assert!(padded.starts_with('A'));
    assert_eq!(fit_field_text("AB").unwrap(), "AB");
}

#[test]
fn limit_is_128_and_long_text_is_cut() {
    let exact = "a".repeat(MAX_FIELD_LENGTH);
    assert_eq!(fit_field_text(&exact).unwrap(), exact);
    let cut = fit_field_text(&"a".repeat(MAX_FIELD_LENGTH + 1)).unwrap();
    assert_eq!(utf16_len(&cut), MAX_FIELD_LENGTH);
    assert!(cut.ends_with('\u{2026}'));
    assert_eq!(
        cut.chars().take(MAX_FIELD_LENGTH - 1).collect::<String>(),
        "a".repeat(MAX_FIELD_LENGTH - 1)
    );
}

#[test]
fn counts_utf16_units_and_keeps_surrogate_pairs_whole() {
    // U+1F3B5 needs two UTF-16 units. 64 of them are exactly 128 units: no cut.
    let note = "\u{1F3B5}";
    assert_eq!(utf16_len(note), 2);
    let full = note.repeat(64);
    assert_eq!(fit_field_text(&full).unwrap(), full);
    // 65 of them: the cut must not split a pair, and the result must fit.
    let cut = fit_field_text(&note.repeat(65)).unwrap();
    assert!(utf16_len(&cut) <= MAX_FIELD_LENGTH);
    assert!(cut.ends_with('\u{2026}'));
    assert_eq!(cut.strip_suffix('\u{2026}').unwrap(), note.repeat(63));
}

#[test]
fn cutting_at_an_odd_position_drops_the_half_pair() {
    // 126 plain units, then a pair (units 126 and 127), then more text. The cut point (unit 127) is inside the pair.
    let text = format!("{}\u{1F3B5}bb", "a".repeat(126));
    assert_eq!(
        fit_field_text(&text).unwrap(),
        format!("{}\u{2026}", "a".repeat(126))
    );
}

#[test]
fn multi_byte_text_counts_characters_not_bytes() {
    let german = "\u{00E4}".repeat(100); // 200 bytes in UTF-8, 100 units.
    assert_eq!(fit_field_text(&german).unwrap(), german);
}

#[test]
fn long_title_in_a_template_is_cut() {
    let track = TrackInfo {
        title: "x".repeat(300),
        ..sample()
    };
    let result = render_field("{title} - {artist}", &track, 1.0).unwrap();
    assert_eq!(utf16_len(&result), MAX_FIELD_LENGTH);
}
