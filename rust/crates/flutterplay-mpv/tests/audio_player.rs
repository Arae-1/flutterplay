// SPDX-License-Identifier: GPL-3.0-or-later
//! Test of `MpvAudioPlayer` as `AudioPlayer` with a recording `PlayerEvents` sink.
//! This test has no C++ original.
//! It covers the mapping from the mpv events to `PlayerEvents`.

mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::write_click_track;
use flutterplay_mpv::{MpvAudioPlayer, Options};
use flutterplay_platform::{
    AnalysisFrame, AudioPlayer, EngineState, LoadRequest, NextTrack, PlayerEvents, PositionSample,
    StreamInfo,
};

#[derive(Debug, Clone, PartialEq)]
enum Seen {
    Position(PositionSample),
    State(EngineState),
    Track(u64),
    Levels,
    Duration(Option<i64>),
    Info(StreamInfo),
}

#[derive(Default)]
struct Recorder {
    seen: Mutex<Vec<Seen>>,
}

impl Recorder {
    fn push(&self, item: Seen) {
        self.seen.lock().unwrap().push(item);
    }

    fn states(&self) -> Vec<EngineState> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .filter_map(|item| match item {
                Seen::State(state) => Some(state.clone()),
                _ => None,
            })
            .collect()
    }

    fn wait(&self, what: impl Fn(&[Seen]) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            if what(&self.seen.lock().unwrap()) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }
}

impl PlayerEvents for Recorder {
    fn position(&self, sample: PositionSample) {
        self.push(Seen::Position(sample));
    }
    fn state(&self, state: EngineState) {
        self.push(Seen::State(state));
    }
    fn track_changed(&self, token: u64) {
        self.push(Seen::Track(token));
    }
    fn levels(&self, _frame: AnalysisFrame) {
        self.push(Seen::Levels);
    }
    fn duration(&self, duration_ms: Option<i64>) {
        self.push(Seen::Duration(duration_ms));
    }
    fn stream_info(&self, info: StreamInfo) {
        self.push(Seen::Info(info));
    }
}

fn player(recorder: &Arc<Recorder>) -> MpvAudioPlayer {
    MpvAudioPlayer::new(
        &Options {
            audio_output: "null".to_owned(),
            ..Options::default()
        },
        Arc::clone(recorder) as Arc<dyn PlayerEvents>,
    )
    .expect("mpv starts")
}

fn request(token: u64, url: &str) -> LoadRequest {
    LoadRequest {
        token,
        url: url.to_owned(),
        ..LoadRequest::default()
    }
}

#[test]
fn plays_a_file_and_reports_position_and_end() {
    let dir = tempfile::tempdir().unwrap();
    let track = dir.path().join("short.wav");
    write_click_track(&track, 2);
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);
    engine.load(request(1, track.to_str().unwrap()));
    assert!(recorder.wait(|seen| {
        seen.iter()
            .any(|s| matches!(s, Seen::State(EngineState::Ended)))
    }));
    let states = recorder.states();
    assert_eq!(states.first(), Some(&EngineState::Loading));
    assert!(states.contains(&EngineState::Ready));
    assert_eq!(states.last(), Some(&EngineState::Ended));
    let seen = recorder.seen.lock().unwrap();
    let positions: Vec<_> = seen
        .iter()
        .filter_map(|s| match s {
            Seen::Position(p) => Some(*p),
            _ => None,
        })
        .collect();
    assert!(!positions.is_empty());
    assert!(positions.windows(2).all(|w| w[1].clock_ns >= w[0].clock_ns));
}

#[test]
fn a_next_track_gives_track_changed() {
    let dir = tempfile::tempdir().unwrap();
    let track = dir.path().join("short.wav");
    write_click_track(&track, 2);
    let url = track.to_str().unwrap();
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);
    engine.load(LoadRequest {
        next: Some(NextTrack {
            token: 7,
            url: url.to_owned(),
            replaygain_db: None,
            cache_key: String::new(),
        }),
        ..request(1, url)
    });
    assert!(recorder.wait(|seen| seen.contains(&Seen::Track(7))));
    assert!(recorder.wait(|seen| {
        seen.iter()
            .any(|s| matches!(s, Seen::State(EngineState::Ended)))
    }));
    // No state change between the two files: the end comes once, after the track change.
    let seen = recorder.seen.lock().unwrap();
    let ended = seen
        .iter()
        .filter(|s| matches!(s, Seen::State(EngineState::Ended)))
        .count();
    assert_eq!(ended, 1);
}

#[test]
fn a_missing_file_gives_error_and_an_empty_url_gives_idle() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing.wav");
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);
    engine.load(request(1, missing.to_str().unwrap()));
    assert!(recorder.wait(|seen| {
        seen.iter()
            .any(|s| matches!(s, Seen::State(EngineState::Error(_))))
    }));
    let track = dir.path().join("long.wav");
    write_click_track(&track, 5);
    engine.load(request(2, track.to_str().unwrap()));
    assert!(recorder.wait(|seen| {
        seen.iter()
            .filter(|s| matches!(s, Seen::State(EngineState::Ready)))
            .count()
            >= 1
    }));
    engine.load(request(0, ""));
    assert!(recorder.wait(|seen| seen.contains(&Seen::State(EngineState::Idle))));
}

#[test]
fn analysis_gives_levels() {
    let dir = tempfile::tempdir().unwrap();
    let track = dir.path().join("long.wav");
    write_click_track(&track, 5);
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);
    engine.set_analysis_enabled(true);
    engine.load(request(1, track.to_str().unwrap()));
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end && !recorder.seen.lock().unwrap().contains(&Seen::Levels) {
        engine.request_analysis();
        std::thread::sleep(Duration::from_millis(33));
    }
    assert!(recorder.seen.lock().unwrap().contains(&Seen::Levels));
}

/// The number of `Ready` states after the first `mark` states.
fn ready_in(seen: &[Seen], mark: usize) -> usize {
    seen.iter()
        .filter_map(|item| match item {
            Seen::State(state) => Some(state),
            _ => None,
        })
        .skip(mark)
        .filter(|state| **state == EngineState::Ready)
        .count()
}

#[test]
fn one_load_and_one_seek_give_one_ready_each() {
    let dir = tempfile::tempdir().unwrap();
    let track = dir.path().join("long.wav");
    write_click_track(&track, 20);
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);
    engine.load(LoadRequest {
        start_paused: true,
        ..request(1, track.to_str().unwrap())
    });
    assert!(recorder.wait(|seen| ready_in(seen, 0) >= 1));
    // A second restart of the same load would come soon after the first.
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(ready_in(&recorder.seen.lock().unwrap(), 0), 1);
    let mark = recorder.states().len();
    engine.seek(5_000);
    assert!(recorder.wait(|seen| ready_in(seen, mark) >= 1));
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(ready_in(&recorder.seen.lock().unwrap(), mark), 1);
}

#[test]
fn a_next_track_set_after_the_load_gives_track_changed() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.wav");
    let second = dir.path().join("second.wav");
    write_click_track(&first, 3);
    write_click_track(&second, 2);
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);
    engine.load(request(1, first.to_str().unwrap()));
    assert!(recorder.wait(|seen| ready_in(seen, 0) >= 1));
    engine.set_next(Some(NextTrack {
        token: 7,
        url: second.to_str().unwrap().to_owned(),
        replaygain_db: None,
        cache_key: String::new(),
    }));
    assert!(recorder.wait(|seen| seen.contains(&Seen::Track(7))));
    assert!(recorder.wait(|seen| {
        seen.iter()
            .any(|s| matches!(s, Seen::State(EngineState::Ended)))
    }));
    let states = recorder.states();
    let ended = states
        .iter()
        .filter(|state| **state == EngineState::Ended)
        .count();
    assert_eq!(ended, 1, "no state change between the two files");
}

#[test]
fn a_next_track_removed_after_the_load_ends_the_playback() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.wav");
    let second = dir.path().join("second.wav");
    write_click_track(&first, 2);
    write_click_track(&second, 2);
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);
    engine.load(LoadRequest {
        next: Some(NextTrack {
            token: 7,
            url: second.to_str().unwrap().to_owned(),
            replaygain_db: None,
            cache_key: String::new(),
        }),
        ..request(1, first.to_str().unwrap())
    });
    assert!(recorder.wait(|seen| ready_in(seen, 0) >= 1));
    engine.set_next(None);
    assert!(recorder.wait(|seen| {
        seen.iter()
            .any(|s| matches!(s, Seen::State(EngineState::Ended)))
    }));
    assert!(!recorder.seen.lock().unwrap().contains(&Seen::Track(7)));
}

#[test]
fn the_duration_and_the_stream_information_come_as_events() {
    let dir = tempfile::tempdir().unwrap();
    let track = dir.path().join("long.wav");
    write_click_track(&track, 4);
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);
    engine.load(request(1, track.to_str().unwrap()));
    assert!(recorder.wait(|seen| {
        seen.iter()
            .any(|s| matches!(s, Seen::Duration(Some(ms)) if (3_900..=4_100).contains(ms)))
    }));
    assert!(recorder.wait(|seen| {
        seen.iter()
            .any(|s| matches!(s, Seen::Info(info) if info.channels > 0 && info.sample_rate > 0 && !info.codec.is_empty()))
    }));
}

#[test]
fn stop_gives_idle() {
    let dir = tempfile::tempdir().unwrap();
    let track = dir.path().join("long.wav");
    write_click_track(&track, 10);
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);
    engine.load(request(1, track.to_str().unwrap()));
    assert!(recorder.wait(|seen| ready_in(seen, 0) >= 1));
    engine.stop();
    assert!(recorder.wait(|seen| seen.contains(&Seen::State(EngineState::Idle))));
}

/// Serve the file once as a stream that cannot seek: no length and no range requests. Return the address.
fn serve_stream_without_seek(path: &std::path::Path) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let data = std::fs::read(path).unwrap();
    std::thread::spawn(move || {
        // mpv can open the address more than once to probe it.
        while let Ok((mut socket, _)) = listener.accept() {
            let mut request = [0u8; 2048];
            let _ = socket.read(&mut request);
            let head = "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nConnection: close\r\n\r\n";
            if socket.write_all(head.as_bytes()).is_err() || socket.write_all(&data).is_err() {
                continue;
            }
        }
    });
    format!("http://{address}/stream.wav")
}

#[test]
fn can_seek_to_follows_the_seek_state_of_mpv_without_a_wait() {
    let dir = tempfile::tempdir().unwrap();
    let track = dir.path().join("long.wav");
    write_click_track(&track, 20);
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);
    // No file: no seek works, as in mpv.
    assert!(!engine.can_seek_to(1_000));

    // A file that mpv can seek in.
    engine.load(request(1, track.to_str().unwrap()));
    // The load gives "no" at once, before the file is loaded.
    assert!(!engine.can_seek_to(1_000));
    assert!(recorder.wait(|seen| ready_in(seen, 0) >= 1));
    assert!(engine.can_seek_to(1_000));
    assert!(engine.can_seek_to(19_000));

    // A stream that cannot seek: only the part that mpv has read.
    let url = serve_stream_without_seek(&track);
    let mark = recorder.states().len();
    engine.load(request(2, &url));
    assert!(!engine.can_seek_to(1_000));
    assert!(recorder.wait(|seen| ready_in(seen, mark) >= 1));
    let end = Instant::now() + Duration::from_secs(10);
    while !engine.can_seek_to(1_000) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(engine.can_seek_to(1_000), "inside the cache");
    assert!(!engine.can_seek_to(3_600_000), "behind the cache");

    // The empty address stops the player and gives "no" at once.
    engine.stop();
    assert!(!engine.can_seek_to(1_000));
}

#[test]
fn pitch_correction_is_on_and_can_change() {
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);
    assert_eq!(engine.pitch_correction(), Some(true));
    engine.set_pitch_correction(false);
    assert!(wait_for(|| engine.pitch_correction() == Some(false)));
    engine.set_pitch_correction(true);
    assert!(wait_for(|| engine.pitch_correction() == Some(true)));
}

/// Poll `what` for up to two seconds. Return the last answer.
fn wait_for(what: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        if what() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    what()
}

/// The last position of the sample list, in microseconds.
fn last_position_us(recorder: &Recorder) -> Option<i64> {
    recorder
        .seen
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find_map(|item| match item {
            Seen::Position(sample) => Some(sample.media_us),
            _ => None,
        })
}

/// mpv shows a position before the target after a seek of a file that played a little and is paused.
/// The engine shows the target.
#[test]
fn a_seek_of_a_paused_file_shows_the_target_after_a_short_play() {
    let dir = tempfile::tempdir().unwrap();
    let track = dir.path().join("long.wav");
    write_click_track(&track, 30);
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);
    engine.load(request(1, track.to_str().unwrap()));
    assert!(recorder.wait(|seen| ready_in(seen, 0) >= 1));
    std::thread::sleep(Duration::from_millis(100));
    engine.set_paused(true);
    let mark = recorder.states().len();
    engine.seek(700);
    engine.set_paused(true);
    assert!(recorder.wait(|seen| ready_in(seen, mark) >= 1));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(last_position_us(&recorder), Some(700_000));
}

#[test]
fn the_position_follows_mpv_again_after_the_file_plays_on() {
    let dir = tempfile::tempdir().unwrap();
    let track = dir.path().join("long.wav");
    write_click_track(&track, 30);
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);
    engine.load(request(1, track.to_str().unwrap()));
    assert!(recorder.wait(|seen| ready_in(seen, 0) >= 1));
    std::thread::sleep(Duration::from_millis(100));
    engine.set_paused(true);
    engine.seek(700);
    std::thread::sleep(Duration::from_millis(300));
    engine.set_paused(false);
    assert!(wait_for(|| {
        last_position_us(&recorder).is_some_and(|position| position > 800_000)
    }));
}

#[test]
fn gapless_next_track_plays_after_prior_pause() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.wav");
    let second = dir.path().join("second.wav");
    write_click_track(&first, 2);
    write_click_track(&second, 2);
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);
    engine.set_paused(true);
    engine.load(LoadRequest {
        next: Some(NextTrack {
            token: 7,
            url: second.to_str().unwrap().to_owned(),
            replaygain_db: None,
            cache_key: String::new(),
        }),
        ..request(1, first.to_str().unwrap())
    });
    assert!(recorder.wait(|seen| seen.contains(&Seen::Track(7))));
    assert!(recorder.wait(|seen| {
        seen.iter()
            .any(|s| matches!(s, Seen::State(EngineState::Ended)))
    }));
    assert!(last_position_us(&recorder).is_some_and(|pos| pos > 1_000_000));
}

#[test]
fn superseded_load_does_not_emit_idle_or_ended_for_replaced_track() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.wav");
    let second = dir.path().join("second.wav");
    write_click_track(&first, 10);
    write_click_track(&second, 2);
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);
    engine.load(request(1, first.to_str().unwrap()));
    assert!(recorder.wait(|seen| ready_in(seen, 0) >= 1));
    let mark = recorder.states().len();
    engine.load(request(2, second.to_str().unwrap()));
    assert!(recorder.wait(|seen| ready_in(seen, mark) >= 1));
    let after_replace: Vec<_> = recorder.states().into_iter().skip(mark).collect();
    assert!(
        !after_replace.contains(&EngineState::Idle),
        "replacing a playing track must not emit Idle: {after_replace:?}"
    );
    assert!(
        !after_replace.contains(&EngineState::Ended),
        "replacing a playing track must not emit Ended before the new track finishes: {after_replace:?}"
    );
    assert!(recorder.wait(|seen| {
        seen.iter()
            .any(|s| matches!(s, Seen::State(EngineState::Ended)))
    }));
}

#[test]
fn audio_output_devices_and_settings_round_trip() {
    let recorder = Arc::new(Recorder::default());
    let engine = player(&recorder);

    let initial = engine.audio_output_settings();
    assert_eq!(initial.device, "auto");
    assert!(!initial.exclusive);
    assert!(initial.gapless);

    let devices = engine.list_audio_devices();
    assert!(
        devices.iter().any(|d| d.name == "auto"),
        "expected 'auto' in audio-device-list: {devices:?}"
    );

    engine.set_audio_device("null");
    engine.set_audio_exclusive(true);
    engine.set_gapless_audio(false);
    let updated = engine.audio_output_settings();
    assert_eq!(updated.device, "null");
    assert!(updated.exclusive);
    assert!(!updated.gapless);

    engine.set_audio_device("");
    assert_eq!(engine.audio_output_settings().device, "auto");
}
