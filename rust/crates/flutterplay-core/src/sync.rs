// SPDX-License-Identifier: GPL-3.0-or-later
//! The library sync (`librarysync.cpp`). It reads the server and writes the cache, one step after the other.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flutterplay_api::{
    NativeClient, NativeListRequest, SubsonicClient, native_parser, native_playlists,
};
use flutterplay_store::HomeListStore;
use flutterplay_types::{ErrorKind, Song};
use futures_util::StreamExt;

use crate::library::LibraryDb;
use crate::types::{CoreError, SyncPhase};

pub(crate) const ALBUM_PAGE_SIZE: i32 = 500;
pub(crate) const SONG_PAGE_SIZE: i32 = 1000;
pub(crate) const PARALLEL_ALBUM_REQUESTS: usize = 4;
const RESCAN_POLL_INTERVAL: Duration = Duration::from_secs(1);
const RESCAN_MAX_POLLS: usize = 60;

const STATE_LAST_SCAN: &str = "last_scan";
const STATE_COMPLETE: &str = "content_complete";
pub(crate) const STATE_SYNCED_AT: &str = "synced_at";

/// What a running sync reports to the actor.
#[derive(Debug)]
pub(crate) enum SyncEvent {
    Phase(SyncPhase),
    Progress {
        done: i32,
        total: i32,
    },
    /// The rows of the cache changed.
    LibraryChanged,
    /// The sync ended without an error. It holds the time of the end.
    Finished {
        synced_at: String,
    },
    Failed(CoreError),
}

pub(crate) struct LibrarySync {
    pub subsonic: Arc<SubsonicClient>,
    pub native: Arc<NativeClient>,
    pub library: Arc<LibraryDb>,
    pub emit: Box<dyn Fn(SyncEvent) + Send + Sync>,
}

/// The time as `QDateTime::toString(Qt::ISODate)` writes it for UTC. The stars of the library use this text.
pub fn now_iso_utc() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64);
    iso_utc(seconds)
}

fn iso_utc(unix_seconds: i64) -> String {
    let days = unix_seconds.div_euclid(86_400);
    let rest = unix_seconds.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (proleptic Gregorian calendar).
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

impl LibrarySync {
    fn phase(&self, phase: SyncPhase) {
        (self.emit)(SyncEvent::Phase(phase));
    }

    fn progress(&self, done: i32, total: i32) {
        (self.emit)(SyncEvent::Progress { done, total });
    }

    fn changed(&self) {
        (self.emit)(SyncEvent::LibraryChanged);
    }

    /// Run the sync and report the end. The task that runs this can be aborted at any await point.
    pub(crate) async fn run(self, force: bool) {
        match self.sync(force).await {
            Ok(synced_at) => (self.emit)(SyncEvent::Finished { synced_at }),
            Err(error) => (self.emit)(SyncEvent::Failed(error)),
        }
    }

    /// Ask the server to scan its library, wait for the scan to finish (if scanning), and then run a forced sync.
    pub(crate) async fn run_rescan(self) {
        self.phase(SyncPhase::Checking);
        if let Ok(status) = self.subsonic.start_scan().await
            && status.scanning
        {
            for _ in 0..RESCAN_MAX_POLLS {
                tokio::time::sleep(RESCAN_POLL_INTERVAL).await;
                match self.subsonic.get_scan_status().await {
                    Ok(next) if !next.scanning => break,
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        }
        self.run(true).await;
    }

    async fn sync(&self, force: bool) -> Result<String, CoreError> {
        self.phase(SyncPhase::Checking);
        let (last_scan, complete, generation) = self
            .library
            .run(|store| {
                Ok((
                    store.sync_state(STATE_LAST_SCAN)?,
                    store.sync_state(STATE_COMPLETE)? == "1",
                    store.next_generation()?,
                ))
            })
            .await?;

        // A Server error only means that the server has no scan state. Any other error ends the sync.
        let scan = match self.subsonic.get_scan_status().await {
            Ok(scan) => Some(scan),
            Err(error) if error.kind == ErrorKind::Server => None,
            Err(error) => return Err(error.into()),
        };
        let scanning = scan.as_ref().is_some_and(|scan| scan.scanning);
        let unchanged = !force
            && complete
            && !scanning
            && scan
                .as_ref()
                .is_some_and(|scan| !scan.last_scan.is_empty() && scan.last_scan == last_scan);
        if !unchanged {
            self.library
                .run(|store| store.set_sync_state(STATE_COMPLETE, "0"))
                .await?;
            self.sync_artists(generation).await?;
            self.sync_albums(generation, !complete).await?;
            self.sync_songs(generation).await?;
            self.sync_genres().await?;
            // If the server was mid-scan when we checked, keep content_complete = "0" so a
            // subsequent refresh does not skip syncing the finished scan.
            let new_scan = if scanning {
                None
            } else {
                Some(scan.map(|scan| scan.last_scan).unwrap_or_default())
            };
            // Expire cached home lists after a forced refresh or a subsequent scan sync so
            // HomeAlbumList fetches fresh rows, while avoiding a double fetch on initial connect.
            let expire_home_lists = complete || force;
            self.library
                .run(move |store| {
                    store.prune(generation)?;
                    if let Some(new_scan) = new_scan {
                        store.set_sync_state(STATE_LAST_SCAN, &new_scan)?;
                        store.set_sync_state(STATE_COMPLETE, "1")?;
                    }
                    if expire_home_lists {
                        HomeListStore::new(store).expire()?;
                    }
                    Ok(())
                })
                .await?;
        }
        self.sync_playlists().await?;
        self.sync_starred().await
    }

    async fn sync_artists(&self, generation: i32) -> Result<(), CoreError> {
        self.phase(SyncPhase::Artists);
        self.progress(0, -1);
        let artists = self.subsonic.get_artists().await?;
        let count = artists.len() as i32;
        self.library
            .run(move |store| store.upsert_artists(&artists, generation))
            .await?;
        self.progress(count, count);
        Ok(())
    }

    async fn sync_albums(&self, generation: i32, notify_progress: bool) -> Result<(), CoreError> {
        self.phase(SyncPhase::Albums);
        let mut offset = 0;
        loop {
            self.progress(offset, -1);
            let albums = self
                .subsonic
                .get_album_list("alphabeticalByName", ALBUM_PAGE_SIZE, offset)
                .await?;
            let received = albums.len() as i32;
            self.library
                .run(move |store| store.upsert_albums(&albums, generation))
                .await?;
            offset += received;
            if received < ALBUM_PAGE_SIZE {
                if notify_progress {
                    self.changed();
                }
                self.progress(offset, offset);
                return Ok(());
            }
        }
    }

    async fn sync_songs(&self, generation: i32) -> Result<(), CoreError> {
        self.phase(SyncPhase::Songs);
        self.progress(0, -1);
        if self.sync_songs_native(generation).await? {
            self.library
                .run(|store| store.fill_song_cover_art_from_albums())
                .await?;
        } else {
            self.sync_songs_per_album(generation).await?;
        }
        Ok(())
    }

    /// Read the songs through the native API. The result is false when the native API cannot give a complete list.
    /// The native API is not a stable public API, so the caller then uses the OpenSubsonic API.
    async fn sync_songs_native(&self, generation: i32) -> Result<bool, CoreError> {
        let mut start = 0;
        let mut total = -1;
        let mut received = 0;
        loop {
            let request = NativeListRequest {
                resource: "song".to_owned(),
                start,
                end: start + SONG_PAGE_SIZE,
                sort: "id".to_owned(),
                // Without this filter, the server also lists the records of files that have gone from the disk.
                filters: vec![("missing".to_owned(), "false".to_owned())],
                ..NativeListRequest::default()
            };
            let Ok(page) = self.native.list(&request).await else {
                return Ok(false);
            };
            if start == 0 {
                total = page.total_count;
            }
            received += page.items.len() as i32;
            // The filter removes the missing rows. Skip them anyway.
            let songs: Vec<Song> = page
                .items
                .iter()
                .filter_map(|value| value.as_object())
                .filter(|object| {
                    !object
                        .get("missing")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                })
                .map(native_parser::parse_song)
                .collect();
            let last_page =
                page.items.len() < SONG_PAGE_SIZE as usize || (total >= 0 && received >= total);
            self.library
                .run(move |store| store.upsert_songs(&songs, generation))
                .await?;
            self.progress(received, total);
            if !last_page {
                start += SONG_PAGE_SIZE;
                continue;
            }
            // The pages do not match the total. Rows can be missing, so the caller reads the songs again the safe way.
            return Ok(total < 0 || received == total);
        }
    }

    async fn sync_songs_per_album(&self, generation: i32) -> Result<(), CoreError> {
        let ids = self.library.run(|store| store.album_ids()).await?;
        let total = ids.len() as i32;
        self.progress(0, total);
        let mut details = futures_util::stream::iter(ids)
            .map(|id| {
                let request = self.subsonic.get_album(&id);
                async move { (id, request.await) }
            })
            .buffer_unordered(PARALLEL_ALBUM_REQUESTS);
        let mut done = 0;
        while let Some((album_id, result)) = details.next().await {
            let detail = result?;
            let mut songs = detail.songs;
            for song in &mut songs {
                if song.album_id.is_empty() {
                    song.album_id.clone_from(&album_id);
                }
                if song.cover_art_id.is_empty() {
                    song.cover_art_id.clone_from(&detail.album.cover_art_id);
                }
            }
            self.library
                .run(move |store| store.upsert_songs(&songs, generation))
                .await?;
            done += 1;
            self.progress(done, total);
        }
        Ok(())
    }

    async fn sync_genres(&self) -> Result<(), CoreError> {
        self.phase(SyncPhase::Genres);
        let genres = self.subsonic.get_genres().await?;
        self.library
            .run(move |store| store.replace_genres(&genres))
            .await
    }

    async fn sync_playlists(&self) -> Result<(), CoreError> {
        self.phase(SyncPhase::Playlists);
        self.progress(0, -1);
        let mut playlists = self.subsonic.get_playlists().await?;
        if let Ok(native_list) = native_playlists::list_playlists(&self.native).await {
            let native_by_id: HashMap<String, native_playlists::NativePlaylist> = native_list
                .into_iter()
                .map(|item| (item.id.clone(), item))
                .collect();
            for playlist in &mut playlists {
                if let Some(native) = native_by_id.get(&playlist.id) {
                    playlist.is_smart = native.is_smart();
                    playlist.comment = native.comment.clone();
                    playlist.rules_json = native.rules_json();
                }
            }
        }
        let ids: Vec<String> = playlists
            .iter()
            .map(|playlist| playlist.id.clone())
            .collect();
        self.library
            .run(move |store| store.replace_playlists(&playlists))
            .await?;
        for playlist_id in ids {
            let detail = self.subsonic.get_playlist(&playlist_id).await?;
            let song_ids: Vec<String> = detail.songs.into_iter().map(|song| song.id).collect();
            self.library
                .run(move |store| store.set_playlist_songs(&playlist_id, &song_ids))
                .await?;
        }
        Ok(())
    }

    async fn sync_starred(&self) -> Result<String, CoreError> {
        self.phase(SyncPhase::Starred);
        let starred = self.subsonic.get_starred().await?;
        let synced_at = now_iso_utc();
        let stored = synced_at.clone();
        self.library
            .run(move |store| {
                store.replace_starred(&starred)?;
                store.set_sync_state(STATE_SYNCED_AT, &stored)
            })
            .await?;
        Ok(synced_at)
    }
}

#[cfg(test)]
mod tests {
    use super::iso_utc;

    #[test]
    fn iso_text_matches_the_qt_format() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(951_782_400 + 86_399), "2000-02-29T23:59:59Z");
        assert_eq!(iso_utc(1_795_167_296), "2026-11-20T09:34:56Z");
    }
}
