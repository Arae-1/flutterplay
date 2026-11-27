// SPDX-License-Identifier: GPL-3.0-or-later
//! "Play similar": the server answer replaces the queue, the seed comes first, and a refusal keeps the queue.

use super::*;

const SIMILAR_ANSWER: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","similarSongs2":{"song":[{"id":"s1","title":"Seed again"},{"id":"s2","title":"Two"},{"id":"s3","title":"Three"},{"id":"s2","title":"Two again"}]}}}"#;

#[test]
fn play_similar_puts_the_seed_first_and_each_song_once_and_plays_it() {
    let transport = RecordingTransport::ok();
    transport.route("getSimilarSongs2", SIMILAR_ANSWER);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::PlaySimilar {
        id: "s1".to_owned(),
        seed: Some(Box::new(group_song("s1"))),
    });
    harness.until("the queue", |h| h.queue.len() == 3);
    let ids: Vec<&str> = harness.queue.iter().map(|e| e.song.id.as_str()).collect();
    assert_eq!(ids, ["s1", "s2", "s3"]);
    // The seed keeps its own data. The answer for the same id is left out.
    assert_eq!(harness.queue[0].song.title, "Title s1");
    assert_eq!(harness.queue[1].song.title, "Two");
    harness.until("the first song plays", |h| {
        h.player.song.as_ref().is_some_and(|song| song.id == "s1")
    });
    let query = &transport.queries_of("getSimilarSongs2")[0];
    assert!(query.contains("id=s1"), "{query}");
    assert!(query.contains("count=50"), "{query}");
}

#[test]
fn play_similar_without_a_seed_takes_the_answer_as_it_comes() {
    let transport = RecordingTransport::ok();
    transport.route("getSimilarSongs2", SIMILAR_ANSWER);
    let mut harness = Harness::connected(transport);
    harness.core.send(Command::PlaySimilar {
        id: "ar1".to_owned(),
        seed: None,
    });
    harness.until("the queue", |h| h.queue.len() == 3);
    let ids: Vec<&str> = harness.queue.iter().map(|e| e.song.id.as_str()).collect();
    assert_eq!(ids, ["s1", "s2", "s3"]);
    assert_eq!(harness.queue[0].song.title, "Seed again");
}

#[test]
fn an_answer_without_a_song_that_is_not_the_seed_keeps_the_queue() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getSimilarSongs2",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","similarSongs2":{"song":[{"id":"s1","title":"Seed again"}]}}}"#,
    );
    let mut harness = Harness::connected(transport);
    harness.core.send(Command::PlaySimilar {
        id: "s1".to_owned(),
        seed: Some(Box::new(group_song("s1"))),
    });
    harness.until("the notice", |h| {
        h.notices.contains(&crate::NoticeCode::NoSimilarSongs)
    });
    assert!(harness.queue.is_empty());
    assert!(harness.similar_failures.is_empty());
}

#[test]
fn a_refused_request_gives_the_error_and_the_queue_stays() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getSimilarSongs2",
        r#"{"subsonic-response":{"status":"failed","version":"1.16.1","error":{"code":70,"message":"Data not found"}}}"#,
    );
    let mut harness = Harness::connected(transport);
    harness.core.send(Command::PlaySimilar {
        id: "s1".to_owned(),
        seed: None,
    });
    harness.until("the refusal", |h| !h.similar_failures.is_empty());
    assert_eq!(harness.similar_failures[0].api_code, 70);
    assert!(harness.queue.is_empty());
    assert!(!harness.notices.contains(&crate::NoticeCode::NoSimilarSongs));
}

#[test]
fn play_similar_asks_nothing_without_an_id_and_gives_a_notice_offline() {
    let transport = RecordingTransport::ok();
    transport.route("getSimilarSongs2", SIMILAR_ANSWER);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::PlaySimilar {
        id: String::new(),
        seed: None,
    });
    harness.core.send(Command::SetOfflineMode(true));
    harness.until("offline", |h| h.offline.kind == OfflineKind::Manual);
    harness.core.send(Command::PlaySimilar {
        id: "s1".to_owned(),
        seed: None,
    });
    harness.until("the notice", |h| {
        h.notices.contains(&crate::NoticeCode::SimilarOffline)
    });
    assert!(
        !harness
            .notices
            .contains(&crate::NoticeCode::OfflineNotPossible)
    );
    assert!(transport.queries_of("getSimilarSongs2").is_empty());
    assert!(harness.queue.is_empty());
}
