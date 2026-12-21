// SPDX-License-Identifier: GPL-3.0-or-later
//! Export songs, albums, or playlists from a Subsonic server into the device Downloads directory.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};

use flutterplay_api::SubsonicClient;
use flutterplay_offline::PinKind;
use flutterplay_platform::{DownloadEvent, DownloadOutcome, DownloadRequest, Downloader};
use flutterplay_store::{LibraryEntity, LibraryQuery, LibraryStore};
use flutterplay_types::Song;

use crate::types::CoreError;

static NEXT_EXPORT_TRANSFER_ID: AtomicU64 = AtomicU64::new(1);

/// One audio file resolved for export into a Downloads folder or Android `MediaStore.Downloads`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportTarget {
    pub song_id: String,
    pub url: String,
    pub fallback_url: String,
    pub relative_dir: String,
    pub file_name: String,
    pub mime_type: String,
}

/// Summary reported after running a batch export into the local Downloads directory.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExportOutcome {
    pub saved: u32,
    pub failed: u32,
    pub destination: String,
    pub first_error: String,
}

/// Sanitize a single directory or file name segment for safe cross-platform storage.
pub fn sanitize_segment(name: &str) -> String {
    let mut cleaned = String::with_capacity(name.len());
    let mut prev_space = false;

    for ch in name.chars() {
        let mapped = match ch {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c if c.is_whitespace() => ' ',
            c => c,
        };
        if mapped == ' ' {
            if !prev_space {
                cleaned.push(' ');
                prev_space = true;
            }
        } else {
            cleaned.push(mapped);
            prev_space = false;
        }
    }

    let trimmed = cleaned
        .trim()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .trim();

    if trimmed.is_empty() {
        "unknown".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Return the MIME type for a common audio file suffix.
pub fn mime_type_for_suffix(suffix: &str) -> &'static str {
    let normalized = suffix.trim().trim_start_matches('.').to_ascii_lowercase();
    match normalized.as_str() {
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "m4a" | "mp4" | "aac" => "audio/mp4",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/opus",
        "wav" => "audio/wav",
        "wma" => "audio/x-ms-wma",
        "aif" | "aiff" => "audio/aiff",
        "wv" => "audio/x-wavpack",
        "ape" => "audio/x-ape",
        _ => "application/octet-stream",
    }
}

/// Resolve a song, album, or playlist from the library cache into signed download targets.
pub fn build_export_targets(
    store: &LibraryStore,
    api: &SubsonicClient,
    kind: PinKind,
    item_id: &str,
) -> Result<Vec<ExportTarget>, CoreError> {
    if item_id.is_empty() {
        return Err(CoreError::not_found("item id is empty"));
    }

    let mut targets = match kind {
        PinKind::Song => build_song_target(store, api, item_id)?,
        PinKind::Album => build_album_targets(store, api, item_id)?,
        PinKind::Playlist => build_playlist_targets(store, api, item_id)?,
    };

    deduplicate_targets(&mut targets);
    Ok(targets)
}

fn build_song_target(
    store: &LibraryStore,
    api: &SubsonicClient,
    song_id: &str,
) -> Result<Vec<ExportTarget>, CoreError> {
    let songs = store
        .songs_by_ids(&[song_id.to_owned()])
        .map_err(store_error)?;
    let song = songs
        .into_iter()
        .next()
        .ok_or_else(|| CoreError::not_found("song not found"))?;

    let artist = song.artist_name.trim();
    let title = song.title.trim();
    let base = if artist.is_empty() {
        title.to_owned()
    } else {
        format!("{artist} - {title}")
    };

    Ok(vec![make_target(api, &song, "", &base)?])
}

fn build_album_targets(
    store: &LibraryStore,
    api: &SubsonicClient,
    album_id: &str,
) -> Result<Vec<ExportTarget>, CoreError> {
    let album = store.album_by_id(album_id).map_err(store_error)?;
    let mut query = LibraryQuery::for_entity(LibraryEntity::Song);
    query.album_id = album_id.to_owned();
    let mut songs = store.fetch_songs(&query, 0, 5000).map_err(store_error)?;
    if songs.is_empty() {
        return Err(CoreError::not_found("album has no songs"));
    }

    songs.sort_by(|a, b| {
        a.disc_number
            .max(0)
            .cmp(&b.disc_number.max(0))
            .then_with(|| a.track_number.max(0).cmp(&b.track_number.max(0)))
            .then_with(|| a.title.cmp(&b.title))
    });

    let album_name = album
        .map(|row| row.name)
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| songs[0].album_name.clone());
    let relative_dir = sanitize_segment(&album_name);

    let discs: HashSet<i32> = songs
        .iter()
        .map(|song| song.disc_number)
        .filter(|&disc| disc > 0)
        .collect();
    let multi_disc = discs.len() > 1;

    let mut targets = Vec::with_capacity(songs.len());
    for song in &songs {
        let title = song.title.trim();
        let base = if song.track_number > 0 {
            if multi_disc {
                format!(
                    "{}-{:02} - {title}",
                    song.disc_number.max(1),
                    song.track_number
                )
            } else {
                format!("{:02} - {title}", song.track_number)
            }
        } else {
            title.to_owned()
        };
        targets.push(make_target(api, song, &relative_dir, &base)?);
    }

    Ok(targets)
}

fn build_playlist_targets(
    store: &LibraryStore,
    api: &SubsonicClient,
    playlist_id: &str,
) -> Result<Vec<ExportTarget>, CoreError> {
    let playlist = store.playlist_by_id(playlist_id).map_err(store_error)?;
    let song_ids = store.playlist_song_ids(playlist_id).map_err(store_error)?;
    if song_ids.is_empty() {
        return Err(CoreError::not_found("playlist has no songs"));
    }

    let songs = store.songs_by_ids(&song_ids).map_err(store_error)?;
    let by_id: HashMap<String, Song> = songs
        .into_iter()
        .map(|song| (song.id.clone(), song))
        .collect();
    let ordered: Vec<&Song> = song_ids.iter().filter_map(|id| by_id.get(id)).collect();
    if ordered.is_empty() {
        return Err(CoreError::not_found("playlist has no cached songs"));
    }

    let playlist_name = playlist
        .map(|row| row.name)
        .unwrap_or_else(|| "playlist".to_owned());
    let relative_dir = sanitize_segment(&playlist_name);
    let width = ordered.len().to_string().len().max(2);

    let mut targets = Vec::with_capacity(ordered.len());
    for (index, song) in ordered.iter().enumerate() {
        let pos = index + 1;
        let artist = song.artist_name.trim();
        let title = song.title.trim();
        let base = if artist.is_empty() {
            format!("{pos:0width$} - {title}")
        } else {
            format!("{pos:0width$} - {artist} - {title}")
        };
        targets.push(make_target(api, song, &relative_dir, &base)?);
    }

    Ok(targets)
}

fn make_target(
    api: &SubsonicClient,
    song: &Song,
    relative_dir: &str,
    base_name: &str,
) -> Result<ExportTarget, CoreError> {
    let url = api.download_url(&song.id)?.to_string();
    let fallback_url = api.stream_url(&song.id, 0, 0, "")?.to_string();
    let raw_suffix = song.suffix.trim().trim_start_matches('.');
    let suffix = if raw_suffix.is_empty() {
        String::new()
    } else {
        sanitize_segment(raw_suffix)
    };
    let stem = sanitize_segment(base_name);
    let file_name = if suffix.is_empty() {
        stem
    } else {
        format!("{stem}.{suffix}")
    };

    Ok(ExportTarget {
        song_id: song.id.clone(),
        url,
        fallback_url,
        relative_dir: relative_dir.to_owned(),
        file_name,
        mime_type: mime_type_for_suffix(raw_suffix).to_owned(),
    })
}

fn deduplicate_targets(targets: &mut [ExportTarget]) {
    let mut seen: HashMap<String, HashSet<String>> = HashMap::new();
    for target in targets {
        let dir_set = seen.entry(target.relative_dir.clone()).or_default();
        let original = target.file_name.clone();
        let mut candidate = original.clone();
        let mut counter = 2usize;
        while !dir_set.insert(candidate.to_ascii_lowercase()) {
            candidate = with_duplicate_suffix(&original, counter);
            counter += 1;
        }
        target.file_name = candidate;
    }
}

fn with_duplicate_suffix(file_name: &str, index: usize) -> String {
    match file_name.rfind('.') {
        Some(dot) if dot > 0 => {
            let (stem, ext) = file_name.split_at(dot);
            format!("{stem} ({index}){ext}")
        }
        _ => format!("{file_name} ({index})"),
    }
}

fn unique_disk_path(dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let mut counter = 2usize;
    loop {
        let next = dir.join(with_duplicate_suffix(file_name, counter));
        if !next.exists() {
            return next;
        }
        counter += 1;
    }
}

fn store_error(err: flutterplay_store::StoreError) -> CoreError {
    crate::library::storage_error(err)
}

/// Download each target into `download_dir[/relative_dir]/file_name` via `downloader`.
///
/// Falls back from `target.url` to `target.fallback_url` if the primary transfer fails.
/// Avoids overwriting existing files by appending ` (2)`, ` (3)`, etc. before the extension.
pub fn run_export(
    targets: Vec<ExportTarget>,
    download_dir: &Path,
    downloader: &dyn Downloader,
) -> ExportOutcome {
    let destination = common_destination(&targets, download_dir);
    let mut outcome = ExportOutcome {
        saved: 0,
        failed: 0,
        destination,
        first_error: String::new(),
    };

    if targets.is_empty() {
        return outcome;
    }

    let (tx, rx) = mpsc::channel::<(u64, DownloadOutcome)>();
    downloader.set_listener(Some(Arc::new(move |event| {
        if let DownloadEvent::Finished {
            id,
            outcome: result,
        } = event
        {
            let _ = tx.send((id, result));
        }
    })));

    for target in targets {
        let dest_dir = if target.relative_dir.is_empty() {
            download_dir.to_path_buf()
        } else {
            download_dir.join(&target.relative_dir)
        };

        if let Err(err) = fs::create_dir_all(&dest_dir) {
            record_failure(&mut outcome, err.to_string());
            continue;
        }

        let dest_path = unique_disk_path(&dest_dir, &target.file_name);
        let dest_str = dest_path.to_string_lossy().into_owned();

        let primary = transfer_one(downloader, &rx, &target.url, &dest_str);
        let final_result = match primary {
            Ok(()) => Ok(()),
            Err(primary_err)
                if !target.fallback_url.is_empty() && target.fallback_url != target.url =>
            {
                let _ = fs::remove_file(&dest_path);
                transfer_one(downloader, &rx, &target.fallback_url, &dest_str)
                    .map_err(|_| primary_err)
            }
            Err(err) => Err(err),
        };

        match final_result {
            Ok(()) => outcome.saved += 1,
            Err(err) => {
                let _ = fs::remove_file(&dest_path);
                record_failure(&mut outcome, err);
            }
        }
    }

    downloader.set_listener(None);
    outcome
}

fn common_destination(targets: &[ExportTarget], download_dir: &Path) -> String {
    let first_dir = targets.first().map(|t| t.relative_dir.as_str()).unwrap_or("");
    if !first_dir.is_empty()
        && targets
            .iter()
            .all(|t| t.relative_dir.as_str() == first_dir)
    {
        download_dir.join(first_dir).to_string_lossy().into_owned()
    } else {
        download_dir.to_string_lossy().into_owned()
    }
}

fn transfer_one(
    downloader: &dyn Downloader,
    rx: &mpsc::Receiver<(u64, DownloadOutcome)>,
    url: &str,
    destination: &str,
) -> Result<(), String> {
    let id = NEXT_EXPORT_TRANSFER_ID.fetch_add(1, Ordering::Relaxed);
    downloader.enqueue(DownloadRequest {
        id,
        url: url.to_owned(),
        destination: destination.to_owned(),
        headers: Vec::new(),
        resume: false,
        expected_bytes: None,
    });
    loop {
        match rx.recv() {
            Ok((finished_id, result)) if finished_id == id => {
                return match result {
                    DownloadOutcome::Completed { .. } => Ok(()),
                    DownloadOutcome::Failed { error, .. } => Err(error),
                    DownloadOutcome::Cancelled => Err("download cancelled".to_owned()),
                };
            }
            Ok(_) => continue,
            Err(_) => return Err("download channel closed".to_owned()),
        }
    }
}

fn record_failure(outcome: &mut ExportOutcome, error: String) {
    outcome.failed += 1;
    if outcome.first_error.is_empty() {
        outcome.first_error = error;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flutterplay_api::transport::{
        ApiTransport, BoxFuture, HttpRequest, HttpResponse, HttpTransport, TransportError,
        TransportErrorKind,
    };
    use flutterplay_types::{Album, Playlist, ServerProfile, network_code};
    use std::sync::Mutex;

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

    fn test_client() -> SubsonicClient {
        let profile = ServerProfile {
            base_url: "https://music.example.com".to_owned(),
            user_name: "alice".to_owned(),
            ..ServerProfile::default()
        };
        let transport = ApiTransport::new(Arc::new(DummyTransport));
        SubsonicClient::new(profile, "secret", transport)
    }

    fn sample_song(id: &str, title: &str, artist: &str, album_id: &str, album: &str, disc: i32, track: i32, suffix: &str) -> Song {
        Song {
            id: id.to_owned(),
            title: title.to_owned(),
            artist_name: artist.to_owned(),
            album_id: album_id.to_owned(),
            album_name: album.to_owned(),
            disc_number: disc,
            track_number: track,
            suffix: suffix.to_owned(),
            ..Song::default()
        }
    }

    #[test]
    fn sanitize_segment_handles_special_chars_traversal_and_empty() {
        assert_eq!(sanitize_segment("a/b\\c:d*e?f\"g<h>i|j"), "a_b_c_d_e_f_g_h_i_j");
        assert_eq!(sanitize_segment("..secret.."), "secret");
        assert_eq!(sanitize_segment("   ..   "), "unknown");
        assert_eq!(sanitize_segment("hello\n\tworld\x00!"), "hello__world_!");
        assert_eq!(sanitize_segment("  spaced   out... "), "spaced out");
        assert_eq!(sanitize_segment(""), "unknown");
        assert_eq!(sanitize_segment("///"), "___");
    }

    #[test]
    fn mime_type_for_suffix_maps_known_and_unknown() {
        assert_eq!(mime_type_for_suffix("mp3"), "audio/mpeg");
        assert_eq!(mime_type_for_suffix(".FLAC"), "audio/flac");
        assert_eq!(mime_type_for_suffix("m4a"), "audio/mp4");
        assert_eq!(mime_type_for_suffix("mp4"), "audio/mp4");
        assert_eq!(mime_type_for_suffix("aac"), "audio/mp4");
        assert_eq!(mime_type_for_suffix("ogg"), "audio/ogg");
        assert_eq!(mime_type_for_suffix("oga"), "audio/ogg");
        assert_eq!(mime_type_for_suffix("opus"), "audio/opus");
        assert_eq!(mime_type_for_suffix("wav"), "audio/wav");
        assert_eq!(mime_type_for_suffix("wma"), "audio/x-ms-wma");
        assert_eq!(mime_type_for_suffix("aif"), "audio/aiff");
        assert_eq!(mime_type_for_suffix("aiff"), "audio/aiff");
        assert_eq!(mime_type_for_suffix("wv"), "audio/x-wavpack");
        assert_eq!(mime_type_for_suffix("ape"), "audio/x-ape");
        assert_eq!(mime_type_for_suffix("bin"), "application/octet-stream");
        assert_eq!(mime_type_for_suffix(""), "application/octet-stream");
    }

    #[test]
    fn build_export_targets_single_song_with_and_without_artist() {
        let mut store = LibraryStore::new();
        store.open_in_memory().unwrap();
        let s1 = sample_song("s1", "Track: One", "The Artist", "a1", "Album", 1, 1, "flac");
        let s2 = sample_song("s2", "Solo", "", "a1", "Album", 1, 2, "mp3");
        store.upsert_songs(&[s1, s2], 1).unwrap();
        let api = test_client();

        let t1 = build_export_targets(&store, &api, PinKind::Song, "s1").unwrap();
        assert_eq!(t1.len(), 1);
        assert_eq!(t1[0].relative_dir, "");
        assert_eq!(t1[0].file_name, "The Artist - Track_ One.flac");
        assert_eq!(t1[0].mime_type, "audio/flac");
        assert!(t1[0].url.contains("/rest/download?"));
        assert!(t1[0].url.contains("id=s1"));
        assert!(t1[0].fallback_url.contains("/rest/stream?"));
        assert!(t1[0].fallback_url.contains("id=s1"));

        let t2 = build_export_targets(&store, &api, PinKind::Song, "s2").unwrap();
        assert_eq!(t2[0].file_name, "Solo.mp3");
        assert_eq!(t2[0].mime_type, "audio/mpeg");
    }

    #[test]
    fn build_export_targets_multi_disc_album_and_duplicates() {
        let mut store = LibraryStore::new();
        store.open_in_memory().unwrap();
        store
            .upsert_albums(
                &[Album {
                    id: "alb1".to_owned(),
                    name: "Live/Best".to_owned(),
                    ..Album::default()
                }],
                1,
            )
            .unwrap();
        let songs = vec![
            sample_song("s3", "Finale", "Band", "alb1", "Live/Best", 2, 1, "flac"),
            sample_song("s1", "Intro", "Band", "alb1", "Live/Best", 1, 1, "flac"),
            sample_song("s2", "Intro", "Band", "alb1", "Live/Best", 1, 1, "flac"),
            sample_song("s4", "Bonus", "Band", "alb1", "Live/Best", 2, 0, "mp3"),
        ];
        store.upsert_songs(&songs, 1).unwrap();
        let api = test_client();

        let targets = build_export_targets(&store, &api, PinKind::Album, "alb1").unwrap();
        assert_eq!(targets.len(), 4);
        assert!(targets.iter().all(|t| t.relative_dir == "Live_Best"));
        assert_eq!(targets[0].file_name, "1-01 - Intro.flac");
        assert_eq!(targets[1].file_name, "1-01 - Intro (2).flac");
        assert_eq!(targets[2].file_name, "Bonus.mp3");
        assert_eq!(targets[3].file_name, "2-01 - Finale.flac");
    }

    #[test]
    fn build_export_targets_playlist_preserves_order_and_pads() {
        let mut store = LibraryStore::new();
        store.open_in_memory().unwrap();
        let s1 = sample_song("p1", "First", "Artist A", "a1", "A", 1, 1, "opus");
        let s2 = sample_song("p2", "Second", "", "a1", "A", 1, 2, "ogg");
        store.upsert_songs(&[s1, s2], 1).unwrap();
        store
            .upsert_playlist(&Playlist {
                id: "pl1".to_owned(),
                name: "Road Trip?".to_owned(),
                ..Playlist::default()
            })
            .unwrap();
        store
            .set_playlist_songs("pl1", &["p2".to_owned(), "p1".to_owned()])
            .unwrap();
        let api = test_client();

        let targets = build_export_targets(&store, &api, PinKind::Playlist, "pl1").unwrap();
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].relative_dir, "Road Trip_");
        assert_eq!(targets[0].file_name, "01 - Second.ogg");
        assert_eq!(targets[0].mime_type, "audio/ogg");
        assert_eq!(targets[1].file_name, "02 - Artist A - First.opus");
        assert_eq!(targets[1].mime_type, "audio/opus");
    }

    struct StubDownloader {
        fail_download_endpoint: bool,
        listener: Mutex<Option<Arc<dyn Fn(DownloadEvent) + Send + Sync>>>,
        seen_urls: Mutex<Vec<String>>,
    }

    impl Downloader for StubDownloader {
        fn enqueue(&self, req: DownloadRequest) {
            self.seen_urls.lock().unwrap().push(req.url.clone());
            let outcome = if self.fail_download_endpoint && req.url.contains("/rest/download") {
                DownloadOutcome::Failed {
                    error: "endpoint missing".to_owned(),
                    retryable: false,
                }
            } else {
                fs::write(&req.destination, b"audio-bytes").unwrap();
                DownloadOutcome::Completed { bytes: 11 }
            };
            if let Some(cb) = self.listener.lock().unwrap().clone() {
                cb(DownloadEvent::Finished {
                    id: req.id,
                    outcome,
                });
            }
        }

        fn cancel(&self, _id: u64) {}

        fn set_listener(&self, listener: Option<Arc<dyn Fn(DownloadEvent) + Send + Sync>>) {
            *self.listener.lock().unwrap() = listener;
        }
    }

    #[test]
    fn run_export_falls_back_and_avoids_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("Artist - Song.mp3"), b"existing").unwrap();
        let downloader = StubDownloader {
            fail_download_endpoint: true,
            listener: Mutex::new(None),
            seen_urls: Mutex::new(Vec::new()),
        };
        let targets = vec![ExportTarget {
            song_id: "s1".to_owned(),
            url: "https://music.example.com/rest/download?id=s1".to_owned(),
            fallback_url: "https://music.example.com/rest/stream?id=s1".to_owned(),
            relative_dir: String::new(),
            file_name: "Artist - Song.mp3".to_owned(),
            mime_type: "audio/mpeg".to_owned(),
        }];

        let outcome = run_export(targets, dir.path(), &downloader);
        assert_eq!(outcome.saved, 1);
        assert_eq!(outcome.failed, 0);
        assert!(dir.path().join("Artist - Song.mp3").exists());
        assert!(dir.path().join("Artist - Song (2).mp3").exists());
        assert_eq!(
            fs::read(dir.path().join("Artist - Song.mp3")).unwrap(),
            b"existing"
        );
        assert_eq!(
            fs::read(dir.path().join("Artist - Song (2).mp3")).unwrap(),
            b"audio-bytes"
        );
        assert_eq!(downloader.seen_urls.lock().unwrap().len(), 2);
    }
}
