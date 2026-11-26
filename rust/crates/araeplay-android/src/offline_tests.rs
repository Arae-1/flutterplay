// SPDX-License-Identifier: GPL-3.0-or-later
//! The tests of the offline commands of the handle, with the configuration of the Android crate and the fake server.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use araeplay_core::{Command, PinKind};
use araeplay_testserver::{FakeServer, FakeServerOptions};

use crate::handle::{AppPaths, CoreHandle};
use crate::library::ListFilter;
use crate::test_support::{
    Collector, NoSecrets, RecordingPlayer, plain_filter, until_async, wait_for,
};

/// The files below `folder` that are not partial downloads, in any order.
fn finished_files(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(directory) = open.pop() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                open.push(path);
            } else if path.extension().is_some_and(|suffix| suffix != "part") {
                found.push(path);
            }
        }
    }
    found
}

/// The core has a downloader on Android. A pinned album downloads into the folder of the app, and the core
/// gives the path of the file to the player (milestone O0 of OFFLINE_DESIGN.md, finding F19).
#[test]
fn a_pinned_album_downloads_and_the_core_plays_it_from_the_file() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let server = runtime
        .block_on(FakeServer::start(FakeServerOptions {
            stream_seconds: 2,
            ..FakeServerOptions::default()
        }))
        .expect("the fake server (set ARAEPLAY_FAKESERVER)");
    let directory = tempfile::tempdir().expect("a folder");
    let folder = |name: &str| directory.path().join(name).display().to_string();
    let collector = Arc::new(Collector::default());
    let player = Arc::new(RecordingPlayer::default());
    let handle = CoreHandle::start(
        AppPaths {
            data_dir: folder("data"),
            cache_dir: folder("cache"),
            config_dir: folder("config"),
            download_dir: folder("downloads"),
        },
        Arc::new(NoSecrets),
        player.clone(),
        collector.clone(),
    );
    handle.sign_in(
        server.base_url().to_owned(),
        server.user().to_owned(),
        server.password().to_owned(),
        true,
    );
    wait_for("the session", || collector.session_ready());

    // The app sends the folder at each start, so the core never asks for a choice.
    handle.core.send(Command::SetOfflineSettings {
        storage_directory: String::new(),
        quality_key: "original".to_owned(),
        storage_chosen: true,
    });
    until_async(&runtime, "the synced albums", || async {
        handle
            .albums(plain_filter(false), 0, 1)
            .await
            .is_ok_and(|page| !page.rows.is_empty())
    });
    let album = runtime
        .block_on(handle.albums(plain_filter(false), 0, 1))
        .expect("albums")
        .rows
        .remove(0);
    let album_songs = ListFilter {
        album_id: album.id.clone(),
        ..plain_filter(false)
    };
    until_async(&runtime, "the synced songs", || async {
        handle
            .songs(album_songs.clone(), 0, 50)
            .await
            .is_ok_and(|page| !page.rows.is_empty())
    });
    let song_ids: Vec<String> = runtime
        .block_on(handle.songs(album_songs, 0, 50))
        .expect("songs")
        .rows
        .into_iter()
        .map(|row| row.id)
        .collect();
    assert!(!song_ids.is_empty());
    handle.core.send(Command::Pin {
        kind: PinKind::Album,
        item_id: album.id,
    });

    // The offline folder is `data_dir/offline` (finding F3).
    let offline = directory.path().join("data").join("offline");
    until_async(&runtime, "the files of the album", || async {
        finished_files(&offline)
            .iter()
            .filter(|path| path.metadata().is_ok_and(|meta| meta.len() > 0))
            .count()
            >= song_ids.len()
    });

    handle.play_songs(vec![song_ids[0].clone()], 0);
    wait_for("the load of the song", || !player.loads().is_empty());
    let url = player.loads().remove(0).url;
    assert!(
        url.starts_with(&offline.display().to_string()),
        "the player got an address instead of a path"
    );
    assert!(Path::new(&url).is_file());
}
