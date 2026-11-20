// SPDX-License-Identifier: GPL-3.0-or-later
//! The pull queries. Each one runs as a task on the core runtime, so the caller can use any executor.

use std::future::Future;
use std::sync::Arc;

use araeplay_store::{
    LibraryEntity, LibraryQuery, LibraryStore, PlayHistoryEntry, PlayHistoryStore, SortSpec,
    StoreResult,
};
use araeplay_types::{
    Album, Artist, Bookmark, Genre, InternetRadioStation, Page, Playlist, SearchResults, Song,
};

use crate::core::{Core, ServerHandles};
use crate::types::{CoreError, ErrorCode, PageRequest};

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
