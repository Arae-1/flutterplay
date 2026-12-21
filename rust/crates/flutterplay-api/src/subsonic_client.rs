// SPDX-License-Identifier: GPL-3.0-or-later
//! Client for the OpenSubsonic API with token authentication.
//!
//! Each call sends its request when the call is made. It returns a future for the answer.
//! The future is not tied to the client. The client can end before the answer comes.
//! A caller that drops the future gets no result. The request still goes out
//! (see [`HttpTransport`](crate::HttpTransport)). Use the futures from any executor.

use std::fmt;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flutterplay_types::{
    Album, AlbumDetail, ApiError, ApiResult, Artist, ArtistDetail, ArtistInfo, Bookmark, ErrorKind,
    Genre, InternetRadioStation, ItemKind, Playlist, PlaylistDetail, ScanStatus, SearchResults,
    ServerCapabilities, ServerInfo, ServerPlayQueue, ServerProfile, Song, StarredItems,
    StructuredLyrics, network_code,
};
use url::Url;

use crate::JsonObject;
use crate::query::Query;
use crate::subsonic_auth::{make_salt, make_token};
use crate::subsonic_parser as parser;
use crate::transport::{ApiTransport, Gate, HttpRequest, append_path};

const API_VERSION: &str = "1.16.1";
const CLIENT_NAME: &str = "flutterplay";

/// The largest page size that Navidrome accepts for getAlbumList2.
pub const MAX_ALBUM_PAGE_SIZE: i32 = 500;
/// The most songs that getRandomSongs gives, from the documentation of the API.
pub const MAX_RANDOM_SONGS: i32 = 500;

#[derive(Debug, Clone, Copy, Default)]
struct Detection {
    capabilities: ServerCapabilities,
    detected: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct SendOptions {
    /// The arguments, also the login token, go in the body of a POST request and not in the address.
    post: bool,
    /// The request goes out also in the offline mode (the gate of the transport).
    bypass_gate: bool,
    /// A time-out that replaces the standard one.
    timeout: Option<Duration>,
}

/// Client for the OpenSubsonic API.
pub struct SubsonicClient {
    profile: ServerProfile,
    password: String,
    transport: Arc<ApiTransport>,
    detection: Arc<Mutex<Detection>>,
}

impl fmt::Debug for SubsonicClient {
    // The password stays out of the text.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SubsonicClient")
            .field("profile", &self.profile)
            .finish_non_exhaustive()
    }
}

impl SubsonicClient {
    pub fn new(
        profile: ServerProfile,
        password: impl Into<String>,
        transport: Arc<ApiTransport>,
    ) -> Self {
        Self {
            profile,
            password: password.into(),
            transport,
            detection: Arc::default(),
        }
    }

    pub fn profile(&self) -> &ServerProfile {
        &self.profile
    }

    /// What the server supports. Plain until `detect_capabilities` has finished.
    pub fn capabilities(&self) -> ServerCapabilities {
        self.detection().capabilities
    }

    /// True when the server answered the read of the extensions (also with an error that means "no extensions").
    pub fn capabilities_detected(&self) -> bool {
        self.detection().detected
    }

    fn detection(&self) -> Detection {
        *self
            .detection
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The signed URL of an endpoint. Each call makes a new salt. The URL holds the login token: do not log it.
    ///
    /// # Errors
    /// Returns a `Network` error when the address of the profile is not an address.
    pub fn request_url(&self, endpoint: &str, parameters: &Query) -> ApiResult<Url> {
        let base = Url::parse(&self.profile.base_url).map_err(|_| {
            ApiError::new(
                ErrorKind::Network,
                "The address of the server is not valid.",
                network_code::PROTOCOL_UNKNOWN,
            )
        })?;
        let salt = make_salt();
        let mut query = Query::new();
        query.add("u", self.profile.user_name.as_str());
        query.add("t", make_token(&self.password, &salt));
        query.add("s", salt);
        query.add("v", API_VERSION);
        query.add("c", CLIENT_NAME);
        query.add("f", "json");
        for (key, value) in parameters.items() {
            query.add(key.as_str(), value.as_str());
        }
        let mut url = append_path(&base, &format!("rest/{endpoint}"));
        url.set_query(Some(&query.encoded()));
        Ok(url)
    }

    /// The signed URL of a cover art image. A size of zero asks for the original size.
    pub fn cover_art_url(&self, cover_art_id: &str, size: i32) -> ApiResult<Url> {
        let mut parameters = Query::new();
        parameters.add("id", cover_art_id);
        if size > 0 {
            parameters.add("size", size.to_string());
        }
        self.request_url("getCoverArt", &parameters)
    }

    /// The signed URL that streams a song. Without a bit rate limit the URL asks for the original file (format "raw").
    /// A limit is in kilobits per second.
    /// A start offset above 0 (in whole seconds) makes the server start the stream at that time of the song.
    /// Use the offset only when the server has the capability "transcodeOffset".
    /// The URL holds the login token. Do not log it.
    /// A `format` (for example "mp3", "opus", or "aac") asks for a transcode to that format.
    /// Without a limit and without a format, the URL asks for the original file.
    /// The offline cache sets the format. So the file has the format that the user chose.
    pub fn stream_url(
        &self,
        song_id: &str,
        max_bit_rate_kbps: i32,
        start_offset_seconds: i32,
        format: &str,
    ) -> ApiResult<Url> {
        let mut parameters = Query::new();
        parameters.add("id", song_id);
        if max_bit_rate_kbps > 0 {
            parameters.add("maxBitRate", max_bit_rate_kbps.to_string());
        }
        if !format.is_empty() {
            parameters.add("format", format);
        } else if max_bit_rate_kbps <= 0 {
            parameters.add("format", "raw");
        }
        if start_offset_seconds > 0 {
            parameters.add("timeOffset", start_offset_seconds.to_string());
        }
        self.request_url("stream", &parameters)
    }

    /// The signed URL that downloads the original file of a song.
    /// The URL holds the login token. Do not log it.
    pub fn download_url(&self, song_id: &str) -> ApiResult<Url> {
        let mut parameters = Query::new();
        parameters.add("id", song_id);
        self.request_url("download", &parameters)
    }

    /// Send the request now, and return the future of the checked answer object.
    fn send(
        &self,
        endpoint: &str,
        parameters: &Query,
        options: SendOptions,
    ) -> impl Future<Output = ApiResult<JsonObject>> + Send + use<> {
        let pending = self.request_url(endpoint, parameters).map(|mut url| {
            let gate = if options.bypass_gate {
                Gate::Bypass
            } else {
                Gate::Respect
            };
            let request = if options.post {
                let body = url.query().unwrap_or_default().as_bytes().to_vec();
                url.set_query(None);
                HttpRequest::post_form(url, body, options.timeout)
            } else {
                HttpRequest::get(url, options.timeout)
            };
            self.transport.fetch_api(request, gate)
        });
        async move {
            let response = pending?.await?;
            parser::parse_envelope(&response.body)
        }
    }

    /// Send a call and parse the answer with `parse`.
    fn call<T: Send + 'static>(
        &self,
        endpoint: &str,
        parameters: &Query,
        parse: fn(&JsonObject) -> ApiResult<T>,
    ) -> impl Future<Output = ApiResult<T>> + Send + use<T> {
        let pending = self.send(endpoint, parameters, SendOptions::default());
        async move { parse(&pending.await?) }
    }

    /// Send a call that changes data and returns no data. The arguments go in a POST body when the server supports it.
    fn send_action(
        &self,
        endpoint: &str,
        parameters: &Query,
    ) -> impl Future<Output = ApiResult<()>> + Send + use<> {
        let pending = self.send(
            endpoint,
            parameters,
            SendOptions {
                post: self.capabilities().form_post,
                ..SendOptions::default()
            },
        );
        async move { pending.await.map(|_| ()) }
    }

    /// Ask the server if it is there. This is the one call that the gate of the transport lets through in the offline mode.
    /// This call is the health probe. A `timeout` replaces the standard time-out of a request.
    pub fn ping(
        &self,
        timeout: Option<Duration>,
    ) -> impl Future<Output = ApiResult<ServerInfo>> + Send + use<> {
        let pending = self.send(
            "ping",
            &Query::new(),
            SendOptions {
                bypass_gate: true,
                timeout,
                ..SendOptions::default()
            },
        );
        async move { Ok(parser::parse_server_info(&pending.await?)) }
    }

    pub fn get_scan_status(&self) -> impl Future<Output = ApiResult<ScanStatus>> + Send + use<> {
        self.call("getScanStatus", &Query::new(), parser::parse_scan_status)
    }

    pub fn start_scan(&self) -> impl Future<Output = ApiResult<ScanStatus>> + Send + use<> {
        self.call("startScan", &Query::new(), parser::parse_scan_status)
    }

    pub fn get_artists(&self) -> impl Future<Output = ApiResult<Vec<Artist>>> + Send + use<> {
        self.call("getArtists", &Query::new(), parser::parse_artists)
    }

    pub fn get_artist(
        &self,
        artist_id: &str,
    ) -> impl Future<Output = ApiResult<ArtistDetail>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("id", artist_id);
        self.call("getArtist", &parameters, parser::parse_artist_detail)
    }

    /// `kind` is a getAlbumList2 type such as "alphabeticalByName". `size` is at most [`MAX_ALBUM_PAGE_SIZE`].
    pub fn get_album_list(
        &self,
        kind: &str,
        size: i32,
        offset: i32,
    ) -> impl Future<Output = ApiResult<Vec<Album>>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("type", kind);
        parameters.add("size", size.to_string());
        parameters.add("offset", offset.to_string());
        self.call("getAlbumList2", &parameters, parser::parse_album_list)
    }

    pub fn get_album(
        &self,
        album_id: &str,
    ) -> impl Future<Output = ApiResult<AlbumDetail>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("id", album_id);
        self.call("getAlbum", &parameters, parser::parse_album_detail)
    }

    pub fn get_genres(&self) -> impl Future<Output = ApiResult<Vec<Genre>>> + Send + use<> {
        self.call("getGenres", &Query::new(), parser::parse_genres)
    }

    pub fn get_playlists(&self) -> impl Future<Output = ApiResult<Vec<Playlist>>> + Send + use<> {
        self.call("getPlaylists", &Query::new(), parser::parse_playlists)
    }

    pub fn get_playlist(
        &self,
        playlist_id: &str,
    ) -> impl Future<Output = ApiResult<PlaylistDetail>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("id", playlist_id);
        self.call("getPlaylist", &parameters, parser::parse_playlist_detail)
    }

    /// Create a playlist on the server with the given name and songs.
    pub fn create_playlist<S: AsRef<str>>(
        &self,
        name: &str,
        song_ids: &[S],
    ) -> impl Future<Output = ApiResult<PlaylistDetail>> + Send + use<S> {
        let mut parameters = Query::new();
        parameters.add("name", name);
        for id in song_ids {
            parameters.add("songId", id.as_ref());
        }
        self.call("createPlaylist", &parameters, parser::parse_create_playlist)
    }

    /// Replace all songs of a playlist on the server.
    pub fn replace_playlist_songs<S: AsRef<str>>(
        &self,
        playlist_id: &str,
        song_ids: &[S],
    ) -> impl Future<Output = ApiResult<PlaylistDetail>> + Send + use<S> {
        let mut parameters = Query::new();
        parameters.add("playlistId", playlist_id);
        for id in song_ids {
            parameters.add("songId", id.as_ref());
        }
        self.call("createPlaylist", &parameters, parser::parse_create_playlist)
    }

    /// Change the name, the public state, or the songs of a playlist on the server.
    pub fn update_playlist<S: AsRef<str>>(
        &self,
        playlist_id: &str,
        name: Option<&str>,
        is_public: Option<bool>,
        song_ids_to_add: &[S],
        song_indexes_to_remove: &[i32],
    ) -> impl Future<Output = ApiResult<()>> + Send + use<S> {
        let mut parameters = Query::new();
        parameters.add("playlistId", playlist_id);
        if let Some(name) = name {
            parameters.add("name", name);
        }
        if let Some(is_public) = is_public {
            parameters.add("public", if is_public { "true" } else { "false" });
        }
        for id in song_ids_to_add {
            parameters.add("songIdToAdd", id.as_ref());
        }
        for index in song_indexes_to_remove {
            parameters.add("songIndexToRemove", index.to_string());
        }
        self.send_action("updatePlaylist", &parameters)
    }

    /// Delete a playlist on the server.
    pub fn delete_playlist(
        &self,
        playlist_id: &str,
    ) -> impl Future<Output = ApiResult<()>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("id", playlist_id);
        self.send_action("deletePlaylist", &parameters)
    }

    pub fn get_starred(&self) -> impl Future<Output = ApiResult<StarredItems>> + Send + use<> {
        self.call("getStarred2", &Query::new(), parser::parse_starred)
    }

    /// Search the artists, albums, and songs on the server. `count` is the largest number of results of each kind.
    /// The call only reads. An empty query returns everything on Navidrome. So callers send a query with text.
    pub fn search(
        &self,
        query: &str,
        count: i32,
    ) -> impl Future<Output = ApiResult<SearchResults>> + Send + use<> {
        self.search_page(query, count, 0)
    }

    /// Search the artists, albums, and songs on the server with pagination.
    pub fn search_page(
        &self,
        query: &str,
        count: i32,
        offset: i32,
    ) -> impl Future<Output = ApiResult<SearchResults>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("query", query);
        let count = count.max(1).to_string();
        let offset = offset.max(0).to_string();
        parameters.add("artistCount", count.as_str());
        parameters.add("albumCount", count.as_str());
        parameters.add("songCount", count.as_str());
        parameters.add("artistOffset", offset.as_str());
        parameters.add("albumOffset", offset.as_str());
        parameters.add("songOffset", offset.as_str());
        self.call("search3", &parameters, parser::parse_search_results)
    }

    /// Songs that are similar to a song, an album, or an artist (getSimilarSongs2). The call takes the id of one of them.
    /// Navidrome needs an external source for this (Last.fm). Without it, the list is empty.
    pub fn get_similar_songs(
        &self,
        id: &str,
        count: i32,
    ) -> impl Future<Output = ApiResult<Vec<Song>>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("id", id);
        parameters.add("count", count.to_string());
        self.call("getSimilarSongs2", &parameters, parser::parse_similar_songs)
    }

    /// The biography and the similar artists of an artist (getArtistInfo2). `count` is the largest number of similar artists.
    /// Navidrome may ask outside services for this. Call it only when the user allowed it.
    pub fn get_artist_info(
        &self,
        artist_id: &str,
        count: i32,
    ) -> impl Future<Output = ApiResult<ArtistInfo>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("id", artist_id);
        parameters.add("count", count.to_string());
        self.call("getArtistInfo2", &parameters, parser::parse_artist_info)
    }

    /// One song (getSong). A song that the server does not have gives the error kind `Server` with the code 70.
    pub fn get_song(&self, song_id: &str) -> impl Future<Output = ApiResult<Song>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("id", song_id);
        self.call("getSong", &parameters, parser::parse_song_response)
    }

    /// Random songs from the whole library (getRandomSongs). `size` is at most [`MAX_RANDOM_SONGS`].
    pub fn get_random_songs(
        &self,
        size: i32,
    ) -> impl Future<Output = ApiResult<Vec<Song>>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("size", size.clamp(1, MAX_RANDOM_SONGS).to_string());
        self.call("getRandomSongs", &parameters, parser::parse_random_songs)
    }

    /// The structured lyrics of a song (OpenSubsonic extension "songLyrics"). Use it only when `capabilities().song_lyrics` is true.
    pub fn get_lyrics_by_song_id(
        &self,
        song_id: &str,
    ) -> impl Future<Output = ApiResult<Vec<StructuredLyrics>>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("id", song_id);
        parameters.add("enhanced", "true");
        self.call("getLyricsBySongId", &parameters, parser::parse_lyrics_list)
    }

    /// The plain text lyrics for an artist and a title (the older call getLyrics). The text is empty when there are none.
    pub fn get_lyrics(
        &self,
        artist: &str,
        title: &str,
    ) -> impl Future<Output = ApiResult<String>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("artist", artist);
        parameters.add("title", title);
        self.call("getLyrics", &parameters, parser::parse_lyrics)
    }

    pub fn get_open_subsonic_extensions(
        &self,
    ) -> impl Future<Output = ApiResult<ServerCapabilities>> + Send + use<> {
        self.call(
            "getOpenSubsonicExtensions",
            &Query::new(),
            parser::parse_capabilities,
        )
    }

    /// Read the extensions of the server and use them for the later calls. The future ends when the read is done.
    /// A server that fails the read with an answer is treated like a server without extensions.
    /// A server that cannot be reached says nothing, so the capabilities stay as they are.
    pub fn detect_capabilities(&self) -> impl Future<Output = ()> + Send + use<> {
        let pending = self.get_open_subsonic_extensions();
        let detection = Arc::clone(&self.detection);
        async move {
            let result = pending.await;
            let mut detection = detection
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match result {
                Ok(capabilities) => {
                    *detection = Detection {
                        capabilities,
                        detected: true,
                    }
                }
                Err(error)
                    if !error.is_connection_failure() && error.kind != ErrorKind::Offline =>
                {
                    // The server answered and does not know the call: it has no extensions.
                    *detection = Detection {
                        capabilities: ServerCapabilities::default(),
                        detected: true,
                    };
                }
                Err(_) => {}
            }
        }
    }

    /// Read the play queue that the server stores. The call uses the index based endpoint when the server has it.
    pub fn get_play_queue(
        &self,
    ) -> impl Future<Output = ApiResult<ServerPlayQueue>> + Send + use<> {
        if self.capabilities().index_based_queue {
            self.call(
                "getPlayQueueByIndex",
                &Query::new(),
                parser::parse_play_queue_by_index,
            )
        } else {
            self.call("getPlayQueue", &Query::new(), parser::parse_play_queue)
        }
    }

    /// Store the play queue on the server. This replaces the queue of the user, also for other apps.
    /// An empty list of songs clears the stored queue. The current index is ignored then.
    /// The call uses the index based endpoint and a POST body when the server supports them.
    pub fn save_play_queue<S: AsRef<str>>(
        &self,
        song_ids: &[S],
        current_index: i32,
        position_ms: i64,
    ) -> impl Future<Output = ApiResult<()>> + Send + use<S> {
        let index_based = self.capabilities().index_based_queue;
        let mut parameters = Query::new();
        for id in song_ids {
            parameters.add("id", id.as_ref());
        }
        if !song_ids.is_empty() {
            let last = i32::try_from(song_ids.len() - 1).unwrap_or(i32::MAX);
            let index = current_index.clamp(0, last);
            if index_based {
                parameters.add("currentIndex", index.to_string());
            } else {
                parameters.add(
                    "current",
                    song_ids[usize::try_from(index).unwrap_or(0)].as_ref(),
                );
            }
            parameters.add("position", position_ms.to_string());
        }
        self.send_action(
            if index_based {
                "savePlayQueueByIndex"
            } else {
                "savePlayQueue"
            },
            &parameters,
        )
    }

    /// Tell the server about a play of a song (scrobble).
    /// `played_at_ms` is the time at which the play started, in milliseconds since 1 January 1970.
    /// With `submission` false, the call only tells the server that the song plays now.
    /// With `submission` true, the server counts a play. The call changes data on the server.
    pub fn scrobble(
        &self,
        song_id: &str,
        played_at_ms: i64,
        submission: bool,
    ) -> impl Future<Output = ApiResult<()>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("id", song_id);
        parameters.add("time", played_at_ms.to_string());
        parameters.add("submission", if submission { "true" } else { "false" });
        self.send_action("scrobble", &parameters)
    }

    /// Star or unstar a song, an album, or an artist.
    pub fn set_starred(
        &self,
        kind: ItemKind,
        id: &str,
        starred: bool,
    ) -> impl Future<Output = ApiResult<()>> + Send + use<> {
        // A song is a file. An album and an artist have their own arguments, for clients that browse by tags.
        let argument = match kind {
            ItemKind::Song => "id",
            ItemKind::Album => "albumId",
            ItemKind::Artist => "artistId",
        };
        let mut parameters = Query::new();
        parameters.add(argument, id);
        self.send_action(if starred { "star" } else { "unstar" }, &parameters)
    }

    /// Set the rating of a song, from 1 to 5. A rating of 0 removes it.
    pub fn set_rating(
        &self,
        song_id: &str,
        rating: i32,
    ) -> impl Future<Output = ApiResult<()>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("id", song_id);
        parameters.add("rating", rating.clamp(0, 5).to_string());
        self.send_action("setRating", &parameters)
    }

    /// Read all bookmarks of the user from the server.
    pub fn get_bookmarks(&self) -> impl Future<Output = ApiResult<Vec<Bookmark>>> + Send + use<> {
        self.call("getBookmarks", &Query::new(), parser::parse_bookmarks)
    }

    /// Create or update a bookmark for a song at a position in milliseconds.
    pub fn create_bookmark(
        &self,
        song_id: &str,
        position_ms: i64,
        comment: &str,
    ) -> impl Future<Output = ApiResult<()>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("id", song_id);
        parameters.add("position", position_ms.max(0).to_string());
        if !comment.is_empty() {
            parameters.add("comment", comment);
        }
        self.send_action("createBookmark", &parameters)
    }

    /// Delete the bookmark of a song on the server.
    pub fn delete_bookmark(
        &self,
        song_id: &str,
    ) -> impl Future<Output = ApiResult<()>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("id", song_id);
        self.send_action("deleteBookmark", &parameters)
    }

    /// Read all internet radio stations from the server.
    pub fn get_internet_radio_stations(
        &self,
    ) -> impl Future<Output = ApiResult<Vec<InternetRadioStation>>> + Send + use<> {
        self.call(
            "getInternetRadioStations",
            &Query::new(),
            parser::parse_internet_radio_stations,
        )
    }

    /// Create an internet radio station on the server.
    pub fn create_internet_radio_station(
        &self,
        name: &str,
        stream_url: &str,
        home_page_url: &str,
    ) -> impl Future<Output = ApiResult<()>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("streamUrl", stream_url);
        parameters.add("name", name);
        if !home_page_url.is_empty() {
            parameters.add("homepageUrl", home_page_url);
        }
        self.send_action("createInternetRadioStation", &parameters)
    }

    /// Update an internet radio station on the server.
    pub fn update_internet_radio_station(
        &self,
        id: &str,
        name: &str,
        stream_url: &str,
        home_page_url: &str,
    ) -> impl Future<Output = ApiResult<()>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("id", id);
        parameters.add("streamUrl", stream_url);
        parameters.add("name", name);
        if !home_page_url.is_empty() {
            parameters.add("homepageUrl", home_page_url);
        }
        self.send_action("updateInternetRadioStation", &parameters)
    }

    /// Delete an internet radio station on the server.
    pub fn delete_internet_radio_station(
        &self,
        id: &str,
    ) -> impl Future<Output = ApiResult<()>> + Send + use<> {
        let mut parameters = Query::new();
        parameters.add("id", id);
        self.send_action("deleteInternetRadioStation", &parameters)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{
        ApiTransport, BoxFuture, HttpResponse, HttpTransport, TransportError, TransportErrorKind,
    };
    use std::collections::HashMap;

    struct DummyTransport;

    impl HttpTransport for DummyTransport {
        fn send(&self, _request: HttpRequest) -> BoxFuture<Result<HttpResponse, TransportError>> {
            Box::pin(async {
                Err(TransportError {
                    kind: TransportErrorKind::Network,
                    text: "unused".to_owned(),
                    code: network_code::PROTOCOL_UNKNOWN,
                    url: None,
                })
            })
        }
    }

    #[test]
    fn download_url_uses_rest_download_with_id_and_auth() {
        let profile = ServerProfile {
            base_url: "https://music.example.com/navidrome".to_owned(),
            user_name: "alice".to_owned(),
            ..ServerProfile::default()
        };
        let transport = ApiTransport::new(Arc::new(DummyTransport));
        let client = SubsonicClient::new(profile, "secret", transport);

        let url = client.download_url("song-42").expect("download_url");
        assert_eq!(url.scheme(), "https");
        assert_eq!(url.host_str(), Some("music.example.com"));
        assert_eq!(url.path(), "/navidrome/rest/download");

        let params: HashMap<String, String> = url.query_pairs().into_owned().collect();
        assert_eq!(params.get("id").map(String::as_str), Some("song-42"));
        assert_eq!(params.get("u").map(String::as_str), Some("alice"));
        assert_eq!(params.get("v").map(String::as_str), Some(API_VERSION));
        assert_eq!(params.get("c").map(String::as_str), Some(CLIENT_NAME));
        assert_eq!(params.get("f").map(String::as_str), Some("json"));
        let salt = params.get("s").expect("salt");
        assert!(!salt.is_empty());
        let token = params.get("t").expect("token");
        assert_eq!(token, &make_token("secret", salt));
    }
}
