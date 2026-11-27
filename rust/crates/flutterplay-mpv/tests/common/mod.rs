// SPDX-License-Identifier: GPL-3.0-or-later
//! Helpers for the tests against a real mpv core.
//! They include an event loop that replaces the Qt event loop, and `QSignalSpy`.
//! They include the WAV file of the click track (`clicktrack.cpp` of the C++ code).

#![allow(dead_code)]

use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use flutterplay_mpv::{MpvPlayer, Options, PlayerEvent};

/// The time that a test waits for an event of mpv.
pub const WAIT: Duration = Duration::from_millis(10_000);

/// A player with the event loop of a test.
/// `events` holds all events since the start, like a `QSignalSpy` for each signal.
/// A test takes the length of `events` as a mark. It then counts the events after the mark.
pub struct Harness {
    pub player: MpvPlayer,
    pub events: Vec<PlayerEvent>,
    notify: Arc<(Mutex<bool>, Condvar)>,
}

impl Harness {
    pub fn new(options: &Options) -> Self {
        let notify = Arc::new((Mutex::new(false), Condvar::new()));
        let signal = Arc::clone(&notify);
        let player = MpvPlayer::new(options, move || {
            let (flag, condition) = &*signal;
            *flag.lock().unwrap() = true;
            condition.notify_all();
        })
        .expect("mpv starts");
        let mut harness = Self {
            player,
            events: Vec::new(),
            notify,
        };
        harness.pump(Duration::ZERO);
        harness
    }

    /// A player with the null audio output. The null output plays in real time.
    pub fn null() -> Self {
        Self::new(&Options {
            audio_output: "null".to_owned(),
            ..Options::default()
        })
    }

    /// Take the events that the calls of the player made. This is the synchronous signal of Qt.
    pub fn collect(&mut self) {
        let events = self.player.take_events();
        self.events.extend(events);
    }

    /// Wait for a wakeup of mpv or for the deadline of the player, but not longer than `timeout`.
    /// Then read the events.
    pub fn pump(&mut self, timeout: Duration) {
        let mut limit = timeout;
        if let Some(deadline) = self.player.next_deadline() {
            limit = limit.min(deadline.saturating_duration_since(Instant::now()));
        }
        {
            let (flag, condition) = &*self.notify;
            let guard = flag.lock().unwrap();
            let (mut guard, _) = condition
                .wait_timeout_while(guard, limit, |woken| !*woken)
                .unwrap();
            *guard = false;
        }
        let events = self.player.process_events();
        self.events.extend(events);
    }

    /// Run the event loop for `duration` (`QTest::qWait`).
    pub fn wait(&mut self, duration: Duration) {
        let end = Instant::now() + duration;
        loop {
            let now = Instant::now();
            if now >= end {
                return;
            }
            self.pump(end - now);
        }
    }

    /// Run the event loop until `condition` is true or until `timeout` has passed.
    /// (`QTRY_VERIFY_WITH_TIMEOUT`). Return the last value of the condition.
    ///
    /// The loop has the steps of `QTRY`. It checks the condition, and it reads the events once.
    /// Then it waits the full step (50 ms) before it checks again.
    /// The race of a test with mpv has the same size as in the C++ test.
    pub fn wait_until(
        &mut self,
        timeout: Duration,
        mut condition: impl FnMut(&mut Self) -> bool,
    ) -> bool {
        if condition(self) {
            return true;
        }
        self.pump(Duration::ZERO);
        let timeout_ms = timeout.as_millis() as u64;
        let step = if timeout_ms < 350 {
            timeout_ms / 7 + 1
        } else {
            50
        };
        let mut elapsed = 0;
        while elapsed < timeout_ms && !condition(self) {
            self.wait(Duration::from_millis(step));
            elapsed += step;
        }
        condition(self)
    }

    /// Run the event loop until `condition` is true or until `timeout` has passed.
    /// Return at the first event that makes it true (`QSignalSpy::wait`).
    pub fn wait_signal(
        &mut self,
        timeout: Duration,
        mut condition: impl FnMut(&mut Self) -> bool,
    ) -> bool {
        let end = Instant::now() + timeout;
        loop {
            if condition(self) {
                return true;
            }
            let now = Instant::now();
            if now >= end {
                return false;
            }
            self.pump((end - now).min(Duration::from_millis(50)));
        }
    }

    /// Return the number of events after `mark` that `matches` accepts.
    pub fn count_since(&self, mark: usize, matches: impl Fn(&PlayerEvent) -> bool) -> usize {
        self.events[mark..].iter().filter(|e| matches(e)).count()
    }

    /// Return the events after `mark` that `matches` accepts.
    pub fn since(&self, mark: usize, matches: impl Fn(&PlayerEvent) -> bool) -> Vec<&PlayerEvent> {
        self.events[mark..].iter().filter(|e| matches(e)).collect()
    }

    /// Wait until `count` events after `mark` match (`QSignalSpy::wait`).
    pub fn wait_signal_count(
        &mut self,
        mark: usize,
        count: usize,
        matches: impl Fn(&PlayerEvent) -> bool + Copy,
    ) -> bool {
        self.wait_signal(WAIT, |h| h.count_since(mark, matches) >= count)
    }

    /// Wait until `count` events after `mark` match (`QTRY_COMPARE` on the count of a spy).
    pub fn wait_count(
        &mut self,
        mark: usize,
        count: usize,
        matches: impl Fn(&PlayerEvent) -> bool + Copy,
    ) -> bool {
        self.wait_until(WAIT, |h| h.count_since(mark, matches) >= count)
    }
}

pub fn is_loaded(event: &PlayerEvent) -> bool {
    matches!(event, PlayerEvent::FileLoaded)
}

pub fn is_restarted(event: &PlayerEvent) -> bool {
    matches!(event, PlayerEvent::PlaybackRestarted)
}

pub fn is_ended(event: &PlayerEvent) -> bool {
    matches!(event, PlayerEvent::FileEnded { .. })
}

pub fn is_error(event: &PlayerEvent) -> bool {
    matches!(event, PlayerEvent::ErrorOccurred(_))
}

pub fn is_stream_info(event: &PlayerEvent) -> bool {
    matches!(event, PlayerEvent::StreamInfoChanged(_))
}

/// Write a WAV test file with 16 bit mono samples at 8000 Hz.
/// The file has a short click at the start of each second. The file is silent between the clicks.
pub fn write_click_track(path: &Path, seconds: u32) {
    const SAMPLE_RATE: u32 = 8000;
    const CLICK_SAMPLES: u32 = 40;
    const CLICK_LEVEL: i16 = 20000;
    let sample_count = seconds * SAMPLE_RATE;
    let data_size = sample_count * 2;
    let mut data = Vec::with_capacity(44 + data_size as usize);
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&(36 + data_size).to_le_bytes());
    data.extend_from_slice(b"WAVEfmt ");
    data.extend_from_slice(&16_u32.to_le_bytes()); // size of the fmt block
    data.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    data.extend_from_slice(&1_u16.to_le_bytes()); // mono
    data.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    data.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // bytes per second
    data.extend_from_slice(&2_u16.to_le_bytes()); // bytes per sample frame
    data.extend_from_slice(&16_u16.to_le_bytes()); // bits per sample
    data.extend_from_slice(b"data");
    data.extend_from_slice(&data_size.to_le_bytes());
    for index in 0..sample_count {
        let sample = if index % SAMPLE_RATE < CLICK_SAMPLES {
            CLICK_LEVEL
        } else {
            0
        };
        data.extend_from_slice(&sample.to_le_bytes());
    }
    std::fs::write(path, data).expect("the click track is written");
}

/// One tone of [`write_tones`].
#[derive(Clone, Copy)]
pub struct Tone {
    pub hz: f64,
    pub amplitude: f64,
}

/// Write a WAV file with the sum of some sines (`Wav::writeTones` of the C++ tests).
/// The sum is moved into the range of the samples. A sum above full scale clips.
/// With `square`, the tones are square waves.
pub fn write_tones(
    path: &Path,
    tones: &[Tone],
    seconds: f64,
    square: bool,
    sample_rate: u32,
    channels: u16,
) -> String {
    let samples = (seconds * f64::from(sample_rate)) as u32;
    let frame_bytes = 2 * u32::from(channels);
    let mut data = Vec::new();
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&(36 + samples * frame_bytes).to_le_bytes());
    data.extend_from_slice(b"WAVEfmt ");
    data.extend_from_slice(&16_u32.to_le_bytes());
    data.extend_from_slice(&1_u16.to_le_bytes());
    data.extend_from_slice(&channels.to_le_bytes());
    data.extend_from_slice(&sample_rate.to_le_bytes());
    data.extend_from_slice(&(sample_rate * frame_bytes).to_le_bytes());
    data.extend_from_slice(&(frame_bytes as u16).to_le_bytes());
    data.extend_from_slice(&16_u16.to_le_bytes());
    data.extend_from_slice(b"data");
    data.extend_from_slice(&(samples * frame_bytes).to_le_bytes());
    for index in 0..samples {
        let mut sum = 0.0;
        for tone in tones {
            let phase = (2.0 * std::f64::consts::PI * tone.hz * f64::from(index)
                / f64::from(sample_rate))
            .sin();
            sum += tone.amplitude
                * if square {
                    if phase >= 0.0 { 1.0 } else { -1.0 }
                } else {
                    phase
                };
        }
        let value = (sum.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        for _ in 0..channels {
            data.extend_from_slice(&value.to_le_bytes());
        }
    }
    std::fs::write(path, data).expect("the tone file is written");
    path.to_str().unwrap().to_owned()
}

/// Write a mono WAV file with one sine (`Wav::writeSine`): amplitude 0.25.
pub fn write_sine(path: &Path, hz: f64, seconds: f64, sample_rate: u32) -> String {
    write_tones(
        path,
        &[Tone {
            hz,
            amplitude: 0.25,
        }],
        seconds,
        false,
        sample_rate,
        1,
    )
}

/// The RMS of a mono 16 bit WAV file between two times, or -1 when the file cannot be read or the
/// span is empty (`Wav::rms`).
pub fn rms(path: &Path, from_seconds: f64, to_seconds: f64, sample_rate: u32) -> f64 {
    let Ok(bytes) = std::fs::read(path) else {
        return -1.0;
    };
    let header = 44;
    let mut sum = 0.0;
    let mut count = 0_u64;
    let first = (from_seconds * f64::from(sample_rate)) as usize;
    let last = (to_seconds * f64::from(sample_rate)) as usize;
    for frame in first..last {
        let at = header + frame * 2;
        if at + 2 > bytes.len() {
            break;
        }
        let sample = f64::from(i16::from_le_bytes([bytes[at], bytes[at + 1]]));
        sum += sample * sample;
        count += 1;
    }
    if count > 0 {
        (sum / count as f64).sqrt()
    } else {
        -1.0
    }
}
