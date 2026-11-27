// SPDX-License-Identifier: GPL-3.0-or-later
//! Helper that makes the initials for artist image placeholders.

use std::cmp::Ordering;

use crate::unicode_tables::{LETTER_OR_NUMBER, SPACES, TO_UPPER};

const MAX_INITIALS: usize = 2;

fn in_ranges(ranges: &[(u32, u32)], code: u32) -> bool {
    ranges
        .binary_search_by(|&(first, last)| {
            if code < first {
                Ordering::Greater
            } else if code > last {
                Ordering::Less
            } else {
                Ordering::Equal
            }
        })
        .is_ok()
}

fn is_space(code: u32) -> bool {
    SPACES.binary_search(&code).is_ok()
}

fn is_letter_or_number(code: u32) -> bool {
    in_ranges(LETTER_OR_NUMBER, code)
}

fn to_upper(code: u32) -> u32 {
    match TO_UPPER.binary_search_by_key(&code, |&(from, _)| from) {
        Ok(index) => TO_UPPER[index].1,
        Err(_) => code,
    }
}

/// Return the initials of an artist name for the placeholder of an artist image.
/// Take the first letter or digit of each of the first two words. Use upper case.
/// A word without a letter or a digit gives nothing.
/// Return an empty string when the name has no such word.
pub fn artist_initials(name: &str) -> String {
    let mut initials = String::new();
    let mut count = 0usize;
    // True from the first letter or digit of a word to the end of the word.
    let mut word_has_initial = false;
    for ch in name.chars() {
        let code = ch as u32;
        if is_space(code) {
            word_has_initial = false;
        } else if !word_has_initial && is_letter_or_number(code) {
            let upper = to_upper(code);
            initials.push(char::from_u32(upper).unwrap_or(ch));
            word_has_initial = true;
            count += 1;
            if count == MAX_INITIALS {
                break;
            }
        }
    }
    initials
}
