// SPDX-License-Identifier: GPL-3.0-or-later
//! Persistent INI configuration (`<config_dir>/flutterplayrc`) for `flutterplayd`.

use std::path::{Path, PathBuf};

use flutterplay_core::{
    AudioOutputSettings, Command, Core, EqSettings, PlayerState, ReplayGainMode,
    ReplayGainSettings, Update, equalizer,
};
use flutterplay_mpv::Options as MpvOptions;
use flutterplay_playback::PlaybackController;
use flutterplay_queue::{
    DEFAULT_REPEAT_COUNT, MAX_REPEAT_COUNT, MIN_REPEAT_COUNT, RepeatMode, ShuffleStyle,
};
use flutterplay_settings::SettingsFile;

pub const DEFAULT_HTTP_PORT: u16 = 8765;
pub const MIN_HTTP_PORT: i32 = 1024;
pub const MAX_HTTP_PORT: i32 = 65535;
pub const DEFAULT_BIND_ADDR: &str = "0.0.0.0";

mod keys {
    pub const PLAYBACK_GROUP: &str = "Playback";
    pub const VOLUME: &str = "Volume";
    pub const SPEED: &str = "Speed";
    pub const PITCH_CORRECTION: &str = "PitchCorrection";
    pub const SHUFFLE: &str = "Shuffle";
    pub const REPEAT: &str = "Repeat";
    pub const SHUFFLE_STYLE: &str = "ShuffleStyle";
    pub const AUTO_CONTINUE: &str = "AutoContinue";
    pub const REPEAT_COUNT: &str = "RepeatCount";

    pub const AUDIO_GROUP: &str = "Audio";
    pub const CROSSFADE_SECONDS: &str = "CrossfadeSeconds";

    pub const EQUALIZER_GROUP: &str = "Equalizer";
    pub const ENABLED: &str = "Enabled";
    pub const AUTO_HEADROOM: &str = "AutoHeadroom";
    pub const PREAMP: &str = "Preamp";
    pub const GAINS: &str = "Gains";

    pub const REPLAY_GAIN_GROUP: &str = "ReplayGain";
    pub const MODE: &str = "Mode";
    pub const FALLBACK: &str = "Fallback";
    pub const PREVENT_CLIPPING: &str = "PreventClipping";

    pub const AUDIO_OUTPUT_GROUP: &str = "AudioOutput";
    pub const DEVICE: &str = "Device";
    pub const EXCLUSIVE: &str = "Exclusive";
    pub const GAPLESS: &str = "Gapless";

    pub const HTTP_API_GROUP: &str = "HttpApi";
    pub const PORT: &str = "Port";
    pub const TOKEN: &str = "Token";
    pub const CORS_ENABLED: &str = "CorsEnabled";
    pub const BIND: &str = "Bind";
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackSettings {
    pub volume: i32,
    pub speed: f64,
    pub pitch_correction: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub shuffle_style: ShuffleStyle,
    pub auto_continue: bool,
    pub repeat_count: i32,
    pub crossfade_seconds: i32,
}

impl Default for PlaybackSettings {
    fn default() -> Self {
        Self {
            volume: 100,
            speed: 1.0,
            pitch_correction: true,
            shuffle: false,
            repeat: RepeatMode::Off,
            shuffle_style: ShuffleStyle::Random,
            auto_continue: false,
            repeat_count: DEFAULT_REPEAT_COUNT,
            crossfade_seconds: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpApiSettings {
    pub bind: String,
    pub port: u16,
    pub token: String,
    pub cors_enabled: bool,
}

impl Default for HttpApiSettings {
    fn default() -> Self {
        Self {
            bind: DEFAULT_BIND_ADDR.to_owned(),
            port: DEFAULT_HTTP_PORT,
            token: String::new(),
            cors_enabled: false,
        }
    }
}

/// Persistent daemon settings backed by `<config_dir>/flutterplayrc`.
#[derive(Debug, Clone)]
pub struct ServerSettings {
    path: PathBuf,
    file: SettingsFile,
    pub playback: PlaybackSettings,
    pub equalizer: EqSettings,
    pub replay_gain: ReplayGainSettings,
    pub audio_output: AudioOutputSettings,
    pub http_api: HttpApiSettings,
}

impl ServerSettings {
    /// Load settings from `<config_dir>/flutterplayrc`, falling back to defaults if absent.
    pub fn load(config_dir: &Path) -> Self {
        let path = config_dir.join("flutterplayrc");
        let file = match SettingsFile::read(&path) {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => SettingsFile::new(),
            Err(err) => {
                eprintln!("Warning: failed to read {}: {err}", path.display());
                SettingsFile::new()
            }
        };
        Self::from_file(path, file)
    }

    fn from_file(path: PathBuf, file: SettingsFile) -> Self {
        let playback_defaults = PlaybackSettings::default();
        let playback = PlaybackSettings {
            volume: file
                .get_i32(&[keys::PLAYBACK_GROUP], keys::VOLUME)
                .map_or(playback_defaults.volume, |v| v.clamp(0, 100)),
            speed: file
                .get_f64(&[keys::PLAYBACK_GROUP], keys::SPEED)
                .filter(|v| v.is_finite())
                .map_or(playback_defaults.speed, |v| {
                    v.clamp(PlaybackController::MIN_SPEED, PlaybackController::MAX_SPEED)
                }),
            pitch_correction: file
                .get_bool(&[keys::PLAYBACK_GROUP], keys::PITCH_CORRECTION)
                .unwrap_or(playback_defaults.pitch_correction),
            shuffle: file
                .get_bool(&[keys::PLAYBACK_GROUP], keys::SHUFFLE)
                .unwrap_or(playback_defaults.shuffle),
            repeat: file
                .get_i32(&[keys::PLAYBACK_GROUP], keys::REPEAT)
                .map_or(playback_defaults.repeat, repeat_from_stored),
            shuffle_style: file
                .get_i32(&[keys::PLAYBACK_GROUP], keys::SHUFFLE_STYLE)
                .and_then(shuffle_style_from_stored)
                .unwrap_or(playback_defaults.shuffle_style),
            auto_continue: file
                .get_bool(&[keys::PLAYBACK_GROUP], keys::AUTO_CONTINUE)
                .unwrap_or(playback_defaults.auto_continue),
            repeat_count: file
                .get_i32(&[keys::PLAYBACK_GROUP], keys::REPEAT_COUNT)
                .map_or(playback_defaults.repeat_count, |v| {
                    v.clamp(MIN_REPEAT_COUNT, MAX_REPEAT_COUNT)
                }),
            crossfade_seconds: file
                .get_i32(&[keys::AUDIO_GROUP], keys::CROSSFADE_SECONDS)
                .map_or(playback_defaults.crossfade_seconds, |v| {
                    v.clamp(0, PlaybackController::MAX_CROSSFADE_SECONDS)
                }),
        };

        let raw_eq = EqSettings {
            enabled: file
                .get_bool(&[keys::EQUALIZER_GROUP], keys::ENABLED)
                .unwrap_or(false),
            auto_headroom: file
                .get_bool(&[keys::EQUALIZER_GROUP], keys::AUTO_HEADROOM)
                .unwrap_or(true),
            preamp_db: file
                .get_f64(&[keys::EQUALIZER_GROUP], keys::PREAMP)
                .filter(|v| v.is_finite())
                .unwrap_or(0.0),
            gains_db: gains_from_strings(
                &file
                    .get_string_list(&[keys::EQUALIZER_GROUP], keys::GAINS)
                    .unwrap_or_default(),
            ),
        };
        let equalizer = equalizer::clamped(&raw_eq);

        let mut rg = ReplayGainSettings::default();
        if let Some(mode_name) = file.get_string(&[keys::REPLAY_GAIN_GROUP], keys::MODE) {
            rg.mode = replay_gain_mode_from_name(&mode_name);
        }
        rg.preamp_db = file
            .get_f64(&[keys::REPLAY_GAIN_GROUP], keys::PREAMP)
            .filter(|v| v.is_finite())
            .unwrap_or(rg.preamp_db);
        rg.fallback_db = file
            .get_f64(&[keys::REPLAY_GAIN_GROUP], keys::FALLBACK)
            .filter(|v| v.is_finite())
            .unwrap_or(rg.fallback_db);
        rg.prevent_clipping = file
            .get_bool(&[keys::REPLAY_GAIN_GROUP], keys::PREVENT_CLIPPING)
            .unwrap_or(rg.prevent_clipping);
        let replay_gain = rg.clamped();

        let audio_output = AudioOutputSettings {
            device: file
                .get_string(&[keys::AUDIO_OUTPUT_GROUP], keys::DEVICE)
                .unwrap_or_default(),
            exclusive: file
                .get_bool(&[keys::AUDIO_OUTPUT_GROUP], keys::EXCLUSIVE)
                .unwrap_or(false),
            gapless: file
                .get_bool(&[keys::AUDIO_OUTPUT_GROUP], keys::GAPLESS)
                .unwrap_or(true),
        };

        let http_defaults = HttpApiSettings::default();
        let port = file
            .get_i32(&[keys::HTTP_API_GROUP], keys::PORT)
            .map_or(http_defaults.port, |p| {
                p.clamp(MIN_HTTP_PORT, MAX_HTTP_PORT) as u16
            });
        let bind = file
            .get_string(&[keys::HTTP_API_GROUP], keys::BIND)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(http_defaults.bind);
        let token = file
            .get_string(&[keys::HTTP_API_GROUP], keys::TOKEN)
            .unwrap_or(http_defaults.token);
        let cors_enabled = file
            .get_bool(&[keys::HTTP_API_GROUP], keys::CORS_ENABLED)
            .unwrap_or(http_defaults.cors_enabled);
        let http_api = HttpApiSettings {
            bind,
            port,
            token,
            cors_enabled,
        };

        Self {
            path,
            file,
            playback,
            equalizer,
            replay_gain,
            audio_output,
            http_api,
        }
    }

    /// Build `flutterplay_mpv::Options` from persisted audio output settings and CLI overrides.
    pub fn mpv_options(
        &self,
        ao_override: Option<&str>,
        device_override: Option<&str>,
    ) -> MpvOptions {
        MpvOptions {
            audio_output: ao_override.unwrap_or_default().to_owned(),
            audio_device: device_override
                .map(str::to_owned)
                .unwrap_or_else(|| self.audio_output.device.clone()),
            audio_exclusive: self.audio_output.exclusive,
            gapless_audio: self.audio_output.gapless,
            ..MpvOptions::default()
        }
    }

    /// Apply persisted settings to `Core` on startup.
    pub fn apply_to_core(&self, core: &Core) {
        core.send(Command::SetVolume(self.playback.volume));
        core.send(Command::SetSpeed(self.playback.speed));
        core.send(Command::SetPitchCorrection(self.playback.pitch_correction));
        core.send(Command::SetShuffle(self.playback.shuffle));
        core.send(Command::SetRepeat(self.playback.repeat));
        core.send(Command::SetShuffleStyle(self.playback.shuffle_style));
        core.send(Command::SetAutoContinue(self.playback.auto_continue));
        core.send(Command::SetRepeatCount(self.playback.repeat_count));
        core.send(Command::SetCrossfadeSeconds(self.playback.crossfade_seconds));
        core.send(Command::SetEqualizer(self.equalizer));
        core.send(Command::SetReplayGain(self.replay_gain));
    }

    /// Persist any settings changes observed in a core `Update` or in `core.audio_output_settings()`.
    pub fn on_update(&mut self, update: &Update, core: &Core) {
        let mut dirty = false;
        match update {
            Update::Player(player) => {
                dirty |= self.update_from_player(player);
            }
            Update::Equalizer(eq) => {
                let clamped = equalizer::clamped(&eq.settings);
                if clamped != self.equalizer {
                    self.equalizer = clamped;
                    self.write_equalizer();
                    dirty = true;
                }
            }
            Update::ReplayGain(rg) => {
                let clamped = rg.clamped();
                if clamped != self.replay_gain {
                    self.replay_gain = clamped;
                    self.write_replay_gain();
                    dirty = true;
                }
            }
            Update::CommandDone(_) => {
                dirty |= self.sync_audio_output(&core.audio_output_settings());
            }
            _ => {}
        }

        if dirty {
            self.save();
        }
    }

    /// Persist audio output changes if they differ from the last saved values.
    pub fn sync_audio_output(&mut self, output: &AudioOutputSettings) -> bool {
        if *output == self.audio_output {
            return false;
        }
        self.audio_output = output.clone();
        self.file
            .set_string(&[keys::AUDIO_OUTPUT_GROUP], keys::DEVICE, &output.device);
        self.file.set_bool(
            &[keys::AUDIO_OUTPUT_GROUP],
            keys::EXCLUSIVE,
            output.exclusive,
        );
        self.file
            .set_bool(&[keys::AUDIO_OUTPUT_GROUP], keys::GAPLESS, output.gapless);
        true
    }

    fn update_from_player(&mut self, player: &PlayerState) -> bool {
        let mut changed = false;
        let volume = player.volume.clamp(0, 100);
        if volume != self.playback.volume {
            self.playback.volume = volume;
            self.file
                .set_i32(&[keys::PLAYBACK_GROUP], keys::VOLUME, volume);
            changed = true;
        }
        if !player.speed_locked {
            let speed = player
                .speed
                .clamp(PlaybackController::MIN_SPEED, PlaybackController::MAX_SPEED);
            if (speed - self.playback.speed).abs() > 1e-6 {
                self.playback.speed = speed;
                self.file
                    .set_f64(&[keys::PLAYBACK_GROUP], keys::SPEED, speed);
                changed = true;
            }
            if player.pitch_correction != self.playback.pitch_correction {
                self.playback.pitch_correction = player.pitch_correction;
                self.file.set_bool(
                    &[keys::PLAYBACK_GROUP],
                    keys::PITCH_CORRECTION,
                    player.pitch_correction,
                );
                changed = true;
            }
        }
        if player.shuffle != self.playback.shuffle {
            self.playback.shuffle = player.shuffle;
            self.file
                .set_bool(&[keys::PLAYBACK_GROUP], keys::SHUFFLE, player.shuffle);
            changed = true;
        }
        if player.repeat != self.playback.repeat {
            self.playback.repeat = player.repeat;
            self.file.set_i32(
                &[keys::PLAYBACK_GROUP],
                keys::REPEAT,
                repeat_to_stored(player.repeat),
            );
            changed = true;
        }
        if player.shuffle_style != self.playback.shuffle_style {
            self.playback.shuffle_style = player.shuffle_style;
            self.file.set_i32(
                &[keys::PLAYBACK_GROUP],
                keys::SHUFFLE_STYLE,
                shuffle_style_to_stored(player.shuffle_style),
            );
            changed = true;
        }
        if player.auto_continue != self.playback.auto_continue {
            self.playback.auto_continue = player.auto_continue;
            self.file.set_bool(
                &[keys::PLAYBACK_GROUP],
                keys::AUTO_CONTINUE,
                player.auto_continue,
            );
            changed = true;
        }
        let repeat_count = player
            .repeat_count
            .clamp(MIN_REPEAT_COUNT, MAX_REPEAT_COUNT);
        if repeat_count != self.playback.repeat_count {
            self.playback.repeat_count = repeat_count;
            self.file
                .set_i32(&[keys::PLAYBACK_GROUP], keys::REPEAT_COUNT, repeat_count);
            changed = true;
        }
        let crossfade = player
            .crossfade_seconds
            .clamp(0, PlaybackController::MAX_CROSSFADE_SECONDS);
        if crossfade != self.playback.crossfade_seconds {
            self.playback.crossfade_seconds = crossfade;
            self.file
                .set_i32(&[keys::AUDIO_GROUP], keys::CROSSFADE_SECONDS, crossfade);
            changed = true;
        }
        changed
    }

    fn write_equalizer(&mut self) {
        self.file
            .set_bool(&[keys::EQUALIZER_GROUP], keys::ENABLED, self.equalizer.enabled);
        self.file.set_bool(
            &[keys::EQUALIZER_GROUP],
            keys::AUTO_HEADROOM,
            self.equalizer.auto_headroom,
        );
        self.file.set_f64(
            &[keys::EQUALIZER_GROUP],
            keys::PREAMP,
            self.equalizer.preamp_db,
        );
        let gains = gains_to_strings(&self.equalizer.gains_db);
        self.file
            .set_string_list(&[keys::EQUALIZER_GROUP], keys::GAINS, &gains);
    }

    fn write_replay_gain(&mut self) {
        self.file.set_string(
            &[keys::REPLAY_GAIN_GROUP],
            keys::MODE,
            replay_gain_mode_name(self.replay_gain.mode),
        );
        self.file.set_f64(
            &[keys::REPLAY_GAIN_GROUP],
            keys::PREAMP,
            self.replay_gain.preamp_db,
        );
        self.file.set_f64(
            &[keys::REPLAY_GAIN_GROUP],
            keys::FALLBACK,
            self.replay_gain.fallback_db,
        );
        self.file.set_bool(
            &[keys::REPLAY_GAIN_GROUP],
            keys::PREVENT_CLIPPING,
            self.replay_gain.prevent_clipping,
        );
    }

    pub fn save(&mut self) {
        if let Some(parent) = self.path.parent() {
            if let Err(err) = std::fs::create_dir_all(parent) {
                eprintln!("Warning: cannot create config dir {}: {err}", parent.display());
                return;
            }
        }
        if let Err(err) = self.file.sync_to(&self.path) {
            eprintln!("Warning: failed to save {}: {err}", self.path.display());
        }
    }
}

fn repeat_to_stored(repeat: RepeatMode) -> i32 {
    match repeat {
        RepeatMode::Off => 0,
        RepeatMode::All => 1,
        RepeatMode::One => 2,
    }
}

fn repeat_from_stored(value: i32) -> RepeatMode {
    match value {
        1 => RepeatMode::All,
        2 => RepeatMode::One,
        _ => RepeatMode::Off,
    }
}

fn shuffle_style_to_stored(style: ShuffleStyle) -> i32 {
    match style {
        ShuffleStyle::Random => 0,
        ShuffleStyle::ByAlbum => 1,
        ShuffleStyle::Weighted => 2,
    }
}

fn shuffle_style_from_stored(value: i32) -> Option<ShuffleStyle> {
    match value {
        0 => Some(ShuffleStyle::Random),
        1 => Some(ShuffleStyle::ByAlbum),
        2 => Some(ShuffleStyle::Weighted),
        _ => None,
    }
}

fn replay_gain_mode_name(mode: ReplayGainMode) -> &'static str {
    match mode {
        ReplayGainMode::Off => "off",
        ReplayGainMode::Track => "track",
        ReplayGainMode::Album => "album",
        ReplayGainMode::Auto => "auto",
    }
}

fn replay_gain_mode_from_name(name: &str) -> ReplayGainMode {
    match name {
        "track" => ReplayGainMode::Track,
        "album" => ReplayGainMode::Album,
        "auto" => ReplayGainMode::Auto,
        _ => ReplayGainMode::Off,
    }
}

fn gains_to_strings(gains: &[f64; EqSettings::BANDS]) -> Vec<String> {
    gains
        .iter()
        .map(|&gain| {
            let normalized = if gain == 0.0 { 0.0 } else { gain };
            format!("{normalized:.2}")
        })
        .collect()
}

fn gains_from_strings(strings: &[String]) -> [f64; EqSettings::BANDS] {
    let mut gains = [0.0; EqSettings::BANDS];
    if strings.len() == EqSettings::BANDS {
        for (band, text) in strings.iter().enumerate() {
            let value = text.trim().parse::<f64>().unwrap_or(0.0);
            if value.is_finite() {
                gains[band] = value.clamp(EqSettings::MIN_GAIN_DB, EqSettings::MAX_GAIN_DB);
            }
        }
    }
    gains
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn loads_defaults_when_file_missing() {
        let dir = TempDir::new().unwrap();
        let settings = ServerSettings::load(dir.path());

        assert_eq!(settings.playback, PlaybackSettings::default());
        assert_eq!(settings.equalizer, EqSettings::default());
        assert_eq!(settings.replay_gain, ReplayGainSettings::default());
        assert_eq!(settings.audio_output, AudioOutputSettings::default());
        assert_eq!(settings.http_api, HttpApiSettings::default());
    }

    #[test]
    fn parses_sections_and_clamps_values() {
        let dir = TempDir::new().unwrap();
        let rc = dir.path().join("flutterplayrc");
        std::fs::write(
            &rc,
            "\
[Playback]
Volume=150
Speed=0.5
PitchCorrection=false
Shuffle=true
Repeat=2
ShuffleStyle=1
AutoContinue=true
RepeatCount=99

[Audio]
CrossfadeSeconds=25

[Equalizer]
Enabled=true
AutoHeadroom=false
Preamp=20
Gains=3.5,-2,0,0,0,0,0,0,0,15

[ReplayGain]
Mode=album
Preamp=4.5
Fallback=-3.0
PreventClipping=false

[AudioOutput]
Device=alsa/default
Exclusive=true
Gapless=false

[HttpApi]
Bind=127.0.0.1
Port=9000
Token=secret-token
CorsEnabled=true
",
        )
        .unwrap();

        let settings = ServerSettings::load(dir.path());
        assert_eq!(settings.playback.volume, 100);
        assert_eq!(settings.playback.speed, 0.5);
        assert!(!settings.playback.pitch_correction);
        assert!(settings.playback.shuffle);
        assert_eq!(settings.playback.repeat, RepeatMode::One);
        assert_eq!(settings.playback.shuffle_style, ShuffleStyle::ByAlbum);
        assert!(settings.playback.auto_continue);
        assert_eq!(settings.playback.repeat_count, MAX_REPEAT_COUNT);
        assert_eq!(
            settings.playback.crossfade_seconds,
            PlaybackController::MAX_CROSSFADE_SECONDS
        );

        assert!(settings.equalizer.enabled);
        assert!(!settings.equalizer.auto_headroom);
        assert_eq!(settings.equalizer.preamp_db, EqSettings::MAX_PREAMP_DB);
        assert_eq!(settings.equalizer.gains_db[0], 3.5);
        assert_eq!(settings.equalizer.gains_db[1], -2.0);
        assert_eq!(settings.equalizer.gains_db[9], EqSettings::MAX_GAIN_DB);

        assert_eq!(settings.replay_gain.mode, ReplayGainMode::Album);
        assert_eq!(settings.replay_gain.preamp_db, 4.5);
        assert_eq!(settings.replay_gain.fallback_db, -3.0);
        assert!(!settings.replay_gain.prevent_clipping);

        assert_eq!(settings.audio_output.device, "alsa/default");
        assert!(settings.audio_output.exclusive);
        assert!(!settings.audio_output.gapless);

        assert_eq!(settings.http_api.bind, "127.0.0.1");
        assert_eq!(settings.http_api.port, 9000);
        assert_eq!(settings.http_api.token, "secret-token");
        assert!(settings.http_api.cors_enabled);
    }

    #[test]
    fn mpv_options_respects_cli_overrides() {
        let dir = TempDir::new().unwrap();
        let mut settings = ServerSettings::load(dir.path());
        settings.audio_output = AudioOutputSettings {
            device: "pulse/sink1".to_owned(),
            exclusive: true,
            gapless: false,
        };

        let opts = settings.mpv_options(Some("null"), Some("alsa/hw:0"));
        assert_eq!(opts.audio_output, "null");
        assert_eq!(opts.audio_device, "alsa/hw:0");
        assert!(opts.audio_exclusive);
        assert!(!opts.gapless_audio);

        let default_opts = settings.mpv_options(None, None);
        assert_eq!(default_opts.audio_output, "");
        assert_eq!(default_opts.audio_device, "pulse/sink1");
    }
}
