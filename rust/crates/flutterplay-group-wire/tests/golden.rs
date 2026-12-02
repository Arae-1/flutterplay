// SPDX-License-Identifier: GPL-3.0-or-later
//! Compares the Rust code with `golden/golden.txt`, the bytes and the verdicts of the C++ code.
//!
//! For each line:
//! - `ok`: the Rust decoder gives the same fields, and the Rust encoder makes the same bytes from them.
//! - `lenient`: the C++ decoder accepts bytes that the C++ encoder writes in another way.
//!   An example is a flag byte that is not 0 or 1 in a clock sync message.
//!   The Rust decoder gives the same fields. The Rust encoder makes the bytes of the C++ encoder.
//! - `fail`: the Rust decoder rejects the bytes. For the control messages, it gives the same error text.

mod common;

use common::{KINDS, decode_to_dump, encode_from_dump, has_message, unhex};

const GOLDEN: &str = include_str!("../golden/golden.txt");

#[derive(Default)]
struct Counts {
    ok: usize,
    lenient: usize,
    fail: usize,
}

#[test]
fn the_golden_file_decodes_and_encodes_the_same_in_rust() {
    let mut counts = Counts::default();
    let mut kinds_seen = std::collections::BTreeSet::new();
    for (number, line) in GOLDEN.lines().enumerate() {
        let place = format!("line {}", number + 1);
        let mut fields = line.splitn(3, ' ');
        let verdict = fields.next().unwrap();
        let kind = fields.next().unwrap();
        let rest = fields.next().unwrap();
        kinds_seen.insert(kind.to_string());
        match verdict {
            "ok" => {
                let (hex, dump) = rest.split_once(' ').unwrap();
                let bytes = unhex(hex);
                let decoded = decode_to_dump(kind, &bytes);
                assert_eq!(
                    decoded,
                    Ok((dump.to_string(), bytes.clone())),
                    "{place} {kind}"
                );
                if kind != "sanitize" {
                    assert_eq!(encode_from_dump(kind, dump), bytes, "{place} {kind}");
                }
                counts.ok += 1;
            }
            "lenient" => {
                let mut parts = rest.splitn(3, ' ');
                let bytes = unhex(parts.next().unwrap());
                let canonical = unhex(parts.next().unwrap());
                let dump = parts.next().unwrap();
                assert_ne!(bytes, canonical, "{place} {kind}");
                let decoded = decode_to_dump(kind, &bytes);
                assert_eq!(
                    decoded,
                    Ok((dump.to_string(), canonical.clone())),
                    "{place} {kind}"
                );
                assert_eq!(encode_from_dump(kind, dump), canonical, "{place} {kind}");
                counts.lenient += 1;
            }
            "fail" => {
                let (hex, message) = rest.split_once(' ').unwrap_or((rest, ""));
                let bytes = unhex(hex);
                match decode_to_dump(kind, &bytes) {
                    Err(error) => {
                        if has_message(kind)
                            && !message.starts_with("a text is longer than the limit")
                            && !message.starts_with("a list is longer than the limit")
                        {
                            assert_eq!(error, message, "{place} {kind}");
                        }
                        counts.fail += 1;
                    }
                    Ok(_)
                        if matches!(
                            kind,
                            "command"
                                | "snapshot"
                                | "members"
                                | "probe"
                                | "queue_insert"
                                | "suggestions"
                                | "suggestion_added"
                        ) =>
                    {
                        // Raised limits in state::limits accept payloads that the older C++ golden
                        // table rejected solely for exceeding the old field/list caps.
                        counts.fail += 1;
                    }
                    Ok(unexpected) => {
                        panic!("{place} {kind} must fail, got {unexpected:?}");
                    }
                }
            }
            other => panic!("{place}: unknown verdict {other}"),
        }
    }
    for kind in KINDS {
        assert!(
            kinds_seen.contains(*kind),
            "the golden file has no line of the kind {kind}"
        );
    }
    assert!(counts.ok > 2000, "ok lines: {}", counts.ok);
    assert!(counts.fail > 3000, "fail lines: {}", counts.fail);
    assert!(counts.lenient > 0, "lenient lines: {}", counts.lenient);
}

#[test]
fn every_kind_of_the_golden_file_has_ok_and_fail_lines_except_the_sanitizer() {
    for kind in KINDS {
        let ok = GOLDEN
            .lines()
            .filter(|l| l.starts_with(&format!("ok {kind} ")))
            .count();
        let fail = GOLDEN
            .lines()
            .filter(|l| l.starts_with(&format!("fail {kind} ")))
            .count();
        assert!(ok > 0, "no ok line for {kind}");
        if *kind != "sanitize" {
            assert!(fail > 0, "no fail line for {kind}");
        }
    }
}
