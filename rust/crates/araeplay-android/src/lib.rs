// SPDX-License-Identifier: GPL-3.0-or-later
//! The UniFFI crate of the Android app. Kotlin calls the Rust core through the functions and types that this crate exports.
//! Only this crate depends on UniFFI (RUST_PLAN.md section 4.1, rule 1).

mod handle;
mod library;
mod playback;
mod player;
mod secrets;
mod session;
mod theme;
#[cfg(target_os = "android")]
mod tls;

uniffi::setup_scaffolding!();

/// The version of the Rust core.
#[uniffi::export]
pub fn core_version() -> String {
    araeplay_core::VERSION.to_owned()
}

/// True when the server transcodes a song of `song_bit_rate` kilobits per second for the limit `max_bit_rate`.
/// 0 means "no limit" or "not known". The core uses the same rule.
#[uniffi::export]
pub fn stream_is_transcoded(song_bit_rate: i32, max_bit_rate: i32) -> bool {
    araeplay_core::is_transcoded(song_bit_rate, max_bit_rate)
}

#[cfg(test)]
mod tests {
    use super::core_version;

    #[test]
    fn the_core_version_is_the_version_of_the_workspace() {
        assert_eq!(core_version(), env!("CARGO_PKG_VERSION"));
        assert!(!core_version().is_empty());
    }
}
