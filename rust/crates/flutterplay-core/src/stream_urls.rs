//! The addresses that the player opens. These are the stream of a song and the stream that starts at an offset.
//! The addresses hold the login token. They go to the player and nowhere else.

use std::sync::atomic::Ordering;

use flutterplay_api::Url;
use flutterplay_types::Song;

use crate::core::Shared;

/// The values of the maximum stream bit rate that the user can set, in kilobits per second. 0 means no limit.
pub(crate) const STREAM_BIT_RATES: [i32; 7] = [0, 64, 96, 128, 192, 256, 320];

/// The format that the server transcodes the streams to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StreamFormat {
    /// The address has no format. The server uses its own setting for the player.
    #[default]
    ServerDefault,
    Mp3,
    Opus,
}

impl StreamFormat {
    /// The value of the parameter `format` of the stream address. It is empty for the server default.
    pub fn parameter(self) -> &'static str {
        match self {
            Self::ServerDefault => "",
            Self::Mp3 => "mp3",
            Self::Opus => "opus",
        }
    }
}

/// The limit and the format of the streams. They change together.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StreamQuality {
    /// The most kilobits per second. 0 means no limit.
    pub max_bit_rate: i32,
    pub format: StreamFormat,
}

impl StreamQuality {
    /// A limit with the server default format.
    pub fn with_limit(max_bit_rate: i32) -> Self {
        Self {
            max_bit_rate,
            format: StreamFormat::ServerDefault,
        }
    }

    /// True when `max_bit_rate` is a value that the user can set.
    pub(crate) fn is_valid(self) -> bool {
        STREAM_BIT_RATES.contains(&self.max_bit_rate)
    }
}

/// True when the server transcodes a song for the limit: the limit is set and the bit rate of the song is above it.
/// A song without a bit rate counts as a song that the server sends as it is.
pub fn is_transcoded_for_limit(song_bit_rate: i32, max_bit_rate: i32) -> bool {
    max_bit_rate > 0 && song_bit_rate > max_bit_rate
}

/// True when the server transcodes a song for the format: a format is set and the file of the song has another format.
/// A song without a file suffix counts as a song of another format.
pub fn is_transcoded_for_format(song_suffix: &str, format: StreamFormat) -> bool {
    format != StreamFormat::ServerDefault && !song_suffix.eq_ignore_ascii_case(format.parameter())
}

/// True when the server transcodes a song for the limit or for the format.
pub fn is_transcoded(
    song_bit_rate: i32,
    max_bit_rate: i32,
    song_suffix: &str,
    format: StreamFormat,
) -> bool {
    is_transcoded_for_limit(song_bit_rate, max_bit_rate)
        || is_transcoded_for_format(song_suffix, format)
}

/// The bit rate in kilobits per second that Navidrome uses for a format when the address has no limit. These are the values of its
/// default transcodings. A server with other settings can differ, so they are the last source of the bit rate.
const MP3_DEFAULT_KBPS: i32 = 192;
const OPUS_DEFAULT_KBPS: i32 = 128;

/// Return the bit rate of the stream that plays, in bits per second. Return 0 when it is not known.
/// The sources, from the best to the last:
/// 1. `reported_bps`, what the player measured or read from the stream.
/// 2. For a transcoded stream, the requested limit, and without a limit the default bit rate of the format.
/// 3. For a stream that the server sends as it is, the bit rate of the song file.
pub fn stream_bit_rate(
    reported_bps: i32,
    song_bit_rate: i32,
    song_suffix: &str,
    max_bit_rate: i32,
    format: StreamFormat,
) -> i32 {
    if reported_bps > 0 {
        return reported_bps;
    }
    let kbps = if !is_transcoded(song_bit_rate, max_bit_rate, song_suffix, format) {
        song_bit_rate
    } else if max_bit_rate > 0 {
        max_bit_rate
    } else {
        match format {
            StreamFormat::Mp3 => MP3_DEFAULT_KBPS,
            StreamFormat::Opus => OPUS_DEFAULT_KBPS,
            StreamFormat::ServerDefault => 0,
        }
    };
    kbps.max(0).saturating_mul(1000)
}

/// Return the address of a radio station in its normal form. Return an empty text when it is no http or https address with a host.
///
/// The form is the form of Qt (`QUrl::FullyEncoded`), which the C++ application used. An address without a path gets no slash.
/// `https://radio.example` stays as it is.
pub fn normalized_http_url(text: &str) -> String {
    let text = text.trim();
    match Url::parse(text) {
        Ok(url) if matches!(url.scheme(), "http" | "https") && url.host_str().is_some() => {
            let mut normal = url.to_string();
            // The parser adds "/" after the host when the text has no path. The user wrote no path, so the slash goes.
            let rest = text.split_once("://").map_or("", |(_, rest)| rest);
            let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            let wrote_path = rest[authority_end..].starts_with('/');
            let prefix = format!("{}://{}", url.scheme(), url.authority());
            if !wrote_path && url.path() == "/" && normal.starts_with(&prefix) {
                normal.remove(prefix.len());
            }
            normal
        }
        _ => String::new(),
    }
}

impl Shared {
    /// Return the path of the offline file of a song. Return an empty text when the song has none.
    /// Return the path of the offline file of a song. Return an empty text when the song has none.
    pub(crate) fn local_file(&self, song: &Song) -> String {
        let Some(downloads) = self.get().and_then(|server| server.downloads.clone()) else {
            return String::new();
        };
        if song.is_radio() {
            return String::new();
        }
        let path = downloads.local_files().song_path(&song.id);
        if path.is_empty() {
            return String::new();
        }
        if std::fs::metadata(&path).is_ok_and(|meta| meta.is_file())
            && std::fs::File::open(&path).is_ok()
        {
            return path;
        }
        downloads.report_lost_file(&song.id);
        String::new()
    }

    /// True when the song can play now. In offline mode, only a song with a file in the index of the local files plays.
    /// A radio station does not play in offline mode. The function reads the index in memory only.
    /// Without a server, all songs can play.
    pub(crate) fn is_playable(&self, song: &Song) -> bool {
        let Some(server) = self.get() else {
            return true;
        };
        let offline = server
            .offline
            .as_ref()
            .is_some_and(|mode| mode.is_offline());
        if song.is_radio() {
            return !offline;
        }
        !offline
            || server
                .downloads
                .as_ref()
                .is_some_and(|downloads| downloads.local_files().has_song(&song.id))
    }

    /// Return the address of the stream of a song or of a radio station. It is empty in offline mode, because the player opens no address then.
    pub(crate) fn stream_url(&self, song: &Song) -> String {
        let Some(server) = self.get() else {
            return String::new();
        };
        if server
            .offline
            .as_ref()
            .is_some_and(|mode| mode.is_offline())
        {
            return String::new();
        }
        if song.is_radio() {
            return normalized_http_url(&song.stream_url);
        }
        let StreamQuality {
            max_bit_rate,
            format,
        } = self.stream_quality();
        server
            .subsonic
            .stream_url(&song.id, max_bit_rate, 0, format.parameter())
            .map(String::from)
            .unwrap_or_default()
    }

    /// Return the key of the audio cache for the plain stream of a song: `profile/song/limit-format`.
    /// The address of a stream holds a new login salt on each request, so it cannot be the key.
    /// The limit and the format are part of the key, because the server sends other bytes for each pair.
    /// Return an empty text when the player shall not cache the stream: a radio station, or a core without a server.
    pub(crate) fn cache_key(&self, song: &Song) -> String {
        let Some(server) = self.get().filter(|_| !song.is_radio()) else {
            return String::new();
        };
        let StreamQuality {
            max_bit_rate,
            format,
        } = self.stream_quality();
        format!(
            "{}/{}/{}-{}",
            server.profile_id,
            song.id,
            max_bit_rate,
            format.parameter()
        )
    }

    /// Return the address of a stream that starts `offset_seconds` into the song. Return an empty text when the song needs no such stream.
    /// A stream that the server sends as it is can seek by bytes. The server transcodes a song when its bit rate is above the limit
    /// or when its file has another format than the chosen format.
    /// A song without a bit rate counts as a song that the server sends as it is.
    /// An offset on such a stream would start the song at the wrong place. The exception is a song of a group.
    pub(crate) fn seek_url(&self, song: &Song, offset_seconds: i32) -> String {
        // A radio stream has no offset.
        let Some(server) = self.get().filter(|_| !song.is_radio()) else {
            return String::new();
        };
        let StreamQuality {
            max_bit_rate,
            format,
        } = self.stream_quality();
        // The songs of a group have no bit rate. So in a group, the player decides.
        // The controller asks for the stream with an offset only when the player cannot seek.
        // The server sends a stream that it does not transcode, with the ability to seek.
        let unknown_rate_is_fine = song.bit_rate <= 0 && self.in_group.load(Ordering::Relaxed);
        let limit_transcodes = max_bit_rate > 0
            && (is_transcoded_for_limit(song.bit_rate, max_bit_rate) || unknown_rate_is_fine);
        if server
            .offline
            .as_ref()
            .is_some_and(|mode| mode.is_offline())
            || !server.subsonic.capabilities().transcode_offset
            || !(limit_transcodes || is_transcoded_for_format(&song.suffix, format))
        {
            return String::new();
        }
        server
            .subsonic
            .stream_url(&song.id, max_bit_rate, offset_seconds, format.parameter())
            .map(String::from)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        StreamFormat, is_transcoded, is_transcoded_for_format, normalized_http_url, stream_bit_rate,
    };

    #[test]
    fn the_bit_rate_that_the_player_reports_wins() {
        assert_eq!(
            stream_bit_rate(131_000, 900, "flac", 128, StreamFormat::Mp3),
            131_000
        );
    }

    #[test]
    fn a_transcoded_stream_without_a_report_has_the_limit() {
        assert_eq!(
            stream_bit_rate(0, 900, "flac", 128, StreamFormat::ServerDefault),
            128_000
        );
        assert_eq!(
            stream_bit_rate(0, 900, "flac", 96, StreamFormat::Opus),
            96_000
        );
        assert_eq!(stream_bit_rate(0, 0, "flac", 96, StreamFormat::Mp3), 96_000);
    }

    #[test]
    fn a_transcoded_stream_without_a_limit_has_the_default_of_the_format() {
        assert_eq!(
            stream_bit_rate(0, 900, "flac", 0, StreamFormat::Mp3),
            192_000
        );
        assert_eq!(
            stream_bit_rate(0, 900, "flac", 0, StreamFormat::Opus),
            128_000
        );
    }

    #[test]
    fn a_stream_that_the_server_sends_as_it_is_has_the_rate_of_the_file() {
        assert_eq!(
            stream_bit_rate(0, 320, "mp3", 0, StreamFormat::ServerDefault),
            320_000
        );
        assert_eq!(
            stream_bit_rate(0, 128, "mp3", 192, StreamFormat::Mp3),
            128_000
        );
    }

    #[test]
    fn a_bit_rate_that_nothing_gives_is_not_known() {
        assert_eq!(
            stream_bit_rate(0, 0, "flac", 0, StreamFormat::ServerDefault),
            0
        );
        assert_eq!(
            stream_bit_rate(0, -1, "mp3", 0, StreamFormat::ServerDefault),
            0
        );
        assert_eq!(
            stream_bit_rate(0, 0, "mp3", 128, StreamFormat::ServerDefault),
            0
        );
    }

    #[test]
    fn a_song_is_transcoded_only_above_a_limit() {
        let default = StreamFormat::ServerDefault;
        assert!(!is_transcoded(320, 0, "flac", default));
        assert!(!is_transcoded(128, 128, "flac", default));
        assert!(is_transcoded(129, 128, "flac", default));
        assert!(!is_transcoded(0, 128, "flac", default));
    }

    #[test]
    fn a_song_is_transcoded_for_a_format_that_its_file_does_not_have() {
        assert!(is_transcoded(0, 0, "flac", StreamFormat::Mp3));
        assert!(is_transcoded(0, 0, "mp3", StreamFormat::Opus));
        assert!(is_transcoded(0, 0, "", StreamFormat::Opus));
        assert!(!is_transcoded_for_format("MP3", StreamFormat::Mp3));
        assert!(!is_transcoded_for_format("opus", StreamFormat::Opus));
        assert!(!is_transcoded_for_format(
            "flac",
            StreamFormat::ServerDefault
        ));
    }

    #[test]
    fn the_format_has_the_value_of_the_address_parameter() {
        assert_eq!(StreamFormat::ServerDefault.parameter(), "");
        assert_eq!(StreamFormat::Mp3.parameter(), "mp3");
        assert_eq!(StreamFormat::Opus.parameter(), "opus");
    }

    #[test]
    fn an_address_without_a_path_keeps_its_form() {
        assert_eq!(
            normalized_http_url("  https://chill.example  "),
            "https://chill.example"
        );
        assert_eq!(
            normalized_http_url("https://chill.example?lang=en"),
            "https://chill.example?lang=en"
        );
        assert_eq!(
            normalized_http_url("https://chill.example/"),
            "https://chill.example/"
        );
    }

    #[test]
    fn an_address_with_a_path_keeps_the_path() {
        assert_eq!(
            normalized_http_url("  https://chill.example/stream  "),
            "https://chill.example/stream"
        );
        assert_eq!(
            normalized_http_url("http://127.0.0.1:8000/stream"),
            "http://127.0.0.1:8000/stream"
        );
    }

    #[test]
    fn only_http_and_https_addresses_with_a_host_are_addresses() {
        for text in [
            "ftp://radio.example/live",
            "file:///tmp/audio.mp3",
            "http://",
            "radio.example",
            "",
        ] {
            assert_eq!(normalized_http_url(text), "", "{text}");
        }
    }
}
