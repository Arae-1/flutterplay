// SPDX-License-Identifier: GPL-3.0-or-later
//! Writes a file for the check of the C++ code (the direction Rust to C++):
//!
//!   cargo run -p flutterplay_group_wire --example write_cross -- cross.txt
//!   build-golden/gen_golden --check cross.txt
//!
//! The file has random messages that the Rust encoder made. It also has cuts and changes of their bytes.
//! The format is the format of `golden/golden.txt`. Each line has the verdict of the Rust decoder.
//! The C++ check decodes the bytes. It shall give the same verdict, the same fields, and the same bytes from the C++ encoder.
//! For the control messages, it shall also give the same error text.

#[path = "../tests/common/mod.rs"]
mod common;

use std::io::Write;

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("the path of the output file");
    let mut file = std::io::BufWriter::new(std::fs::File::create(path).expect("the output file"));
    let mut rng = common::Lcg::new(2026);
    let mut lines = 0;
    for kind in common::KINDS {
        for _ in 0..400 {
            let valid = rng.below(3) != 0;
            let good = common::random_bytes_of_kind(kind, &mut rng, valid);
            let mut candidates = vec![good.clone()];
            for _ in 0..8 {
                candidates.push(common::mutate(&good, &mut rng));
            }
            for bytes in candidates {
                writeln!(file, "{}", common::golden_line(kind, &bytes)).unwrap();
                lines += 1;
            }
        }
    }
    file.flush().unwrap();
    eprintln!("{lines} lines written");
}
