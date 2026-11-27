// SPDX-License-Identifier: GPL-3.0-or-later
//! Token authentication of the Subsonic API. The token is md5(password + salt), written in lower case hexadecimal.

use std::fmt::Write;

use md5::{Digest, Md5};

/// A new random salt of 16 hexadecimal characters.
///
/// # Panics
/// Panics when the system has no random source. Every supported platform has one.
pub fn make_salt() -> String {
    let number = getrandom::u64().expect("the system random source is not available");
    format!("{number:016x}")
}

/// The token for the password and the salt.
pub fn make_token(password: &str, salt: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(password.as_bytes());
    hasher.update(salt.as_bytes());
    let hash = hasher.finalize();
    hash.iter()
        .fold(String::with_capacity(32), |mut text, byte| {
            // Writing to a String cannot fail.
            let _ = write!(text, "{byte:02x}");
            text
        })
}
