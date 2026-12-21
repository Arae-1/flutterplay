// SPDX-License-Identifier: GPL-3.0-or-later
//! The record types of the library items. The API parsers produce them.
//! They are plain data. The field names are the names that the UI layer maps to its role names.

/// The kinds of library item that a user can star.
/// Only a song has a rating and a play count that the user sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Song,
    Album,
    Artist,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub sort_name: String,
    pub album_count: i32,
    pub cover_art_id: String,
    /// Time stamp text from the server. Empty when the item is not starred.
    pub starred_at: String,
    pub rating: i32,
}

impl Artist {
    pub fn is_starred(&self) -> bool {
        !self.starred_at.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Album {
    pub id: String,
    pub name: String,
    pub sort_name: String,
    pub artist_id: String,
    pub artist_name: String,
    pub year: i32,
    pub genre: String,
    pub song_count: i32,
    pub duration_ms: i64,
    pub cover_art_id: String,
    pub created_at: String,
    pub starred_at: String,
    pub rating: i32,
}

impl Album {
    pub fn is_starred(&self) -> bool {
        !self.starred_at.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub album_id: String,
    pub album_name: String,
    pub artist_id: String,
    pub artist_name: String,
    pub track_number: i32,
    pub disc_number: i32,
    pub duration_ms: i64,
    pub year: i32,
    pub genre: String,
    pub suffix: String,
    pub bit_rate: i32,
    pub size: i64,
    pub path: String,
    pub cover_art_id: String,
    pub starred_at: String,
    pub rating: i32,
    pub play_count: i64,
    /// The update time of the file on the server (the modification time of the file).
    /// Only the native API of Navidrome sends it.
    /// The OpenSubsonic answers hold no such value. Their "created" is the time of the first scan or the update time,
    /// depending on a server setting. Therefore the parser does not use it. Empty when the value is not known.
    pub updated_at: String,
    // ReplayGain values. NaN means that the server sent no value.
    pub replay_gain_track_gain: f64,
    pub replay_gain_album_gain: f64,
    pub replay_gain_track_peak: f64,
    pub replay_gain_album_peak: f64,
    /// Only the OpenSubsonic answers hold these two values.
    /// The native API of Navidrome fills the library cache. It holds none of these values.
    /// Therefore the library cache does not store them, and the player does not use them.
    pub replay_gain_base_gain: f64,
    pub replay_gain_fallback_gain: f64,
    /// Direct stream address for an internet radio station. Empty for a library song.
    pub stream_url: String,
}

impl Default for Song {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            album_id: String::new(),
            album_name: String::new(),
            artist_id: String::new(),
            artist_name: String::new(),
            track_number: 0,
            disc_number: 0,
            duration_ms: 0,
            year: 0,
            genre: String::new(),
            suffix: String::new(),
            bit_rate: 0,
            size: 0,
            path: String::new(),
            cover_art_id: String::new(),
            starred_at: String::new(),
            rating: 0,
            play_count: 0,
            updated_at: String::new(),
            replay_gain_track_gain: f64::NAN,
            replay_gain_album_gain: f64::NAN,
            replay_gain_track_peak: f64::NAN,
            replay_gain_album_peak: f64::NAN,
            replay_gain_base_gain: f64::NAN,
            replay_gain_fallback_gain: f64::NAN,
            stream_url: String::new(),
        }
    }
}

impl Song {
    pub fn is_starred(&self) -> bool {
        !self.starred_at.is_empty()
    }

    pub fn is_radio(&self) -> bool {
        !self.stream_url.is_empty()
    }

    /// True for a song that has an id, but no artist id and no album id.
    /// Such a song comes from a group or a remote command. The core did not fill it yet.
    /// The core fills it from the library (see the queue filler). Its gain is not known before.
    pub fn is_bare(&self) -> bool {
        !self.is_radio()
            && !self.id.is_empty()
            && self.artist_id.is_empty()
            && self.album_id.is_empty()
    }

    /// The id to ask the server for the cover of the song.
    /// Use the cover art id. If there is none, use the album id. If there is no album, use the song itself.
    /// The server accepts the id of a song or of an album for getCoverArt. So a song with no cover art id still has a cover.
    /// A radio item uses only its own cover art id.
    pub fn cover_art_key(&self) -> &str {
        if self.is_radio() {
            return &self.cover_art_id;
        }
        if !self.cover_art_id.is_empty() {
            &self.cover_art_id
        } else if !self.album_id.is_empty() {
            &self.album_id
        } else {
            &self.id
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Genre {
    pub name: String,
    pub song_count: i32,
    pub album_count: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub is_public: bool,
    pub song_count: i32,
    pub duration_ms: i64,
    pub updated_at: String,
    pub cover_art_id: String,
    pub is_smart: bool,
    pub comment: String,
    pub rules_json: String,
}

impl Playlist {
    /// True when the user owns the playlist. A playlist without an owner counts as owned.
    pub fn is_owned_by(&self, user_name: &str) -> bool {
        self.owner.is_empty() || self.owner == user_name
    }

    /// True when the tracks of the playlist can be edited directly. Smart playlists are edited through their rules.
    pub fn is_tracks_editable(&self) -> bool {
        !self.is_smart
    }
}

/// An album with its songs, as getAlbum returns it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AlbumDetail {
    pub album: Album,
    pub songs: Vec<Song>,
}

/// An artist with its albums, as getArtist returns it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ArtistDetail {
    pub artist: Artist,
    pub albums: Vec<Album>,
}

/// A playlist with its songs, as getPlaylist returns it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlaylistDetail {
    pub playlist: Playlist,
    pub songs: Vec<Song>,
}

/// The starred items of the user, as getStarred2 returns them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StarredItems {
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
    pub songs: Vec<Song>,
}

/// The result of a search3 call: the artists, albums, and songs that match.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SearchResults {
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
    pub songs: Vec<Song>,
}

/// The play queue that the server stores for the user.
#[derive(Debug, Clone, PartialEq)]
pub struct ServerPlayQueue {
    pub songs: Vec<Song>,
    /// -1 when the queue is empty.
    pub current_index: i32,
    /// The position in the current song.
    pub position_ms: i64,
    /// Time stamp text. Empty when the server does not report it.
    pub changed: String,
    /// The client name of the last writer. Empty when the server does not report it.
    pub changed_by: String,
}

impl Default for ServerPlayQueue {
    fn default() -> Self {
        Self {
            songs: Vec::new(),
            current_index: -1,
            position_ms: 0,
            changed: String::new(),
            changed_by: String::new(),
        }
    }
}

/// What a server can do beyond the base API, from getOpenSubsonicExtensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ServerCapabilities {
    /// getPlayQueueByIndex and savePlayQueueByIndex.
    pub index_based_queue: bool,
    /// The server reads the arguments from a POST body.
    pub form_post: bool,
    /// The call "stream" starts a song at the parameter "timeOffset", also when the server transcodes it.
    pub transcode_offset: bool,
    /// The call getLyricsBySongId answers with structured lyrics.
    pub song_lyrics: bool,
}

/// One word cue in a line of lyrics. The start and the end are in milliseconds from the start of the song.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LyricCue {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

/// One line of lyrics. The start is in milliseconds from the start of the song. A line of unsynced lyrics has the start 0.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LyricLine {
    pub start_ms: i64,
    pub text: String,
    pub cues: Vec<LyricCue>,
}

/// One set of lyrics of a song, as getLyricsBySongId gives it (the element structuredLyrics).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StructuredLyrics {
    pub synced: bool,
    /// In milliseconds. A positive value means that the lines appear sooner. This is already applied to "lines".
    pub offset_ms: i64,
    pub language: String,
    pub kind: String,
    pub lines: Vec<LyricLine>,
}

/// The state of the library scan on the server.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScanStatus {
    pub scanning: bool,
    pub count: i64,
    /// Time stamp text. Empty when the server does not report it.
    pub last_scan: String,
}

/// What the server tells about itself in the reply to ping.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ServerInfo {
    pub api_version: String,
    pub server_type: String,
    pub server_version: String,
    pub open_subsonic: bool,
}

/// A bookmark of a song on the server, as getBookmarks returns it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bookmark {
    pub entry: Song,
    pub position_ms: i64,
    pub comment: String,
    pub username: String,
    pub created_at: String,
    pub changed_at: String,
}

/// An internet radio station on the server, as getInternetRadioStations returns it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InternetRadioStation {
    pub id: String,
    pub name: String,
    pub stream_url: String,
    pub home_page_url: String,
    pub cover_art_id: String,
}

/// One page of a list, with the total number of items on the server (-1 when unknown).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total_count: i32,
}

impl<T> Default for Page<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            total_count: -1,
        }
    }
}
