// SPDX-License-Identifier: GPL-3.0-or-later
//! What the server knows about an artist (getArtistInfo2).

use crate::records::Artist;

/// The address of an artist on MusicBrainz for an id. Empty when the id is empty. The id must be one that the parser has checked.
pub fn musicbrainz_artist_url(musicbrainz_id: &str) -> String {
    if musicbrainz_id.is_empty() {
        String::new()
    } else {
        format!("https://musicbrainz.org/artist/{musicbrainz_id}")
    }
}

/// What the server knows about an artist (getArtistInfo2). Navidrome may fetch this from outside services, so the application asks
/// only when the user turned on "Show artist info".
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ArtistInfo {
    /// The biography as plain text. The server sends HTML, and the parser removes the tags.
    pub biography: String,
    /// The page of the artist on Last.fm. An address with the scheme http or https, or empty. The server sends the address and the parser checks it.
    pub last_fm_url: String,
    /// The MusicBrainz id of the artist (a UUID), or empty. The parser checks the form.
    pub musicbrainz_id: String,
    /// The artists that are like this artist, in the order of the server. The server gives only artists that its library has.
    pub similar_artists: Vec<Artist>,
}

impl ArtistInfo {
    /// True when the server has no information at all.
    pub fn is_empty(&self) -> bool {
        self.biography.is_empty()
            && self.last_fm_url.is_empty()
            && self.musicbrainz_id.is_empty()
            && self.similar_artists.is_empty()
    }

    /// The address of the artist on MusicBrainz. Empty when there is no id.
    pub fn musicbrainz_url(&self) -> String {
        musicbrainz_artist_url(&self.musicbrainz_id)
    }
}
