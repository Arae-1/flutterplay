// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of `tst_playqueuemodel.cpp`.

use std::collections::HashSet;

use flutterplay_queue::{
    MAX_REPEAT_COUNT, MIN_REPEAT_COUNT, PlayQueue, PlaybackModes, QueueDiff, QueueEvent,
    RepeatMode, ShuffleStyle,
};
use flutterplay_types::Song;

fn ids(letters: &str) -> Vec<String> {
    letters.chars().map(|ch| ch.to_string()).collect()
}

fn make_songs(song_ids: &[&str]) -> Vec<Song> {
    song_ids
        .iter()
        .map(|&id| Song {
            id: id.to_owned(),
            title: format!("Title {id}"),
            ..Song::default()
        })
        .collect()
}

fn make_songs_owned(song_ids: &[String]) -> Vec<Song> {
    let refs: Vec<&str> = song_ids.iter().map(String::as_str).collect();
    make_songs(&refs)
}

fn ids_of(queue: &PlayQueue) -> Vec<String> {
    queue.songs().into_iter().map(|s| s.id).collect()
}

fn current_id(queue: &PlayQueue) -> String {
    queue
        .current_song()
        .map(|s| s.id.clone())
        .unwrap_or_default()
}

fn walk_forward(queue: &mut PlayQueue) -> Vec<String> {
    let mut result = vec![current_id(queue)];
    while queue.go_to_next() {
        result.push(current_id(queue));
    }
    result
}

#[test]
fn current_entry_id_is_unique_for_each_entry_and_stable() {
    let mut queue = PlayQueue::with_seed(1);
    assert_eq!(queue.current_entry_id(), 0);
    let song = Song {
        id: String::from("s"),
        ..Song::default()
    };
    queue.append(vec![song.clone(), song]);
    let first = queue.current_entry_id();
    assert_ne!(first, 0);
    queue.set_shuffle(true);
    assert_eq!(queue.current_entry_id(), first);
    queue.set_shuffle(false);
    assert!(queue.set_current_index(1));
    assert_ne!(queue.current_entry_id(), first);
    assert!(queue.set_current_index(0));
    assert_eq!(queue.current_entry_id(), first);
    queue.clear();
    assert_eq!(queue.current_entry_id(), 0);
}

#[test]
fn starts_empty() {
    let mut queue = PlayQueue::with_seed(1);
    assert_eq!(queue.count(), 0);
    assert_eq!(queue.current_index(), None);
    assert!(queue.current_song().is_none());
    assert_eq!(queue.next_index(), None);
    assert_eq!(queue.previous_index(), None);
    assert!(!queue.go_to_next());
}

#[test]
fn append_to_empty_queue_selects_first_song() {
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs(&["a", "b"]));
    assert_eq!(queue.current_index(), Some(0));
    assert_eq!(current_id(&queue), "a");
    let events = queue.take_events();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, QueueEvent::CurrentSongChanged))
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, QueueEvent::ContentChanged))
            .count(),
        1
    );
}

#[test]
fn replace_announces_the_song_before_the_views_get_the_reset() {
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs(&["x"]));
    let _ = queue.take_events();

    queue.replace(make_songs(&["a", "b", "c"]), 1);
    let events = queue.take_events();
    let song_pos = events
        .iter()
        .position(|e| matches!(e, QueueEvent::CurrentSongChanged))
        .expect("current song changed");
    let reset_pos = events
        .iter()
        .position(|e| matches!(e, QueueEvent::Diff(QueueDiff::Reset(_))))
        .expect("reset diff");
    let content_pos = events
        .iter()
        .position(|e| matches!(e, QueueEvent::ContentChanged))
        .expect("content changed");

    assert!(song_pos < reset_pos);
    assert!(reset_pos < content_pos);
    assert_eq!(ids_of(&queue), vec!["a", "b", "c"]);
    assert_eq!(current_id(&queue), "b");
}

#[test]
fn replace_replaces_the_rows_in_one_reset() {
    let mut queue = PlayQueue::with_seed(1);
    let songs: Vec<Song> = (0..200)
        .map(|i| Song {
            id: i.to_string(),
            ..Song::default()
        })
        .collect();
    queue.replace(songs, 0);
    let events = queue.take_events();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, QueueEvent::Diff(QueueDiff::Reset(_))))
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, QueueEvent::Diff(QueueDiff::Insert { .. })))
            .count(),
        0
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, QueueEvent::Diff(QueueDiff::Remove { .. })))
            .count(),
        0
    );
    assert_eq!(queue.count(), 200);
}

#[test]
fn append_to_empty_queue_announces_the_song_before_the_rows() {
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs(&["a", "b"]));
    let events = queue.take_events();
    let song_pos = events
        .iter()
        .position(|e| matches!(e, QueueEvent::CurrentSongChanged))
        .expect("current song changed");
    let insert_pos = events
        .iter()
        .position(|e| matches!(e, QueueEvent::Diff(QueueDiff::Insert { .. })))
        .expect("insert diff");
    assert!(song_pos < insert_pos);
}

#[test]
fn append_keeps_current_song() {
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs(&["a"]));
    let _ = queue.take_events();
    queue.append(make_songs(&["b", "c"]));
    assert_eq!(ids_of(&queue), vec!["a", "b", "c"]);
    assert_eq!(current_id(&queue), "a");
    let events = queue.take_events();
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, QueueEvent::CurrentSongChanged))
    );
}

#[test]
fn play_next_goes_after_current_song() {
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs(&["a", "b"]));
    queue.play_next(make_songs(&["x", "y"]));
    assert_eq!(ids_of(&queue), vec!["a", "x", "y", "b"]);
    assert_eq!(current_id(&queue), "a");
    assert_eq!(queue.next_index(), Some(1));
}

#[test]
fn play_next_in_empty_queue_selects_song() {
    let mut queue = PlayQueue::with_seed(1);
    queue.play_next(make_songs(&["x"]));
    assert_eq!(current_id(&queue), "x");
}

#[test]
fn insert_before_current_keeps_current_song() {
    let mut queue = PlayQueue::with_seed(1);
    queue.replace(make_songs(&["a", "b", "c"]), 2);
    queue.play_next(make_songs(&["x"]));
    assert_eq!(current_id(&queue), "c");
    assert_eq!(queue.current_index(), Some(2));
}

#[test]
fn replace_sets_current_song() {
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs(&["old"]));
    queue.replace(make_songs(&["a", "b", "c"]), 1);
    assert_eq!(ids_of(&queue), vec!["a", "b", "c"]);
    assert_eq!(queue.current_index(), Some(1));
    queue.replace(make_songs(&["a"]), 7);
    assert_eq!(queue.current_index(), Some(0));
    queue.replace(Vec::new(), 0);
    assert_eq!(queue.current_index(), None);
}

#[test]
fn remove_before_current_keeps_current_song() {
    let mut queue = PlayQueue::with_seed(1);
    queue.replace(make_songs(&["a", "b", "c"]), 2);
    let _ = queue.take_events();
    assert!(queue.remove_at(0));
    assert_eq!(current_id(&queue), "c");
    assert_eq!(queue.current_index(), Some(1));
    let events = queue.take_events();
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, QueueEvent::CurrentSongChanged))
    );
}

#[test]
fn remove_current_selects_next_song() {
    let mut queue = PlayQueue::with_seed(1);
    queue.replace(make_songs(&["a", "b", "c"]), 1);
    let _ = queue.take_events();
    assert!(queue.remove_at(1));
    assert_eq!(current_id(&queue), "c");
    assert_eq!(queue.current_index(), Some(1));
    let events = queue.take_events();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, QueueEvent::CurrentSongChanged))
            .count(),
        1
    );
}

#[test]
fn remove_last_current_selects_previous_song() {
    let mut queue = PlayQueue::with_seed(1);
    queue.replace(make_songs(&["a", "b"]), 1);
    assert!(queue.remove_at(1));
    assert_eq!(current_id(&queue), "a");
}

#[test]
fn remove_only_song_empties_queue() {
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs(&["a"]));
    let _ = queue.take_events();
    assert!(queue.remove_at(0));
    assert_eq!(queue.current_index(), None);
    let events = queue.take_events();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, QueueEvent::CurrentSongChanged))
            .count(),
        1
    );
}

#[test]
fn remove_outside_queue_fails() {
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs(&["a"]));
    assert!(!queue.remove_at(3));
}

#[test]
fn remove_uses_the_entry_not_the_song_id() {
    let mut queue = PlayQueue::with_seed(1);
    queue.replace(make_songs(&["a", "b", "a"]), 2);
    assert!(queue.remove_at(0));
    assert_eq!(ids_of(&queue), vec!["b", "a"]);
    assert_eq!(queue.current_index(), Some(1));
}

#[test]
fn move_keeps_current_song() {
    let cases = [
        (1, 3, 1, ids("acdb")),
        (0, 2, 1, ids("bcad")),
        (3, 0, 1, ids("dabc")),
        (0, 0, 1, ids("abcd")),
        (2, 0, 2, ids("cabd")),
    ];
    for (from, to, current, expected) in cases {
        let mut queue = PlayQueue::with_seed(1);
        queue.replace(make_songs(&["a", "b", "c", "d"]), current);
        let before = current_id(&queue);
        assert!(queue.move_entry(from, to));
        assert_eq!(ids_of(&queue), expected);
        assert_eq!(current_id(&queue), before);
        assert_eq!(
            queue
                .song_at(queue.current_index().expect("current"))
                .expect("song")
                .id,
            before
        );
    }
}

#[test]
fn move_outside_queue_fails() {
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs(&["a", "b"]));
    assert!(!queue.move_entry(0, 2));
    assert!(!queue.move_entry(2, 0));
}

#[test]
fn clear_empties_queue() {
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs(&["a", "b"]));
    let _ = queue.take_events();
    queue.clear();
    assert_eq!(queue.count(), 0);
    assert_eq!(queue.current_index(), None);
    let events = queue.take_events();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, QueueEvent::CountChanged(0)))
            .count(),
        1
    );
}

#[test]
fn set_current_index_checks_range() {
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs(&["a", "b"]));
    assert!(queue.set_current_index(1));
    assert_eq!(current_id(&queue), "b");
    assert!(!queue.set_current_index(2));
    assert_eq!(current_id(&queue), "b");
}

#[test]
fn roles_give_song_fields_and_current_flag() {
    let mut queue = PlayQueue::with_seed(1);
    queue.replace(make_songs(&["a", "b"]), 1);
    assert_eq!(queue.entries()[0].song.title, "Title a");
    assert_ne!(queue.current_index(), Some(0));
    assert_eq!(queue.current_index(), Some(1));
    let _ = queue.take_events();

    assert!(queue.set_current_index(0));
    let events = queue.take_events();
    let flag_changes: Vec<(usize, bool)> = events
        .iter()
        .filter_map(|e| match e {
            QueueEvent::Diff(QueueDiff::CurrentFlagChanged { at, is_current }) => {
                Some((*at, *is_current))
            }
            _ => None,
        })
        .collect();
    assert_eq!(flag_changes, vec![(1, false), (0, true)]);
    assert_eq!(queue.current_index(), Some(0));
}

#[test]
fn repeat_modes_decide_at_the_end() {
    let mut queue = PlayQueue::with_seed(1);
    queue.replace(make_songs(&["a", "b", "c"]), 2);
    assert_eq!(queue.next_index(), None);
    assert_eq!(queue.previous_index(), Some(1));

    queue.set_repeat(RepeatMode::All);
    assert_eq!(queue.next_index(), Some(0));
    assert!(queue.set_current_index(0));
    assert_eq!(queue.previous_index(), Some(2));

    // Repeat one does not change the choice of the next song. The player handles it.
    queue.set_repeat(RepeatMode::One);
    assert_eq!(queue.next_index(), Some(1));
    assert!(queue.set_current_index(2));
    assert_eq!(queue.next_index(), None);

    queue.set_repeat(RepeatMode::Off);
    assert!(queue.set_current_index(0));
    assert_eq!(queue.previous_index(), None);
}

#[test]
fn go_to_next_and_previous_follow_the_rows() {
    let mut queue = PlayQueue::with_seed(1);
    queue.replace(make_songs(&["a", "b", "c"]), 0);
    assert!(queue.go_to_next());
    assert_eq!(current_id(&queue), "b");
    assert!(queue.go_to_next());
    assert!(!queue.go_to_next());
    assert_eq!(current_id(&queue), "c");
    assert!(queue.go_to_previous());
    assert_eq!(current_id(&queue), "b");
}

#[test]
fn shuffle_keeps_rows_and_plays_every_song_once() {
    let mut queue = PlayQueue::with_seed(7);
    let list = vec!["a", "b", "c", "d", "e", "f"];
    queue.replace(make_songs(&list), 2);
    queue.set_shuffle(true);
    assert_eq!(
        ids_of(&queue),
        list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>()
    );
    assert_eq!(current_id(&queue), "c");

    let walked = walk_forward(&mut queue);
    assert_eq!(walked.len(), list.len());
    assert_eq!(walked[0], "c");
    assert_eq!(walked.iter().collect::<HashSet<_>>().len(), list.len());

    // The walk back reverses the walk forward.
    let mut back = vec![current_id(&queue)];
    while queue.go_to_previous() {
        back.push(current_id(&queue));
    }
    back.reverse();
    assert_eq!(back, walked);
}

#[test]
fn shuffle_off_gives_row_order_again() {
    let mut queue = PlayQueue::with_seed(3);
    queue.replace(make_songs(&["a", "b", "c", "d"]), 1);
    queue.set_shuffle(true);
    queue.set_shuffle(false);
    assert_eq!(walk_forward(&mut queue), vec!["b", "c", "d"]);
}

#[test]
fn shuffle_repeat_all_wraps_to_the_first_song() {
    let mut queue = PlayQueue::with_seed(11);
    queue.replace(make_songs(&["a", "b", "c"]), 0);
    queue.set_shuffle(true);
    queue.set_repeat(RepeatMode::All);

    let mut walked = vec![current_id(&queue)];
    for _ in 0..3 {
        assert!(queue.go_to_next());
        walked.push(current_id(&queue));
    }
    assert_eq!(walked.len(), 4);
    assert_eq!(walked.last(), walked.first());
    assert_eq!(walked.iter().collect::<HashSet<_>>().len(), 3);
}

#[test]
fn shuffle_appended_song_plays_before_the_end() {
    let mut queue = PlayQueue::with_seed(5);
    queue.replace(make_songs(&["a", "b", "c"]), 0);
    queue.set_shuffle(true);
    queue.append(make_songs(&["x"]));
    let walked = walk_forward(&mut queue);
    assert_eq!(walked.len(), 4);
    assert!(walked.iter().any(|id| id == "x"));
}

#[test]
fn shuffle_play_next_is_the_next_song() {
    let mut queue = PlayQueue::with_seed(9);
    queue.replace(make_songs(&["a", "b", "c", "d"]), 0);
    queue.set_shuffle(true);
    queue.play_next(make_songs(&["x", "y"]));
    assert!(queue.go_to_next());
    assert_eq!(current_id(&queue), "x");
    assert!(queue.go_to_next());
    assert_eq!(current_id(&queue), "y");
}

#[test]
fn shuffle_jump_keeps_unplayed_songs_and_history() {
    let mut queue = PlayQueue::with_seed(13);
    queue.replace(make_songs(&["a", "b", "c", "d", "e"]), 0);
    queue.set_shuffle(true);
    assert!(queue.go_to_next());
    let second = current_id(&queue);

    // Pick a song that is not "a" and not the second song.
    let mut pick = None;
    for row in 0..queue.count() {
        let id = &queue.song_at(row).expect("song").id;
        if id != "a" && id != &second {
            pick = Some(row);
        }
    }
    let pick = pick.expect("picked row");
    let picked = queue.song_at(pick).expect("picked song").id.clone();
    assert!(queue.set_current_index(pick));
    assert!(queue.go_to_previous());
    assert_eq!(current_id(&queue), second);
    assert!(queue.go_to_next());
    assert_eq!(current_id(&queue), picked);
    assert_eq!(walk_forward(&mut queue).len(), 3);
}

#[test]
fn shuffle_remove_current_selects_next_song_in_order() {
    let mut queue = PlayQueue::with_seed(21);
    queue.replace(make_songs(&["a", "b", "c", "d"]), 0);
    queue.set_shuffle(true);
    let next = queue.next_index().expect("next index");
    let expected = queue.song_at(next).expect("next song").id.clone();
    assert!(queue.remove_at(queue.current_index().expect("current")));
    assert_eq!(current_id(&queue), expected);
}

#[test]
fn shuffle_by_album_plays_albums_in_track_order() {
    let mut queue = PlayQueue::with_seed(4);
    let mut songs = Vec::new();
    for track in (1..=2).rev() {
        for album in ["x", "y", "z"] {
            songs.push(Song {
                id: format!("{album}{track}"),
                album_id: album.to_owned(),
                track_number: track,
                ..Song::default()
            });
        }
    }
    queue.set_shuffle_style(ShuffleStyle::ByAlbum);
    queue.replace(songs, 0);
    queue.set_shuffle(true);
    let walked = walk_forward(&mut queue);
    assert_eq!(walked.len(), 6);
    assert_eq!(walked[0], "x2");
    let rest = &walked[1..];
    for album in ["y", "z"] {
        let pos1 = rest
            .iter()
            .position(|id| id == &format!("{album}1"))
            .expect("t1");
        let pos2 = rest
            .iter()
            .position(|id| id == &format!("{album}2"))
            .expect("t2");
        assert_eq!(pos2, pos1 + 1);
    }
}

#[test]
fn change_of_shuffle_style_builds_a_new_order_and_keeps_the_current_song() {
    let songs: Vec<Song> = (0..12)
        .map(|i| Song {
            id: i.to_string(),
            album_id: (i / 4).to_string(),
            track_number: i % 4,
            ..Song::default()
        })
        .collect();

    let mut unchanged = PlayQueue::with_seed(8);
    unchanged.replace(songs.clone(), 5);
    unchanged.set_shuffle(true);

    let mut changed = PlayQueue::with_seed(8);
    changed.replace(songs, 5);
    changed.set_shuffle(true);
    changed.set_shuffle_style(ShuffleStyle::ByAlbum);

    assert_eq!(current_id(&changed), "5");
    let after = walk_forward(&mut changed);
    assert_eq!(after[0], "5");
    assert_eq!(after.iter().collect::<HashSet<_>>().len(), 12);
    assert_ne!(after, walk_forward(&mut unchanged));
}

#[test]
fn style_does_not_change_the_rows_with_shuffle_off() {
    let mut queue = PlayQueue::with_seed(1);
    queue.replace(make_songs_owned(&ids("abcd")), 0);
    queue.set_shuffle_style(ShuffleStyle::ByAlbum);
    assert_eq!(walk_forward(&mut queue), ids("abcd"));
}

#[test]
fn update_song_changes_every_entry_of_the_song_and_keeps_the_current_song() {
    let mut queue = PlayQueue::with_seed(1);
    queue.replace(make_songs_owned(&ids("abca")), 3);
    let _ = queue.take_events();

    queue.update_song("a", |song| {
        song.rating = 4;
    });
    assert_eq!(queue.song_at(0).expect("row 0").rating, 4);
    assert_eq!(queue.song_at(3).expect("row 3").rating, 4);
    assert_eq!(queue.song_at(1).expect("row 1").rating, 0);

    let events = queue.take_events();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, QueueEvent::Diff(QueueDiff::EntryChanged { .. })))
            .count(),
        2
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, QueueEvent::CurrentSongDataChanged))
            .count(),
        1
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, QueueEvent::CurrentSongChanged))
    );
    assert_eq!(queue.current_index(), Some(3));
    assert_eq!(ids_of(&queue), ids("abca"));

    // Another song than the current song gives no CurrentSongDataChanged.
    queue.update_song("b", |song| {
        song.starred_at = String::from("x");
    });
    assert!(queue.song_at(1).expect("row 1").is_starred());
    let events_b = queue.take_events();
    assert!(
        !events_b
            .iter()
            .any(|e| matches!(e, QueueEvent::CurrentSongDataChanged))
    );

    // A song that is not in the queue changes nothing.
    queue.update_song("z", |_| {});
    assert!(queue.take_events().is_empty());
}

#[test]
fn the_filter_skips_songs_that_cannot_play_in_both_directions() {
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs_owned(&ids("abcde")));
    let _ = queue.take_events();

    queue.set_playable_filter(Some(Box::new(|song| song.id != "b" && song.id != "c")));
    let events = queue.take_events();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, QueueEvent::PlayableChanged))
            .count(),
        1
    );
    assert_eq!(queue.count(), 5);
    assert!(queue.is_playable(0));
    assert!(!queue.is_playable(1));
    assert!(!queue.is_playable(99));

    assert_eq!(queue.next_index_counting_skipped(), (Some(3), 2));
    assert!(queue.go_to_next());
    assert_eq!(current_id(&queue), "d");
    assert_eq!(queue.previous_index_counting_skipped(), (Some(0), 2));
    assert!(queue.go_to_previous());
    assert_eq!(current_id(&queue), "a");

    queue.set_playable_filter(None);
    assert_eq!(queue.next_index_counting_skipped(), (Some(1), 0));
}

#[test]
fn the_filter_skips_songs_at_the_end_of_the_queue_too() {
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs_owned(&ids("abc")));
    queue.set_playable_filter(Some(Box::new(|song| song.id == "a")));
    assert_eq!(queue.next_index_counting_skipped(), (None, 0));
    assert!(!queue.go_to_next());
    assert_eq!(current_id(&queue), "a");
}

#[test]
fn repeat_all_wraps_to_the_first_song_that_can_play() {
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs_owned(&ids("abcd")));
    queue.set_repeat(RepeatMode::All);
    queue.set_playable_filter(Some(Box::new(|song| song.id == "c" || song.id == "d")));
    assert!(queue.set_current_index(3));
    assert_eq!(queue.next_index_counting_skipped(), (Some(2), 2));
    assert_eq!(queue.previous_index_counting_skipped(), (Some(2), 0));
    assert!(queue.set_current_index(2));
    assert_eq!(queue.previous_index_counting_skipped(), (Some(3), 2));
}

#[test]
fn a_queue_with_no_song_that_can_play_has_no_next_song_also_with_repeat_all() {
    let mut queue = PlayQueue::with_seed(1);
    queue.append(make_songs_owned(&ids("abc")));
    queue.set_repeat(RepeatMode::All);
    queue.set_playable_filter(Some(Box::new(|_| false)));
    assert_eq!(queue.next_index(), None);
    assert_eq!(queue.previous_index(), None);

    // One song that can play and is the current song: repeat all gives the song itself.
    queue.set_playable_filter(Some(Box::new(|song| song.id == "a")));
    assert_eq!(queue.next_index_counting_skipped(), (Some(0), 2));
}

#[test]
fn the_shuffle_order_skips_the_songs_that_cannot_play_and_visits_the_others_once() {
    let mut queue = PlayQueue::with_seed(7);
    queue.append(make_songs_owned(&ids("abcdefgh")));
    queue.set_shuffle(true);
    queue.set_playable_filter(Some(Box::new(|song| {
        song.id != "b" && song.id != "e" && song.id != "f"
    })));
    let visited = walk_forward(&mut queue);
    for blocked in ["b", "e", "f"] {
        assert!(!visited.iter().any(|id| id == blocked) || visited[0] == blocked);
    }
    let unique: HashSet<&String> = visited.iter().collect();
    assert_eq!(unique.len(), visited.len());
}

#[test]
fn refresh_playable_sends_the_signal() {
    let mut queue = PlayQueue::with_seed(1);
    queue.refresh_playable();
    assert_eq!(queue.take_events(), vec![QueueEvent::PlayableChanged]);
}

#[test]
fn upcoming_rows_follow_play_order_without_repeat() {
    let mut queue = PlayQueue::with_seed(1);
    queue.replace(make_songs(&["a", "b", "c", "d"]), 1);
    queue.set_repeat(RepeatMode::All);
    assert_eq!(queue.upcoming_rows(), vec![2, 3]);
}

#[test]
fn playback_modes_defaults_and_clamping() {
    let mut modes = PlaybackModes::new();
    assert!(!modes.stop_after_current());
    assert_eq!(modes.shuffle_style(), ShuffleStyle::Random);
    assert!(!modes.auto_continue());
    assert_eq!(modes.repeat_count(), flutterplay_queue::DEFAULT_REPEAT_COUNT);

    assert!(modes.set_repeat_count(5));
    assert_eq!(modes.repeat_count(), 5);
    assert!(modes.set_repeat_count(0));
    assert_eq!(modes.repeat_count(), MIN_REPEAT_COUNT);
    assert!(!modes.set_repeat_count(-5));
    assert_eq!(modes.repeat_count(), MIN_REPEAT_COUNT);
    assert!(modes.set_repeat_count(99));
    assert_eq!(modes.repeat_count(), MAX_REPEAT_COUNT);
    assert!(!modes.set_repeat_count(MAX_REPEAT_COUNT));
}

#[test]
fn queue_mode_setters_emit_an_event_only_when_the_value_changes() {
    let mut queue = PlayQueue::with_seed(1);
    queue.replace(make_songs(&["a", "b"]), 0);
    queue.take_events();

    queue.set_auto_continue(false);
    queue.set_repeat_count(flutterplay_queue::DEFAULT_REPEAT_COUNT);
    queue.set_shuffle_style(ShuffleStyle::Random);
    assert!(queue.take_events().is_empty());

    queue.set_auto_continue(true);
    queue.set_repeat_count(99);
    queue.set_shuffle_style(ShuffleStyle::Weighted);
    let events = queue.take_events();
    assert_eq!(events.len(), 3, "{events:?}");
    assert!(
        events
            .iter()
            .all(|event| matches!(event, QueueEvent::ModesChanged(_)))
    );
    let modes = *queue.modes();
    assert!(modes.auto_continue());
    assert_eq!(modes.repeat_count(), MAX_REPEAT_COUNT);
    assert_eq!(modes.shuffle_style(), ShuffleStyle::Weighted);

    queue.set_repeat_count(MAX_REPEAT_COUNT);
    queue.set_auto_continue(true);
    assert!(queue.take_events().is_empty());
}

#[test]
fn play_order_keeps_full_shuffle_order_and_playable_flags() {
    use flutterplay_queue::PlayOrderEntry;

    let mut queue = PlayQueue::with_seed(7);
    queue.replace(make_songs(&["a", "b", "c", "d", "e"]), 0);
    queue.set_shuffle(true);
    queue.set_playable_filter(Some(Box::new(|song| song.id != "c")));

    let initial_order = queue.play_order();
    assert_eq!(initial_order.len(), 5);
    assert_eq!(initial_order[0].id, queue.current_entry_id());
    assert!(initial_order.iter().all(|entry| {
        let row = queue
            .entries()
            .iter()
            .position(|e| e.id == entry.id)
            .expect("entry in queue");
        entry.playable == (queue.entries()[row].song.id != "c")
    }));

    // Advancing and rewinding does not alter the play order; stepping skips unplayable entries.
    assert!(queue.go_to_next());
    assert_eq!(queue.play_order(), initial_order);
    let second_id = queue.current_entry_id();
    while queue.go_to_next() {
        assert_ne!(queue.current_song().expect("song").id, "c");
    }
    assert_eq!(queue.play_order(), initial_order);
    while queue.go_to_previous() {
        assert_ne!(queue.current_song().expect("song").id, "c");
    }
    assert_eq!(queue.current_entry_id(), initial_order[0].id);

    // Repeat All wraps across the ends of the full play order.
    queue.set_repeat(RepeatMode::All);
    assert!(queue.go_to_previous());
    let expected_last = initial_order
        .iter()
        .rev()
        .find(|entry| entry.playable)
        .copied()
        .expect("last playable");
    assert_eq!(
        PlayOrderEntry {
            id: queue.current_entry_id(),
            playable: true
        },
        expected_last
    );

    // Next wraps forward back to initial_order[0], then advances to second_id.
    assert!(queue.go_to_next());
    assert_eq!(queue.current_entry_id(), initial_order[0].id);
    assert!(queue.go_to_next());
    assert_eq!(queue.current_entry_id(), second_id);
}

#[test]
fn a_random_row_is_in_the_list_and_a_shuffled_replace_starts_the_order_with_it() {
    let mut queue = PlayQueue::new();
    assert_eq!(queue.random_row(0), 0);
    queue.seed_random(7);
    queue.set_shuffle(true);
    let letters = "abcdefghij";
    for _ in 0..20 {
        let row = queue.random_row(letters.len());
        assert!(row < letters.len());
        queue.replace(make_songs_owned(&ids(letters)), row);
        let order = queue.play_order();
        assert_eq!(order.len(), letters.len());
        assert_eq!(order[0].id, queue.entries()[row].id);
    }
}
