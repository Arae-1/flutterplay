// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for queue/playlist sharing in `CoreHandle`.

use flutterplay_testserver::FakeServerOptions;

use crate::sharing::{PlaylistExportView, ShareApplyMode, decode_share_code};
use crate::test_support::{Fixture, block_on, plain_filter, wait_for};

#[test]
fn share_lookup_and_apply_shared_songs_work_end_to_end() {
    let fixture = Fixture::start(FakeServerOptions::default());
    let albums = fixture.albums(2);
    let mut ids = fixture.song_ids(&albums[0].id);
    if ids.len() < 3 {
        ids.extend(fixture.song_ids(&albums[1].id));
    }
    assert!(ids.len() >= 3);
    let first_id = ids[0].clone();
    let second_id = ids[1].clone();
    let third_id = ids[2].clone();

    let lookup = block_on(fixture.handle.share_lookup(vec![
        first_id.clone(),
        "missing-song-id".to_owned(),
        second_id.clone(),
    ]))
    .expect("share_lookup");
    assert_eq!(lookup.found.len(), 2);
    assert_eq!(lookup.found[0].id, first_id);
    assert_eq!(lookup.found[1].id, second_id);
    assert_eq!(lookup.missing_count, 1);
    assert_eq!(lookup.resolved_count, 3);

    // ReplaceAndPlay
    let applied = block_on(fixture.handle.apply_shared_songs(
        vec![first_id.clone(), "missing-song-id".to_owned()],
        ShareApplyMode::ReplaceAndPlay,
    ))
    .expect("replace and play");
    assert_eq!(applied, 1);
    wait_for("replace and play queue", || {
        fixture.collector.queue_song_ids() == vec![first_id.as_str()]
    });

    // PlayNext
    let applied_next = block_on(
        fixture
            .handle
            .apply_shared_songs(vec![third_id.clone()], ShareApplyMode::PlayNext),
    )
    .expect("play next");
    assert_eq!(applied_next, 1);
    wait_for("play next queue", || {
        fixture.collector.queue_song_ids() == vec![first_id.as_str(), third_id.as_str()]
    });

    // Append
    let applied_append = block_on(
        fixture
            .handle
            .apply_shared_songs(vec![second_id.clone()], ShareApplyMode::Append),
    )
    .expect("append");
    assert_eq!(applied_append, 1);
    wait_for("append queue", || {
        fixture.collector.queue_song_ids()
            == vec![first_id.as_str(), third_id.as_str(), second_id.as_str()]
    });

    // CreatePlaylist
    let rev_before = fixture.collector.library_revisions();
    let applied_pl = block_on(fixture.handle.apply_shared_songs(
        vec![first_id.clone(), second_id.clone()],
        ShareApplyMode::CreatePlaylist {
            name: "Shared Mix".to_owned(),
        },
    ))
    .expect("create playlist");
    assert_eq!(applied_pl, 2);
    wait_for("playlist created revision", || {
        fixture.collector.library_revisions() > rev_before
    });

    let playlists =
        block_on(fixture.handle.playlists(plain_filter(false), 0, 50)).expect("playlists");
    let created = playlists
        .rows
        .iter()
        .find(|p| p.name == "Shared Mix")
        .expect("created playlist");
    assert_eq!(created.song_count, 2);

    // Export playlist code
    fixture.handle.export_playlist_code(created.id.clone());
    wait_for("playlist export", || {
        fixture.collector.last_playlist_export().is_some()
    });
    match fixture
        .collector
        .last_playlist_export()
        .expect("playlist export")
    {
        PlaylistExportView::Copied { name, code } => {
            assert_eq!(name, "Shared Mix");
            let decoded = decode_share_code(code).expect("decode exported code");
            assert_eq!(decoded.name, "Shared Mix");
            assert_eq!(decoded.ids, vec![first_id, second_id]);
        }
        other => panic!("expected Copied export, got {other:?}"),
    }
}
