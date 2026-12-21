// SPDX-License-Identifier: GPL-3.0-or-later
//! Wrapper of one libmpv handle (`mpvplayer.*` of the C++ code).
//!
//! The player lives in one thread. All its functions run in that thread.
//! The commands run asynchronously. A failed command is reported as [`PlayerEvent::ErrorOccurred`].
//!
//! The wrapper sets `vid=no`, `audio-display=no`, `gapless-audio=yes`, `prefetch-playlist=yes`,
//! `idle=yes`, and `keep-open=no`.
//!
//! The C++ player sends Qt signals. This player collects the same signals as [`PlayerEvent`] values.
//! The owner calls [`MpvPlayer::process_events`] when the wakeup function ran, and when
//! [`MpvPlayer::next_deadline`] has passed. The C++ player used a queued call and a `QTimer` for this.
//!
//! Gapless playback: the player keeps at most one file after the current file in the mpv playlist
//! ([`MpvPlayer::set_next`]).
//! When the current file ends, mpv goes on with that file at once.
//! Then [`PlayerEvent::FileEnded`] has `continues` set. The state of the player does not leave `Playing` in this case.
//! The commands that change the playlist run in mpv later than the call.
//! The player reads the replies of mpv. The replies come in the same order as the events of mpv.
//! So `continues` tells what mpv did. This holds also when the playlist changed in the moment that the file ended.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use flutterplay_platform::{AnalysisFrame, AudioDeviceInfo, AudioOutputSettings, EqSettings};
use flutterplay_playback::equalizer::{
    EqualizerSettingsExt, VALUES, band_filter_name, filter_label, volume_filter_name,
};
use flutterplay_playback::{
    AnalysisMetadata, EndReason, PlaybackState, StreamInfo, analysis_filter_spec,
    analysis_property, derive_playback_state, parse_analysis, redact_url_queries,
};

use crate::ffi::{
    EndFileReason, Event, Handle, Node, ObserveFormat, PropertyValue, ReplyKind, error_string,
};

/// Values of `reply_userdata`. A reply with an error is reported to the user.
const COMMAND_REPLY: u64 = 1;
/// The replies of the commands that change the playlist.
/// Each reply tells what the playlist of mpv holds now.
const LOAD_REPLY: u64 = 2;
const STOP_REPLY: u64 = 3;
const CLEAR_REPLY: u64 = 4;
const APPEND_REPLY: u64 = 5;
/// The replies of the commands that set the equalizer.
const EQUALIZER_LIVE_REPLY: u64 = 6;
const EQUALIZER_CHAIN_REPLY: u64 = 7;
/// The reply of a new filter chain for the measurement filter.
/// It tells nothing to the user of the player.
const ANALYSIS_CHAIN_REPLY: u64 = 8;
/// The reply of the property `af-metadata/<label>`.
const ANALYSIS_REPLY: u64 = 9;
const GAIN_REPLY: u64 = 10;
/// The `reply_userdata` of the observed property `audio-bitrate`.
const BIT_RATE_OBSERVER: u64 = 11;
/// The reply of setting `pause`. Tracked so async pause commands never lose to stale pause state.
const PAUSE_REPLY: u64 = 12;

/// The time that the bit rate waits after a report.
const BIT_RATE_INTERVAL: Duration = Duration::from_millis(1000);

/// Options for the creation of the player.
#[derive(Debug, Clone)]
pub struct Options {
    /// Value for the mpv option `ao`, for example `"null"`. An empty value selects the default output.
    pub audio_output: String,
    /// Value for the mpv option `audio-device`. An empty value selects the default device.
    pub audio_device: String,
    /// Enable exclusive audio output mode (`audio-exclusive=yes`).
    pub audio_exclusive: bool,
    /// Enable gapless audio playback (`gapless-audio=yes`). Defaults to `true`.
    pub gapless_audio: bool,
    /// More mpv options by name. This is for tests.
    /// An option set here wins over the options that the wrapper sets.
    pub extra_options: BTreeMap<String, String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            audio_output: String::new(),
            audio_device: String::new(),
            audio_exclusive: false,
            gapless_audio: true,
            extra_options: BTreeMap::new(),
        }
    }
}

/// An event of the player. These are the signals of the C++ `MpvPlayer`.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    StateChanged(PlaybackState),
    DurationChanged(Option<f64>),
    /// The file is ready to play. Seeking is possible.
    FileLoaded,
    /// A seek, or a start after a load, is finished and the audio plays again from the new position.
    PlaybackRestarted,
    /// A file ended. `continues` is true when mpv goes on with the next file (see [`MpvPlayer::set_next`]).
    /// This happens after an end with the reason `EndOfFile` or `Error`.
    /// The state is then not `Stopped`, and no new load is needed.
    /// `next_id` is the name that `set_next` gave to the file that mpv starts. It is empty when `continues` is false.
    FileEnded {
        reason: EndReason,
        continues: bool,
        next_id: String,
    },
    PositionChanged(f64),
    /// A value of the stream information changed.
    /// The bit rate of a stream changes at most once for each second. It changes only when the rounded value in kbit/s changes.
    StreamInfoChanged(StreamInfo),
    ErrorOccurred(String),
    /// A change of the equalizer reached mpv. `live` is true when the live filters took it.
    /// `live` is false when mpv built the filter chain again.
    /// A failed live change ends with a new chain. So this event comes once for each change.
    EqualizerUpdated {
        live: bool,
    },
    /// The answer to [`MpvPlayer::request_analysis`]: the newest levels of the measurement filter.
    AnalysisReady(AnalysisFrame),
    /// A warning for the log. It is an option that mpv did not take, or a log message of mpv.
    /// The text has no query part of an address.
    Warning(String),
}

/// What decides whether a seek works: the `seekable` flag of mpv, and the ranges of the demuxer cache.
/// The ranges are those that mpv can seek in. The default is a player with no file. No seek works.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeekState {
    /// mpv can seek in the file by itself.
    pub seekable: bool,
    /// The seekable ranges of the demuxer cache in seconds (start, end). They count only when `seekable` is false.
    pub ranges: Vec<(f64, f64)>,
}

impl SeekState {
    /// Return true when a seek to `seconds` works.
    pub fn allows(&self, seconds: f64) -> bool {
        self.seekable
            || self
                .ranges
                .iter()
                .any(|&(start, end)| seconds >= start && seconds <= end)
    }
}

/// A file after the current file, as the player knows it.
/// It has the name that the user of the player gave, and the gain of the file.
#[derive(Debug, Clone, Default)]
struct NextFile {
    id: String,
    gain_db: f64,
}

/// Wrapper of one libmpv handle.
pub struct MpvPlayer {
    handle: Handle,
    /// Set by the wakeup function of mpv. `process_events` clears it first.
    wakeup_pending: Arc<AtomicBool>,
    file_loaded: bool,
    loading: bool,
    paused: bool,
    /// The desired pause state from the newest `load` or `set_paused` call.
    target_paused: bool,
    /// Pending `PAUSE_REPLY` commands whose replies have not arrived yet.
    pending_pause_replies: u32,
    /// Pending `LOAD_REPLY` / `STOP_REPLY` commands whose replies have not arrived yet.
    pending_playlist_ops: u32,
    /// `set_next` gave an address, and no later call removed it.
    next_requested: bool,
    /// The next file in the playlist of mpv, as the replies of mpv say.
    next_in_mpv: Option<NextFile>,
    /// The append commands that have no reply yet.
    append_names: VecDeque<NextFile>,
    /// The gain that the current file shall have.
    gain_db: f64,
    /// The gain that mpv has for the current file: the value that it got when the file started, or
    /// a later live value.
    file_gain_db: f64,
    equalizer: EqSettings,
    /// The entry of the equalizer in the value of `af` that mpv has. Empty when mpv has no equalizer.
    equalizer_chain: String,
    /// The measurement filter shall be in the chain.
    analysis: bool,
    /// The value of `af` that mpv has includes the measurement filter.
    analysis_in_chain: bool,
    /// A request of the measurement has no answer yet.
    analysis_pending: bool,
    /// The values that the live filters have.
    equalizer_values: [f64; VALUES],
    /// The live commands that have no reply yet.
    equalizer_commands_pending: i32,
    equalizer_command_failed: bool,
    /// A file ended and mpv goes on with the next file. Its start is not a new load.
    transition: bool,
    state: PlaybackState,
    duration: Option<f64>,
    /// The values that the event gave last, except the bit rate (see `pending_bit_rate`).
    stream_info: StreamInfo,
    /// The newest bit rate of mpv in bits per second. `stream_info` has it after the next report.
    pending_bit_rate: i32,
    /// mpv started the current file, so the property changes are for this file.
    stream_open: bool,
    /// The time when the bit rate may change again. `None` when no report waits.
    bit_rate_deadline: Option<Instant>,
    /// The events that the owner has not taken yet, tagged with whether they belong to the current load/stop generation.
    out: Vec<(bool, PlayerEvent)>,
    audio_device: String,
    audio_exclusive: bool,
    gapless_audio: bool,
}

/// The filter "amerge" of FFmpeg warns each time it joins streams that have no channel layout.
/// The measurement filter does so by design. It joins one mono stream for each band.
/// The warning has no meaning for the user.
fn is_merge_notice(text: &str) -> bool {
    text.contains("Parsed_amerge")
        && (text.contains("No channel layout for input")
            || text.contains("channel layouts overlap"))
}

/// The mpv option of the gain of one file. The text has two decimals.
fn gain_option(gain_db: f64) -> String {
    format!("volume-gain={gain_db:.2}")
}

fn to_end_reason(reason: EndFileReason) -> EndReason {
    match reason {
        EndFileReason::EndOfFile => EndReason::EndOfFile,
        EndFileReason::Error => EndReason::Error,
        EndFileReason::Stopped | EndFileReason::Redirect => EndReason::Stopped,
    }
}

impl MpvPlayer {
    /// Create the mpv handle and start the core.
    ///
    /// `wakeup` runs in a thread of mpv when mpv has new events. It shall not block.
    /// The owner calls [`Self::process_events`] after it. The player calls `wakeup` at most once until the owner called `process_events`.
    /// mpv needs the numeric locale `C` in the process. A Rust program has this locale unless it calls `setlocale`.
    ///
    /// The owner shall call `process_events` once after this function.
    /// Events that mpv queued before the wakeup function was set do not call it.
    ///
    /// # Errors
    ///
    /// Return the error text of mpv when the core does not start.
    pub fn new(
        options: &Options,
        wakeup: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let mut handle = Handle::create().ok_or_else(|| "mpv_create failed".to_owned())?;
        let mut out = Vec::new();
        let mut set = |name: &str, value: &str| {
            if let Err(error) = handle.set_option(name, value) {
                out.push((
                    true,
                    PlayerEvent::Warning(format!(
                        "Cannot set mpv option {name}: {}",
                        error.message()
                    )),
                ));
            }
        };
        set("config", "no");
        set("terminal", "no");
        set("ytdl", "no");
        // The built-in script "auto_profiles" registers hooks.
        // The player has no profiles. mpv warns about the open hooks when it closes.
        set("load-auto-profiles", "no");
        set("load-scripts", "no");
        // Disable built-in Lua scripts that are not covered by load-scripts=no.
        set("load-stats-overlay", "no");
        set("load-console", "no");
        set("load-select", "no");
        set("load-positioning", "no");
        set("load-commands", "no");
        set("load-context-menu", "no");
        set("osc", "no");
        set("osd-bar", "no");
        set("input-default-bindings", "no");
        set("input-vo-keyboard", "no");
        set("sub-auto", "no");
        set("demuxer-max-bytes", "4MiB");
        set("demuxer-max-back-bytes", "1MiB");
        set("demuxer-readahead-secs", "10");
        set("idle", "yes");
        set("vid", "no");
        set("vo", "null");
        set("hwdec", "no");
        set("audio-display", "no");
        set(
            "gapless-audio",
            if options.gapless_audio { "yes" } else { "no" },
        );
        if options.audio_exclusive {
            set("audio-exclusive", "yes");
        }
        // Open the next file of the playlist as soon as the current file is read.
        // A stream then has no start delay.
        set("prefetch-playlist", "yes");
        set("keep-open", "no");
        set("audio-client-name", "flutterplay");
        if !options.audio_output.is_empty() {
            set("ao", &options.audio_output);
        }
        if !options.audio_device.is_empty() {
            set("audio-device", &options.audio_device);
        }
        for (name, value) in &options.extra_options {
            set(name, value);
        }

        handle.initialize().map_err(|error| error.message())?;

        handle.request_log_messages("warn");
        handle.observe_property(0, "pause", ObserveFormat::Flag);
        handle.observe_property(0, "duration", ObserveFormat::Double);
        handle.observe_property(0, "time-pos", ObserveFormat::Double);
        handle.observe_property(BIT_RATE_OBSERVER, "audio-bitrate", ObserveFormat::Double);
        let wakeup_pending = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&wakeup_pending);
        // This function runs in a thread of mpv. It only tells the owner once for each batch.
        handle.set_wakeup(Some(Box::new(move || {
            if !flag.swap(true, Ordering::AcqRel) {
                wakeup();
            }
        })));
        Ok(Self {
            handle,
            wakeup_pending,
            file_loaded: false,
            loading: false,
            paused: false,
            target_paused: false,
            pending_pause_replies: 0,
            pending_playlist_ops: 0,
            next_requested: false,
            next_in_mpv: None,
            append_names: VecDeque::new(),
            gain_db: 0.0,
            file_gain_db: 0.0,
            equalizer: EqSettings::default(),
            equalizer_chain: String::new(),
            analysis: false,
            analysis_in_chain: false,
            analysis_pending: false,
            equalizer_values: [0.0; VALUES],
            equalizer_commands_pending: 0,
            equalizer_command_failed: false,
            transition: false,
            state: PlaybackState::Stopped,
            duration: None,
            stream_info: StreamInfo::default(),
            pending_bit_rate: 0,
            stream_open: false,
            bit_rate_deadline: None,
            out,
            audio_device: if options.audio_device.is_empty() {
                "auto".to_owned()
            } else {
                options.audio_device.clone()
            },
            audio_exclusive: options.audio_exclusive,
            gapless_audio: options.gapless_audio,
        })
    }

    /// Replace the current file with `url`. Start to play it, or hold it paused.
    /// `gain_db` is the gain of this file in dB (see [`Self::set_gain`]).
    pub fn load(&mut self, url: &str, start_paused: bool, gain_db: f64) {
        self.next_requested = false;
        self.transition = false;
        self.reset_stream_info();
        self.gain_db = gain_db;
        self.file_gain_db = gain_db;
        self.target_paused = start_paused;
        self.send_pause(start_paused);
        // The fourth argument is the index of the playlist entry. -1 means that mpv picks the default.
        // The fifth argument is the list of options of this file only. Do not pass `pause` here:
        // mpv restores per-file options on end-of-file, which would revert `pause` to a stale
        // prior value right before a gapless next file starts.
        let options = gain_option(gain_db);
        if self.send_command(&["loadfile", url, "replace", "-1", &options], LOAD_REPLY) {
            self.pending_playlist_ops += 1;
        }
    }

    /// Set the file that mpv plays without a gap after the current file. This replaces an earlier next file.
    /// An empty `url` removes the next file.
    /// The call has no effect when no file is loaded.
    /// `id` is a name for the next file. [`PlayerEvent::FileEnded`] gives it back when mpv goes on with that file.
    /// `gain_db` is the gain of that file. mpv sets it when it starts the file. So the gain of the next song starts with the song.
    pub fn set_next(&mut self, url: &str, id: &str, gain_db: f64) {
        if !self.next_requested && url.is_empty() {
            return;
        }
        // The command keeps the file that plays now. The commands run in the order of the calls.
        self.send_command(&["playlist-clear"], CLEAR_REPLY);
        self.next_requested = !url.is_empty();
        if self.next_requested {
            self.append_names.push_back(NextFile {
                id: id.to_owned(),
                gain_db,
            });
            if !self.send_command(
                &["loadfile", url, "append", "-1", &gain_option(gain_db)],
                APPEND_REPLY,
            ) {
                self.append_names.pop_back();
                self.next_requested = false;
            }
        }
    }

    /// Return true after `set_next` with an address, until the next file is removed, replaced, or
    /// played.
    pub fn has_next(&self) -> bool {
        self.next_requested
    }

    pub fn stop(&mut self) {
        self.next_requested = false;
        self.transition = false;
        self.reset_stream_info();
        if self.send_command(&["stop"], STOP_REPLY) {
            self.pending_playlist_ops += 1;
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.target_paused = paused;
        self.send_pause(paused);
    }

    /// Return the last observed `pause` property of mpv.
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    fn send_pause(&mut self, paused: bool) {
        let value = if paused { "yes" } else { "no" };
        if self.send_command(&["set", "pause", value], PAUSE_REPLY) {
            self.pending_pause_replies += 1;
        }
    }

    fn reconcile_pause(&mut self) {
        if self.pending_pause_replies == 0
            && (self.file_loaded || self.loading || self.transition)
            && self.paused != self.target_paused
        {
            self.send_pause(self.target_paused);
        }
    }

    /// Seek to an exact position in the current file.
    pub fn seek(&mut self, seconds: f64) {
        self.send_command(
            &["seek", &format!("{seconds:.6}"), "absolute+exact"],
            COMMAND_REPLY,
        );
    }

    /// Set the playback speed. mpv accepts 0.01 to 100.
    /// The speed is a property of the player, not of one file. So it stays for the next files.
    /// The pitch stays the same while pitch correction is on (see [`Self::set_pitch_correction`]).
    pub fn set_speed(&mut self, speed: f64) {
        let _ = self.handle.set_double_async(COMMAND_REPLY, "speed", speed);
    }

    /// Switch the pitch correction on or off.
    /// On: mpv inserts the filter `scaletempo2` when the speed is not 1. So the pitch stays the same.
    /// Off: the pitch changes with the speed. The filter mutes the audio for a speed below 0.25 and above 8.
    pub fn set_pitch_correction(&mut self, enabled: bool) {
        let _ = self
            .handle
            .set_flag_async(COMMAND_REPLY, "audio-pitch-correction", enabled);
    }

    /// Set the volume. 0 is silent and 100 is the volume of the file.
    pub fn set_volume(&mut self, percent: f64) {
        let _ = self
            .handle
            .set_double_async(COMMAND_REPLY, "volume", percent);
    }

    /// Mute the output. The volume stays as it is.
    pub fn set_muted(&mut self, muted: bool) {
        let _ = self.handle.set_flag_async(COMMAND_REPLY, "mute", muted);
    }

    /// Return the audio output devices reported by mpv's `audio-device-list` property.
    pub fn list_audio_devices(&self) -> Vec<AudioDeviceInfo> {
        let Some(Node::Array(entries)) = self.handle.get_node("audio-device-list") else {
            return Vec::new();
        };
        entries
            .into_iter()
            .filter_map(|entry| {
                let Node::Map(fields) = entry else {
                    return None;
                };
                let mut name = None;
                let mut description = String::new();
                for (key, value) in fields {
                    if let Node::String(text) = value {
                        match key.as_str() {
                            "name" => name = Some(text),
                            "description" => description = text,
                            _ => {}
                        }
                    }
                }
                Some(AudioDeviceInfo {
                    name: name?,
                    description,
                })
            })
            .collect()
    }

    /// Return the current audio output device and mode settings.
    pub fn audio_output_settings(&self) -> AudioOutputSettings {
        AudioOutputSettings {
            device: self.audio_device.clone(),
            exclusive: self.audio_exclusive,
            gapless: self.gapless_audio,
        }
    }

    /// Set the active audio output device (`"auto"` when `device` is empty).
    pub fn set_audio_device(&mut self, device: &str) {
        let target = if device.is_empty() { "auto" } else { device };
        self.audio_device = target.to_owned();
        self.send_command(&["set", "audio-device", target], COMMAND_REPLY);
    }

    /// Enable or disable exclusive audio output mode (`audio-exclusive`).
    pub fn set_audio_exclusive(&mut self, enabled: bool) {
        self.audio_exclusive = enabled;
        self.send_command(
            &["set", "audio-exclusive", if enabled { "yes" } else { "no" }],
            COMMAND_REPLY,
        );
    }

    /// Enable or disable gapless audio playback (`gapless-audio`).
    pub fn set_gapless_audio(&mut self, enabled: bool) {
        self.gapless_audio = enabled;
        self.send_command(
            &["set", "gapless-audio", if enabled { "yes" } else { "no" }],
            COMMAND_REPLY,
        );
    }

    /// Set the gain of the file that plays now, in dB.
    /// It is the mpv option `volume-gain`. mpv applies it on top of the volume.
    /// The gain is only for this file. mpv sets the old value again when the file ends.
    /// The gain of the next file comes with [`Self::set_next`]. A change while the file plays is live.
    /// So the stream does not restart. When no file is loaded, the player writes the gain when the file has loaded.
    pub fn set_gain(&mut self, db: f64) {
        self.gain_db = db;
        if self.file_loaded {
            self.write_gain();
        }
    }

    pub fn gain(&self) -> f64 {
        self.gain_db
    }

    /// Send the gain of the current file to mpv when it is not the gain that mpv has.
    fn write_gain(&mut self) {
        // The comparison is exact on purpose, as in the C++ code.
        if self.gain_db == self.file_gain_db {
            return;
        }
        self.file_gain_db = self.gain_db;
        // The property sets the option for the file that plays. mpv resets it when the file stops.
        let value = format!("{:.2}", self.gain_db);
        self.send_command(
            &["set", "file-local-options/volume-gain", &value],
            GAIN_REPLY,
        );
    }

    /// Set the equalizer. A change while a file plays goes to the live filters of mpv.
    /// So the stream does not restart, and the audio does not break.
    /// Only a change that cannot go to a live filter makes mpv build the filter chain again.
    /// This happens at the first switch on while no equalizer is in the chain.
    /// It also happens at a change when no file is loaded.
    /// A file that starts later gets the chain of the settings that were stored at that time.
    /// When these settings are older than the settings now, the player writes the new settings in the first moment of the new file.
    pub fn set_equalizer(&mut self, settings: &EqSettings) {
        self.equalizer = settings.clamped();
        if self.file_loaded {
            self.update_equalizer_live();
        } else {
            // No chain plays. mpv can build the new chain without a break in the audio.
            self.write_filter_chain(EQUALIZER_CHAIN_REPLY);
        }
    }

    pub fn equalizer(&self) -> &EqSettings {
        &self.equalizer
    }

    /// The value of the mpv option `af` for the equalizer and the measurement filter. Empty when
    /// mpv needs no filter.
    fn filter_chain_spec(&self) -> String {
        let mut entries = Vec::new();
        // The equalizer comes first, so the measurement shows the sound that the equalizer made.
        let equalizer = self.equalizer.filter_spec();
        if !equalizer.is_empty() {
            entries.push(equalizer);
        }
        if self.analysis {
            entries.push(analysis_filter_spec());
        }
        entries.join(",")
    }

    /// Write the filter chain as the mpv option `af`. mpv builds the filter chain again.
    /// `reply_id` is the reply of the command.
    fn write_filter_chain(&mut self, reply_id: u64) {
        self.equalizer_chain = self.equalizer.filter_spec();
        self.equalizer_values = self.equalizer.filter_values();
        self.analysis_in_chain = self.analysis;
        // The value is the new list of audio filters. An empty value removes all filters.
        let spec = self.filter_chain_spec();
        self.send_command(&["set", "af", &spec], reply_id);
    }

    /// Add the measurement filter of the visualiser to the audio filter chain, after the equalizer.
    /// Or take it out.
    /// The filter costs CPU time. So the chain has it only while the visualiser needs it.
    /// A change makes mpv build the filter chain again.
    /// The filter is a separate entry of the chain. The equalizer keeps its live filters.
    /// The sound has the format 48 kHz and stereo while the filter is on.
    pub fn set_analysis_enabled(&mut self, enabled: bool) {
        if self.analysis == enabled {
            return;
        }
        self.analysis = enabled;
        self.write_filter_chain(ANALYSIS_CHAIN_REPLY);
    }

    pub fn analysis_enabled(&self) -> bool {
        self.analysis
    }

    /// Ask mpv for the newest measurement of the filter. The answer comes as [`PlayerEvent::AnalysisReady`].
    /// A request is ignored while the last request has no answer.
    /// mpv gives no answer when the filter has not measured a block yet.
    pub fn request_analysis(&mut self) {
        if !self.analysis || !self.analysis_in_chain || self.analysis_pending {
            return;
        }
        self.analysis_pending = self
            .handle
            .get_node_async(ANALYSIS_REPLY, &analysis_property())
            .is_ok();
    }

    /// Send the changed values of the equalizer to the filters of the chain that plays.
    fn update_equalizer_live(&mut self) {
        if self.equalizer_chain.is_empty() {
            // mpv has no equalizer in its chain. Only a switch on needs one.
            if self.equalizer.enabled {
                self.write_filter_chain(EQUALIZER_CHAIN_REPLY);
            }
            return;
        }
        let values = self.equalizer.filter_values();
        for (index, &value) in values.iter().enumerate() {
            if value == self.equalizer_values[index] {
                continue;
            }
            let is_band = index < EqSettings::BANDS;
            let target = if is_band {
                band_filter_name(index)
            } else {
                volume_filter_name().to_owned()
            };
            let text = format!("{value:.2}");
            // The commands of FFmpeg: "gain" of the filter "equalizer" in dB, and "volume" of the
            // filter "volume".
            let (command, argument) = if is_band {
                ("gain", text)
            } else {
                ("volume", format!("{text}dB"))
            };
            if self.send_command(
                &["af-command", filter_label(), command, &argument, &target],
                EQUALIZER_LIVE_REPLY,
            ) {
                self.equalizer_commands_pending += 1;
            } else {
                self.equalizer_command_failed = true;
            }
        }
        self.equalizer_values = values;
        if self.equalizer_commands_pending == 0 && self.equalizer_command_failed {
            self.equalizer_command_failed = false;
            self.write_filter_chain(EQUALIZER_CHAIN_REPLY);
        }
    }

    pub fn state(&self) -> PlaybackState {
        self.state
    }

    /// Return the duration of the current file in seconds, or `None` when it is not known.
    pub fn duration(&self) -> Option<f64> {
        self.duration
    }

    /// Return the stream information of the file that plays.
    /// It is empty from the call of [`Self::load`] or [`Self::stop`] until mpv knows the values of the new file.
    /// The values come after [`PlayerEvent::FileLoaded`], one by one.
    pub fn stream_info(&self) -> &StreamInfo {
        &self.stream_info
    }

    /// Read the gain that mpv applies to the current file from mpv now, in dB. The function waits
    /// for mpv.
    pub fn applied_gain(&self) -> Option<f64> {
        self.handle.get_double("volume-gain")
    }

    /// Read the audio position in seconds from mpv now. The value includes the delay of the audio
    /// driver. The function waits for mpv. Return `None` when no audio plays.
    pub fn audio_pts(&self) -> Option<f64> {
        self.handle.get_double("audio-pts")
    }

    /// Read the normal playback position in seconds from mpv now.
    pub fn time_pos(&self) -> Option<f64> {
        self.handle.get_double("time-pos")
    }

    /// Read the playback speed from mpv now.
    pub fn speed(&self) -> Option<f64> {
        self.handle.get_double("speed")
    }

    /// Read the pitch correction from mpv now. Return `None` when mpv does not answer.
    pub fn pitch_correction(&self) -> Option<bool> {
        self.handle.get_flag("audio-pitch-correction")
    }

    /// Read the volume in percent from mpv now. Return `None` when mpv does not answer.
    pub fn volume(&self) -> Option<f64> {
        self.handle.get_double("volume")
    }

    /// Read the mute state from mpv now. Return `None` when mpv does not answer.
    pub fn muted(&self) -> Option<bool> {
        self.handle.get_flag("mute")
    }

    /// Return true when a seek to `seconds` works now.
    /// A file that mpv can seek in always works.
    /// A stream without a length and without range requests (the output of a transcoder) cannot seek.
    /// mpv drops a seek to a position that it has not read yet. It sends no event for the dropped seek.
    /// Such a stream can seek inside the part that mpv has read. The function waits for mpv.
    pub fn can_seek_to(&self, seconds: f64) -> bool {
        self.seek_state().allows(seconds)
    }

    /// Read from mpv now what decides whether a seek works. The function waits for mpv.
    /// The result answers [`SeekState::allows`] later, without mpv.
    pub fn seek_state(&self) -> SeekState {
        if self.handle.get_flag("seekable") == Some(true) {
            return SeekState {
                seekable: true,
                ranges: Vec::new(),
            };
        }
        // The stream cannot seek by itself. The demuxer cache can seek inside the ranges that it holds.
        let mut ranges = Vec::new();
        let Some(Node::Map(state)) = self.handle.get_node("demuxer-cache-state") else {
            return SeekState::default();
        };
        for (key, entries) in &state {
            let Node::Array(entries) = entries else {
                continue;
            };
            if key != "seekable-ranges" {
                continue;
            }
            for range in entries {
                let Node::Map(values) = range else {
                    continue;
                };
                let mut start = 0.0;
                let mut end = -1.0;
                for (name, value) in values {
                    let Node::Double(value) = value else {
                        continue;
                    };
                    match name.as_str() {
                        "start" => start = *value,
                        "end" => end = *value,
                        _ => {}
                    }
                }
                ranges.push((start, end));
            }
        }
        SeekState {
            seekable: false,
            ranges,
        }
    }

    /// Return the time when the owner shall call [`Self::process_events`] again, even when mpv sent
    /// no wakeup. It is the end of the one second that the bit rate waits.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.bit_rate_deadline
    }

    fn push_event(&mut self, event: PlayerEvent) {
        self.out.push((self.pending_playlist_ops == 0, event));
    }

    /// Send a command to mpv. The reply comes as an event. Return false when mpv did not take the
    /// command.
    fn send_command(&mut self, arguments: &[&str], reply_id: u64) -> bool {
        match self.handle.command_async(reply_id, arguments) {
            Ok(()) => true,
            Err(error) => {
                self.push_event(PlayerEvent::ErrorOccurred(error.message()));
                false
            }
        }
    }

    /// Read all events of mpv and the timers, and return the events of the player in order.
    pub fn process_events(&mut self) -> Vec<PlayerEvent> {
        self.process_tagged_events()
            .into_iter()
            .map(|(_, event)| event)
            .collect()
    }

    /// Read all events of mpv and the timers, tagged with whether the event belongs to the current load/stop generation.
    pub(crate) fn process_tagged_events(&mut self) -> Vec<(bool, PlayerEvent)> {
        // Clear the flag first. A wakeup during the loop then calls the owner again.
        self.wakeup_pending.store(false, Ordering::Release);
        if self
            .bit_rate_deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            self.bit_rate_deadline = None;
            self.publish_stream_info();
        }
        while let Some(event) = self.handle.next_event() {
            self.handle_event(event);
        }
        std::mem::take(&mut self.out)
    }

    /// Return the events that the calls of the player made, without a read of mpv. The C++ player
    /// sends these as signals at once, for example `StreamInfoChanged` in [`Self::load`].
    /// [`Self::process_events`] returns them too.
    pub fn take_events(&mut self) -> Vec<PlayerEvent> {
        std::mem::take(&mut self.out)
            .into_iter()
            .map(|(_, event)| event)
            .collect()
    }

    fn handle_event(&mut self, event: Event) {
        match event {
            Event::StartFile => {
                self.stream_open = true;
                // A new observation reports the bit rate of the new file also when it is the same
                // as the bit rate of the file before.
                self.observe_bit_rate();
                if !self.transition {
                    self.loading = true;
                    self.file_loaded = false;
                    self.set_state();
                }
                self.transition = false;
            }
            Event::FileLoaded => {
                self.loading = false;
                self.file_loaded = true;
                self.set_state();
                self.reconcile_pause();
                self.write_gain(); // The gain may have changed while the file loaded.
                // The chain of this file came from the value of "af" that mpv had when the file started.
                if self.equalizer_chain != self.equalizer.filter_spec() {
                    self.write_filter_chain(EQUALIZER_CHAIN_REPLY);
                } else if self.analysis_in_chain != self.analysis {
                    self.write_filter_chain(ANALYSIS_CHAIN_REPLY);
                }
                self.push_event(PlayerEvent::FileLoaded);
            }
            Event::EndFile { reason, error } => self.handle_end_file(reason, error),
            Event::PlaybackRestart => {
                self.reconcile_pause();
                self.read_stream_format();
                self.push_event(PlayerEvent::PlaybackRestarted);
            }
            Event::PropertyChange { name, value } => self.handle_property_change(&name, &value),
            Event::Reply {
                kind: ReplyKind::Command | ReplyKind::SetProperty,
                userdata,
                error,
            } => self.handle_reply(userdata, error),
            Event::GetPropertyReply {
                userdata,
                error,
                value,
            } => self.handle_analysis_reply(userdata, error, value),
            Event::LogMessage { prefix, text } => {
                if !is_merge_notice(&text) {
                    // The text can hold a stream address with the login token.
                    self.push_event(PlayerEvent::Warning(format!(
                        "{prefix} {}",
                        redact_url_queries(text.trim_end())
                    )));
                }
            }
            Event::Other => {}
        }
    }

    fn handle_end_file(&mut self, reason: EndFileReason, error: i32) {
        if reason == EndFileReason::Redirect {
            return;
        }
        self.reset_stream_info();
        // mpv chose the next file when it sent this event. The replies before this event show the
        // playlist at that time.
        let continues = self.next_in_mpv.is_some()
            && matches!(reason, EndFileReason::EndOfFile | EndFileReason::Error);
        let mut next_id = String::new();
        if continues && let Some(next) = self.next_in_mpv.take() {
            // mpv starts the next file now. The state stays as it is, so that no stop shows
            // between the songs.
            next_id = next.id;
            // mpv sets the options of the next file when it starts it.
            self.gain_db = next.gain_db;
            self.file_gain_db = next.gain_db;
            self.next_requested = false;
            self.transition = true;
            self.reconcile_pause();
        } else {
            self.loading = false;
            self.file_loaded = false;
            self.set_state();
        }
        if reason == EndFileReason::Error {
            self.push_event(PlayerEvent::ErrorOccurred(error_string(error)));
        }
        self.push_event(PlayerEvent::FileEnded {
            reason: to_end_reason(reason),
            continues,
            next_id,
        });
    }

    fn handle_reply(&mut self, userdata: u64, error: i32) {
        match userdata {
            LOAD_REPLY => {
                self.next_in_mpv = None;
                self.pending_playlist_ops = self.pending_playlist_ops.saturating_sub(1);
                self.reconcile_pause();
            }
            STOP_REPLY => {
                self.next_in_mpv = None;
                self.pending_playlist_ops = self.pending_playlist_ops.saturating_sub(1);
            }
            CLEAR_REPLY => self.next_in_mpv = None,
            PAUSE_REPLY => {
                self.pending_pause_replies = self.pending_pause_replies.saturating_sub(1);
                self.reconcile_pause();
            }
            EQUALIZER_LIVE_REPLY => {
                // A live filter that does not exist, or that does not take the value, makes the chain wrong.
                // Build the chain again.
                self.equalizer_command_failed = self.equalizer_command_failed || error < 0;
                self.equalizer_commands_pending -= 1;
                if self.equalizer_commands_pending == 0 {
                    if self.equalizer_command_failed {
                        self.equalizer_command_failed = false;
                        self.write_filter_chain(EQUALIZER_CHAIN_REPLY);
                    } else {
                        self.push_event(PlayerEvent::EqualizerUpdated { live: true });
                    }
                }
                return; // A failed live command is not an error for the user. The chain is built again.
            }
            EQUALIZER_CHAIN_REPLY => self.push_event(PlayerEvent::EqualizerUpdated { live: false }),
            GAIN_REPLY => {
                if error < 0 {
                    // The file ended in the moment of the command. The gain of the next file comes
                    // with that file.
                    self.push_event(PlayerEvent::Warning(format!(
                        "Cannot set the gain of the file: {}",
                        error_string(error)
                    )));
                }
                return;
            }
            APPEND_REPLY => {
                if let Some(file) = self.append_names.pop_front()
                    && error >= 0
                {
                    self.next_in_mpv = Some(file);
                }
            }
            _ => {}
        }
        if error < 0 {
            self.push_event(PlayerEvent::ErrorOccurred(error_string(error)));
        }
    }

    fn handle_analysis_reply(&mut self, userdata: u64, error: i32, value: Option<Node>) {
        if userdata != ANALYSIS_REPLY {
            return;
        }
        self.analysis_pending = false;
        // An error means that the filter has no metadata yet: the file has not started, or the
        // chain is new.
        if error < 0 {
            return;
        }
        let Some(Node::Map(entries)) = value else {
            return;
        };
        let metadata: AnalysisMetadata = entries
            .into_iter()
            .filter_map(|(key, value)| match value {
                Node::String(text) => Some((key, text)),
                _ => None,
            })
            .collect();
        if let Some(frame) = parse_analysis(&metadata) {
            self.push_event(PlayerEvent::AnalysisReady(frame));
        }
    }

    fn handle_property_change(&mut self, name: &str, value: &PropertyValue) {
        match (name, value) {
            ("pause", PropertyValue::Flag(paused)) => {
                self.paused = *paused;
                self.set_state();
                self.reconcile_pause();
            }
            ("duration", value) => {
                self.duration = match value {
                    PropertyValue::Double(seconds) => Some(*seconds),
                    _ => None,
                };
                self.push_event(PlayerEvent::DurationChanged(self.duration));
            }
            ("time-pos", PropertyValue::Double(seconds)) => {
                self.push_event(PlayerEvent::PositionChanged(*seconds));
            }
            ("audio-bitrate", value) if self.stream_open => {
                self.pending_bit_rate = match value {
                    // The C++ code casts the double to int. The cast cuts the fraction.
                    PropertyValue::Double(rate) => *rate as i32,
                    _ => 0,
                };
                self.publish_stream_info();
            }
            _ => {}
        }
    }

    /// Observe `audio-bitrate` from the start. The first report has the value that mpv has now.
    fn observe_bit_rate(&self) {
        self.handle.unobserve_property(BIT_RATE_OBSERVER);
        self.handle
            .observe_property(BIT_RATE_OBSERVER, "audio-bitrate", ObserveFormat::Double);
    }

    /// Read the codec, the sample rate, and the channels of the file that plays from mpv.
    fn read_stream_format(&mut self) {
        if !self.stream_open {
            return;
        }
        // mpv reports a change of the decoder values only when they differ from the values that it reported last.
        // It keeps the old values until the decoder of the new file starts.
        // So an observer can miss the values of a file with the same format as the file before.
        // At the restart the decoder runs. A read then gives the values of this file.
        self.stream_info.codec = self
            .handle
            .get_string("audio-codec-name")
            .unwrap_or_default();
        self.stream_info.sample_rate = self
            .handle
            .get_int("audio-params/samplerate")
            .and_then(|value| i32::try_from(value).ok())
            .unwrap_or(0);
        self.stream_info.channels = self
            .handle
            .get_int("audio-params/channel-count")
            .and_then(|value| i32::try_from(value).ok())
            .unwrap_or(0);
        self.publish_stream_info();
    }

    /// Remove all stream information and close the file for property changes until mpv starts the
    /// next file.
    fn reset_stream_info(&mut self) {
        self.stream_open = false;
        self.pending_bit_rate = 0;
        self.bit_rate_deadline = None;
        if !self.stream_info.is_empty() {
            self.stream_info = StreamInfo::default();
            self.push_event(PlayerEvent::StreamInfoChanged(self.stream_info.clone()));
        }
    }

    /// Send the changed values of the stream information. The bit rate waits when the last report
    /// is less than a second old.
    fn publish_stream_info(&mut self) {
        let mut info = self.stream_info.clone();
        let pending = StreamInfo {
            bit_rate: self.pending_bit_rate,
            ..StreamInfo::default()
        };
        // A bit rate with a new rounded value is reported at once when the last report is more than a second old.
        // Otherwise the timer calls this function again later.
        if pending.bit_rate_kbps() != self.stream_info.bit_rate_kbps()
            && self.bit_rate_deadline.is_none()
        {
            info.bit_rate = self.pending_bit_rate;
            self.bit_rate_deadline = Some(Instant::now() + BIT_RATE_INTERVAL);
        }
        if info != self.stream_info {
            self.stream_info = info;
            self.push_event(PlayerEvent::StreamInfoChanged(self.stream_info.clone()));
        }
    }

    fn set_state(&mut self) {
        let state = derive_playback_state(self.file_loaded, self.loading, self.paused);
        if state != self.state {
            self.state = state;
            self.push_event(PlayerEvent::StateChanged(state));
        }
    }
}
