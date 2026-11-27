// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_htmltext.cpp.

use flutterplay_api::htmltext::plain_text_from_html;

#[test]
fn plain_text_stays_as_it_is() {
    assert_eq!(
        plain_text_from_html("A band from Oslo."),
        "A band from Oslo."
    );
    assert_eq!(plain_text_from_html(""), "");
    assert_eq!(plain_text_from_html("One\nTwo"), "One\nTwo");
}

#[test]
fn tags_go_and_the_text_of_a_link_stays() {
    assert_eq!(
        plain_text_from_html("Hello <b>big</b> <i>world</i>."),
        "Hello big world."
    );
    assert_eq!(
        plain_text_from_html(
            "Text <a href=\"https://www.last.fm/music/X\" rel=\"nofollow\">Read more on Last.fm</a>"
        ),
        "Text Read more on Last.fm"
    );
    assert!(
        !plain_text_from_html("<a href=\"https://example.invalid/\">x</a>")
            .contains("example.invalid")
    );
}

#[test]
fn breaks_and_paragraphs_give_lines() {
    assert_eq!(
        plain_text_from_html("One<br>Two<br/>Three<BR />Four"),
        "One\nTwo\nThree\nFour"
    );
    // The end of a paragraph and the start of the next one give one empty line between them.
    assert_eq!(
        plain_text_from_html("<p>First</p><p>Second</p>"),
        "First\n\nSecond"
    );
    assert_eq!(
        plain_text_from_html("<ul><li>One</li><li>Two</li></ul>"),
        "One\n\nTwo"
    );
    // Many empty lines are one empty line. The lines at the ends go away.
    assert_eq!(
        plain_text_from_html("\n\n One \n\n\n\n Two \n\n"),
        "One\n\nTwo"
    );
}

#[test]
fn entities_give_their_characters() {
    assert_eq!(
        plain_text_from_html("Tom &amp; Jerry &lt;3 &quot;x&quot; &apos;y&apos; &gt;"),
        "Tom & Jerry <3 \"x\" 'y' >"
    );
    assert_eq!(
        plain_text_from_html("caf&#233; &#x1F3B5; a&nbsp;b"),
        "caf\u{e9} \u{1F3B5} a\u{a0}b"
    );
    // An entity is decoded one time: the result is text, not HTML.
    assert_eq!(plain_text_from_html("&amp;lt;b&amp;gt;"), "&lt;b&gt;");
}

#[test]
fn entities_that_are_not_valid_stay_or_become_the_replacement_character() {
    assert_eq!(plain_text_from_html("R&B and AT&T"), "R&B and AT&T");
    assert_eq!(plain_text_from_html("a &unknown; b"), "a &unknown; b");
    assert_eq!(plain_text_from_html("a&#0;b"), "a\u{fffd}b");
    assert_eq!(plain_text_from_html("a&#xD800;b"), "a\u{fffd}b");
    assert_eq!(plain_text_from_html("a&#1114112;b"), "a\u{fffd}b");
    // A name that is too long for an entity is text.
    assert_eq!(plain_text_from_html("a&#99999999999;b"), "a&#99999999999;b");
    assert_eq!(plain_text_from_html("a & b; c"), "a & b; c");
}

#[test]
fn a_sign_that_is_not_a_tag_stays() {
    assert_eq!(plain_text_from_html("2 < 3 and 4 > 1"), "2 < 3 and 4 > 1");
    assert_eq!(plain_text_from_html("a <b"), "a <b");
    assert_eq!(plain_text_from_html("end <"), "end <");
}

#[test]
fn script_and_style_have_no_text() {
    assert_eq!(
        plain_text_from_html("A<script>alert('x')</script>B<style>p {color: red}</style>C"),
        "ABC"
    );
    // An element that never ends takes the rest of the text.
    assert_eq!(plain_text_from_html("A<script>alert('x')"), "A");
    assert_eq!(plain_text_from_html("A<SCRIPT>x</SCRIPT >B"), "AB");
}

#[test]
fn comments_and_odd_tags_go_away() {
    assert_eq!(plain_text_from_html("A<!-- hidden -->B"), "AB");
    assert_eq!(plain_text_from_html("A<?xml version=\"1.0\"?>B"), "AB");
    // A tag with a ">" inside a quoted attribute ends at the first ">". The rest is text, never a tag again.
    assert!(!plain_text_from_html("<img src=x onerror=alert(1)>text").contains('<'));
}

#[test]
fn a_long_input_with_many_tags_ends() {
    let html = "<b>a</b>&amp;<".repeat(20_000);
    assert!(plain_text_from_html(&html).starts_with("a&<"));
}
