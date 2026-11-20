// SPDX-License-Identifier: GPL-3.0-or-later
//! The pull queries. Each one runs as a task on the core runtime, so the caller can use any executor.

use std::future::Future;
use std::sync::Arc;

use araeplay_store::{
    HomeListStore, LibraryEntity, LibraryQuery, LibraryStore, ListeningStatsReport,
    ListeningStatsStore, PlayHistoryEntry, PlayHistoryStore, SortSpec, StoreResult,
};
use araeplay_types::{
    Album, Artist, Bookmark, Genre, InternetRadioStation, Page, Playlist, SearchResults, Song,
};

use crate::core::{Core, ServerHandles};
use crate::types::{CoreError, ErrorCode, HomeAlbums, PageRequest};

/// The number of albums in a list of the Home page.
pub const HOME_LIST_SIZE: i32 = 20;

/// The most results of each kind that a search asks for.
const RESULTS_PER_KIND: i32 = 30;

type Fetch<T> = fn(&LibraryStore, &LibraryQuery, i32, i32) -> StoreResult<Vec<T>>;

impl Core {
    /// The pins of the offline files, sorted by name. Empty when no server is set up.
    pub async fn pins(&self) -> Vec<araeplay_offline::OfflinePin> {
        match self
            .current_server()
            .and_then(|server| server.downloads.clone())
        {
            Some(downloads) => downloads.pins_async().await,
            None => Vec::new(),
        }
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

    /// All plays of the history in the order of `sort`. A play shows the song of the library cache when the cache has it, and else the
    /// copy that the history made at the play. The sort is as the store takes it: the caller applies `effective_sort` for the context
    /// `History` first (an empty sort is the order by time with the oldest play first).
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

    /// The statistics of the plays between two times (milliseconds since 1 January 1970). A bound of 0 or less means no bound. `limit`
    /// is the length of each top list. The UI makes the bounds, because the period starts at midnight of the local day.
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

    /// The album list of one kind (`recent`, `frequent`, `newest`, `random`) as the cache holds it. In offline mode the list has only
    /// the albums that are ready offline. An empty kind gives an empty list.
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

    /// Ask the server for the list of a kind and keep it in the cache. The answer is `None` when no request is needed: in offline mode,
    /// or when the cached list is younger than the lifetime of the kind and `force` is false. The call does not raise
    /// `Update::LibraryChanged`. The caller shows the answer.
    pub async fn refresh_home_albums(
        &self,
        kind: String,
        force: bool,
    ) -> Result<Option<HomeAlbums>, CoreError> {
        let server = self.server()?;
        let offline = is_offline(&server);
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
            let albums = server
                .subsonic
                .get_album_list(&kind, HOME_LIST_SIZE, 0)
                .await?;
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

    /// Search the server for artists, albums, and songs. An empty text gives an empty result.
    pub async fn search(&self, text: String) -> Result<SearchResults, CoreError> {
        let server = self.server()?;
        self.on_runtime(async move {
            let text = text.trim();
            if text.is_empty() {
                return Ok(SearchResults::default());
            }
            Ok(server.subsonic.search(text, RESULTS_PER_KIND).await?)
        })
        .await
    }

    /// Read the bookmarks of the user from the server. Not possible in offline mode.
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

    /// Read the internet radio stations from the server. Not possible in offline mode.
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

    /// The image data of a cover (the bytes as the server sent them). A size of 0 asks for the original size. The core keeps the images
    /// in a cache directory, and it reads the offline file of the cover first, unless `use_offline_file` is false.
    /// A caller that finds that the offline file is no image asks again with `use_offline_file` false.
    pub async fn cover_art(
        &self,
        cover_art_id: String,
        size: i32,
        use_offline_file: bool,
    ) -> Result<Vec<u8>, CoreError> {
        let server = self.server()?;
        self.on_runtime(async move {
            let data = server
                .covers
                .request(&cover_art_id, size, use_offline_file)
                .await?;
            Ok(Arc::unwrap_or_clone(data))
        })
        .await
    }

    /// The path of a file that has the cover now: the offline file, else the file of the cache for the size. `None` when there is
    /// none. The call asks the disk.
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

/// How long a cached list of the Home page stays current. The plays change while the user listens. New albums come with a scan. The
/// random list changes only when the user asks.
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
