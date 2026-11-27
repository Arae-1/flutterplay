// SPDX-License-Identifier: GPL-3.0-or-later
//! The UniFFI crate of the Android app. Kotlin calls the Rust core through the functions and types that this crate exports.
//! Only this crate depends on UniFFI (RUST_PLAN.md section 4.1, rule 1).

#[cfg(test)]
mod audio_tests;
#[cfg(test)]
mod bookmarks_tests;
mod equalizer;
mod group;
#[cfg(test)]
mod group_tests;
mod handle;
#[cfg(test)]
mod history_tests;
mod library;
mod lyrics;
#[cfg(test)]
mod modes_tests;
mod notices;
mod offline;
#[cfg(test)]
mod offline_tests;
mod playback;
#[cfg(test)]
mod radio_tests;
mod player;
mod replaygain;
mod secrets;
mod session;
mod sharing;
#[cfg(test)]
mod sharing_tests;
#[cfg(test)]
mod test_support;
mod theme;
#[cfg(target_os = "android")]
mod tls;

use playback::StreamFormatView;

uniffi::setup_scaffolding!();

/// The version of the Rust core.
#[uniffi::export]
pub fn core_version() -> String {
    flutterplay_core::VERSION.to_owned()
}

/// True when the server transcodes a song for the limit `max_bit_rate` or for the format.
/// `song_bit_rate` is in kilobits per second. 0 means "no limit" or "not known". The core uses the same rule.
/// `song_suffix` is the file suffix of the song, for example "flac".
#[uniffi::export]
pub fn stream_is_transcoded(
    song_bit_rate: i32,
    max_bit_rate: i32,
    song_suffix: String,
    format: StreamFormatView,
) -> bool {
    flutterplay_core::is_transcoded(song_bit_rate, max_bit_rate, &song_suffix, format.into())
}

#[cfg(test)]
mod tests {
    use flutterplay_core::StreamFormat;

    use super::{StreamFormatView, core_version, stream_is_transcoded};

    #[test]
    fn the_core_version_is_the_version_of_the_workspace() {
        assert_eq!(core_version(), env!("CARGO_PKG_VERSION"));
        assert!(!core_version().is_empty());
    }

    #[test]
    fn a_song_is_transcoded_for_the_limit_or_for_the_format() {
        let default = StreamFormatView::ServerDefault;
        assert!(!stream_is_transcoded(320, 0, "flac".into(), default));
        assert!(stream_is_transcoded(320, 128, "flac".into(), default));
        assert!(stream_is_transcoded(
            0,
            0,
            "flac".into(),
            StreamFormatView::Mp3
        ));
        assert!(!stream_is_transcoded(
            0,
            0,
            "mp3".into(),
            StreamFormatView::Mp3
        ));
    }

    #[test]
    fn the_views_of_the_format_map_to_the_formats_of_the_core() {
        assert_eq!(
            StreamFormat::from(StreamFormatView::ServerDefault),
            StreamFormat::ServerDefault
        );
        assert_eq!(StreamFormat::from(StreamFormatView::Mp3), StreamFormat::Mp3);
        assert_eq!(
            StreamFormat::from(StreamFormatView::Opus),
            StreamFormat::Opus
        );
    }
}
