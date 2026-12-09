// SPDX-License-Identifier: GPL-3.0-or-later
//! The activity that the application sends to Discord and the rules that build it from the state of the playback.

use crate::text::{TrackInfo, render_field};
use serde_json::{Map, Value, json};

/// The text templates of one playback state. A template uses the placeholders of `expand_template()`. An empty result means: the field is not sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresenceTemplates {
    pub details: String,
    pub state: String,
    pub large_image_text: String,
    /// The text of the small image. Only the paused state shows a small image.
    pub small_image_text: String,
}

/// What the timer of the activity shows while a song plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceTimer {
    /// The time that the song has played, counting up.
    Elapsed,
    /// The time that is left, counting down.
    Remaining,
    /// Elapsed time, a bar, and the length of the song.
    Bar,
}

/// Which text of the activity Discord shows in the status of the user (the member list): "Listening to ..." with the name of the application,
/// the state line, or the details line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PresenceStatusText {
    #[default]
    ApplicationName = 0,
    State = 1,
    Details = 2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresenceSettings {
    pub enabled: bool,
    /// The ID of the application in the developer portal of Discord. Empty by default. Nothing is sent without a valid ID.
    pub application_id: String,
    /// The key of an image that the user uploaded in the "Art Assets" of that application. The application never sends an address.
    pub large_image_key: String,
    /// The key of the image that shows while the song is paused. Empty: no small image.
    pub small_image_key: String,
    pub playing: PresenceTemplates,
    pub paused: PresenceTemplates,
    pub show_cover_art: bool,
    pub show_timer: bool,
    pub timer: PresenceTimer,
    pub status_text: PresenceStatusText,
}

impl Default for PresenceSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            application_id: String::new(),
            large_image_key: "flutterplay".into(),
            small_image_key: String::new(),
            playing: PresenceTemplates {
                details: "{title}".into(),
                state: "{artist}".into(),
                large_image_text: "{album}".into(),
                small_image_text: String::new(),
            },
            paused: PresenceTemplates {
                details: "{title}".into(),
                state: "Paused \u{00B7} {artist}".into(),
                large_image_text: "{album}".into(),
                small_image_text: "Paused".into(),
            },
            show_cover_art: true,
            show_timer: true,
            timer: PresenceTimer::Elapsed,
            status_text: PresenceStatusText::ApplicationName,
        }
    }
}

impl PresenceSettings {
    /// An application ID is a number of 15 to 20 digits (a snowflake).
    pub fn is_valid_application_id(id: &str) -> bool {
        (15..=20).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_digit())
    }

    /// True when the ID is valid, so that the switch can go on.
    pub fn can_enable(&self) -> bool {
        Self::is_valid_application_id(&self.application_id)
    }
}

/// The activity that the application sends to Discord ("Listening", type 2). It holds no address of any kind.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Activity {
    pub details: String,
    pub state: String,
    /// Unix time in seconds. Discord shows a timer when one of them is set, and a bar when both are set.
    pub start: Option<i64>,
    pub end: Option<i64>,
    pub large_image: String,
    pub large_text: String,
    pub small_image: String,
    pub small_text: String,
    pub status_text: PresenceStatusText,
}

impl Activity {
    /// The type "Listening" of the activity of Discord.
    pub const TYPE_LISTENING: i64 = 2;

    pub fn to_json(&self) -> Map<String, Value> {
        let mut object = Map::new();
        object.insert("type".into(), json!(Self::TYPE_LISTENING));
        if self.status_text != PresenceStatusText::ApplicationName {
            object.insert("status_display_type".into(), json!(self.status_text as i32));
        }
        if !self.details.is_empty() {
            object.insert("details".into(), json!(self.details));
        }
        if !self.state.is_empty() {
            object.insert("state".into(), json!(self.state));
        }
        if self.start.is_some() || self.end.is_some() {
            let mut timestamps = Map::new();
            if let Some(start) = self.start {
                timestamps.insert("start".into(), json!(start));
            }
            if let Some(end) = self.end {
                timestamps.insert("end".into(), json!(end));
            }
            object.insert("timestamps".into(), Value::Object(timestamps));
        }
        let mut assets = Map::new();
        if !self.large_image.is_empty() {
            assets.insert("large_image".into(), json!(self.large_image));
            if !self.large_text.is_empty() {
                assets.insert("large_text".into(), json!(self.large_text));
            }
        }
        if !self.small_image.is_empty() {
            assets.insert("small_image".into(), json!(self.small_image));
            if !self.small_text.is_empty() {
                assets.insert("small_text".into(), json!(self.small_text));
            }
        }
        if !assets.is_empty() {
            object.insert("assets".into(), Value::Object(assets));
        }
        object
    }
}

/// What the playback does, as far as the activity needs to know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PresenceStateKind {
    #[default]
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PresenceState {
    pub kind: PresenceStateKind,
    pub track: TrackInfo,
    pub position_ms: i64,
    /// The factor by which the position moves in one second of real time.
    pub speed: f64,
    /// Optional public HTTPS URL of the album cover art (e.g. from Cover Art Archive).
    pub cover_art_url: Option<String>,
}

impl Default for PresenceState {
    fn default() -> Self {
        Self {
            kind: PresenceStateKind::Stopped,
            track: TrackInfo::default(),
            position_ms: 0,
            speed: 1.0,
            cover_art_url: None,
        }
    }
}

/// Unix seconds of a time in milliseconds. A time that is not a whole second goes to the second before it.
fn seconds(ms: i64) -> i64 {
    ms.div_euclid(1000)
}

/// The longest key that the application sends. Discord documents no limit for an image key, but a key is short.
const MAX_IMAGE_KEY_LENGTH: usize = 64;

/// Maximum length for an external cover art URL sent in `large_image`.
const MAX_COVER_URL_LENGTH: usize = 256;

/// An asset key has letters, digits, "_", "-", and "." only. Discord also accepts an address in this field (an external image), so any other
/// text, and especially an address, is not sent: the result is empty.
fn clean_key(key: &str) -> String {
    let trimmed = key.trim();
    let allowed = !trimmed.is_empty()
        && trimmed.encode_utf16().count() <= MAX_IMAGE_KEY_LENGTH
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.');
    if allowed {
        trimmed.to_owned()
    } else {
        String::new()
    }
}

/// Validate an external album cover URL for Discord's `large_image` field.
/// Must be a clean `https://` URL without whitespace or control characters and within `MAX_COVER_URL_LENGTH`.
fn clean_cover_art_url(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_COVER_URL_LENGTH
        || !trimmed.starts_with("https://")
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    let rest = &trimmed["https://".len()..];
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() || !host.contains('.') {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Make the activity for a state. Nothing for a stopped playback: the activity is cleared.
/// The paused state has no timestamps. The playing state has them when the timer is on: the start is the time when the position was 0,
/// and the end is the time when the position reaches the end of the song, both at the speed of the playback. `now_ms` is the Unix time in milliseconds.
pub fn build_activity(
    settings: &PresenceSettings,
    state: &PresenceState,
    now_ms: i64,
) -> Option<Activity> {
    if state.kind == PresenceStateKind::Stopped {
        return None;
    }
    let playing = state.kind == PresenceStateKind::Playing;
    let templates = if playing {
        &settings.playing
    } else {
        &settings.paused
    };
    let speed = if state.speed > 0.0 { state.speed } else { 1.0 };
    let render = |text: &str| render_field(text, &state.track, speed).unwrap_or_default();

    let large_image = if settings.show_cover_art {
        state
            .cover_art_url
            .as_deref()
            .and_then(clean_cover_art_url)
            .unwrap_or_else(|| clean_key(&settings.large_image_key))
    } else {
        clean_key(&settings.large_image_key)
    };

    let mut activity = Activity {
        status_text: settings.status_text,
        details: render(&templates.details),
        state: render(&templates.state),
        large_image,
        ..Activity::default()
    };
    if !activity.large_image.is_empty() {
        activity.large_text = render(&templates.large_image_text);
    }
    if !playing {
        activity.small_image = clean_key(&settings.small_image_key);
        if !activity.small_image.is_empty() {
            activity.small_text = render(&templates.small_image_text);
        }
    }

    if playing && settings.show_timer {
        // The timer of Discord runs in real time. The position of the song runs "speed" times as fast.
        let position = state.position_ms.max(0);
        let duration = state.track.duration_ms;
        let has_end = duration > 0;
        let start_ms = now_ms - (position as f64 / speed).round() as i64;
        let end_ms = now_ms + ((duration - position).max(0) as f64 / speed).round() as i64;
        match settings.timer {
            PresenceTimer::Elapsed => activity.start = Some(seconds(start_ms)),
            PresenceTimer::Remaining => {
                if has_end {
                    activity.end = Some(seconds(end_ms));
                }
            }
            PresenceTimer::Bar => {
                activity.start = Some(seconds(start_ms));
                if has_end {
                    activity.end = Some(seconds(end_ms));
                }
            }
        }
    }
    Some(activity)
}
