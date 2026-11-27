// SPDX-License-Identifier: GPL-3.0-or-later
//! Ports of the cases of `src/core/lyrics/autotests/tst_lrcparser.cpp`, then extra cases.

use flutterplay_lrc::{
    LrcTag, LyricCue, LyricLine, parse_lrc, parse_lrc_document, split_plain_lyrics,
};

fn line(start_ms: i64, text: &str) -> LyricLine {
    LyricLine {
        start_ms,
        text: text.to_owned(),
        cues: Vec::new(),
    }
}

fn cue(start_ms: i64, end_ms: i64, text: &str) -> LyricCue {
    LyricCue {
        start_ms,
        end_ms,
        text: text.to_owned(),
    }
}

#[test]
fn parses_lines_and_ignores_tags() {
    let text = "[ar:Artist]\n[00:12.50] First line\n[01:02.5]Second line\nplain text\n";
    assert_eq!(
        parse_lrc(text),
        vec![line(12_500, "First line"), line(62_500, "Second line")]
    );
}

#[test]
fn handles_milliseconds() {
    assert_eq!(parse_lrc("[00:01.234]Text"), vec![line(1_234, "Text")]);
}

#[test]
fn expands_repeated_time_stamps_and_sorts() {
    assert_eq!(
        parse_lrc("[00:05.00]Verse\n[00:01.00][00:09.00]Chorus"),
        vec![
            line(1_000, "Chorus"),
            line(5_000, "Verse"),
            line(9_000, "Chorus")
        ]
    );
}

#[test]
fn handles_time_stamp_without_fraction() {
    assert_eq!(parse_lrc("[01:23]Text"), vec![line(83_000, "Text")]);
}

#[test]
fn handles_more_than_sixty_minutes_and_windows_line_breaks() {
    assert_eq!(
        parse_lrc("[00:01.00]A\r\n[00:02.00]B\r\n[61:00.00]C"),
        vec![line(1_000, "A"), line(2_000, "B"), line(3_660_000, "C")]
    );
}

#[test]
fn empty_text_is_a_gap() {
    assert_eq!(
        parse_lrc("[00:01.00]A\n[00:02.00]\n[00:03.00]B"),
        vec![line(1_000, "A"), line(2_000, ""), line(3_000, "B")]
    );
}

#[test]
fn ignores_all_metadata_tags() {
    let text =
        "[ti:Title]\n[ar:Artist]\n[al:Album]\n[by:Someone]\n[length: 03:20]\n[00:01.00]Only line";
    assert_eq!(parse_lrc(text), vec![line(1_000, "Only line")]);
}

#[test]
fn positive_offset_makes_lines_appear_sooner() {
    assert_eq!(
        parse_lrc("[offset:+100]\n[00:01.00]A\n[00:03.00]B"),
        vec![line(900, "A"), line(2_900, "B")]
    );
}

#[test]
fn negative_offset_makes_lines_appear_later() {
    assert_eq!(
        parse_lrc("[00:01.00]A\n[offset:-250]"),
        vec![line(1_250, "A")]
    );
}

#[test]
fn offset_never_gives_a_negative_start() {
    assert_eq!(
        parse_lrc("[offset:1000]\n[00:00.50]A\n[00:01.50]B"),
        vec![line(0, "A"), line(500, "B")]
    );
}

#[test]
fn text_without_time_stamps_gives_no_lines() {
    assert!(parse_lrc("First\nSecond").is_empty());
}

#[test]
fn splits_plain_lyrics() {
    assert_eq!(
        split_plain_lyrics("\n One \r\n\nTwo\n\n"),
        vec![line(0, "One"), line(0, ""), line(0, "Two")]
    );
    assert!(split_plain_lyrics("  \n ").is_empty());
}

#[test]
fn empty_input_gives_no_lines() {
    assert!(parse_lrc("").is_empty());
}

#[test]
fn parses_enhanced_lrc_word_timestamps_and_fills_missing_ends() {
    let text = "[00:10.00]<00:10.00>Hello <00:10.50>world <00:11.200>today<00:12.00>\n\
                [00:15.00]Plain line without cues\n\
                [00:18]<00:18>Last <00:19.1>line\n";
    let lines = parse_lrc(text);
    assert_eq!(lines.len(), 3);

    assert_eq!(lines[0].start_ms, 10_000);
    assert_eq!(lines[0].text, "Hello world today");
    assert_eq!(
        lines[0].cues,
        vec![
            cue(10_000, 10_500, "Hello "),
            cue(10_500, 11_200, "world "),
            cue(11_200, 12_000, "today"),
        ]
    );

    assert_eq!(lines[1].start_ms, 15_000);
    assert_eq!(lines[1].text, "Plain line without cues");
    assert!(lines[1].cues.is_empty());

    assert_eq!(lines[2].start_ms, 18_000);
    assert_eq!(lines[2].text, "Last line");
    assert_eq!(
        lines[2].cues,
        vec![cue(18_000, 19_100, "Last "), cue(19_100, 0, "line")]
    );
}

#[test]
fn enhanced_lrc_fills_last_cue_end_from_next_line_and_applies_offset() {
    let text = "[offset:+500]\n[00:00.40]<00:00.40>Word <00:00.80>two\n[00:02.00]Next\n";
    let lines = parse_lrc(text);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].start_ms, 0);
    assert_eq!(lines[0].text, "Word two");
    assert_eq!(
        lines[0].cues,
        vec![cue(0, 300, "Word "), cue(300, 1_500, "two")]
    );
    assert_eq!(lines[1].start_ms, 1_500);
}

#[test]
fn enhanced_lrc_with_leading_text_before_first_inline_tag() {
    let lines = parse_lrc("[00:05.00]Start <00:05.40>later\n[00:06.00]End\n");
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].text, "Start later");
    assert_eq!(
        lines[0].cues,
        vec![cue(5_000, 5_400, "Start "), cue(5_400, 6_000, "later")]
    );
}

// Extra cases: the document API and edge cases of the C++ regular expressions.

#[test]
fn document_gives_offset_and_tags() {
    let doc = parse_lrc_document(
        "[ti: Title ]\n[AR:Artist]\n[offset: +100 ]\n[length: 03:20]\n[00:01.00]A\n[OFFSET:-5]",
    );
    assert_eq!(doc.offset_ms, -5);
    assert_eq!(doc.lines, vec![line(1_005, "A")]);
    let tag = |key: &str, value: &str| LrcTag {
        key: key.to_owned(),
        value: value.to_owned(),
    };
    assert_eq!(
        doc.tags,
        vec![
            tag("ti", "Title"),
            tag("ar", "Artist"),
            tag("length", "03:20")
        ]
    );
}

#[test]
fn colon_separates_the_fraction() {
    assert_eq!(parse_lrc("[00:01:50]A"), vec![line(1_500, "A")]);
}

#[test]
fn bad_time_stamps_give_no_line() {
    for text in [
        "[0:1]A",
        "[00:1]A",
        "[00:01.]A",
        "[00:01.2345]A",
        "[00:01.5A",
        "[:01]A",
        "[00:01)A",
        "[aa:bb]A",
        "[-1:00]A",
        "00:01.00 A",
    ] {
        assert!(parse_lrc(text).is_empty(), "{text}");
    }
}

#[test]
fn text_may_contain_later_brackets() {
    assert_eq!(
        parse_lrc("[00:01.00] a [00:02.00] b"),
        vec![line(1_000, "a [00:02.00] b")]
    );
}

#[test]
fn bad_inline_stamps_stay_in_the_text() {
    assert_eq!(
        parse_lrc("[00:01.00]a <0:2> b <> <00:02.> c"),
        vec![line(1_000, "a <0:2> b <> <00:02.> c")]
    );
}

#[test]
fn inline_stamp_at_the_end_trims_the_last_cue() {
    let lines = parse_lrc("[00:01.00]<00:01.00>a  <00:02.00>");
    assert_eq!(lines[0].text, "a");
    assert_eq!(lines[0].cues, vec![cue(1_000, 2_000, "a")]);
}

#[test]
fn unicode_text_is_kept() {
    assert_eq!(
        parse_lrc("[00:01.00]  \u{3053}\u{3093}<00:02.00>\u{306b}\u{1f3b5}"),
        vec![LyricLine {
            start_ms: 1_000,
            text: "\u{3053}\u{3093}\u{306b}\u{1f3b5}".to_owned(),
            cues: vec![
                cue(1_000, 2_000, "\u{3053}\u{3093}"),
                cue(2_000, 0, "\u{306b}\u{1f3b5}")
            ],
        }]
    );
}

#[test]
fn huge_numbers_do_not_panic() {
    let big = "9".repeat(40);
    let text = format!("[offset:{big}]\n[{big}:59.999]A\n[00:01.00]<{big}:00>B<00:02>");
    let lines = parse_lrc(&text);
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().all(|l| l.start_ms >= 0));
}

#[test]
fn huge_line_is_fast_and_correct() {
    let body = "a ".repeat(500_000);
    let text = format!("[00:01.00]{body}");
    let lines = parse_lrc(&text);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text.len(), body.trim().len());

    let many_stamps = "[00:01.00]".repeat(20_000) + "x";
    assert_eq!(parse_lrc(&many_stamps).len(), 20_000);

    let many_inline = format!("[00:01.00]{}", "<00:02.00>w".repeat(20_000));
    assert_eq!(parse_lrc(&many_inline)[0].cues.len(), 20_000);

    let open_brackets = "<".repeat(200_000);
    assert_eq!(parse_lrc(&format!("[00:01.00]{open_brackets}")).len(), 1);
}

#[test]
fn only_line_breaks_and_white_space() {
    for text in [
        "\n",
        "\r\n\r\n",
        "\r",
        " \t ",
        "[",
        "]",
        "[]",
        "<>",
        "[offset:]",
    ] {
        assert!(parse_lrc(text).is_empty(), "{text:?}");
    }
}

/// A small fixed-seed generator (xorshift64*), so the test is the same on each run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[test]
fn random_input_never_panics_and_keeps_the_invariants() {
    const PIECES: &[&str] = &[
        "[",
        "]",
        "<",
        ">",
        ":",
        ".",
        "0",
        "1",
        "9",
        "00",
        "12",
        "999",
        "-",
        "+",
        " ",
        "\t",
        "\n",
        "\r",
        "\r\n",
        "offset",
        "[offset:",
        "[00:01.00]",
        "[01:02]",
        "<00:03.50>",
        "<1:2>",
        "ar:",
        "word",
        "\u{3042}",
        "\u{1f3b5}",
        "\u{a0}",
        "\u{2028}",
        "[offset:+300]",
        "[offset:-300]",
        "99999999999999999999",
    ];
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for _ in 0..20_000 {
        let count = rng.below(40);
        let text: String = (0..count)
            .map(|_| PIECES[rng.below(PIECES.len())])
            .collect();
        let doc = parse_lrc_document(&text);
        assert!(doc.lines.windows(2).all(|w| w[0].start_ms <= w[1].start_ms));
        for l in &doc.lines {
            assert!(l.start_ms >= 0, "{text:?}");
            assert_eq!(l.text, l.text.trim(), "{text:?}");
            assert!(
                l.cues.windows(2).all(|w| w[0].start_ms <= w[1].start_ms),
                "{text:?}"
            );
            for c in &l.cues {
                assert!(
                    c.start_ms >= 0 && c.end_ms >= 0 && !c.text.is_empty(),
                    "{text:?}"
                );
            }
        }
        let plain = split_plain_lyrics(&text);
        assert!(plain.iter().all(|l| l.start_ms == 0 && l.cues.is_empty()));
    }
}

#[test]
fn random_bytes_as_lossy_utf8_never_panic() {
    let mut rng = Rng(0x1234_5678_9abc_def1);
    for _ in 0..2_000 {
        let bytes: Vec<u8> = (0..rng.below(200)).map(|_| rng.next() as u8).collect();
        let text = String::from_utf8_lossy(&bytes);
        let _ = parse_lrc(&text);
        let _ = split_plain_lyrics(&text);
    }
}
