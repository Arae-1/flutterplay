// SPDX-License-Identifier: GPL-3.0-or-later
//! Plain data types of the server API: the library records, the API error, the artist info, and the server profile.
//! The crate does no I/O and has no Qt types.

mod apierror;
mod artistinfo;
mod metadata;
mod records;
mod serverprofile;

pub use apierror::{ApiError, ApiResult, ErrorKind, network_code};
pub use artistinfo::{ArtistInfo, musicbrainz_artist_url};
pub use metadata::{MetadataConfig, MetadataProvider};
pub use records::{
    Album, AlbumDetail, Artist, ArtistDetail, Bookmark, Genre, InternetRadioStation, ItemKind,
    LyricCue, LyricLine, Page, Playlist, PlaylistDetail, ScanStatus, SearchResults,
    ServerCapabilities, ServerInfo, ServerPlayQueue, Song, StarredItems, StructuredLyrics,
};
pub use serverprofile::{ServerProfile, address_parts};
