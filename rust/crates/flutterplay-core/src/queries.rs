// SPDX-License-Identifier: GPL-3.0-or-later
//! The pull queries. Each one runs as a task on the core runtime, so the caller can use any executor.

use std::future::Future;
use std::sync::Arc;

use flutterplay_api::SubsonicClient;
use futures_util::StreamExt;

use flutterplay_store::{
    ArtistInfoStore, HomeListStore, LibraryEntity, LibraryQuery, LibraryStore,
    ListeningStatsReport, ListeningStatsStore, PlayHistoryEntry, PlayHistoryStore, Section,
    SortSpec, StoreResult,
};
use flutterplay_types::{
    Album, ApiError, Artist, Bookmark, ErrorKind, Genre, InternetRadioStation, MetadataProvider,
    Page, Playlist, SearchResults, Song,
};

use crate::core::{Core, ServerHandles};
use crate::metadata::{
    CAA_ALBUM_COVER_PREFIX, EXTERNAL_ARTIST_COVER_PREFIX, caa_album_cover_id,
    external_artist_cover_id,
};
use crate::types::{
    ArtistInfoView, CoreError, ErrorCode, HomeAlbums, PageRequest, ShareLookup, SongDetails,
};

/// The number of albums in a list of the Home page.
pub const HOME_LIST_SIZE: i32 = 20;

/// The number of similar artists that a request for the information about an artist asks for.
pub const ARTIST_INFO_SIMILAR_COUNT: i32 = 20;

/// How long the information about an artist stays current: 7 days.
pub const ARTIST_INFO_LIFETIME_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// The most calls of `getSong` that run at the same time.
const MAX_PARALLEL_SONG_REQUESTS: usize = 4;

/// The most results of each kind that a search asks for.
const RESULTS_PER_KIND: i32 = 30;

type Fetch<T> = fn(&LibraryStore, &LibraryQuery, i32, i32) -> StoreResult<Vec<T>>;

impl Core {
    /// The pins and the needed songs of the offline files, read at once. Empty when no server is set up.
    pub async fn offline_snapshot(&self) -> flutterplay_offline::OfflineSnapshot {
        match self
            .current_server()
            .and_then(|server| server.downloads.clone())
        {
            Some(downloads) => downloads.snapshot_async().await,
            None => flutterplay_offline::OfflineSnapshot::default(),
        }
    }

    /// The pins of the offline files, sorted by name. Empty when no server is set up.
    pub async fn pins(&self) -> Vec<flutterplay_offline::OfflinePin> {
        match self
            .current_server()
            .and_then(|server| server.downloads.clone())
        {
            Some(downloads) => downloads.pins_async().await,
            None => Vec::new(),
        }
    }

    /// The free bytes of the disk that holds the offline files, or -1 when the core cannot read them.
    /// The call asks the disk. Without a server it reads the folder of the settings.
    pub async fn offline_free_bytes(&self) -> i64 {
        let Some(downloads) = self
            .current_server()
            .and_then(|server| server.downloads.clone())
        else {
            return -1;
        };
        let root = downloads.storage_root();
        self.on_runtime(async move {
            Ok(tokio::task::spawn_blocking(move || {
                flutterplay_offline::OfflineStorage::free_bytes(&root)
            })
            .await
            .unwrap_or(-1))
        })
        .await
        .unwrap_or(-1)
    }

    /// The sections of a list sorted by name (see `LibraryStore::sections`). Empty for another order.
    pub async fn sections(
        &self,
        entity: LibraryEntity,
        mut query: LibraryQuery,
    ) -> Result<Vec<Section>, CoreError> {
        let server = self.server()?;
        query.entity = entity;
        self.on_runtime(async move {
            server
                .library
                .run(move |store| store.sections(&query))
                .await
        })
        .await
    }

    pub async fn albums(
        &self,
        query: LibraryQuery,
        page: PageRequest,
    ) -> Result<Page<Album>, CoreError> {
        self.page(
            LibraryEntity::Album,
            query,
            page,
            LibraryStore::fetch_albums,
        )
        .await
    }

    pub async fn artists(
        &self,
        query: LibraryQuery,
        page: PageRequest,
    ) -> Result<Page<Artist>, CoreError> {
        self.page(
            LibraryEntity::Artist,
            query,
            page,
            LibraryStore::fetch_artists,
        )
        .await
    }

    pub async fn songs(
        &self,
        query: LibraryQuery,
        page: PageRequest,
    ) -> Result<Page<Song>, CoreError> {
        self.page(LibraryEntity::Song, query, page, LibraryStore::fetch_songs)
            .await
    }

    pub async fn genres(
        &self,
        query: LibraryQuery,
        page: PageRequest,
    ) -> Result<Page<Genre>, CoreError> {
        self.page(
            LibraryEntity::Genre,
            query,
            page,
            LibraryStore::fetch_genres,
        )
        .await
    }

    pub async fn playlists(
        &self,
        query: LibraryQuery,
        page: PageRequest,
    ) -> Result<Page<Playlist>, CoreError> {
        self.page(
            LibraryEntity::Playlist,
            query,
            page,
            LibraryStore::fetch_playlists,
        )
        .await
    }

    /// Return one album of the library cache. The answer is `None` when the cache has no album with the id.
    pub async fn album(&self, album_id: String) -> Result<Option<Album>, CoreError> {
        let server = self.server()?;
        self.on_runtime(async move {
            server
                .library
                .run(move |store| store.album_by_id(&album_id))
                .await
        })
        .await
    }

    /// Return an album and its songs, falling back to the server when missing or uncached online.
    pub async fn album_detail(&self, album_id: String) -> Result<(Album, Vec<Song>), CoreError> {
        let server = self.server()?;
        let offline = is_offline(&server);
        self.on_runtime(async move {
            if album_id.is_empty() {
                return Err(CoreError::not_found("album not found"));
            }
            let id = album_id.clone();
            let (album, songs) = server
                .library
                .run(move |store| {
                    let album = store.album_by_id(&id)?;
                    let mut query = LibraryQuery::for_entity(LibraryEntity::Song);
                    query.album_id = id;
                    let songs = store.fetch_songs(&query, 0, 500)?;
                    Ok((album, songs))
                })
                .await?;
            if let Some(album) = album {
                if !songs.is_empty() || offline {
                    return Ok((album, songs));
                }
            }
            if offline {
                return Err(CoreError::not_found("album not found"));
            }
            let detail = server
                .subsonic
                .get_album(&album_id)
                .await
                .map_err(api_error_to_core)?;
            if detail.album.id.is_empty() {
                return Err(CoreError::not_found("album not found"));
            }
            Ok((detail.album, detail.songs))
        })
        .await
    }

    /// Return an artist and their albums, falling back to the server when missing or uncached online.
    pub async fn artist_detail(&self, artist_id: String) -> Result<(Artist, Vec<Album>), CoreError> {
        let server = self.server()?;
        let offline = is_offline(&server);
        self.on_runtime(async move {
            if artist_id.is_empty() {
                return Err(CoreError::not_found("artist not found"));
            }
            let id = artist_id.clone();
            let (artist, albums) = server
                .library
                .run(move |store| {
                    let artist = store.artist_by_id(&id)?;
                    let mut query = LibraryQuery::for_entity(LibraryEntity::Album);
                    query.artist_id = id;
                    let albums = store.fetch_albums(&query, 0, 500)?;
                    Ok((artist, albums))
                })
                .await?;
            if let Some(artist) = artist {
                if !albums.is_empty() || offline {
                    return Ok((artist, albums));
                }
            }
            if offline {
                return Err(CoreError::not_found("artist not found"));
            }
            let detail = server
                .subsonic
                .get_artist(&artist_id)
                .await
                .map_err(api_error_to_core)?;
            if detail.artist.id.is_empty() {
                return Err(CoreError::not_found("artist not found"));
            }
            Ok((detail.artist, detail.albums))
        })
        .await
    }

    /// Return one playlist of the library cache. The answer is `None` when the cache has no playlist with the id.
    pub async fn playlist(&self, playlist_id: String) -> Result<Option<Playlist>, CoreError> {
        let server = self.server()?;
        self.on_runtime(async move {
            server
                .library
                .run(move |store| store.playlist_by_id(&playlist_id))
                .await
        })
        .await
    }

    /// Return a playlist and its songs, falling back to the server when missing or uncached online.
    pub async fn playlist_detail(
        &self,
        playlist_id: String,
    ) -> Result<(Playlist, Vec<Song>), CoreError> {
        let server = self.server()?;
        let offline = is_offline(&server);
        self.on_runtime(async move {
            if playlist_id.is_empty() {
                return Err(CoreError::not_found("playlist not found"));
            }
            let id = playlist_id.clone();
            let (playlist, songs) = server
                .library
                .run(move |store| {
                    let playlist = store.playlist_by_id(&id)?;
                    let mut query = LibraryQuery::for_entity(LibraryEntity::Song);
                    query.playlist_id = id;
                    let songs = store.fetch_songs(&query, 0, 1000)?;
                    Ok((playlist, songs))
                })
                .await?;
            if let Some(playlist) = playlist {
                if !songs.is_empty() || offline {
                    return Ok((playlist, songs));
                }
            }
            if offline {
                return Err(CoreError::not_found("playlist not found"));
            }
            let detail = server
                .subsonic
                .get_playlist(&playlist_id)
                .await
                .map_err(api_error_to_core)?;
            if detail.playlist.id.is_empty() {
                return Err(CoreError::not_found("playlist not found"));
            }
            Ok((detail.playlist, detail.songs))
        })
        .await
    }

    /// Return all plays of the history in the order of `sort`.
    /// A play shows the song of the library cache when the cache has it. Otherwise it shows the copy that the history made at the play.
    /// The store uses the sort as given. The caller applies `effective_sort` for the context `History` first.
    /// An empty sort is the order by time, with the oldest play first.
    pub async fn play_history(&self, sort: SortSpec) -> Result<Vec<PlayHistoryEntry>, CoreError> {
        let server = self.server()?;
        self.on_runtime(async move {
            server
                .library
                .run(move |store| PlayHistoryStore::new(store).entries_with_library_songs(&sort))
                .await
        })
        .await
    }

    /// Return the statistics of the plays between two times, in milliseconds since 1 January 1970.
    /// A bound of 0 or less means no bound. `limit` is the length of each top list.
    /// The UI makes the bounds. The period starts at midnight of the local day.
    pub async fn listening_stats(
        &self,
        since_ms: i64,
        until_ms: i64,
        limit: i32,
    ) -> Result<ListeningStatsReport, CoreError> {
        let server = self.server()?;
        self.on_runtime(async move {
            server
                .library
                .run(move |store| ListeningStatsStore::new(store).report(since_ms, until_ms, limit))
                .await
        })
        .await
    }

    /// Return the album list of one kind (`recent`, `frequent`, `newest`, `random`) as the cache holds it.
    /// In offline mode, the list has only the albums that are ready offline.
    /// An empty kind gives an empty list.
    pub async fn home_albums(&self, kind: String) -> Result<HomeAlbums, CoreError> {
        let server = self.server()?;
        let offline = is_offline(&server);
        self.on_runtime(async move {
            if kind.is_empty() {
                return Ok(HomeAlbums::default());
            }
            server
                .library
                .run(move |store| read_home_list(store, &kind, offline))
                .await
        })
        .await
    }

    /// Ask the server for the list of a kind. Keep the list in the cache.
    /// The answer is `None` when no request is needed. That is the case in offline mode.
    /// It is also the case when the cached list is younger than the lifetime of the kind, and `force` is false.
    /// The call does not raise `Update::LibraryChanged`. The caller shows the answer.
    pub async fn refresh_home_albums(
        &self,
        kind: String,
        force: bool,
    ) -> Result<Option<HomeAlbums>, CoreError> {
        self.refresh_home_albums_with_limit(kind, force, HOME_LIST_SIZE)
            .await
    }

    /// Ask the server for up to `limit` albums of a kind. Keep the list in the cache.
    pub async fn refresh_home_albums_with_limit(
        &self,
        kind: String,
        force: bool,
        limit: i32,
    ) -> Result<Option<HomeAlbums>, CoreError> {
        let server = self.server()?;
        let offline = is_offline(&server);
        let limit = limit.max(1);
        self.on_runtime(async move {
            if kind.is_empty() || offline {
                return Ok(None);
            }
            let stored = {
                let kind = kind.clone();
                server
                    .library
                    .run(move |store| Ok(HomeListStore::new(store).load(&kind)?.fetched_at_ms))
                    .await?
            };
            let now = wall_clock_ms();
            if !force && stored > 0 && now - stored < home_list_lifetime_ms(&kind) {
                return Ok(None);
            }
            let albums = server.subsonic.get_album_list(&kind, limit, 0).await?;
            let saved = albums.clone();
            server
                .library
                .run(move |store| HomeListStore::new(store).save(&kind, &saved, now))
                .await?;
            Ok(Some(HomeAlbums {
                albums,
                fetched_at_ms: now,
            }))
        })
        .await
    }

    /// Ask the server for a page of albums of a kind without updating the home list cache.
    pub async fn home_albums_page(
        &self,
        kind: String,
        limit: i32,
        offset: i32,
    ) -> Result<HomeAlbums, CoreError> {
        let server = self.server()?;
        let offline = is_offline(&server);
        let limit = limit.clamp(1, 500);
        let offset = offset.max(0);
        self.on_runtime(async move {
            if kind.is_empty() || offline {
                return Ok(HomeAlbums {
                    albums: Vec::new(),
                    fetched_at_ms: 0,
                });
            }
            let albums = server.subsonic.get_album_list(&kind, limit, offset).await?;
            Ok(HomeAlbums {
                albums,
                fetched_at_ms: wall_clock_ms(),
            })
        })
        .await
    }

    /// Return the cached information about an artist, and the similar artists that the library has.
    /// In offline mode, the similar artists are only the ones that are ready offline.
    /// Nothing is stored for the artist. The view is empty, and `stored.is_stored()` is false.
    pub async fn artist_info(&self, artist_id: String) -> Result<ArtistInfoView, CoreError> {
        let server = self.server()?;
        let offline = is_offline(&server);
        self.on_runtime(async move {
            server
                .library
                .run(move |store| read_artist_view(store, &artist_id, offline))
                .await
        })
        .await
    }

    /// Clear all cached artist information rows so subsequent refreshes re-fetch using the current metadata settings.
    pub async fn clear_artist_info_cache(&self) -> Result<(), CoreError> {
        let server = self.server()?;
        self.on_runtime(async move {
            server
                .library
                .run(|store| ArtistInfoStore::new(store).clear())
                .await
        })
        .await
    }

    /// Ask the configured metadata providers for the information about an artist. Keep the answer in the cache.
    /// The answer is the view after the write, as the page shows it.
    /// The answer is `None` when no request is needed. That is the case in offline mode.
    /// It is also the case when the cache holds an answer that is younger than `ARTIST_INFO_LIFETIME_MS`.
    pub async fn refresh_artist_info(
        &self,
        artist_id: String,
    ) -> Result<Option<ArtistInfoView>, CoreError> {
        let server = self.server()?;
        let offline = is_offline(&server);
        let private_mode = self.shared_handle().private_mode();
        let config = self.metadata_config();
        self.on_runtime(async move {
            if artist_id.is_empty()
                || offline
                || private_mode
                || config.enabled_providers.is_empty()
            {
                return Ok(None);
            }
            let (stored, artist_name) = {
                let artist_id = artist_id.clone();
                server
                    .library
                    .run(move |store| {
                        let stored = ArtistInfoStore::new(store).load(&artist_id)?;
                        let name = store
                            .artist_by_id(&artist_id)?
                            .map(|artist| artist.name)
                            .unwrap_or_default();
                        Ok((stored, name))
                    })
                    .await?
            };
            let now = wall_clock_ms();
            if stored.is_stored() && now - stored.fetched_at_ms < ARTIST_INFO_LIFETIME_MS {
                return Ok(None);
            }
            let info = if let Some(resolver) = &server.metadata {
                resolver
                    .resolve_artist_info(
                        &artist_id,
                        &artist_name,
                        &config,
                        &server.subsonic,
                        &server.library,
                    )
                    .await?
            } else if config.is_enabled(MetadataProvider::Subsonic) {
                server
                    .subsonic
                    .get_artist_info(&artist_id, ARTIST_INFO_SIMILAR_COUNT)
                    .await?
            } else {
                return Ok(None);
            };
            // The page shows what the cache holds after the write. So an old answer and a new answer show in the same way.
            let view = server
                .library
                .run(move |store| {
                    ArtistInfoStore::new(store).save(&artist_id, &info, now)?;
                    read_artist_view(store, &artist_id, false)
                })
                .await?;
            Ok(Some(view))
        })
        .await
    }

    /// Return the songs with the ids. The places that have bare ids use this, for example a shared queue or a link.
    /// The cache answers first. The server answers for the ids that the cache lacks, with at most 4 calls at the same time.
    /// Empty ids and double ids are left out. Without a server, every id is missing.
    /// The caller keeps the memory of the missing ids.
    pub async fn song_details(&self, ids: Vec<String>) -> Result<SongDetails, CoreError> {
        let mut wanted: Vec<String> = Vec::new();
        for id in ids {
            if !id.is_empty() && !wanted.contains(&id) {
                wanted.push(id);
            }
        }
        let Some(server) = self.current_server() else {
            return Ok(SongDetails {
                found: Vec::new(),
                missing: wanted,
            });
        };
        self.on_runtime(async move {
            let request = wanted.clone();
            let mut known: std::collections::HashMap<String, Song> = server
                .library
                .run(move |store| store.songs_by_ids(&request))
                .await?
                .into_iter()
                .map(|song| (song.id.clone(), song))
                .collect();
            let asked: Vec<String> = wanted
                .iter()
                .filter(|id| !known.contains_key(*id))
                .cloned()
                .collect();
            let answers = fetch_songs(&server.subsonic, asked).await;
            for (id, song) in answers {
                if let Some(song) = song {
                    known.insert(id, song);
                }
            }
            let mut details = SongDetails::default();
            for id in wanted {
                match known.remove(&id) {
                    Some(song) => details.found.push(song),
                    None => details.missing.push(id),
                }
            }
            Ok(details)
        })
        .await
    }

    /// Look up the ids of a shared queue or playlist (C++ `QueueSharing`). The cache answers first.
    /// The server answers for the ids that the cache lacks. At most `SHARE_MAX_LOOKUPS` requests run.
    /// At most `SHARE_MAX_PARALLEL` requests run at the same time.
    /// A request that says "not found" counts as a failure.
    /// After `SHARE_MAX_FAILURES_IN_ROW` such failures in a row, the lookup stops asking. In offline mode, the lookup also stops.
    /// The ids that were not asked are not found. A failure of the connection ends the whole lookup with an error.
    /// Without a server, the call fails.
    pub async fn share_lookup(&self, ids: Vec<String>) -> Result<ShareLookup, CoreError> {
        let mut wanted: Vec<String> = Vec::new();
        for id in ids {
            if !id.is_empty() && !wanted.contains(&id) {
                wanted.push(id);
            }
        }
        let Some(server) = self.current_server() else {
            return Err(CoreError::new(ErrorCode::NoServer, "No server is set up."));
        };
        self.on_runtime(async move {
            let request = wanted.clone();
            let mut known: std::collections::HashMap<String, Song> = server
                .library
                .run(move |store| store.songs_by_ids(&request))
                .await?
                .into_iter()
                .map(|song| (song.id.clone(), song))
                .collect();
            let mut resolved = known.len();
            let pending: Vec<String> = wanted
                .iter()
                .filter(|id| !known.contains_key(*id))
                .cloned()
                .collect();
            let mut limit = pending.len().min(SHARE_MAX_LOOKUPS);
            let mut next = 0usize;
            let mut failures_in_row = 0usize;
            let mut running = futures_util::stream::FuturesUnordered::new();
            loop {
                while running.len() < SHARE_MAX_PARALLEL && next < limit {
                    let id = pending[next].clone();
                    next += 1;
                    let call = server.subsonic.get_song(&id);
                    running.push(async move { (id, call.await) });
                }
                let Some((id, answer)) = running.next().await else {
                    break;
                };
                resolved += 1;
                match answer {
                    Ok(song) => {
                        known.insert(id, song);
                        failures_in_row = 0;
                    }
                    Err(error) if error.kind == flutterplay_types::ErrorKind::Offline => {
                        limit = next;
                    }
                    Err(error) if error.kind == flutterplay_types::ErrorKind::Server => {
                        failures_in_row += 1;
                        if failures_in_row >= SHARE_MAX_FAILURES_IN_ROW {
                            limit = next;
                        }
                    }
                    Err(error) => {
                        return Err(CoreError::new(ErrorCode::Api(error.kind), error.detail));
                    }
                }
            }
            let found = wanted.iter().filter_map(|id| known.remove(id)).collect();
            Ok(ShareLookup { found, resolved })
        })
        .await
    }

    /// Search for artists, albums, and songs. Each kind gives at most `RESULTS_PER_KIND` results. An empty text gives an empty result.
    /// Online, the server answers. The songs keep the order of the server.
    /// The caller sorts them with `flutterplay_store::sort_songs` when the sort changes. No new request is needed for that.
    /// In offline mode, the library cache answers. It has only the items that are ready offline.
    /// `song_sort` decides which songs come first.
    pub async fn search(
        &self,
        text: String,
        song_sort: SortSpec,
    ) -> Result<SearchResults, CoreError> {
        self.search_page(text, song_sort, RESULTS_PER_KIND, 0).await
    }

    /// Search for artists, albums, and songs with explicit `limit` and `offset` pagination.
    pub async fn search_page(
        &self,
        text: String,
        song_sort: SortSpec,
        limit: i32,
        offset: i32,
    ) -> Result<SearchResults, CoreError> {
        let server = self.server()?;
        let offline = is_offline(&server);
        let limit = limit.max(1);
        let offset = offset.max(0);
        self.on_runtime(async move {
            let text = text.trim().to_owned();
            if text.is_empty() {
                return Ok(SearchResults::default());
            }
            if !offline {
                return Ok(server
                    .subsonic
                    .search_page(&text, limit, offset)
                    .await?);
            }
            server
                .library
                .run(move |store| {
                    let filter = |entity, sort| LibraryQuery {
                        entity,
                        sort,
                        playable_only: true,
                        text: text.clone(),
                        ..LibraryQuery::default()
                    };
                    Ok(SearchResults {
                        artists: store.fetch_artists(
                            &filter(LibraryEntity::Artist, SortSpec::default()),
                            offset,
                            limit,
                        )?,
                        albums: store.fetch_albums(
                            &filter(LibraryEntity::Album, SortSpec::default()),
                            offset,
                            limit,
                        )?,
                        songs: store.fetch_songs(
                            &filter(LibraryEntity::Song, song_sort),
                            offset,
                            limit,
                        )?,
                    })
                })
                .await
        })
        .await
    }

    /// Read the bookmarks of the user from the server. This is not possible in offline mode.
    pub async fn bookmarks(&self) -> Result<Vec<Bookmark>, CoreError> {
        let server = self.server()?;
        if server
            .offline
            .as_ref()
            .is_none_or(|offline| offline.is_offline())
        {
            return Err(CoreError::new(ErrorCode::Offline, ""));
        }
        self.on_runtime(async move { Ok(server.subsonic.get_bookmarks().await?) })
            .await
    }

    /// Read the internet radio stations from the server. This is not possible in offline mode.
    pub async fn radio_stations(&self) -> Result<Vec<InternetRadioStation>, CoreError> {
        let server = self.server()?;
        if server
            .offline
            .as_ref()
            .is_none_or(|offline| offline.is_offline())
        {
            return Err(CoreError::new(ErrorCode::Offline, ""));
        }
        self.on_runtime(async move { Ok(server.subsonic.get_internet_radio_stations().await?) })
            .await
    }

    /// Return the image data of a cover, as bytes. A size of 0 asks for the original size.
    /// The core keeps the images in a cache directory.
    ///
    /// Supports:
    /// - Synthetic external artist portrait IDs (`ext:artist:<artist_id>`), backed by `ArtistInfoStore::image_url`
    ///   and fetched via an isolated non-Subsonic transport.
    /// - Synthetic Cover Art Archive album IDs (`caa:album:<album_id>`), resolved via MusicBrainz + Cover Art Archive.
    /// - Standard Subsonic cover art IDs, with automatic Cover Art Archive fallback/priority according to `MetadataConfig`.
    pub async fn cover_art(
        &self,
        cover_art_id: String,
        size: i32,
        use_offline_file: bool,
    ) -> Result<Vec<u8>, CoreError> {
        let server = self.server()?;
        let config = self.metadata_config();
        let offline = is_offline(&server);
        self.on_runtime(async move {
            if let Some(artist_id) = cover_art_id.strip_prefix(EXTERNAL_ARTIST_COVER_PREFIX) {
                let artist_id = artist_id.to_owned();
                let data = fetch_external_artist_portrait(
                    &server,
                    &cover_art_id,
                    &artist_id,
                    size,
                    offline,
                )
                .await?;
                return Ok(Arc::unwrap_or_clone(data));
            }
            if let Some(album_id) = cover_art_id.strip_prefix(CAA_ALBUM_COVER_PREFIX) {
                let album_id = album_id.to_owned();
                let data = fetch_caa_album_cover(
                    &server,
                    &cover_art_id,
                    &album_id,
                    size,
                    offline,
                    config.is_enabled(MetadataProvider::CoverArtArchive),
                )
                .await?;
                return Ok(Arc::unwrap_or_clone(data));
            }

            let caa_enabled = config.is_enabled(MetadataProvider::CoverArtArchive);
            let caa_before_subsonic = caa_enabled
                && match (
                    config.active_priority(MetadataProvider::CoverArtArchive),
                    config.active_priority(MetadataProvider::Subsonic),
                ) {
                    (Some(caa), Some(sub)) => caa < sub,
                    (Some(_), None) => true,
                    _ => false,
                };

            if caa_before_subsonic
                && !offline
                && let Some(resolver) = &server.metadata
                && let Some(album) = lookup_album_by_cover_id(&server, &cover_art_id).await
            {
                let caa_key = caa_album_cover_id(&album.id);
                if let Ok(data) = server
                    .covers
                    .request_with(&caa_key, size, false, || async {
                        resolver
                            .fetch_album_cover_from_caa(&album.name, &album.artist_name, size)
                            .await
                            .ok_or_else(|| {
                                ApiError::new(
                                    ErrorKind::Server,
                                    "Cover Art Archive has no cover for this album.",
                                    404,
                                )
                            })
                    })
                    .await
                {
                    return Ok(Arc::unwrap_or_clone(data));
                }
            }

            match server
                .covers
                .request(&cover_art_id, size, use_offline_file)
                .await
            {
                Ok(data) => Ok(Arc::unwrap_or_clone(data)),
                Err(subsonic_err) => {
                    if caa_enabled
                        && !offline
                        && let Some(resolver) = &server.metadata
                        && let Some(album) = lookup_album_by_cover_id(&server, &cover_art_id).await
                        && let Ok(data) = server
                            .covers
                            .request_with(&cover_art_id, size, false, || async {
                                resolver
                                    .fetch_album_cover_from_caa(
                                        &album.name,
                                        &album.artist_name,
                                        size,
                                    )
                                    .await
                                    .ok_or_else(|| subsonic_err.clone())
                            })
                            .await
                    {
                        return Ok(Arc::unwrap_or_clone(data));
                    }
                    Err(subsonic_err.into())
                }
            }
        })
        .await
    }

    /// Fetch and cache an artist's external portrait image (`ArtistInfo.image_url`) via an isolated transport.
    pub async fn artist_portrait(
        &self,
        artist_id: String,
        size: i32,
    ) -> Result<Vec<u8>, CoreError> {
        self.cover_art(external_artist_cover_id(&artist_id), size, false)
            .await
    }

    /// Fetch and cache album cover art by album ID, honoring `MetadataConfig` for Subsonic vs Cover Art Archive
    /// (including albums that have no Subsonic `cover_art_id`).
    pub async fn album_cover_art(
        &self,
        album_id: String,
        size: i32,
        use_offline_file: bool,
    ) -> Result<Vec<u8>, CoreError> {
        let server = self.server()?;
        let config = self.metadata_config();
        let offline = is_offline(&server);
        let album = self
            .on_runtime({
                let server = Arc::clone(&server);
                let album_id = album_id.clone();
                async move {
                    server
                        .library
                        .run(move |store| store.album_by_id(&album_id))
                        .await
                }
            })
            .await?;

        let Some(album) = album else {
            return Err(CoreError::new(
                ErrorCode::Api(ErrorKind::Server),
                "Album not found in library.",
            ));
        };

        let caa_enabled = config.is_enabled(MetadataProvider::CoverArtArchive);
        let subsonic_enabled = config.is_enabled(MetadataProvider::Subsonic);
        let caa_before_subsonic = caa_enabled
            && match (
                config.active_priority(MetadataProvider::CoverArtArchive),
                config.active_priority(MetadataProvider::Subsonic),
            ) {
                (Some(caa), Some(sub)) => caa < sub,
                (Some(_), None) => true,
                _ => false,
            };

        if caa_before_subsonic
            && !offline
            && let Ok(bytes) = self
                .cover_art(caa_album_cover_id(&album.id), size, false)
                .await
        {
            return Ok(bytes);
        }

        if subsonic_enabled && !album.cover_art_id.is_empty() {
            match self
                .cover_art(album.cover_art_id.clone(), size, use_offline_file)
                .await
            {
                Ok(bytes) => return Ok(bytes),
                Err(_) if caa_enabled && !offline => {}
                Err(err) => return Err(err),
            }
        }

        if caa_enabled {
            return self
                .cover_art(caa_album_cover_id(&album.id), size, false)
                .await;
        }

        Err(CoreError::new(
            ErrorCode::Api(ErrorKind::Server),
            "There is no cover art available for this album.",
        ))
    }

    /// Return the address of a cover on the server, for a size in pixels. A size of 0 asks for the original size.
    /// Return `None` without a server. Each call makes a new login salt, so two calls give two different addresses for the same cover.
    /// The address holds the login token. The caller gives it to an image loader and nowhere else: it shall not log it.
    pub fn cover_url(&self, cover_art_id: &str, size: i32) -> Option<String> {
        let server = self.current_server()?;
        if is_offline(&server) {
            return None;
        }
        server
            .subsonic
            .cover_art_url(cover_art_id, size)
            .ok()
            .map(String::from)
    }

    /// Return the path of a file that has the cover now: the offline file, or else the cache file for the size.
    /// Return `None` when there is none. The call asks the disk.
    /// Return the path of the cache file of a cover for a size. This is the file that `cover_art_file` finds. Return `None` without a server.
    pub fn cover_cache_path(&self, cover_art_id: &str, size: i32) -> Option<String> {
        let server = self.current_server()?;
        Some(
            server
                .covers
                .cache_path(cover_art_id, size)
                .display()
                .to_string(),
        )
    }

    /// Resolve a song, album, or playlist from the library cache into signed download targets.
    /// Platforms such as Android can stream these targets directly into `MediaStore.Downloads`.
    pub async fn export_targets(
        &self,
        kind: flutterplay_offline::PinKind,
        item_id: String,
    ) -> Result<Vec<crate::export::ExportTarget>, CoreError> {
        let server = self.server()?;
        self.on_runtime(async move {
            let api = Arc::clone(&server.subsonic);
            server
                .library
                .run(move |store| {
                    Ok(crate::export::build_export_targets(
                        store, &api, kind, &item_id,
                    ))
                })
                .await?
        })
        .await
    }

    pub async fn cover_art_file(&self, cover_art_id: String, size: i32) -> Option<String> {
        let server = self.current_server()?;
        self.on_runtime(async move {
            let path = tokio::task::spawn_blocking(move || {
                server.covers.existing_file(&cover_art_id, size)
            })
            .await
            .ok()
            .flatten();
            Ok(path.map(|path| path.display().to_string()))
        })
        .await
        .ok()
        .flatten()
    }

    /// Return the path of the offline file of a cover. Return `None` when the offline cache holds no file.
    /// `cover_art` reads that file first. The call asks the disk.
    pub async fn cover_art_offline_file(&self, cover_art_id: String) -> Option<String> {
        let server = self.current_server()?;
        self.on_runtime(async move {
            let path =
                tokio::task::spawn_blocking(move || server.covers.offline_file(&cover_art_id))
                    .await
                    .ok()
                    .flatten();
            Ok(path.map(|path| path.display().to_string()))
        })
        .await
        .ok()
        .flatten()
    }

    /// Resolve and verify the public Cover Art Archive `front-500` URL for `(album_name, artist_name)`.
    /// Returns `None` in private mode, while offline, or when no front cover exists.
    pub async fn resolve_album_cover_url(
        &self,
        album_name: String,
        artist_name: String,
    ) -> Option<String> {
        if self.shared_handle().private_mode() {
            return None;
        }
        let server = self.current_server()?;
        if is_offline(&server) {
            return None;
        }
        let resolver = server.metadata.as_ref()?.clone();
        self.on_runtime(async move {
            Ok(resolver
                .resolve_album_cover_url(&album_name, &artist_name)
                .await)
        })
        .await
        .ok()
        .flatten()
    }

    async fn page<T: Send + 'static>(
        &self,
        entity: LibraryEntity,
        mut query: LibraryQuery,
        page: PageRequest,
        fetch: Fetch<T>,
    ) -> Result<Page<T>, CoreError> {
        let server = self.server()?;
        query.entity = entity;
        self.on_runtime(async move {
            server
                .library
                .run(move |store| {
                    let items = fetch(store, &query, page.offset, page.limit)?;
                    Ok(Page {
                        items,
                        total_count: store.count(&query)?,
                    })
                })
                .await
        })
        .await
    }

    fn server(&self) -> Result<Arc<ServerHandles>, CoreError> {
        self.current_server()
            .ok_or_else(|| CoreError::new(ErrorCode::NoServer, "No server is set up."))
    }

    pub(crate) async fn on_runtime<R: Send + 'static>(
        &self,
        task: impl Future<Output = Result<R, CoreError>> + Send + 'static,
    ) -> Result<R, CoreError> {
        self.runtime_handle()
            .spawn(task)
            .await
            .map_err(|error| CoreError::new(ErrorCode::TaskFailed, error.to_string()))?
    }
}

/// How long a cached list of the Home page stays current. The plays change while the user listens. New albums come with a scan.
/// The random list changes only when the user asks.
pub fn home_list_lifetime_ms(kind: &str) -> i64 {
    const MINUTE: i64 = 60_000;
    match kind {
        "random" => 30 * MINUTE,
        "newest" => 5 * MINUTE,
        _ => MINUTE,
    }
}

fn is_offline(server: &ServerHandles) -> bool {
    server
        .offline
        .as_ref()
        .is_some_and(|offline| offline.is_offline())
}

fn api_error_to_core(err: ApiError) -> CoreError {
    if err.kind == ErrorKind::Server && err.code == 70 {
        CoreError::not_found(err.detail)
    } else {
        CoreError::from(err)
    }
}

/// The time now in milliseconds since 1 January 1970.
fn wall_clock_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

/// The cached list, and in offline mode only the albums that are ready offline.
fn read_home_list(store: &mut LibraryStore, kind: &str, offline: bool) -> StoreResult<HomeAlbums> {
    let mut list = HomeListStore::new(store).load(kind)?;
    if offline && !list.albums.is_empty() {
        let query = LibraryQuery {
            entity: LibraryEntity::Album,
            playable_only: true,
            ..LibraryQuery::default()
        };
        let ready: std::collections::HashSet<String> = store
            .fetch_albums(&query, 0, i32::MAX)?
            .into_iter()
            .map(|album| album.id)
            .collect();
        list.albums.retain(|album| ready.contains(&album.id));
    }
    Ok(HomeAlbums {
        albums: list.albums,
        fetched_at_ms: list.fetched_at_ms,
    })
}

/// Return the stored answer for an artist, and the similar artists of the library.
/// A similar artist that the library does not have is left out.
fn read_artist_view(
    store: &mut LibraryStore,
    artist_id: &str,
    offline: bool,
) -> StoreResult<ArtistInfoView> {
    let stored = ArtistInfoStore::new(store).load(artist_id)?;
    let mut similar_artists = Vec::new();
    for id in &stored.similar_ids {
        if id == artist_id {
            continue;
        }
        let query = LibraryQuery {
            entity: LibraryEntity::Artist,
            artist_id: id.clone(),
            playable_only: offline,
            ..LibraryQuery::default()
        };
        similar_artists.extend(store.fetch_artists(&query, 0, 1)?);
    }
    Ok(ArtistInfoView {
        stored,
        similar_artists,
    })
}

/// The most server requests of one share lookup (`Core::share_lookup`), matching `QueueCode::MAX_SONGS`.
pub const SHARE_MAX_LOOKUPS: usize = 5000;
/// The most server requests of one share lookup that run at the same time.
pub const SHARE_MAX_PARALLEL: usize = 6;
/// The number of answers in a row that say "not found" (an API error) after which a share lookup stops asking.
pub const SHARE_MAX_FAILURES_IN_ROW: usize = 20;

/// Ask the server for each song id. At most `MAX_PARALLEL_SONG_REQUESTS` calls run at the same time.
/// Each id returns the song. It returns `None` when the server gave no song for it.
pub(crate) async fn fetch_songs(
    subsonic: &SubsonicClient,
    ids: Vec<String>,
) -> Vec<(String, Option<Song>)> {
    futures_util::stream::iter(ids)
        .map(|id| {
            let call = subsonic.get_song(&id);
            async move { (id, call.await.ok()) }
        })
        .buffer_unordered(MAX_PARALLEL_SONG_REQUESTS)
        .collect()
        .await
}

async fn lookup_album_by_cover_id(server: &ServerHandles, cover_art_id: &str) -> Option<Album> {
    let id = cover_art_id.to_owned();
    server
        .library
        .run(move |store| store.album_by_cover_art_id(&id))
        .await
        .ok()
        .flatten()
}

async fn fetch_external_artist_portrait(
    server: &ServerHandles,
    cache_key: &str,
    artist_id: &str,
    size: i32,
    offline: bool,
) -> Result<Arc<Vec<u8>>, CoreError> {
    if artist_id.is_empty() {
        return Err(CoreError::new(
            ErrorCode::Api(ErrorKind::Server),
            "There is no artist id.",
        ));
    }
    let artist_id = artist_id.to_owned();
    let data = server
        .covers
        .request_with(cache_key, size, false, || async move {
            if offline {
                return Err(ApiError::new(
                    ErrorKind::Offline,
                    "The application is in offline mode.",
                    0,
                ));
            }
            let resolver = server.metadata.as_ref().ok_or_else(|| {
                ApiError::new(
                    ErrorKind::Network,
                    "External metadata transport is unavailable.",
                    0,
                )
            })?;
            let stored = server
                .library
                .run(move |store| ArtistInfoStore::new(store).load(&artist_id))
                .await
                .map_err(|err| ApiError::new(ErrorKind::Server, err.detail, 0))?;
            if stored.image_url.is_empty() {
                return Err(ApiError::new(
                    ErrorKind::Server,
                    "No external portrait URL stored for this artist.",
                    404,
                ));
            }
            resolver.fetch_external_image(&stored.image_url).await
        })
        .await?;
    Ok(data)
}

async fn fetch_caa_album_cover(
    server: &ServerHandles,
    cache_key: &str,
    album_id: &str,
    size: i32,
    offline: bool,
    caa_enabled: bool,
) -> Result<Arc<Vec<u8>>, CoreError> {
    if album_id.is_empty() {
        return Err(CoreError::new(
            ErrorCode::Api(ErrorKind::Server),
            "There is no album id.",
        ));
    }
    let album_id = album_id.to_owned();
    let data = server
        .covers
        .request_with(cache_key, size, false, || async move {
            if offline {
                return Err(ApiError::new(
                    ErrorKind::Offline,
                    "The application is in offline mode.",
                    0,
                ));
            }
            if !caa_enabled {
                return Err(ApiError::new(
                    ErrorKind::Server,
                    "Cover Art Archive provider is disabled.",
                    0,
                ));
            }
            let resolver = server.metadata.as_ref().ok_or_else(|| {
                ApiError::new(
                    ErrorKind::Network,
                    "External metadata transport is unavailable.",
                    0,
                )
            })?;
            let album = server
                .library
                .run(move |store| store.album_by_id(&album_id))
                .await
                .map_err(|err| ApiError::new(ErrorKind::Server, err.detail, 0))?
                .ok_or_else(|| {
                    ApiError::new(ErrorKind::Server, "Album not found in library.", 404)
                })?;
            resolver
                .fetch_album_cover_from_caa(&album.name, &album.artist_name, size)
                .await
                .ok_or_else(|| {
                    ApiError::new(
                        ErrorKind::Server,
                        "Cover Art Archive has no cover for this album.",
                        404,
                    )
                })
        })
        .await?;
    Ok(data)
}
