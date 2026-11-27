// SPDX-License-Identifier: GPL-3.0-or-later

use flutterplay_store::artist_initials;

#[test]
fn initials_cases() {
    let cases = [
        ("empty", "", ""),
        ("spaces only", "   \t ", ""),
        ("one word", "Portishead", "P"),
        ("two words", "Pink Floyd", "PF"),
        ("three words", "Red Hot Chili", "RH"),
        ("lower case", "the who", "TW"),
        ("extra spaces", "  Daft   Punk  ", "DP"),
        ("no break space", "Daft\u{00A0}Punk", "DP"),
        ("accent", "Édith Piaf", "ÉP"),
        ("accent lower case", "élan", "É"),
        ("digit", "2 Unlimited", "2U"),
        ("only symbols", "!!!", ""),
        ("leading symbol", "(Sandy) Alex G", "SA"),
        ("symbol word is skipped", "Simon & Garfunkel", "SG"),
        ("slash stays in the word", "AC/DC", "A"),
        ("non Latin", "Кино Группа", "КГ"),
        ("CJK", "宇多田 ヒカル", "宇ヒ"),
        ("outside the basic plane", "\u{10428} Deseret", "\u{10400}D"),
    ];

    for (label, name, expected) in cases {
        assert_eq!(artist_initials(name), expected, "case: {label}");
    }
}
