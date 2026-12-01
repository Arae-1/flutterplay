// SPDX-License-Identifier: GPL-3.0-or-later
//! Cover art. This module has the bytes of an image from the server, and the cache directory that keeps them.
//! It matches `CoverArtCache` of the C++ code.
//!
//! The cache has one file for each pair of cover art id and size. The file holds the image as the server sent it.
//! The cache does not limit the size of the directory.
//! Offline covers: an offline file of the cache can hold a cover. That file is the cover at one size, and it serves every size.
//! It comes before the cache directory and before the server. So a cover that it has causes no request.
//! A file that is missing or empty counts as no file.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use flutterplay_api::{ApiTransport, Gate, HttpRequest, SubsonicClient};
use flutterplay_offline::OfflineLocalFiles;
use flutterplay_types::{ApiError, ApiResult, ErrorKind};
use sha1::{Digest, Sha1};
use tokio::sync::oneshot;

type Waiter = oneshot::Sender<ApiResult<Arc<Vec<u8>>>>;

pub(crate) struct CoverArtCache {
    client: Arc<SubsonicClient>,
    transport: Arc<ApiTransport>,
    directory: PathBuf,
    offline: Option<Arc<OfflineLocalFiles>>,
    /// The callers that wait for a download, by file key. A key that has a download has an entry.
    waiting: Mutex<HashMap<PathBuf, Vec<Waiter>>>,
    /// Make each temporary file name different.
    writes: AtomicU64,
}

impl CoverArtCache {
    pub(crate) fn new(
        client: Arc<SubsonicClient>,
        transport: Arc<ApiTransport>,
        directory: PathBuf,
        offline: Option<Arc<OfflineLocalFiles>>,
    ) -> Self {
        Self {
            client,
            transport,
            directory,
            offline,
            waiting: Mutex::default(),
            writes: AtomicU64::new(0),
        }
    }

    /// The path of the cache file for an id and a size. The id comes from the server.
    /// A hash ensures that the id cannot name a path outside the cache directory.
    pub(crate) fn cache_path(&self, cover_art_id: &str, size: i32) -> PathBuf {
        let mut name = String::new();
        for byte in Sha1::digest(cover_art_id.as_bytes()) {
            let _ = write!(name, "{byte:02x}");
        }
        self.directory.join(format!("{name}_{size}"))
    }

    /// The path of the offline file of a cover when it exists and is not empty. It checks the disk.
    pub(crate) fn offline_file(&self, cover_art_id: &str) -> Option<PathBuf> {
        if cover_art_id.is_empty() {
            return None;
        }
        let path = self.offline.as_ref()?.cover_path(cover_art_id);
        (!path.is_empty() && is_filled_file(Path::new(&path))).then(|| PathBuf::from(path))
    }

    /// The path of a file that has the cover now. It is the offline file, or else the cache file for the size.
    pub(crate) fn existing_file(&self, cover_art_id: &str, size: i32) -> Option<PathBuf> {
        self.offline_file(cover_art_id).or_else(|| {
            let path = self.cache_path(cover_art_id, size);
            is_filled_file(&path).then_some(path)
        })
    }

    /// Return the image data for a cover art id. A size of zero asks for the original size.
    /// Requests for the same id and size at the same time share one download.
    /// When `use_offline_file` is `false`, the offline file is not used.
    /// A caller that finds that the file is not an image asks again with `use_offline_file` set to `false`.
    ///
    /// The function reads files and waits for the network. Call it on a runtime.
    /// Run the call as a task. A caller that stops waiting does not stop the download. Other callers can still wait for it.
    pub(crate) async fn request(
        self: &Arc<Self>,
        cover_art_id: &str,
        size: i32,
        use_offline_file: bool,
    ) -> ApiResult<Arc<Vec<u8>>> {
        self.request_with(cover_art_id, size, use_offline_file, || {
            self.download_subsonic(cover_art_id, size)
        })
        .await
    }

    /// Return cached image bytes for `(cover_art_id, size)` if present on disk, or run `fetch`
    /// once (sharing one download across concurrent callers for the same key) and save the bytes on disk.
    pub(crate) async fn request_with<F, Fut>(
        self: &Arc<Self>,
        cover_art_id: &str,
        size: i32,
        use_offline_file: bool,
        fetch: F,
    ) -> ApiResult<Arc<Vec<u8>>>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = ApiResult<Vec<u8>>>,
    {
        if cover_art_id.is_empty() {
            // An album or a song can have no cover art. The server answers a request with an empty id with an error.
            return Err(ApiError::new(
                ErrorKind::Server,
                "There is no cover art id.",
                0,
            ));
        }
        let key = self.cache_path(cover_art_id, size);
        // The offline file first, and then the file of the cache.
        let offline = if use_offline_file {
            self.offline_file(cover_art_id)
        } else {
            None
        };
        let files: Vec<PathBuf> = offline.into_iter().chain([key.clone()]).collect();
        let read = tokio::task::spawn_blocking(move || {
            files
                .iter()
                .find_map(|path| std::fs::read(path).ok().filter(|data| !data.is_empty()))
        })
        .await
        .ok()
        .flatten();
        if let Some(data) = read {
            return Ok(Arc::new(data));
        }

        let (sender, receiver) = oneshot::channel();
        let downloading = {
            let mut waiting = self.waiting.lock().unwrap_or_else(|e| e.into_inner());
            let downloading = waiting.contains_key(&key);
            waiting.entry(key.clone()).or_default().push(sender);
            downloading
        };
        if !downloading {
            let result = match fetch().await {
                Ok(bytes) => {
                    let data = Arc::new(bytes);
                    self.store_on_disk(&key, &data).await;
                    Ok(data)
                }
                Err(error) => Err(error),
            };
            let waiters = self
                .waiting
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&key)
                .unwrap_or_default();
            for waiter in waiters {
                let _ = waiter.send(result.clone());
            }
        }
        receiver.await.unwrap_or_else(|_| {
            Err(ApiError::new(
                ErrorKind::Network,
                "The download of the cover ended.",
                0,
            ))
        })
    }

    async fn store_on_disk(&self, key: &Path, data: &Arc<Vec<u8>>) {
        let (path, directory, bytes) =
            (key.to_path_buf(), self.directory.clone(), Arc::clone(data));
        let number = self.writes.fetch_add(1, Ordering::Relaxed);
        // A failed write is not an error of the request. The cache is only a help.
        let _ =
            tokio::task::spawn_blocking(move || save_file(&directory, &path, &bytes, number)).await;
    }

    async fn download_subsonic(&self, cover_art_id: &str, size: i32) -> ApiResult<Vec<u8>> {
        let url = self.client.cover_art_url(cover_art_id, size)?;
        // A cover request does not count as an API request. A slow cover is not a failure of the server.
        let response = self
            .transport
            .fetch(HttpRequest::get(url, None), Gate::Respect)
            .await?;
        // On an error the server answers with a JSON or XML document and the HTTP status 200.
        let content_type = response.header("Content-Type").unwrap_or_default();
        if !content_type.starts_with("image/") || response.body.is_empty() {
            return Err(ApiError::new(
                ErrorKind::Server,
                format!("The server did not send an image ({content_type})."),
                0,
            ));
        }
        Ok(response.body)
    }
}

fn is_filled_file(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
}

/// Write the file with a temporary file and a rename. So a reader never sees part of an image.
fn save_file(directory: &Path, path: &Path, data: &[u8], number: u64) -> std::io::Result<()> {
    std::fs::create_dir_all(directory)?;
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".tmp{}-{number}", std::process::id()));
    let temporary = PathBuf::from(temporary);
    let written = std::fs::write(&temporary, data).and_then(|()| std::fs::rename(&temporary, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use flutterplay_types::ServerProfile;

    use super::*;
    use crate::testing::RecordingTransport;

    const IMAGE: &str = "image bytes";

    struct Fixture {
        cache: Arc<CoverArtCache>,
        transport: Arc<RecordingTransport>,
        api: Arc<ApiTransport>,
        directory: tempfile::TempDir,
    }

    fn fixture(offline: Option<Arc<OfflineLocalFiles>>) -> Fixture {
        let transport = RecordingTransport::ok();
        transport.route_typed("getCoverArt", IMAGE, "image/jpeg");
        let api = ApiTransport::new(transport.clone());
        let client = Arc::new(SubsonicClient::new(
            ServerProfile::new("http://music.example", "user"),
            "password",
            Arc::clone(&api),
        ));
        let directory = tempfile::tempdir().expect("temporary directory");
        let cache = Arc::new(CoverArtCache::new(
            client,
            Arc::clone(&api),
            directory.path().join("covers"),
            offline,
        ));
        Fixture {
            cache,
            transport,
            api,
            directory,
        }
    }

    fn hits(fixture: &Fixture) -> usize {
        fixture.transport.queries_of("getCoverArt").len()
    }

    #[tokio::test]
    async fn a_cover_downloads_once_and_then_comes_from_the_file() {
        let f = fixture(None);
        let first = f.cache.request("al-1", 256, true).await.expect("image");
        assert_eq!(first.as_slice(), IMAGE.as_bytes());
        assert_eq!(hits(&f), 1);
        let path = f.cache.cache_path("al-1", 256);
        assert_eq!(std::fs::read(&path).expect("the file"), IMAGE.as_bytes());
        let second = f.cache.request("al-1", 256, true).await.expect("image");
        assert_eq!(second, first);
        assert_eq!(hits(&f), 1);
        // A new instance of the cache with the same directory keeps the file.
        let again = Arc::new(CoverArtCache::new(
            Arc::clone(&f.cache.client),
            Arc::clone(&f.api),
            f.directory.path().join("covers"),
            None,
        ));
        again.request("al-1", 256, true).await.expect("image");
        assert_eq!(hits(&f), 1);
        // The request holds the id and the size.
        let calls = f.transport.queries_of("getCoverArt");
        assert!(
            calls[0].contains("id=al-1") && calls[0].contains("size=256"),
            "{}",
            calls[0]
        );
    }

    #[tokio::test]
    async fn the_file_name_is_the_hash_of_the_id_and_the_size_and_an_id_cannot_leave_the_directory()
    {
        let f = fixture(None);
        let path = f.cache.cache_path("abc", 64);
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("a9993e364706816aba3e25717850c26c9cd0d89d_64")
        );
        let evil = f.cache.cache_path("../../etc/passwd", 0);
        assert_eq!(evil.parent(), path.parent());
        assert_eq!(f.cache.cache_path("abc", 128).parent(), path.parent());
        assert_ne!(f.cache.cache_path("abc", 128), path);
    }

    #[tokio::test]
    async fn different_sizes_are_different_files() {
        let f = fixture(None);
        f.cache.request("al-1", 64, true).await.expect("image");
        f.cache.request("al-1", 128, true).await.expect("image");
        assert_eq!(hits(&f), 2);
        assert!(f.cache.existing_file("al-1", 64).is_some());
        assert!(f.cache.existing_file("al-1", 128).is_some());
        assert!(f.cache.existing_file("al-1", 256).is_none());
    }

    #[tokio::test]
    async fn a_blocked_transport_gives_the_cached_image_and_no_request() {
        let f = fixture(None);
        let loaded = f.cache.request("ar-1", 128, true).await.expect("image");
        f.api.set_blocked(true);
        let cached = f.cache.request("ar-1", 128, true).await.expect("image");
        assert_eq!(cached, loaded);
        let missing = f.cache.request("ar-2", 128, true).await.expect_err("none");
        assert_eq!(missing.kind, ErrorKind::Offline);
        f.api.set_blocked(false);
        assert_eq!(hits(&f), 1);
    }

    #[tokio::test]
    async fn requests_for_the_same_image_share_one_download() {
        let f = fixture(None);
        f.transport.delay("getCoverArt", Duration::from_millis(200));
        let (a, b, c) = tokio::join!(
            f.cache.request("al-1", 64, true),
            f.cache.request("al-1", 64, true),
            f.cache.request("al-1", 64, true),
        );
        assert!(a.is_ok() && b.is_ok() && c.is_ok());
        assert_eq!(hits(&f), 1);
    }

    #[tokio::test]
    async fn an_answer_that_is_no_image_is_an_error_and_is_not_cached() {
        let f = fixture(None);
        f.transport.route_typed(
            "getCoverArt",
            r#"{"subsonic-response":{"status":"failed"}}"#,
            "application/json",
        );
        let error = f.cache.request("al-1", 64, true).await.expect_err("error");
        assert_eq!(error.kind, ErrorKind::Server);
        assert!(error.detail.contains("application/json"), "{error:?}");
        assert!(f.cache.existing_file("al-1", 64).is_none());
        // An empty image is no image.
        f.transport.route_typed("getCoverArt", "", "image/png");
        assert!(f.cache.request("al-1", 64, true).await.is_err());
        assert!(f.cache.existing_file("al-1", 64).is_none());
        // The next try works.
        f.transport.route_typed("getCoverArt", IMAGE, "image/png");
        assert!(f.cache.request("al-1", 64, true).await.is_ok());
    }

    #[tokio::test]
    async fn an_empty_id_is_not_requested() {
        let f = fixture(None);
        let error = f.cache.request("", 64, true).await.expect_err("error");
        assert_eq!(error.kind, ErrorKind::Server);
        assert_eq!(hits(&f), 0);
        assert!(f.cache.existing_file("", 64).is_none());
    }

    #[tokio::test]
    async fn a_network_error_is_reported_and_the_next_request_asks_again() {
        let f = fixture(None);
        f.transport.fail_endpoint("getCoverArt", true);
        let error = f.cache.request("al-1", 64, true).await.expect_err("error");
        assert_eq!(error.kind, ErrorKind::Network);
        f.transport.fail_endpoint("getCoverArt", false);
        assert!(f.cache.request("al-1", 64, true).await.is_ok());
        assert_eq!(hits(&f), 2);
    }

    #[tokio::test]
    async fn the_offline_file_comes_before_the_cache_and_the_server() {
        use flutterplay_offline::{OfflineLocalFiles, OfflineStorage};

        let storage = tempfile::tempdir().expect("temporary directory");
        let files = Arc::new(OfflineLocalFiles::new());
        files.set_storage(&storage.path().display().to_string(), "profile");
        let f = fixture(Some(Arc::clone(&files)));

        // Without the file, the server answers and the cache keeps the answer.
        f.cache.request("al-1", 256, true).await.expect("image");
        assert_eq!(hits(&f), 1);
        assert!(f.cache.offline_file("al-1").is_none());
        assert_eq!(
            f.cache.existing_file("al-1", 256),
            Some(f.cache.cache_path("al-1", 256))
        );

        // With the file, every size gets the file, also a size that the cache has.
        let file = PathBuf::from(files.cover_path("al-1"));
        assert!(file.starts_with(storage.path()), "{file:?}");
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("folder");
        std::fs::write(&file, b"offline image").expect("write");
        for size in [64, 256, 1024] {
            let local = f.cache.request("al-1", size, true).await.expect("image");
            assert_eq!(local.as_slice(), b"offline image");
        }
        assert_eq!(hits(&f), 1);
        assert_eq!(f.cache.offline_file("al-1"), Some(file.clone()));
        assert_eq!(f.cache.existing_file("al-1", 64), Some(file.clone()));
        // A caller can turn the offline file off.
        let remote = f.cache.request("al-1", 256, false).await.expect("image");
        assert_eq!(remote.as_slice(), IMAGE.as_bytes());

        // Another cover has no offline file. So the test asks the server.
        f.cache.request("al-other", 64, true).await.expect("image");
        assert_eq!(hits(&f), 2);

        // An empty file counts as no file.
        std::fs::write(&file, b"").expect("truncate");
        assert!(f.cache.offline_file("al-1").is_none());
        let _ = OfflineStorage::relative_cover_path("al-1");
    }
}
