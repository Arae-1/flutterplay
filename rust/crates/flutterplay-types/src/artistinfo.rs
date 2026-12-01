// SPDX-License-Identifier: GPL-3.0-or-later
//! What the server knows about an artist (getArtistInfo2).

use crate::records::Artist;

/// The address of an artist on MusicBrainz for an id. Empty when the id is empty.
/// The id shall be one that the parser has checked.
pub fn musicbrainz_artist_url(musicbrainz_id: &str) -> String {
    if musicbrainz_id.is_empty() {
        String::new()
    } else {
        format!("https://musicbrainz.org/artist/{musicbrainz_id}")
    }
}

/// What the server knows about an artist (getArtistInfo2).
/// Navidrome can fetch this data from outside services.
/// The application asks only when the user turns on "Show artist info".
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ArtistInfo {
    /// The biography as plain text.
    /// The server sends HTML. The parser removes the tags.
    pub biography: String,
    /// The page of the artist on Last.fm. The value is an address with the scheme http or https, or it is empty.
    /// The server sends the address. The parser checks it.
    pub last_fm_url: String,
    /// The MusicBrainz id of the artist (a UUID), or empty.
    /// The parser checks the form.
    pub musicbrainz_id: String,
    /// The Wikipedia page of the artist. The value is an address with the scheme http or https, or it is empty.
    pub wikipedia_url: String,
    /// External artist portrait URL with the scheme http or https, or empty.
    pub image_url: String,
    /// Comma-separated IDs of the metadata providers that supplied the data (e.g., `"subsonic"`, `"musicbrainz,wikipedia,listenbrainz"`).
    pub source: String,
    /// The artists that are similar to this artist, in the order of the provider.
    /// Contains only artists that exist in the local library.
    pub similar_artists: Vec<Artist>,
}

impl ArtistInfo {
    /// True when there is no information to display.
    pub fn is_empty(&self) -> bool {
        self.biography.is_empty()
            && self.last_fm_url.is_empty()
            && self.musicbrainz_id.is_empty()
            && self.wikipedia_url.is_empty()
            && self.image_url.is_empty()
            && self.similar_artists.is_empty()
    }

    /// The address of the artist on MusicBrainz. Empty when there is no id.
    pub fn musicbrainz_url(&self) -> String {
        musicbrainz_artist_url(&self.musicbrainz_id)
    }
}
