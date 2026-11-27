//! The state of the lyrics controller (the Rust port of the C++ class `LyricsController`, `src/ui/glue/lyricscontroller.cpp`).
//!
//! The object of the Qt side feeds the state with the events: the song and the position of the player, the server, the group rights,
//! and the setting of lrclib.net. Each method returns what changed (`Changes`), so the Qt side emits the matching signals. A method
//! that starts a lookup also returns the request. The Qt side runs the request and gives the answer back with the token.
//!
//! The lookup itself is in the core (`Core::lyrics`). This module has no Qt types, so `cargo test` runs it.

use flutterplay_core::{Lyrics, LyricsRequest, LyricsResult, current_line_index};
use flutterplay_types::{LyricLine, Song};

/// The song that the queue shows as current. An empty id means no song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentSong {
    pub id: String,
    /// A radio station has no lyrics. The lookup does not start for it.
    pub radio: bool,
    /// What the lookup needs to know about the song.
    pub request: LyricsRequest,
}

impl Default for CurrentSong {
    fn default() -> Self {
        Self {
            id: String::new(),
            radio: false,
            request: LyricsRequest {
                song_id: String::new(),
                artist: String::new(),
                title: String::new(),
                album: String::new(),
                duration_ms: 0,
            },
        }
    }
}

impl CurrentSong {
    /// The current song of a player state. `None` means that the queue has no current song.
    pub fn of(song: Option<&Song>) -> Self {
        match song {
            Some(song) => Self {
                id: song.id.clone(),
                radio: song.is_radio(),
                request: LyricsRequest {
                    song_id: song.id.clone(),
                    artist: song.artist_name.clone(),
                    title: song.title.clone(),
                    album: song.album_name.clone(),
                    duration_ms: song.duration_ms,
                },
            },
            None => Self::default(),
        }
    }
}

/// The signals that a change needs. Each flag says that the value of the matching property or signal changed.
/// Set `lines` on each apply, also when the lines are the same. The model resets each time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Changes {
    pub active: bool,
    pub loading: bool,
    pub lines: bool,
    pub current_index: bool,
    pub position: bool,
    pub can_seek: bool,
    pub lookup_on_lrclib: bool,
}

impl Changes {
    pub fn any(&self) -> bool {
        *self != Self::default()
    }
}

/// The state of the controller.
#[derive(Debug, Clone, PartialEq)]
pub struct LyricsState {
    active: bool,
    loading: bool,
    lines: Vec<LyricLine>,
    synced: bool,
    has_word_timing: bool,
    current_index: i32,
    /// The position that the controller shows. It is the position of the player while the module is on and the lyrics are synced.
    position_ms: i64,
    /// The position of the player, as the last update gave it.
    player_position_ms: i64,
    can_seek: bool,
    lookup_on_lrclib: bool,
    song: CurrentSong,
    /// The song of the lines, or of the lookup that runs. Empty when there is none.
    song_id: String,
    /// Counts the lookups. The module drops an answer of an older lookup.
    token: u64,
}

impl Default for LyricsState {
    fn default() -> Self {
        Self {
            active: false,
            loading: false,
            lines: Vec::new(),
            synced: false,
            has_word_timing: false,
            current_index: -1,
            position_ms: 0,
            player_position_ms: 0,
            // Without a group, the user controls the playback.
            can_seek: true,
            lookup_on_lrclib: false,
            song: CurrentSong::default(),
            song_id: String::new(),
            token: 0,
        }
    }
}

/// A lookup that the Qt side starts. The token comes back with the answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lookup {
    pub token: u64,
    pub request: LyricsRequest,
}

impl LyricsState {
    pub fn active(&self) -> bool {
        self.active
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    pub fn has_lyrics(&self) -> bool {
        !self.lines.is_empty()
    }

    pub fn synced(&self) -> bool {
        self.synced
    }

    pub fn has_word_timing(&self) -> bool {
        self.has_word_timing
    }

    pub fn lines(&self) -> &[LyricLine] {
        &self.lines
    }

    pub fn current_index(&self) -> i32 {
        self.current_index
    }

    pub fn position_ms(&self) -> i64 {
        self.position_ms
    }

    pub fn can_seek(&self) -> bool {
        self.can_seek
    }

    pub fn lookup_on_lrclib(&self) -> bool {
        self.lookup_on_lrclib
    }

    /// The module of the side panel is on the screen or is not. A lookup starts only while it is on.
    pub fn set_active(&mut self, active: bool) -> (Changes, Option<Lookup>) {
        let mut changes = Changes::default();
        if active == self.active {
            return (changes, None);
        }
        self.active = active;
        changes.active = true;
        if self.active {
            // A lookup that failed before is tried again. A lookup that worked comes from the cache of the core.
            self.song_id.clear();
            let lookup = self.refresh(&mut changes);
            return (changes, lookup);
        }
        (changes, None)
    }

    /// The player gives its song and its position. The song is checked first, as the C++ class checks it first.
    pub fn player(&mut self, song: CurrentSong, position_ms: i64) -> (Changes, Option<Lookup>) {
        let mut changes = Changes::default();
        self.song = song;
        let lookup = self.refresh(&mut changes);
        self.player_position_ms = position_ms;
        self.update_current_index(&mut changes);
        self.update_position(&mut changes);
        (changes, lookup)
    }

    /// The server changed. The lyrics of the old server are gone. The module looks up the song again when the module is on.
    pub fn server_changed(&mut self) -> (Changes, Option<Lookup>) {
        let mut changes = Changes::default();
        self.song_id.clear();
        let lookup = self.refresh(&mut changes);
        (changes, lookup)
    }

    /// The group lets this device control the playback (`GroupState::can_control`). Without a group it is true.
    pub fn set_can_control(&mut self, can_control: bool) -> Changes {
        let mut changes = Changes::default();
        if self.can_seek != can_control {
            self.can_seek = can_control;
            changes.can_seek = true;
        }
        changes
    }

    /// The setting of lrclib.net. The lookups of the old setting are not valid. The module looks up the song again.
    pub fn set_lookup_on_lrclib(&mut self, enabled: bool) -> (Changes, Option<Lookup>) {
        let mut changes = Changes::default();
        if enabled == self.lookup_on_lrclib {
            return (changes, None);
        }
        self.lookup_on_lrclib = enabled;
        changes.lookup_on_lrclib = true;
        self.song_id.clear();
        let lookup = self.refresh(&mut changes);
        (changes, lookup)
    }

    /// The answer of a lookup. An answer with an old token is dropped. A failed lookup shows no lines, and it keeps the song id, so
    /// the same song is not looked up again by the next update of the player.
    pub fn lookup_finished(&mut self, token: u64, result: &LyricsResult) -> Changes {
        let mut changes = Changes::default();
        if token != self.token {
            return changes;
        }
        let lyrics = match result {
            LyricsResult::Found(lyrics) => Some(lyrics),
            LyricsResult::NotFound | LyricsResult::Failed => None,
        };
        self.apply(lyrics, &mut changes);
        self.set_loading(false, &mut changes);
        changes
    }

    /// The row of a line that the user clicked. `None` when a seek is not allowed, or the lyrics are not synced.
    pub fn seek_target(&self, row: i32) -> Option<i64> {
        if !self.synced || !self.can_seek {
            return None;
        }
        let row = usize::try_from(row).ok()?;
        self.lines.get(row).map(|line| line.start_ms)
    }

    /// Start a new lookup for the current song, when the song changed and the module is on.
    /// The empty song and the radio station have no lookup. The module removes their lines at once.
    fn refresh(&mut self, changes: &mut Changes) -> Option<Lookup> {
        if !self.active {
            return None;
        }
        if self.song.id == self.song_id {
            return None;
        }
        self.song_id = self.song.id.clone();
        self.token += 1;
        let token = self.token;
        if self.song.id.is_empty() || self.song.radio {
            self.set_loading(false, changes);
            self.apply(None, changes);
            return None;
        }
        // The old lines go at once, so the module never shows the lyrics of another song.
        self.apply(None, changes);
        self.set_loading(true, changes);
        Some(Lookup {
            token,
            request: self.song.request.clone(),
        })
    }

    fn apply(&mut self, lyrics: Option<&Lyrics>, changes: &mut Changes) {
        self.synced = lyrics.is_some_and(|lyrics| lyrics.synced);
        self.has_word_timing = lyrics.is_some_and(Lyrics::has_word_timing);
        self.lines = lyrics
            .map(|lyrics| lyrics.lines.clone())
            .unwrap_or_default();
        changes.lines = true;
        self.update_current_index(changes);
        let position = if self.active && self.synced {
            self.player_position_ms
        } else {
            0
        };
        self.set_position(position, changes);
    }

    fn update_position(&mut self, changes: &mut Changes) {
        if self.active && self.synced {
            let position = self.player_position_ms;
            self.set_position(position, changes);
        }
    }

    fn update_current_index(&mut self, changes: &mut Changes) {
        let index = if self.synced {
            current_line_index(&self.lines, self.player_position_ms)
                .map_or(-1, |index| i32::try_from(index).unwrap_or(-1))
        } else {
            -1
        };
        if index != self.current_index {
            self.current_index = index;
            changes.current_index = true;
        }
    }

    fn set_position(&mut self, position_ms: i64, changes: &mut Changes) {
        if position_ms != self.position_ms {
            self.position_ms = position_ms;
            changes.position = true;
        }
    }

    fn set_loading(&mut self, loading: bool, changes: &mut Changes) {
        if loading != self.loading {
            self.loading = loading;
            changes.loading = true;
        }
    }
}

/// The colour of a spoken or an unspoken cue. The channels are from 0 to 255.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colour {
    pub red: i32,
    pub green: i32,
    pub blue: i32,
    pub alpha: i32,
}

impl Colour {
    /// The CSS colour of the C++ class: "#rrggbb" in lower case for an opaque colour, else "rgba(r,g,b,a)" with the alpha to 3 decimals.
    pub fn css(&self) -> String {
        if self.alpha == 255 {
            return format!("#{:02x}{:02x}{:02x}", self.red, self.green, self.blue);
        }
        format!(
            "rgba({},{},{},{:.3})",
            self.red,
            self.green,
            self.blue,
            f64::from(self.alpha) / 255.0
        )
    }
}

/// Escape a text for rich text. The characters are `&`, `<`, `>`, and `"`, as `QString::toHtmlEscaped` escapes them.
pub fn html_escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out
}

/// The rich text of one line. A line without cues is its escaped text. A line with cues has one span for each cue: a cue that the
/// position has reached has the active colour, and the other cues have the inactive colour. An invalid row gives an empty text.
pub fn rich_text_for_line(
    lines: &[LyricLine],
    row: i32,
    position_ms: i64,
    active: Colour,
    inactive: Colour,
) -> String {
    let Some(line) = usize::try_from(row).ok().and_then(|row| lines.get(row)) else {
        return String::new();
    };
    if line.cues.is_empty() {
        return html_escaped(&line.text);
    }
    let active = active.css();
    let inactive = inactive.css();
    let mut html = String::new();
    for cue in &line.cues {
        let colour = if position_ms >= cue.start_ms {
            &active
        } else {
            &inactive
        };
        html.push_str(&format!(
            "<span style=\"color:{colour}\">{}</span>",
            html_escaped(&cue.text)
        ));
    }
    html
}

#[cfg(test)]
mod tests {
    use super::*;
    use flutterplay_types::LyricCue;

    fn song(id: &str, radio: bool) -> CurrentSong {
        CurrentSong {
            id: id.to_owned(),
            radio,
            request: LyricsRequest {
                song_id: id.to_owned(),
                artist: "Artist".to_owned(),
                title: format!("Title {id}"),
                album: "Album".to_owned(),
                duration_ms: 216_000,
            },
        }
    }

    fn line(start_ms: i64, text: &str) -> LyricLine {
        LyricLine {
            start_ms,
            text: text.to_owned(),
            cues: Vec::new(),
        }
    }

    fn synced(lines: Vec<LyricLine>) -> Lyrics {
        Lyrics {
            synced: true,
            lines,
            source: flutterplay_core::LyricsSource::Server,
        }
    }

    fn opaque(red: i32, green: i32, blue: i32) -> Colour {
        Colour {
            red,
            green,
            blue,
            alpha: 255,
        }
    }

    /// A state that is on, with a song that has a lookup, and a token of the lookup.
    fn on_with_lookup(id: &str) -> (LyricsState, u64) {
        let mut state = LyricsState::default();
        state.set_active(true);
        let (_, lookup) = state.player(song(id, false), 0);
        (state, lookup.expect("a lookup starts").token)
    }

    #[test]
    fn the_module_off_starts_no_lookup_and_the_module_on_starts_one() {
        let mut state = LyricsState::default();
        let (_, lookup) = state.player(song("s1", false), 0);
        assert!(lookup.is_none());
        let (changes, lookup) = state.set_active(true);
        assert!(changes.active);
        assert_eq!(lookup.expect("a lookup").request.song_id, "s1");
        assert!(state.loading());
    }

    #[test]
    fn a_song_change_starts_one_lookup_and_the_same_song_starts_none() {
        let (mut state, _) = on_with_lookup("s1");
        let (_, lookup) = state.player(song("s1", false), 500);
        assert!(lookup.is_none());
        let (_, lookup) = state.player(song("s2", false), 0);
        assert_eq!(lookup.expect("a lookup").request.song_id, "s2");
    }

    #[test]
    fn a_radio_station_and_no_song_start_no_lookup_and_clear_the_lines() {
        let (mut state, token) = on_with_lookup("s1");
        state.lookup_finished(token, &LyricsResult::Found(synced(vec![line(0, "one")])));
        assert!(state.has_lyrics());
        let (changes, lookup) = state.player(song("radio", true), 0);
        assert!(lookup.is_none());
        assert!(changes.lines);
        assert!(!state.has_lyrics());
        assert!(!state.loading());
        let (_, lookup) = state.player(CurrentSong::default(), 0);
        assert!(lookup.is_none());
    }

    #[test]
    fn a_lookup_answer_shows_the_lines_and_stops_the_loading() {
        let (mut state, token) = on_with_lookup("s1");
        assert!(state.loading());
        let changes = state.lookup_finished(
            token,
            &LyricsResult::Found(synced(vec![line(0, "one"), line(1000, "two")])),
        );
        assert!(changes.loading && changes.lines);
        assert!(state.synced());
        assert!(state.has_lyrics());
        assert!(!state.loading());
    }

    #[test]
    fn an_answer_of_an_old_lookup_is_dropped() {
        let (mut state, old) = on_with_lookup("s1");
        state.player(song("s2", false), 0);
        let changes =
            state.lookup_finished(old, &LyricsResult::Found(synced(vec![line(0, "old")])));
        assert!(!changes.any());
        assert!(!state.has_lyrics());
        assert!(state.loading());
    }

    #[test]
    fn a_failed_lookup_keeps_the_song_id_and_is_not_looked_up_again_by_the_player() {
        let (mut state, token) = on_with_lookup("s1");
        state.lookup_finished(token, &LyricsResult::Failed);
        assert!(!state.has_lyrics());
        assert!(!state.loading());
        let (_, lookup) = state.player(song("s1", false), 100);
        assert!(lookup.is_none());
    }

    #[test]
    fn a_failed_lookup_is_tried_again_when_the_module_opens_again() {
        let (mut state, token) = on_with_lookup("s1");
        state.lookup_finished(token, &LyricsResult::Failed);
        state.set_active(false);
        let (_, lookup) = state.set_active(true);
        assert_eq!(lookup.expect("a lookup again").request.song_id, "s1");
    }

    #[test]
    fn the_position_is_zero_for_unsynced_lyrics_and_the_index_is_minus_one() {
        let (mut state, token) = on_with_lookup("s1");
        let plain = Lyrics {
            synced: false,
            lines: vec![line(0, "plain")],
            source: flutterplay_core::LyricsSource::Server,
        };
        state.lookup_finished(token, &LyricsResult::Found(plain));
        let (changes, _) = state.player(song("s1", false), 5_000);
        assert!(!changes.current_index);
        assert_eq!(state.current_index(), -1);
        assert_eq!(state.position_ms(), 0);
    }

    #[test]
    fn the_current_index_follows_the_position_while_the_module_is_off_too() {
        let mut state = LyricsState::default();
        state.set_active(true);
        let (_, lookup) = state.player(song("s1", false), 0);
        let token = lookup.expect("a lookup").token;
        state.lookup_finished(
            token,
            &LyricsResult::Found(synced(vec![line(0, "a"), line(700, "b"), line(1400, "c")])),
        );
        state.set_active(false);
        let (changes, _) = state.player(song("s1", false), 800);
        assert!(changes.current_index);
        assert_eq!(state.current_index(), 1);
        // The position of the lyrics is not updated while the module is off.
        assert_eq!(state.position_ms(), 0);
    }

    #[test]
    fn the_position_follows_the_player_while_the_module_is_on_and_synced() {
        let (mut state, token) = on_with_lookup("s1");
        state.lookup_finished(
            token,
            &LyricsResult::Found(synced(vec![line(0, "a"), line(700, "b")])),
        );
        let (changes, _) = state.player(song("s1", false), 900);
        assert!(changes.position);
        assert_eq!(state.position_ms(), 900);
        assert_eq!(state.current_index(), 1);
    }

    #[test]
    fn a_seek_target_needs_synced_lines_and_the_right_to_seek() {
        let (mut state, token) = on_with_lookup("s1");
        assert_eq!(state.seek_target(0), None);
        state.lookup_finished(
            token,
            &LyricsResult::Found(synced(vec![line(0, "a"), line(9_100, "b")])),
        );
        assert_eq!(state.seek_target(1), Some(9_100));
        assert_eq!(state.seek_target(2), None);
        assert_eq!(state.seek_target(-1), None);
        state.set_can_control(false);
        assert_eq!(state.seek_target(1), None);
    }

    #[test]
    fn a_change_of_the_lrclib_setting_starts_the_lookup_again() {
        let (mut state, token) = on_with_lookup("s1");
        state.lookup_finished(token, &LyricsResult::NotFound);
        let (changes, lookup) = state.set_lookup_on_lrclib(true);
        assert!(changes.lookup_on_lrclib);
        assert_eq!(lookup.expect("a lookup").request.song_id, "s1");
        let (changes, _) = state.set_lookup_on_lrclib(true);
        assert!(!changes.any());
    }

    #[test]
    fn a_server_change_starts_the_lookup_of_the_current_song_again() {
        let (mut state, token) = on_with_lookup("s1");
        state.lookup_finished(token, &LyricsResult::NotFound);
        let (_, lookup) = state.server_changed();
        assert_eq!(lookup.expect("a lookup").request.song_id, "s1");
    }

    #[test]
    fn the_rights_of_the_group_change_only_the_seek_flag() {
        let mut state = LyricsState::default();
        assert!(state.can_seek());
        let changes = state.set_can_control(false);
        assert_eq!(
            changes,
            Changes {
                can_seek: true,
                ..Changes::default()
            }
        );
        assert!(!state.set_can_control(false).any());
    }

    #[test]
    fn a_colour_with_full_alpha_is_a_lower_case_hex_text() {
        assert_eq!(
            Colour {
                red: 0x11,
                green: 0x22,
                blue: 0xAB,
                alpha: 255
            }
            .css(),
            "#1122ab"
        );
    }

    #[test]
    fn a_colour_with_less_alpha_is_an_rgba_text_with_three_decimals() {
        let colour = Colour {
            red: 10,
            green: 20,
            blue: 30,
            alpha: 128,
        };
        assert_eq!(colour.css(), "rgba(10,20,30,0.502)");
    }

    #[test]
    fn the_escaping_covers_the_four_characters_and_not_the_apostrophe() {
        assert_eq!(
            html_escaped("A & <B> \"C\" it's"),
            "A &amp; &lt;B&gt; &quot;C&quot; it's"
        );
    }

    #[test]
    fn a_line_without_cues_is_its_escaped_text() {
        let lines = [line(0, "1 < 2")];
        assert_eq!(
            rich_text_for_line(&lines, 0, 0, opaque(1, 2, 3), opaque(4, 5, 6)),
            "1 &lt; 2"
        );
    }

    #[test]
    fn the_cues_before_the_position_are_active_and_the_others_inactive() {
        let lines = [LyricLine {
            start_ms: 1_000,
            text: "A B".to_owned(),
            cues: vec![
                LyricCue {
                    start_ms: 1_000,
                    end_ms: 2_000,
                    text: "A & <B> ".to_owned(),
                },
                LyricCue {
                    start_ms: 2_000,
                    end_ms: 3_000,
                    text: "\"C\"".to_owned(),
                },
            ],
        }];
        let active = Colour {
            red: 0x11,
            green: 0x22,
            blue: 0x33,
            alpha: 255,
        };
        let inactive = Colour {
            red: 10,
            green: 20,
            blue: 30,
            alpha: 128,
        };
        let before = rich_text_for_line(&lines, 0, 1_500, active, inactive);
        assert_eq!(
            before,
            "<span style=\"color:#112233\">A &amp; &lt;B&gt; </span><span style=\"color:rgba(10,20,30,0.502)\">&quot;C&quot;</span>"
        );
        let after = rich_text_for_line(&lines, 0, 2_100, active, inactive);
        assert_eq!(after.matches("#112233").count(), 2);
    }

    #[test]
    fn an_invalid_row_gives_an_empty_text() {
        let lines = [line(0, "one")];
        assert_eq!(
            rich_text_for_line(&lines, 1, 0, opaque(0, 0, 0), opaque(0, 0, 0)),
            ""
        );
        assert_eq!(
            rich_text_for_line(&lines, -1, 0, opaque(0, 0, 0), opaque(0, 0, 0)),
            ""
        );
    }
}
