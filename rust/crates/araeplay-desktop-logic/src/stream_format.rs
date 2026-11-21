// SPDX-License-Identifier: GPL-3.0-or-later
//! The texts about an audio stream for the user. It is the Rust port of the C++ class `StreamFormat` (`src/ui/glue/streamformat.cpp`).
//!
//! A value that is not known gives no text, so the user never sees "0 kbps". The parts that have text are joined with a space (the
//! format) or with ", " (the playing stream). The words are the trait `Words`: the desktop crate translates them with the shim
//! `src/ui/shim/listtexts.cpp`. The rules here do not translate anything, so `cargo test` checks them with English words.

/// The translated words of the texts. Each method gives the whole text of one part.
pub trait Words {
    /// "128 kbps" for `kbps`.
    fn bit_rate(&self, kbps: i32) -> String;
    /// "mono".
    fn mono(&self) -> String;
    /// "stereo".
    fn stereo(&self) -> String;
    /// "6 channels" for `count` (the plural rule of the language is in the translation).
    fn channels(&self, count: i32) -> String;
    /// "48 kHz" for the text of the number, such as "44.1" or "48".
    fn kilohertz(&self, number: &str) -> String;
}

/// The name that the user reads for a codec name of mpv. Codecs that start with "pcm_" are "PCM". An unknown codec is in upper case.
pub fn codec(codec: &str) -> String {
    if codec.is_empty() {
        return String::new();
    }
    if codec.starts_with("pcm_") {
        return "PCM".to_string();
    }
    match codec {
        "opus" => "Opus".to_string(),
        "vorbis" => "Vorbis".to_string(),
        "mp3" => "MP3".to_string(),
        "aac" => "AAC".to_string(),
        "flac" => "FLAC".to_string(),
        "alac" => "ALAC".to_string(),
        other => other.to_uppercase(),
    }
}

/// "128 kbps". Empty when `kbps` is 0 or less.
pub fn bit_rate(words: &impl Words, kbps: i32) -> String {
    if kbps > 0 {
        words.bit_rate(kbps)
    } else {
        String::new()
    }
}

/// "mono", "stereo", or "6 channels". Empty when `count` is 0 or less.
pub fn channels(words: &impl Words, count: i32) -> String {
    match count {
        c if c <= 0 => String::new(),
        1 => words.mono(),
        2 => words.stereo(),
        c => words.channels(c),
    }
}

/// "44.1 kHz" or "48 kHz". Empty when `hertz` is 0 or less. One decimal place at most.
pub fn sample_rate(words: &impl Words, hertz: i32) -> String {
    if hertz <= 0 {
        return String::new();
    }
    let kilohertz = hertz as f64 / 1000.0;
    let number = if hertz % 1000 == 0 {
        format!("{kilohertz:.0}")
    } else {
        format!("{kilohertz:.1}")
    };
    words.kilohertz(&number)
}

/// The parts that are not empty, joined with `separator`.
fn join(parts: &[String], separator: &str) -> String {
    parts
        .iter()
        .filter(|part| !part.is_empty())
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(separator)
}

/// The stream that the server gave: the file suffix and the bit rate, for example "FLAC 900 kbps". `suffix` is the file suffix of the
/// song record and `bit_rate_kbps` its bit rate. Empty when the record has neither.
pub fn source(words: &impl Words, suffix: &str, bit_rate_kbps: i32) -> String {
    join(
        &[suffix.to_uppercase(), bit_rate(words, bit_rate_kbps)],
        " ",
    )
}

/// The stream that plays, for example "Opus 128 kbps, 48 kHz, stereo". Only the known values are in the text.
/// `bit_rate` is in bits per second (the value of the stream info).
pub fn playing(
    words: &impl Words,
    codec_name: &str,
    bit_rate_bps: i32,
    sample_rate_hz: i32,
    channel_count: i32,
) -> String {
    let format = join(
        &[
            codec(codec_name),
            bit_rate(words, (bit_rate_bps + 500) / 1000),
        ],
        " ",
    );
    join(
        &[
            format,
            sample_rate(words, sample_rate_hz),
            channels(words, channel_count),
        ],
        ", ",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// English words, so that the rules show as text.
    struct English;

    impl Words for English {
        fn bit_rate(&self, kbps: i32) -> String {
            format!("{kbps} kbps")
        }
        fn mono(&self) -> String {
            "mono".to_string()
        }
        fn stereo(&self) -> String {
            "stereo".to_string()
        }
        fn channels(&self, count: i32) -> String {
            format!("{count} channels")
        }
        fn kilohertz(&self, number: &str) -> String {
            format!("{number} kHz")
        }
    }

    #[test]
    fn bit_rate_shows_only_known_values() {
        assert_eq!(bit_rate(&English, 0), "");
        assert_eq!(bit_rate(&English, -5), "");
        assert_eq!(bit_rate(&English, 64), "64 kbps");
        assert_eq!(bit_rate(&English, 1411), "1411 kbps");
    }

    #[test]
    fn channels_names_mono_and_stereo() {
        assert_eq!(channels(&English, 0), "");
        assert_eq!(channels(&English, 1), "mono");
        assert_eq!(channels(&English, 2), "stereo");
        assert_eq!(channels(&English, 6), "6 channels");
    }

    #[test]
    fn sample_rate_has_one_decimal_at_most() {
        assert_eq!(sample_rate(&English, 0), "");
        assert_eq!(sample_rate(&English, 44100), "44.1 kHz");
        assert_eq!(sample_rate(&English, 48000), "48 kHz");
        assert_eq!(sample_rate(&English, 8000), "8 kHz");
        assert_eq!(sample_rate(&English, 96000), "96 kHz");
        assert_eq!(sample_rate(&English, 22050), "22.1 kHz");
    }

    #[test]
    fn codec_names() {
        assert_eq!(codec("opus"), "Opus");
        assert_eq!(codec("mp3"), "MP3");
        assert_eq!(codec("pcm_s16le"), "PCM");
        assert_eq!(codec("wavpack"), "WAVPACK");
        assert_eq!(codec(""), "");
    }

    #[test]
    fn source_shows_only_what_the_server_gave() {
        assert_eq!(source(&English, "", 0), "");
        assert_eq!(source(&English, "flac", 0), "FLAC");
        assert_eq!(source(&English, "flac", 900), "FLAC 900 kbps");
        assert_eq!(source(&English, "", 900), "900 kbps");
    }

    #[test]
    fn playing_shows_only_known_values() {
        assert_eq!(playing(&English, "", 0, 0, 0), "");
        assert_eq!(
            playing(&English, "opus", 0, 48000, 2),
            "Opus, 48 kHz, stereo"
        );
        assert_eq!(
            playing(&English, "opus", 128_400, 48000, 2),
            "Opus 128 kbps, 48 kHz, stereo"
        );
        assert_eq!(playing(&English, "", 128_400, 48000, 0), "128 kbps, 48 kHz");
    }
}
