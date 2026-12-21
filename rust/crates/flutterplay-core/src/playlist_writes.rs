//! The writes of the playlists on the server. Each write is followed by the cache write for the answer.
//! It matches the C++ class `Playlists` and its calls.
//!
//! Each function makes one call to the server. Then it writes the library cache. Then it returns its `PlaylistAnswer`.
//! The core sends the answer. The events are in order. A failure of a second call comes before the event of the first call.
//! `touched` is true when the cache changed. So the lists read the cache again before the events.
//!
//! The rules of the object are not here. These are the owner of a playlist, the texts, and the fallback names. The core only makes the calls.

use std::sync::Arc;

use flutterplay_api::{NativeClient, SubsonicClient, native_playlists};
use flutterplay_store::{LibraryStore, StoreResult};
use flutterplay_types::{ErrorKind, Playlist};

use crate::library::LibraryDb;
use crate::types::{CoreError, ErrorCode, PlaylistEvent};

/// The answer of a playlist write: the events in order, and whether the cache changed.
#[derive(Debug, Default)]
pub(crate) struct PlaylistAnswer {
    pub(crate) touched: bool,
    pub(crate) events: Vec<Result<PlaylistEvent, CoreError>>,
}

impl PlaylistAnswer {
    fn failed(error: impl Into<CoreError>) -> Self {
        Self {
            touched: false,
            events: vec![Err(error.into())],
        }
    }

    fn done(event: PlaylistEvent) -> Self {
        Self {
            touched: true,
            events: vec![Ok(event)],
        }
    }
}

/// What a playlist write needs: the client and the cache.
pub(crate) struct Writer {
    pub(crate) client: Arc<SubsonicClient>,
    pub(crate) library: Option<Arc<LibraryDb>>,
}

impl Writer {
    /// Run one job on the cache. Return `None` when the core has no cache or the job failed.
    async fn write<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut LibraryStore) -> StoreResult<R> + Send + 'static,
    ) -> Option<R> {
        self.library.as_ref()?.run(job).await.ok()
    }

    async fn is_smart_playlist(&self, id: &str) -> bool {
        let Some(library) = &self.library else {
            return false;
        };
        let id = id.to_owned();
        library
            .run(move |store| Ok(store.playlist_by_id(&id)?.is_some_and(|p| p.is_smart)))
            .await
            .unwrap_or(false)
    }
}

fn smart_playlist_track_error() -> CoreError {
    CoreError::new(
        ErrorCode::Api(ErrorKind::Server),
        "Cannot edit tracks of a smart playlist.",
    )
}

/// Create a playlist with the songs. A second call makes it public when the server did not, which is the C++ order.
pub(crate) async fn create(
    writer: Writer,
    user_name: String,
    name: String,
    public: bool,
    song_ids: Vec<String>,
) -> PlaylistAnswer {
    let detail = match writer.client.create_playlist(&name, &song_ids).await {
        Ok(detail) => detail,
        Err(error) => return PlaylistAnswer::failed(error),
    };
    let mut created: Playlist = detail.playlist;
    if created.id.is_empty() {
        // The server gave no id: the caller reads the playlists again and shows the text.
        return PlaylistAnswer {
            touched: false,
            events: vec![Ok(PlaylistEvent::Created {
                id: String::new(),
                name,
            })],
        };
    }
    let mut events = Vec::new();
    created.name = name.clone();
    created.owner = user_name;
    if public && !created.is_public {
        let no_songs: &[String] = &[];
        match writer
            .client
            .update_playlist(&created.id, None, Some(true), no_songs, &[])
            .await
        {
            Ok(()) => created.is_public = true,
            Err(error) => events.push(Err(CoreError::from(error))),
        }
    }
    let id = created.id.clone();
    writer
        .write(move |store| {
            Ok(store.upsert_playlist(&created).is_ok()
                && store.set_playlist_songs(&created.id, &song_ids).is_ok())
        })
        .await;
    events.push(Ok(PlaylistEvent::Created { id, name }));
    PlaylistAnswer {
        touched: true,
        events,
    }
}

/// Rename a playlist on the server and in the cache.
pub(crate) async fn rename(writer: Writer, id: String, name: String) -> PlaylistAnswer {
    let no_songs: &[String] = &[];
    if let Err(error) = writer
        .client
        .update_playlist(&id, Some(&name), None, no_songs, &[])
        .await
    {
        return PlaylistAnswer::failed(error);
    }
    let event = PlaylistEvent::Renamed {
        id: id.clone(),
        name: name.clone(),
    };
    writer
        .write(move |store| {
            let Some(mut row) = store.playlist_by_id(&id)? else {
                return Ok(false);
            };
            row.name = name;
            Ok(store.upsert_playlist(&row).is_ok())
        })
        .await;
    PlaylistAnswer::done(event)
}

/// Make a playlist public or private on the server and in the cache.
pub(crate) async fn set_public(writer: Writer, id: String, public: bool) -> PlaylistAnswer {
    let no_songs: &[String] = &[];
    if let Err(error) = writer
        .client
        .update_playlist(&id, None, Some(public), no_songs, &[])
        .await
    {
        return PlaylistAnswer::failed(error);
    }
    let event = PlaylistEvent::Visibility {
        id: id.clone(),
        public,
    };
    writer
        .write(move |store| {
            let Some(mut row) = store.playlist_by_id(&id)? else {
                return Ok(false);
            };
            row.is_public = public;
            Ok(store.upsert_playlist(&row).is_ok())
        })
        .await;
    PlaylistAnswer::done(event)
}

/// Add songs at the end of a playlist. The name of the event is the stored name. It is empty when the cache has none.
pub(crate) async fn add_songs(writer: Writer, id: String, song_ids: Vec<String>) -> PlaylistAnswer {
    if writer.is_smart_playlist(&id).await {
        return PlaylistAnswer::failed(smart_playlist_track_error());
    }
    if let Err(error) = writer
        .client
        .update_playlist(&id, None, None, &song_ids, &[])
        .await
    {
        return PlaylistAnswer::failed(error);
    }
    let count = song_ids.len();
    let event_id = id.clone();
    let name = writer
        .write(move |store| {
            let mut ids = store.playlist_song_ids(&id)?;
            ids.extend(song_ids);
            store.set_playlist_songs(&id, &ids)?;
            Ok(store
                .playlist_by_id(&id)?
                .map(|row| row.name)
                .unwrap_or_default())
        })
        .await
        .unwrap_or_default();
    PlaylistAnswer::done(PlaylistEvent::SongsAdded {
        id: event_id,
        name,
        count,
    })
}

/// Remove the song at a row of a playlist.
pub(crate) async fn remove_at(writer: Writer, id: String, row: usize) -> PlaylistAnswer {
    if writer.is_smart_playlist(&id).await {
        return PlaylistAnswer::failed(smart_playlist_track_error());
    }
    let removed: &[i32] = &[i32::try_from(row).unwrap_or(i32::MAX)];
    let no_songs: &[String] = &[];
    if let Err(error) = writer
        .client
        .update_playlist(&id, None, None, no_songs, removed)
        .await
    {
        return PlaylistAnswer::failed(error);
    }
    let event_id = id.clone();
    let name = writer
        .write(move |store| {
            let mut ids = store.playlist_song_ids(&id)?;
            if row < ids.len() {
                ids.remove(row);
                store.set_playlist_songs(&id, &ids)?;
            }
            Ok(store
                .playlist_by_id(&id)?
                .map(|stored| stored.name)
                .unwrap_or_default())
        })
        .await
        .unwrap_or_default();
    PlaylistAnswer::done(PlaylistEvent::SongRemoved { id: event_id, name })
}

/// Move a song in a playlist on the server and then in the local cache.
/// A failure leaves the local cache unchanged and returns the error.
/// No event is sent for a move that works.
pub(crate) async fn move_song(
    writer: Writer,
    id: String,
    from: usize,
    to: usize,
) -> PlaylistAnswer {
    if writer.is_smart_playlist(&id).await {
        return PlaylistAnswer::failed(smart_playlist_track_error());
    }
    let planned = writer
        .write(move |store| {
            let mut ids = store.playlist_song_ids(&id)?;
            if from >= ids.len() || to >= ids.len() || from == to {
                return Ok((id, Vec::new()));
            }
            let song = ids.remove(from);
            ids.insert(to, song);
            Ok((id, ids))
        })
        .await;
    let Some((id, ids)) = planned.filter(|(_, ids)| !ids.is_empty()) else {
        return PlaylistAnswer::default();
    };
    if let Err(error) = writer.client.replace_playlist_songs(&id, &ids).await {
        return PlaylistAnswer::failed(error);
    }
    let id_for_cache = id;
    writer
        .write(move |store| store.set_playlist_songs(&id_for_cache, &ids))
        .await;
    PlaylistAnswer {
        touched: true,
        events: Vec::new(),
    }
}

/// Delete a playlist on the server and in the cache. The event has the stored name. It is empty when the cache has none.
pub(crate) async fn delete(writer: Writer, id: String) -> PlaylistAnswer {
    if let Err(error) = writer.client.delete_playlist(&id).await {
        return PlaylistAnswer::failed(error);
    }
    let event_id = id.clone();
    let name = writer
        .write(move |store| {
            let name = store
                .playlist_by_id(&id)?
                .map(|row| row.name)
                .unwrap_or_default();
            store.delete_playlist(&id)?;
            Ok(name)
        })
        .await
        .unwrap_or_default();
    PlaylistAnswer::done(PlaylistEvent::Deleted { id: event_id, name })
}

/// Create a smart playlist via the Navidrome native API, refresh its evaluated songs via Subsonic if available, and store locally.
pub(crate) async fn create_smart_playlist(
    writer: Writer,
    native: Arc<NativeClient>,
    user_name: String,
    name: String,
    comment: String,
    is_public: bool,
    rules_json: String,
) -> PlaylistAnswer {
    let rules = match native_playlists::validate_smart_playlist_rules(&rules_json) {
        Ok(rules) => rules,
        Err(error) => return PlaylistAnswer::failed(error),
    };
    let native_playlist = match native_playlists::create_smart_playlist(
        &native, &name, &comment, is_public, &rules,
    )
    .await
    {
        Ok(playlist) => playlist,
        Err(error) => return PlaylistAnswer::failed(error),
    };
    let mut created = native_playlist.to_playlist();
    if created.owner.is_empty() {
        created.owner = user_name;
    }
    if created.name.is_empty() {
        created.name = name.clone();
    }
    created.is_smart = true;
    if created.rules_json.is_empty() {
        created.rules_json = serde_json::to_string(&rules).unwrap_or(rules_json);
    }
    let id = created.id.clone();
    let event_name = created.name.clone();
    let song_ids: Option<Vec<String>> = if !id.is_empty() {
        writer
            .client
            .get_playlist(&id)
            .await
            .ok()
            .map(|detail| detail.songs.into_iter().map(|song| song.id).collect())
    } else {
        None
    };
    if !id.is_empty() {
        writer
            .write(move |store| {
                store.upsert_playlist(&created)?;
                if let Some(ids) = song_ids {
                    store.set_playlist_songs(&created.id, &ids)?;
                }
                Ok(())
            })
            .await;
    }
    PlaylistAnswer::done(PlaylistEvent::Created {
        id,
        name: event_name,
    })
}

/// Update a smart playlist via the Navidrome native API, refresh its evaluated songs via Subsonic if available, and store locally.
pub(crate) async fn update_smart_playlist(
    writer: Writer,
    native: Arc<NativeClient>,
    id: String,
    name: String,
    comment: String,
    is_public: bool,
    rules_json: String,
) -> PlaylistAnswer {
    let rules = match native_playlists::validate_smart_playlist_rules(&rules_json) {
        Ok(rules) => rules,
        Err(error) => return PlaylistAnswer::failed(error),
    };
    let native_playlist = match native_playlists::update_smart_playlist(
        &native, &id, &name, &comment, is_public, &rules,
    )
    .await
    {
        Ok(playlist) => playlist,
        Err(error) => return PlaylistAnswer::failed(error),
    };
    let mut updated = native_playlist.to_playlist();
    if updated.id.is_empty() {
        updated.id = id.clone();
    }
    if updated.name.is_empty() {
        updated.name = name.clone();
    }
    updated.is_smart = true;
    if updated.rules_json.is_empty() {
        updated.rules_json = serde_json::to_string(&rules).unwrap_or(rules_json);
    }
    let event_name = updated.name.clone();
    let song_ids: Option<Vec<String>> = writer
        .client
        .get_playlist(&id)
        .await
        .ok()
        .map(|detail| detail.songs.into_iter().map(|song| song.id).collect());
    writer
        .write(move |store| {
            store.upsert_playlist(&updated)?;
            if let Some(ids) = song_ids {
                store.set_playlist_songs(&updated.id, &ids)?;
            }
            Ok(())
        })
        .await;
    PlaylistAnswer::done(PlaylistEvent::SmartUpdated {
        id,
        name: event_name,
    })
}
