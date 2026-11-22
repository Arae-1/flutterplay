// SPDX-License-Identifier: GPL-3.0-or-later
//! The pure rules of the system tray icon and the close guard of the main window.
//!
//! This module ports the non-Qt logic of `TrayIcon` (`src/ui/glue/trayicon.cpp`) and
//! `CloseToTray` (`src/ui/glue/closetotray.cpp`).

use araeplay_core::{Command, PlayerState};
use araeplay_platform::{TrayEvent, TrayMenuEntry, TrayMenuItem};

use crate::playback_controller::step_volume_command;

/// The name of the application for the empty tooltip.
pub const APPLICATION_NAME: &str = "araeplay";

/// Menu identifier for the play and pause action.
pub const MENU_PLAY_PAUSE: &str = "playPause";
/// Menu identifier for the next song action.
pub const MENU_NEXT: &str = "next";
/// Menu identifier for the previous song action.
pub const MENU_PREVIOUS: &str = "previous";
/// Menu identifier for the show or hide window action.
pub const MENU_TOGGLE_WINDOW: &str = "toggleWindow";
/// Menu identifier for the mini player action.
pub const MENU_MINI_PLAYER: &str = "miniPlayer";
/// Menu identifier for the settings action.
pub const MENU_SETTINGS: &str = "settings";
/// Menu identifier for the quit action.
pub const MENU_QUIT: &str = "quit";

/// Theme icon name for the play state.
pub const ICON_PLAY: &str = "media-playback-start";
/// Theme icon name for the pause state.
pub const ICON_PAUSE: &str = "media-playback-pause";
/// Theme icon name for the next action.
pub const ICON_NEXT: &str = "media-skip-forward";
/// Theme icon name for the previous action.
pub const ICON_PREVIOUS: &str = "media-skip-backward";
/// Theme icon name for the window toggle action.
pub const ICON_WINDOW: &str = "window";
/// Theme icon name for the mini player action.
pub const ICON_MINI_PLAYER: &str = "view-restore";
/// Theme icon name for the settings action.
pub const ICON_SETTINGS: &str = "configure";
/// Theme icon name for the quit action.
pub const ICON_QUIT: &str = "application-exit";

/// Provides translated labels for the tray menu and the tooltip.
pub trait TrayTexts {
    /// Return the label for the play state.
    fn play(&self) -> String;
    /// Return the label for the pause state.
    fn pause(&self) -> String;
    /// Return the label for the next song item.
    fn next(&self) -> String;
    /// Return the label for the previous song item.
    fn previous(&self) -> String;
    /// Return the label that shows the main window.
    fn show_window(&self) -> String;
    /// Return the label that hides the main window.
    fn hide_window(&self) -> String;
    /// Return the label for the mini player item.
    fn mini_player(&self) -> String;
    /// Return the label for the settings item.
    fn settings(&self) -> String;
    /// Return the label for the quit item.
    fn quit(&self) -> String;
    /// Return the tooltip word for the playing state.
    fn playing(&self) -> String;
    /// Return the tooltip word for the paused state.
    fn paused(&self) -> String;
    /// Format the artist name and the playback state for the tooltip subtitle.
    fn artist_and_state(&self, artist: &str, state: &str) -> String;
}

/// Default English strings that match the C++ `TrayIcon` class.
#[derive(Debug, Clone, Copy, Default)]
pub struct EnglishTrayTexts;

impl TrayTexts for EnglishTrayTexts {
    fn play(&self) -> String {
        "Play".to_owned()
    }

    fn pause(&self) -> String {
        "Pause".to_owned()
    }

    fn next(&self) -> String {
        "Next".to_owned()
    }

    fn previous(&self) -> String {
        "Previous".to_owned()
    }

    fn show_window(&self) -> String {
        "Show araeplay".to_owned()
    }

    fn hide_window(&self) -> String {
        "Hide araeplay".to_owned()
    }

    fn mini_player(&self) -> String {
        "Mini player".to_owned()
    }

    fn settings(&self) -> String {
        "Settings".to_owned()
    }

    fn quit(&self) -> String {
        "Quit".to_owned()
    }

    fn playing(&self) -> String {
        "Playing".to_owned()
    }

    fn paused(&self) -> String {
        "Paused".to_owned()
    }

    fn artist_and_state(&self, artist: &str, state: &str) -> String {
        format!("{artist} \u{00b7} {state}")
    }
}

/// The title and subtitle of the tray tooltip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayTooltip {
    pub title: String,
    pub subtitle: String,
}

/// An action that the desktop shell performs after a tray event.
#[derive(Debug, Clone, PartialEq)]
pub enum TrayReaction {
    /// Emit the availability change signal with the new availability state.
    AvailableChanged(bool),
    /// Show, raise, and activate the main window.
    ShowWindow,
    /// Hide the main window.
    HideWindow,
    /// Open or toggle the mini player window.
    MiniPlayerRequested,
    /// Open the settings window.
    SettingsRequested,
    /// Request application quit.
    QuitRequested,
    /// Send a command to the playback core.
    Core(Command),
}

/// Build the tray menu entries from the player state and the window state.
pub fn menu_entries(
    player: &PlayerState,
    has_window: bool,
    window_shown: bool,
    texts: &impl TrayTexts,
) -> Vec<TrayMenuEntry> {
    let has_song = player.song.is_some();
    let shown = has_window && window_shown;
    let (play_label, play_icon) = if player.playing {
        (texts.pause(), ICON_PAUSE)
    } else {
        (texts.play(), ICON_PLAY)
    };
    let toggle_label = if shown {
        texts.hide_window()
    } else {
        texts.show_window()
    };

    vec![
        menu_item(MENU_PLAY_PAUSE, play_label, play_icon, has_song),
        menu_item(MENU_NEXT, texts.next(), ICON_NEXT, player.has_next),
        menu_item(MENU_PREVIOUS, texts.previous(), ICON_PREVIOUS, has_song),
        TrayMenuEntry::Separator,
        menu_item(MENU_TOGGLE_WINDOW, toggle_label, ICON_WINDOW, has_window),
        menu_item(
            MENU_MINI_PLAYER,
            texts.mini_player(),
            ICON_MINI_PLAYER,
            true,
        ),
        menu_item(MENU_SETTINGS, texts.settings(), ICON_SETTINGS, true),
        menu_item(MENU_QUIT, texts.quit(), ICON_QUIT, true),
    ]
}

fn menu_item(id: &str, label: String, icon: &str, enabled: bool) -> TrayMenuEntry {
    TrayMenuEntry::Item(TrayMenuItem {
        id: id.to_owned(),
        label,
        icon: icon.to_owned(),
        enabled,
    })
}

/// Build the tray tooltip from the current player state.
pub fn tooltip(player: &PlayerState, texts: &impl TrayTexts) -> TrayTooltip {
    let Some(song) = &player.song else {
        return TrayTooltip {
            title: APPLICATION_NAME.to_owned(),
            subtitle: String::new(),
        };
    };
    let state = if player.playing {
        texts.playing()
    } else {
        texts.paused()
    };
    let subtitle = if song.artist_name.is_empty() {
        state
    } else {
        texts.artist_and_state(&song.artist_name, &state)
    };
    TrayTooltip {
        title: song.title.clone(),
        subtitle,
    }
}

/// Calculate the volume command for a tray scroll delta.
pub fn scroll_volume_command(current_volume: i32, delta: i32) -> Option<Command> {
    if delta == 0 {
        return None;
    }
    let steps = if delta > 0 { 1 } else { -1 };
    step_volume_command(current_volume, steps)
}

/// Holds the tracked state of the tray logic.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrayState {
    available: bool,
    has_window: bool,
    window_shown: bool,
    player: PlayerState,
}

impl TrayState {
    /// Create a tray state with the initial tray availability.
    pub fn new(available: bool) -> Self {
        Self {
            available,
            has_window: false,
            window_shown: false,
            player: PlayerState::default(),
        }
    }

    /// Return true when a system tray is available.
    pub fn is_available(&self) -> bool {
        self.available
    }

    /// Return true when the main window exists and is shown on screen.
    pub fn is_window_shown(&self) -> bool {
        self.has_window && self.window_shown
    }

    /// Set whether the main window exists and whether the screen shows it.
    pub fn set_window(&mut self, has_window: bool, window_shown: bool) {
        self.has_window = has_window;
        self.window_shown = has_window && window_shown;
    }

    /// Update the visible state of the main window.
    pub fn set_window_shown(&mut self, shown: bool) {
        self.window_shown = self.has_window && shown;
    }

    /// Update the cached player state.
    pub fn set_player(&mut self, player: PlayerState) {
        self.player = player;
    }

    /// Return the current menu entries for the tray icon.
    pub fn menu_entries(&self, texts: &impl TrayTexts) -> Vec<TrayMenuEntry> {
        menu_entries(&self.player, self.has_window, self.window_shown, texts)
    }

    /// Return the current tooltip for the tray icon.
    pub fn tooltip(&self, texts: &impl TrayTexts) -> TrayTooltip {
        tooltip(&self.player, texts)
    }

    /// Handle one event from the tray backend and return the required reactions.
    pub fn handle_event(&mut self, event: TrayEvent) -> Vec<TrayReaction> {
        match event {
            TrayEvent::AvailableChanged(available) => {
                self.available = available;
                let mut reactions = Vec::new();
                // Restore a hidden main window when the tray disappears.
                if !available && self.has_window && !self.window_shown {
                    reactions.push(TrayReaction::ShowWindow);
                }
                reactions.push(TrayReaction::AvailableChanged(available));
                reactions
            }
            TrayEvent::ActivateRequested => self.toggle_window_reaction().into_iter().collect(),
            TrayEvent::SecondaryActivateRequested => {
                vec![TrayReaction::Core(Command::TogglePlayPause)]
            }
            TrayEvent::ScrollRequested(delta) => scroll_volume_command(self.player.volume, delta)
                .map(TrayReaction::Core)
                .into_iter()
                .collect(),
            TrayEvent::MenuTriggered(id) => self.handle_menu_trigger(&id).into_iter().collect(),
        }
    }

    fn toggle_window_reaction(&self) -> Option<TrayReaction> {
        if !self.has_window {
            return None;
        }
        Some(if self.window_shown {
            TrayReaction::HideWindow
        } else {
            TrayReaction::ShowWindow
        })
    }

    fn handle_menu_trigger(&self, id: &str) -> Option<TrayReaction> {
        match id {
            MENU_PLAY_PAUSE => Some(TrayReaction::Core(Command::TogglePlayPause)),
            MENU_NEXT => Some(TrayReaction::Core(Command::Next)),
            MENU_PREVIOUS => Some(TrayReaction::Core(Command::Previous)),
            MENU_TOGGLE_WINDOW => self.toggle_window_reaction(),
            MENU_MINI_PLAYER => Some(TrayReaction::MiniPlayerRequested),
            MENU_SETTINGS => Some(TrayReaction::SettingsRequested),
            MENU_QUIT => Some(TrayReaction::QuitRequested),
            _ => None,
        }
    }
}

/// The decision of the close guard for a window close event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseDecision {
    /// Hide the main window to the tray and ignore the close event.
    HideToTray,
    /// Request application quit and keep the main window open for user confirmation.
    QuitWithConfirmation,
    /// Request application quit and let the main window close.
    QuitAndClose,
    /// Let the close event pass without hiding or requesting quit.
    PassThrough,
}

impl CloseDecision {
    /// Return true when the main window must hide to the tray.
    pub fn should_hide(self) -> bool {
        matches!(self, Self::HideToTray)
    }

    /// Return true when the close guard must emit a quit request.
    pub fn should_request_quit(self) -> bool {
        matches!(self, Self::QuitWithConfirmation | Self::QuitAndClose)
    }

    /// Return true when the event filter must ignore the close event to keep the window alive or open.
    pub fn should_ignore_close(self) -> bool {
        matches!(self, Self::HideToTray | Self::QuitWithConfirmation)
    }
}

/// Tracks application quit state for the main window close guard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CloseToTrayState {
    quitting: bool,
}

impl CloseToTrayState {
    /// Create a close guard state that is not quitting.
    pub fn new() -> Self {
        Self { quitting: false }
    }

    /// Return true after the application starts quitting.
    pub fn is_quitting(&self) -> bool {
        self.quitting
    }

    /// Record that the application received a quit event.
    pub fn begin_quit(&mut self) {
        self.quitting = true;
    }

    /// Decide how to handle a close event on a window.
    pub fn on_window_close(
        &self,
        is_main_window: bool,
        close_to_tray: bool,
        tray_available: bool,
        needs_confirmation: bool,
    ) -> CloseDecision {
        if !is_main_window || self.quitting {
            return CloseDecision::PassThrough;
        }
        if close_to_tray && tray_available {
            return CloseDecision::HideToTray;
        }
        if needs_confirmation {
            CloseDecision::QuitWithConfirmation
        } else {
            CloseDecision::QuitAndClose
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use araeplay_types::Song;

    fn song(id: &str, title: &str, artist: &str) -> Song {
        Song {
            id: id.to_owned(),
            title: title.to_owned(),
            artist_name: artist.to_owned(),
            duration_ms: 20_000,
            ..Song::default()
        }
    }

    fn item<'a>(entries: &'a [TrayMenuEntry], id: &str) -> &'a TrayMenuItem {
        entries
            .iter()
            .find_map(|entry| match entry {
                TrayMenuEntry::Item(item) if item.id == id => Some(item),
                _ => None,
            })
            .expect("menu item exists")
    }

    // Port of `toolTipWithoutASongShowsTheName`.
    #[test]
    fn tooltip_without_a_song_shows_the_name() {
        let tray = TrayState::new(true);
        assert_eq!(
            tray.tooltip(&EnglishTrayTexts),
            TrayTooltip {
                title: "araeplay".to_owned(),
                subtitle: String::new(),
            }
        );
    }

    // Port of `toolTipShowsTitleArtistAndState`.
    #[test]
    fn tooltip_shows_title_artist_and_state() {
        let mut tray = TrayState::new(true);
        tray.set_player(PlayerState {
            song: Some(song("a", "First", "Artist A")),
            playing: true,
            ..PlayerState::default()
        });
        assert_eq!(
            tray.tooltip(&EnglishTrayTexts),
            TrayTooltip {
                title: "First".to_owned(),
                subtitle: "Artist A \u{00b7} Playing".to_owned(),
            }
        );

        tray.set_player(PlayerState {
            song: Some(song("a", "First", "Artist A")),
            playing: false,
            ..PlayerState::default()
        });
        assert_eq!(
            tray.tooltip(&EnglishTrayTexts),
            TrayTooltip {
                title: "First".to_owned(),
                subtitle: "Artist A \u{00b7} Paused".to_owned(),
            }
        );

        // A song without an artist shows only the state.
        tray.set_player(PlayerState {
            song: Some(song("b", "Second", "")),
            playing: true,
            ..PlayerState::default()
        });
        assert_eq!(
            tray.tooltip(&EnglishTrayTexts),
            TrayTooltip {
                title: "Second".to_owned(),
                subtitle: "Playing".to_owned(),
            }
        );
    }

    // Port of `toolTipReturnsToTheNameWhenTheQueueIsEmpty`.
    #[test]
    fn tooltip_returns_to_the_name_when_the_queue_is_empty() {
        let mut tray = TrayState::new(true);
        tray.set_player(PlayerState {
            song: Some(song("a", "First", "Artist A")),
            playing: true,
            ..PlayerState::default()
        });
        assert_eq!(tray.tooltip(&EnglishTrayTexts).title, "First");

        tray.set_player(PlayerState::default());
        assert_eq!(
            tray.tooltip(&EnglishTrayTexts),
            TrayTooltip {
                title: "araeplay".to_owned(),
                subtitle: String::new(),
            }
        );
    }

    // Port of `menuHasTheActionsInOrder`.
    #[test]
    fn menu_has_the_actions_in_order() {
        let tray = TrayState::new(true);
        let names: Vec<&str> = tray
            .menu_entries(&EnglishTrayTexts)
            .into_iter()
            .map(|entry| match entry {
                TrayMenuEntry::Separator => "-",
                TrayMenuEntry::Item(item) => match item.id.as_str() {
                    MENU_PLAY_PAUSE => "playPause",
                    MENU_NEXT => "next",
                    MENU_PREVIOUS => "previous",
                    MENU_TOGGLE_WINDOW => "toggleWindow",
                    MENU_MINI_PLAYER => "miniPlayer",
                    MENU_SETTINGS => "settings",
                    MENU_QUIT => "quit",
                    _ => "unknown",
                },
            })
            .collect();
        assert_eq!(
            names,
            [
                "playPause",
                "next",
                "previous",
                "-",
                "toggleWindow",
                "miniPlayer",
                "settings",
                "quit"
            ]
        );
    }

    // Port of `menuActionsReachTheController`.
    #[test]
    fn menu_actions_reach_the_controller() {
        let mut tray = TrayState::new(true);
        let entries = tray.menu_entries(&EnglishTrayTexts);
        assert!(!item(&entries, MENU_PLAY_PAUSE).enabled);
        assert!(!item(&entries, MENU_NEXT).enabled);
        assert!(!item(&entries, MENU_PREVIOUS).enabled);
        assert_eq!(item(&entries, MENU_PLAY_PAUSE).label, "Play");
        assert_eq!(item(&entries, MENU_PLAY_PAUSE).icon, ICON_PLAY);

        tray.set_player(PlayerState {
            song: Some(song("a", "First", "Artist A")),
            playing: true,
            has_next: true,
            ..PlayerState::default()
        });
        let entries = tray.menu_entries(&EnglishTrayTexts);
        assert!(item(&entries, MENU_PLAY_PAUSE).enabled);
        assert_eq!(item(&entries, MENU_PLAY_PAUSE).label, "Pause");
        assert_eq!(item(&entries, MENU_PLAY_PAUSE).icon, ICON_PAUSE);
        assert!(item(&entries, MENU_NEXT).enabled);
        assert!(item(&entries, MENU_PREVIOUS).enabled);

        assert_eq!(
            tray.handle_event(TrayEvent::MenuTriggered(MENU_PLAY_PAUSE.to_owned())),
            vec![TrayReaction::Core(Command::TogglePlayPause)]
        );
        tray.set_player(PlayerState {
            song: Some(song("a", "First", "Artist A")),
            playing: false,
            has_next: true,
            ..PlayerState::default()
        });
        let entries = tray.menu_entries(&EnglishTrayTexts);
        assert_eq!(item(&entries, MENU_PLAY_PAUSE).label, "Play");
        assert_eq!(item(&entries, MENU_PLAY_PAUSE).icon, ICON_PLAY);

        assert_eq!(
            tray.handle_event(TrayEvent::MenuTriggered(MENU_NEXT.to_owned())),
            vec![TrayReaction::Core(Command::Next)]
        );
        assert_eq!(
            tray.handle_event(TrayEvent::MenuTriggered(MENU_PREVIOUS.to_owned())),
            vec![TrayReaction::Core(Command::Previous)]
        );
    }

    // Port of `nextIsOffAtTheEndOfTheQueue`.
    #[test]
    fn next_is_off_at_the_end_of_the_queue() {
        let mut tray = TrayState::new(true);
        tray.set_player(PlayerState {
            song: Some(song("c", "Third", "Artist C")),
            playing: true,
            has_next: false,
            ..PlayerState::default()
        });
        let entries = tray.menu_entries(&EnglishTrayTexts);
        assert!(!item(&entries, MENU_NEXT).enabled);
        assert!(item(&entries, MENU_PREVIOUS).enabled);
    }

    // Port of `settingsAndQuitSendSignals`.
    #[test]
    fn settings_and_quit_send_signals() {
        let mut tray = TrayState::new(true);
        assert_eq!(
            tray.handle_event(TrayEvent::MenuTriggered(MENU_SETTINGS.to_owned())),
            vec![TrayReaction::SettingsRequested]
        );
        assert_eq!(
            tray.handle_event(TrayEvent::MenuTriggered(MENU_QUIT.to_owned())),
            vec![TrayReaction::QuitRequested]
        );
    }

    // Port of `theMiniPlayerItemSendsASignalAndKeepsTheMainWindow`.
    #[test]
    fn the_mini_player_item_sends_a_signal_and_keeps_the_main_window() {
        let mut tray = TrayState::new(true);
        tray.set_window(true, false);
        let entries = tray.menu_entries(&EnglishTrayTexts);
        let mini = item(&entries, MENU_MINI_PLAYER);
        assert_eq!(mini.label, "Mini player");
        assert_eq!(mini.icon, ICON_MINI_PLAYER);
        assert!(mini.enabled);
        assert_eq!(
            tray.handle_event(TrayEvent::MenuTriggered(MENU_MINI_PLAYER.to_owned())),
            vec![TrayReaction::MiniPlayerRequested]
        );
        assert!(!tray.is_window_shown());
    }

    // Port of `middleClickTogglesPlayAndPause`.
    #[test]
    fn middle_click_toggles_play_and_pause() {
        let mut tray = TrayState::new(true);
        assert_eq!(
            tray.handle_event(TrayEvent::SecondaryActivateRequested),
            vec![TrayReaction::Core(Command::TogglePlayPause)]
        );
    }

    // Port of `scrollChangesTheVolumeInSteps`.
    #[test]
    fn scroll_changes_the_volume_in_steps() {
        let mut tray = TrayState::new(true);
        tray.set_player(PlayerState {
            volume: 50,
            ..PlayerState::default()
        });
        assert_eq!(
            tray.handle_event(TrayEvent::ScrollRequested(120)),
            vec![TrayReaction::Core(Command::SetVolume(55))]
        );
        assert_eq!(
            tray.handle_event(TrayEvent::ScrollRequested(-120)),
            vec![TrayReaction::Core(Command::SetVolume(45))]
        );
        assert!(tray.handle_event(TrayEvent::ScrollRequested(0)).is_empty());

        // The volume stays between 0 and 100.
        tray.set_player(PlayerState {
            volume: 98,
            ..PlayerState::default()
        });
        assert_eq!(
            tray.handle_event(TrayEvent::ScrollRequested(120)),
            vec![TrayReaction::Core(Command::SetVolume(100))]
        );
        tray.set_player(PlayerState {
            volume: 100,
            ..PlayerState::default()
        });
        assert!(
            tray.handle_event(TrayEvent::ScrollRequested(120))
                .is_empty()
        );

        tray.set_player(PlayerState {
            volume: 2,
            ..PlayerState::default()
        });
        assert_eq!(
            tray.handle_event(TrayEvent::ScrollRequested(-120)),
            vec![TrayReaction::Core(Command::SetVolume(0))]
        );
        tray.set_player(PlayerState {
            volume: 0,
            ..PlayerState::default()
        });
        assert!(
            tray.handle_event(TrayEvent::ScrollRequested(-120))
                .is_empty()
        );
    }

    // Port of `clickTogglesTheWindowAndTheMenuText`.
    #[test]
    fn click_toggles_the_window_and_the_menu_text() {
        let mut tray = TrayState::new(true);
        // Without a window, the commands do nothing.
        let entries = tray.menu_entries(&EnglishTrayTexts);
        assert!(!item(&entries, MENU_TOGGLE_WINDOW).enabled);
        assert!(tray.handle_event(TrayEvent::ActivateRequested).is_empty());
        assert!(
            tray.handle_event(TrayEvent::MenuTriggered(MENU_TOGGLE_WINDOW.to_owned()))
                .is_empty()
        );

        tray.set_window(true, false);
        let entries = tray.menu_entries(&EnglishTrayTexts);
        assert!(item(&entries, MENU_TOGGLE_WINDOW).enabled);
        assert_eq!(item(&entries, MENU_TOGGLE_WINDOW).label, "Show araeplay");
        assert_eq!(
            tray.handle_event(TrayEvent::ActivateRequested),
            vec![TrayReaction::ShowWindow]
        );

        tray.set_window_shown(true);
        let entries = tray.menu_entries(&EnglishTrayTexts);
        assert_eq!(item(&entries, MENU_TOGGLE_WINDOW).label, "Hide araeplay");
        assert_eq!(
            tray.handle_event(TrayEvent::ActivateRequested),
            vec![TrayReaction::HideWindow]
        );

        tray.set_window_shown(false);
        let entries = tray.menu_entries(&EnglishTrayTexts);
        assert_eq!(item(&entries, MENU_TOGGLE_WINDOW).label, "Show araeplay");

        assert_eq!(
            tray.handle_event(TrayEvent::MenuTriggered(MENU_TOGGLE_WINDOW.to_owned())),
            vec![TrayReaction::ShowWindow]
        );
        tray.set_window_shown(true);
        assert_eq!(
            tray.handle_event(TrayEvent::MenuTriggered(MENU_TOGGLE_WINDOW.to_owned())),
            vec![TrayReaction::HideWindow]
        );
    }

    // Port of `aMinimizedWindowComesBack`.
    #[test]
    fn a_minimized_window_comes_back() {
        let mut tray = TrayState::new(true);
        // A minimized window reports window_shown as false.
        tray.set_window(true, false);
        assert!(!tray.is_window_shown());
        assert_eq!(
            tray.handle_event(TrayEvent::ActivateRequested),
            vec![TrayReaction::ShowWindow]
        );
    }

    // Port of `aHiddenWindowComesBackWhenTheTrayEnds`.
    #[test]
    fn a_hidden_window_comes_back_when_the_tray_ends() {
        let mut tray = TrayState::new(true);
        tray.set_window(true, false);
        assert!(tray.is_available());
        assert_eq!(
            tray.handle_event(TrayEvent::AvailableChanged(false)),
            vec![
                TrayReaction::ShowWindow,
                TrayReaction::AvailableChanged(false)
            ]
        );
        assert!(!tray.is_available());
        tray.set_window_shown(true);

        // A shown window stays unchanged when the tray comes back.
        assert_eq!(
            tray.handle_event(TrayEvent::AvailableChanged(true)),
            vec![TrayReaction::AvailableChanged(true)]
        );
        tray.set_window_shown(false);
        assert_eq!(
            tray.handle_event(TrayEvent::AvailableChanged(false)),
            vec![
                TrayReaction::ShowWindow,
                TrayReaction::AvailableChanged(false)
            ]
        );
    }

    // Port of `closeWithTheOptionOnHidesAndDoesNotQuit`.
    #[test]
    fn close_with_the_option_on_hides_and_does_not_quit() {
        let guard = CloseToTrayState::new();
        let decision = guard.on_window_close(true, true, true, false);
        assert_eq!(decision, CloseDecision::HideToTray);
        assert!(decision.should_hide());
        assert!(!decision.should_request_quit());
        assert!(decision.should_ignore_close());
    }

    // Port of `closeWithTheOptionOffQuits`.
    #[test]
    fn close_with_the_option_off_quits() {
        let guard = CloseToTrayState::new();
        let decision = guard.on_window_close(true, false, true, false);
        assert_eq!(decision, CloseDecision::QuitAndClose);
        assert!(!decision.should_hide());
        assert!(decision.should_request_quit());
        assert!(!decision.should_ignore_close());
    }

    // Port of `closeQuitsEvenWhenAnotherWindowIsOpen` and `aHiddenWindowDoesNotKeepTheApplicationAlive`.
    #[test]
    fn close_quits_when_other_windows_exist() {
        let guard = CloseToTrayState::new();
        let decision = guard.on_window_close(true, false, true, false);
        assert_eq!(decision, CloseDecision::QuitAndClose);
        assert!(decision.should_request_quit());
    }

    // Port of `closingAnotherWindowNeverQuitsOrHidesTheMainWindow`.
    #[test]
    fn closing_another_window_never_quits_or_hides_the_main_window() {
        let guard = CloseToTrayState::new();
        for close_to_tray in [false, true] {
            let decision = guard.on_window_close(false, close_to_tray, true, false);
            assert_eq!(decision, CloseDecision::PassThrough);
            assert!(!decision.should_hide());
            assert!(!decision.should_request_quit());
            assert!(!decision.should_ignore_close());
        }
    }

    // Port of `aVisibleWindowStaysWhenTheMainWindowHidesToTheTray`.
    #[test]
    fn a_visible_window_stays_when_the_main_window_hides_to_the_tray() {
        let guard = CloseToTrayState::new();
        assert_eq!(
            guard.on_window_close(true, true, true, false),
            CloseDecision::HideToTray
        );
    }

    // Port of `closeWithTheOptionOnQuitsWhenNoTrayIsThere`.
    #[test]
    fn close_with_the_option_on_quits_when_no_tray_is_there() {
        let guard = CloseToTrayState::new();
        let decision = guard.on_window_close(true, true, false, false);
        assert_eq!(decision, CloseDecision::QuitAndClose);
        assert!(!decision.should_hide());
        assert!(decision.should_request_quit());
        assert!(!decision.should_ignore_close());
    }

    // Port of `aCloseThatNeedsAConfirmationKeepsTheWindowOpen`.
    #[test]
    fn a_close_that_needs_a_confirmation_keeps_the_window_open() {
        let guard = CloseToTrayState::new();
        let confirm_decision = guard.on_window_close(true, false, true, true);
        assert_eq!(confirm_decision, CloseDecision::QuitWithConfirmation);
        assert!(confirm_decision.should_request_quit());
        assert!(confirm_decision.should_ignore_close());
        assert!(!confirm_decision.should_hide());

        let direct_decision = guard.on_window_close(true, false, true, false);
        assert_eq!(direct_decision, CloseDecision::QuitAndClose);
        assert!(direct_decision.should_request_quit());
        assert!(!direct_decision.should_ignore_close());
    }

    // Port of `aQuitRequestIsNeverRefused`.
    #[test]
    fn a_quit_request_is_never_refused() {
        let mut guard = CloseToTrayState::new();
        guard.begin_quit();
        assert!(guard.is_quitting());
        let decision = guard.on_window_close(true, true, true, true);
        assert_eq!(decision, CloseDecision::PassThrough);
        assert!(!decision.should_hide());
        assert!(!decision.should_request_quit());
        assert!(!decision.should_ignore_close());
    }
}
