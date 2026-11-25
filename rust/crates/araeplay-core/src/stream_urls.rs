//! The addresses that the player opens. These are the stream of a song and the stream that starts at an offset.
//! The addresses hold the login token. They go to the player and nowhere else.

use std::sync::atomic::Ordering;

use araeplay_api::Url;
use araeplay_types::Song;

use crate::core::Shared;

/// The values of the maximum stream bit rate that the user can set, in kilobits per second. 0 means no limit.
pub(crate) const STREAM_BIT_RATES: [i32; 7] = [0, 64, 96, 128, 192, 256, 320];

/// True when the server transcodes a song for the limit: the limit is set and the bit rate of the song is above it.
/// A song without a bit rate counts as a song that the server sends as it is.
pub fn is_transcoded(song_bit_rate: i32, max_bit_rate: i32) -> bool {
    max_bit_rate > 0 && song_bit_rate > max_bit_rate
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
        let max_bit_rate = self.max_bit_rate.load(Ordering::Relaxed);
        server
            .subsonic
            .stream_url(&song.id, max_bit_rate, 0, "")
            .map(String::from)
            .unwrap_or_default()
    }

    /// Return the address of a stream that starts `offset_seconds` into the song. Return an empty text when the song needs no such stream.
    /// A stream that the server sends as it is can seek by bytes. The server transcodes a song when its bit rate is above the limit.
    /// A song without a bit rate counts as a song that the server sends as it is.
    /// An offset on such a stream would start the song at the wrong place. The exception is a song of a group.
    pub(crate) fn seek_url(&self, song: &Song, offset_seconds: i32) -> String {
        // A radio stream has no offset.
        let Some(server) = self.get().filter(|_| !song.is_radio()) else {
            return String::new();
        };
        let max_bit_rate = self.max_bit_rate.load(Ordering::Relaxed);
        // The songs of a group have no bit rate. So in a group, the player decides.
        // The controller asks for the stream with an offset only when the player cannot seek.
        // The server sends a stream that it does not transcode, with the ability to seek.
        let unknown_rate_is_fine = song.bit_rate <= 0 && self.in_group.load(Ordering::Relaxed);
        if server
            .offline
            .as_ref()
            .is_some_and(|mode| mode.is_offline())
            || !server.subsonic.capabilities().transcode_offset
            || max_bit_rate <= 0
            || (song.bit_rate <= max_bit_rate && !unknown_rate_is_fine)
        {
            return String::new();
        }
        server
            .subsonic
            .stream_url(&song.id, max_bit_rate, offset_seconds, "")
            .map(String::from)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::{is_transcoded, normalized_http_url};

    #[test]
    fn a_song_is_transcoded_only_above_a_limit() {
        assert!(!is_transcoded(320, 0));
        assert!(!is_transcoded(128, 128));
        assert!(is_transcoded(129, 128));
        assert!(!is_transcoded(0, 128));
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
