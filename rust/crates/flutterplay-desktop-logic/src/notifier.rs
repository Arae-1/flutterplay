//! The non-Qt and non-D-Bus logic of `Notifier`. It is the Rust port of the rules of the C++
//! class `Notifier` (`src/ui/glue/notifier.cpp`).
//!
//! It handles the song notification text, the song change gate, the cover wait state, the error
//! extraction from core updates, and the 30 second error deduplication rule.

use std::collections::HashMap;

use flutterplay_core::{
    CoreError, MarkChange, MarkFailure, PlayerError, PlayerState, SessionState, Update,
};
use flutterplay_platform::{Notification, NotificationKind};
use flutterplay_types::{ItemKind, Song};

use crate::backend::{Message, Text, message_of};
use crate::dispatcher::Delta;
use crate::playback::error_detail;

/// The side in pixels of the cover file that the notifier requests from the cache.
pub const COVER_REQUEST_SIZE: i32 = 512;
/// The side in pixels of the cover image that the notification displays.
pub const COVER_SHOWN_SIZE: i32 = 128;
/// The time in milliseconds that a song notification waits for its cover.
pub const COVER_WAIT_MS: u64 = 1000;
/// The time in milliseconds in which the same error sends one notification only.
pub const ERROR_INTERVAL_MS: i64 = 30_000;

/// What the song gate tells the caller to do after a song begins to play.
#[derive(Debug, Clone, PartialEq)]
pub enum SongGateAction {
    /// Do not notify for this update.
    Ignore,
    /// Send the song notification immediately without a cover.
    SendNow(Song),
    /// Request the cover from the cache and start the `COVER_WAIT_MS` timer.
    FetchCover {
        song: Song,
        cover_key: String,
        request: u64,
    },
}

/// The origin of an error notification extracted from core updates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorSource {
    /// A song could not play (`PlayerState::error`).
    Playback(PlayerError),
    /// A star or rating write failed (`Update::MarkFailed`).
    Mark {
        change: MarkChange,
        kind: ItemKind,
        item_id: String,
        error: Message,
    },
    /// A library sync failed (`SessionState::sync_error`).
    Sync(Message),
}

/// An update item for the notifier mailbox.
#[derive(Debug, Clone, PartialEq)]
pub enum NotifierFeed {
    Player(Box<PlayerState>),
    Session(Box<SessionState>),
    MarkFailed(Box<MarkFailure>),
}

/// A merged list of core updates for `Notifier`. The merge keeps the order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NotifierDelta(pub Vec<NotifierFeed>);

impl Delta for NotifierDelta {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// Keep `Player`, `Session`, and `MarkFailed` updates for `Notifier`.
pub fn notifier_delta(update: &Update) -> Option<NotifierDelta> {
    match update {
        Update::Player(state) => Some(NotifierDelta(vec![NotifierFeed::Player(Box::new(
            state.clone(),
        ))])),
        Update::Session(state) => Some(NotifierDelta(vec![NotifierFeed::Session(Box::new(
            state.clone(),
        ))])),
        Update::MarkFailed(failure) => Some(NotifierDelta(vec![NotifierFeed::MarkFailed(
            Box::new(failure.clone()),
        )])),
        _ => None,
    }
}

/// Format `"Artist - Album"`, or the single non-empty field.
pub fn song_details(song: &Song) -> String {
    [song.artist_name.as_str(), song.album_name.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" - ")
}

/// Build a song `Notification` from `song` and optional cover bytes.
pub fn song_notification(song: &Song, cover: Option<Vec<u8>>) -> Notification {
    Notification {
        kind: NotificationKind::Song,
        title: song.title.clone(),
        body: song_details(song),
        image_bytes: cover.filter(|bytes| !bytes.is_empty()),
    }
}

/// Convert a `MarkFailure` into an `ErrorSource`.
pub fn error_from_mark_failure(failure: &MarkFailure) -> ErrorSource {
    ErrorSource::Mark {
        change: failure.change,
        kind: failure.kind,
        item_id: failure.item_id.clone(),
        error: message_of(&failure.error),
    }
}

/// Format an `ErrorSource` into English `(title, message)` matching the C++ texts.
pub fn english_error_text(source: &ErrorSource, item_name: Option<&str>) -> (String, String) {
    match source {
        ErrorSource::Playback(error) => (
            "Playback failed".to_owned(),
            format!("This song cannot be played: {}", error_detail(error)),
        ),
        ErrorSource::Mark {
            change,
            item_id,
            error,
            ..
        } => {
            let name = item_name.filter(|s| !s.is_empty()).unwrap_or(item_id);
            let reason = english_backend_message(error);
            let body = match change {
                MarkChange::Star => {
                    format!("\"{name}\" could not be added to the favorites: {reason}")
                }
                MarkChange::Unstar => {
                    format!("\"{name}\" could not be removed from the favorites: {reason}")
                }
                MarkChange::Rating => {
                    format!("The rating of \"{name}\" could not be saved: {reason}")
                }
            };
            ("The change was not saved".to_owned(), body)
        }
        ErrorSource::Sync(error) => (
            "The server did not answer".to_owned(),
            english_backend_message(error),
        ),
    }
}

fn english_backend_message(message: &Message) -> String {
    let detail = &message.detail;
    let number = message.number;
    match message.text {
        Text::Network => format!("Cannot reach the server: {detail}"),
        Text::Certificate => format!("The certificate of the server is not trusted: {detail}"),
        Text::NotTls => "The server does not answer with HTTPS. Try http:// instead.".to_owned(),
        Text::TlsFailed => format!("Secure connection failed: {detail}"),
        Text::NeedsTls => "The server may need HTTPS. Try https:// instead.".to_owned(),
        Text::Auth => "The server refused the user name or the password.".to_owned(),
        Text::Http => format!("The server answered with the error {number}."),
        Text::Server => format!("The server reported an error: {detail}"),
        Text::Parse => {
            "The answer of the server is not valid. Check that the address is the one of a Navidrome server."
                .to_owned()
        }
        Text::Storage => format!("The library cache failed: {detail}"),
        Text::Offline => "The application is offline.".to_owned(),
        Text::AppDatabaseOpenFailed => {
            format!("The application database cannot be opened: {detail}")
        }
        Text::PasswordNotSaved => {
            "The password of this server is not saved. Enter it to sign in.".to_owned()
        }
        Text::SecretReadFailed => {
            format!("The saved password cannot be read from the wallet: {detail}")
        }
        Text::SecretWriteFailed => {
            format!("The password could not be saved in the wallet: {detail}")
        }
        Text::ServerInputInvalid => {
            "Enter the address of the server and the user name. The address starts with http:// or https://."
                .to_owned()
        }
        Text::PasswordMissing => "Enter the password.".to_owned(),
        Text::ProfileSaveFailed => format!("The server profile cannot be saved: {detail}"),
        Text::FolderCreateFailed => format!("The folder {detail} cannot be created."),
        Text::LibraryOpenFailed => format!("The library cache cannot be opened: {detail}"),
        Text::NoCachedLibrary => {
            "The server cannot be reached, and there is no copy of its library on this computer yet. Check the connection and sign in again."
                .to_owned()
        }
        Text::Detail => detail.clone(),
        Text::CheckingForChanges => "Checking for changes…".to_owned(),
        Text::ReadingArtists => "Reading artists…".to_owned(),
        Text::ReadingAlbums => "Reading albums…".to_owned(),
        Text::ReadingSongs => "Reading songs…".to_owned(),
        Text::ReadingGenres => "Reading genres…".to_owned(),
        Text::ReadingPlaylists => "Reading playlists…".to_owned(),
        Text::ReadingFavorites => "Reading favorites…".to_owned(),
    }
}

/// Stateful pure logic for desktop song and error notifications.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct NotifierState {
    last_song_id: String,
    song_request: u64,
    pending_song: Option<Song>,
    last_player_error: Option<PlayerError>,
    last_sync_error: Option<CoreError>,
    error_times: HashMap<String, i64>,
}

impl NotifierState {
    /// Create a notifier state seeded with the id of the current song at start.
    pub fn new(current_song_id: impl Into<String>) -> Self {
        Self {
            last_song_id: current_song_id.into(),
            ..Self::default()
        }
    }

    /// Record a current song change while paused so its later play does not notify.
    pub fn current_song_changed(&mut self, song_id: &str, playing: bool) {
        if !playing {
            self.last_song_id = song_id.to_owned();
        }
    }

    /// Evaluate the song gate when playback of `song` begins.
    pub fn play_began(
        &mut self,
        song: &Song,
        notify_on_song_change: bool,
        window_active: bool,
    ) -> SongGateAction {
        if song.id == self.last_song_id {
            return SongGateAction::Ignore;
        }
        self.last_song_id = song.id.clone();
        if !notify_on_song_change || window_active {
            return SongGateAction::Ignore;
        }
        self.song_request += 1;
        let cover_key = song.cover_art_key();
        if cover_key.is_empty() {
            self.pending_song = None;
            return SongGateAction::SendNow(song.clone());
        }
        self.pending_song = Some(song.clone());
        SongGateAction::FetchCover {
            song: song.clone(),
            cover_key: cover_key.to_owned(),
            request: self.song_request,
        }
    }

    /// Update the song gate from a `PlayerState` snapshot.
    pub fn on_player_state(
        &mut self,
        state: &PlayerState,
        notify_on_song_change: bool,
        window_active: bool,
    ) -> SongGateAction {
        if state.playing {
            match &state.song {
                Some(song) => self.play_began(song, notify_on_song_change, window_active),
                None => {
                    self.current_song_changed("", false);
                    SongGateAction::Ignore
                }
            }
        } else {
            let id = state.song.as_ref().map_or("", |song| song.id.as_str());
            self.current_song_changed(id, false);
            SongGateAction::Ignore
        }
    }

    /// Deliver a cover result for `request`. Drop stale answers from older song requests.
    pub fn cover_arrived(&mut self, request: u64, cover: Option<Vec<u8>>) -> Option<Notification> {
        if request != self.song_request {
            return None;
        }
        let song = self.pending_song.take()?;
        Some(song_notification(&song, cover))
    }

    /// Flush the pending song notification without a cover when `COVER_WAIT_MS` expires.
    pub fn cover_timed_out(&mut self) -> Option<Notification> {
        // Increment the request counter so a cover that arrives later is dropped.
        self.song_request += 1;
        let song = self.pending_song.take()?;
        Some(song_notification(&song, None))
    }

    /// Extract a new playback error when `PlayerState::error` changes to a new error.
    pub fn take_player_error(&mut self, state: &PlayerState) -> Option<ErrorSource> {
        if state.error == self.last_player_error {
            return None;
        }
        self.last_player_error = state.error.clone();
        state.error.clone().map(ErrorSource::Playback)
    }

    /// Extract a new library sync error when `SessionState::sync_error` changes to a new error.
    pub fn take_sync_error(&mut self, state: &SessionState) -> Option<ErrorSource> {
        if state.sync_error == self.last_sync_error {
            return None;
        }
        self.last_sync_error = state.sync_error.clone();
        state
            .sync_error
            .as_ref()
            .map(|error| ErrorSource::Sync(message_of(error)))
    }

    /// Extract an error from a core `Update` if one occurred.
    pub fn extract_update_error(&mut self, update: &Update) -> Option<ErrorSource> {
        match update {
            Update::Player(state) => self.take_player_error(state),
            Update::MarkFailed(failure) => Some(error_from_mark_failure(failure)),
            Update::Session(state) => self.take_sync_error(state),
            _ => None,
        }
    }

    /// Build an error `Notification` unless the same title and message sent within `ERROR_INTERVAL_MS`.
    pub fn report_error(
        &mut self,
        title: &str,
        message: &str,
        now_ms: i64,
    ) -> Option<Notification> {
        self.error_times
            .retain(|_, time| now_ms - *time < ERROR_INTERVAL_MS);
        let key = format!("{title}\n{message}");
        if self.error_times.contains_key(&key) {
            return None;
        }
        self.error_times.insert(key, now_ms);
        Some(Notification {
            kind: NotificationKind::Error,
            title: title.to_owned(),
            body: message.to_owned(),
            image_bytes: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flutterplay_core::{ErrorCode, Mark, PlayerErrorCode};
    use flutterplay_types::ErrorKind;

    fn song(index: u32, cover_art_id: &str) -> Song {
        Song {
            id: format!("s0-0-{index}"),
            title: format!("Title {index}"),
            artist_name: format!("Artist {index}"),
            album_name: format!("Album {index}"),
            cover_art_id: cover_art_id.to_owned(),
            ..Song::default()
        }
    }

    fn playing_state(song: Song) -> PlayerState {
        PlayerState {
            playing: true,
            song: Some(song),
            ..PlayerState::default()
        }
    }

    #[test]
    fn a_song_change_with_an_inactive_window_sends_one_notification() {
        let mut notifier = NotifierState::new("");
        let s1 = song(1, "");
        let action = notifier.on_player_state(&playing_state(s1), true, false);
        let SongGateAction::FetchCover {
            cover_key, request, ..
        } = action
        else {
            panic!("expected cover request");
        };
        // A song without cover_art_id falls back to its own id as cover key.
        assert_eq!(cover_key, "s0-0-1");

        let note = notifier
            .cover_arrived(request, Some(vec![1, 2, 3]))
            .expect("notification");
        assert_eq!(note.kind, NotificationKind::Song);
        assert_eq!(note.title, "Title 1");
        assert_eq!(note.body, "Artist 1 - Album 1");
        assert_eq!(note.image_bytes, Some(vec![1, 2, 3]));
    }

    #[test]
    fn a_song_with_only_one_part_of_the_details_shows_that_part() {
        let mut no_album = song(1, "");
        no_album.album_name.clear();
        assert_eq!(song_details(&no_album), "Artist 1");

        let mut no_artist = song(1, "");
        no_artist.artist_name.clear();
        assert_eq!(song_details(&no_artist), "Album 1");

        no_album.artist_name.clear();
        assert_eq!(song_details(&no_album), "");
    }

    #[test]
    fn a_song_without_a_cover_key_sends_at_once() {
        let mut notifier = NotifierState::new("");
        let radio = Song {
            id: "r1".to_owned(),
            title: "Radio".to_owned(),
            artist_name: "Station".to_owned(),
            stream_url: "https://example.org/stream".to_owned(),
            ..Song::default()
        };
        let SongGateAction::SendNow(sent) = notifier.play_began(&radio, true, false) else {
            panic!("expected SendNow");
        };
        assert_eq!(sent.id, "r1");
        assert_eq!(sent.title, "Radio");
    }

    #[test]
    fn a_cover_that_fails_or_times_out_still_sends_the_notification() {
        let mut notifier = NotifierState::new("");
        let SongGateAction::FetchCover { request, .. } =
            notifier.play_began(&song(1, "none-1"), true, false)
        else {
            panic!("expected cover request");
        };
        let note = notifier
            .cover_arrived(request, None)
            .expect("notification without cover");
        assert_eq!(note.title, "Title 1");
        assert_eq!(note.image_bytes, None);

        // Cover timeout drops a late cover and sends without cover.
        let SongGateAction::FetchCover { request: req2, .. } =
            notifier.play_began(&song(2, "al-2"), true, false)
        else {
            panic!("expected second cover request");
        };
        let timed_out = notifier.cover_timed_out().expect("timeout notification");
        assert_eq!(timed_out.title, "Title 2");
        assert_eq!(timed_out.image_bytes, None);
        assert_eq!(notifier.cover_arrived(req2, Some(vec![9, 9])), None);
    }

    #[test]
    fn an_active_window_gets_no_notification() {
        let mut notifier = NotifierState::new("");
        assert_eq!(
            notifier.play_began(&song(1, ""), true, true),
            SongGateAction::Ignore
        );
        assert_eq!(
            notifier.play_began(&song(2, ""), true, true),
            SongGateAction::Ignore
        );
        // Making the window inactive later does not replay song 2.
        assert_eq!(
            notifier.play_began(&song(2, ""), true, false),
            SongGateAction::Ignore
        );
    }

    #[test]
    fn the_restore_of_the_queue_and_its_play_send_nothing() {
        let mut notifier = NotifierState::new("");
        let restored = PlayerState {
            playing: false,
            song: Some(song(2, "")),
            ..PlayerState::default()
        };
        assert_eq!(
            notifier.on_player_state(&restored, true, false),
            SongGateAction::Ignore
        );
        // The play of the restored song is not news.
        assert_eq!(
            notifier.on_player_state(&playing_state(song(2, "")), true, false),
            SongGateAction::Ignore
        );

        // A song present at start is also known.
        let mut from_start = NotifierState::new("s0-0-1");
        assert_eq!(
            from_start.play_began(&song(1, ""), true, false),
            SongGateAction::Ignore
        );
    }

    #[test]
    fn the_same_song_again_sends_nothing() {
        let mut notifier = NotifierState::new("");
        let s1 = song(1, "");
        assert!(matches!(
            notifier.play_began(&s1, true, false),
            SongGateAction::FetchCover { .. }
        ));
        // Pause and play, stop and play, or repeat of the same song do not notify.
        assert_eq!(
            notifier.on_player_state(
                &PlayerState {
                    playing: false,
                    song: Some(s1.clone()),
                    ..PlayerState::default()
                },
                true,
                false
            ),
            SongGateAction::Ignore
        );
        assert_eq!(
            notifier.play_began(&s1, true, false),
            SongGateAction::Ignore
        );

        assert!(matches!(
            notifier.play_began(&song(2, ""), true, false),
            SongGateAction::FetchCover { .. }
        ));
    }

    #[test]
    fn a_step_while_paused_sends_nothing() {
        let mut notifier = NotifierState::new("");
        assert!(matches!(
            notifier.play_began(&song(1, ""), true, false),
            SongGateAction::FetchCover { .. }
        ));
        let paused_next = PlayerState {
            playing: false,
            song: Some(song(2, "")),
            ..PlayerState::default()
        };
        assert_eq!(
            notifier.on_player_state(&paused_next, true, false),
            SongGateAction::Ignore
        );
        assert_eq!(
            notifier.play_began(&song(2, ""), true, false),
            SongGateAction::Ignore
        );
    }

    #[test]
    fn a_quick_second_change_sends_the_new_song_of_the_same_kind() {
        let mut notifier = NotifierState::new("");
        let SongGateAction::FetchCover { request: req1, .. } =
            notifier.play_began(&song(1, "al-1"), true, false)
        else {
            panic!("expected first request");
        };
        let SongGateAction::FetchCover { request: req2, .. } =
            notifier.play_began(&song(2, "al-2"), true, false)
        else {
            panic!("expected second request");
        };
        assert_ne!(req1, req2);
        assert_eq!(notifier.cover_arrived(req1, Some(vec![1])), None);
        let note = notifier
            .cover_arrived(req2, Some(vec![2]))
            .expect("second song notification");
        assert_eq!(note.title, "Title 2");
        assert_eq!(note.image_bytes, Some(vec![2]));
    }

    #[test]
    fn with_the_setting_off_songs_send_nothing_and_errors_still_send() {
        let mut notifier = NotifierState::new("");
        assert_eq!(
            notifier.play_began(&song(1, ""), false, false),
            SongGateAction::Ignore
        );
        assert_eq!(
            notifier.play_began(&song(2, ""), false, false),
            SongGateAction::Ignore
        );

        let failure = MarkFailure {
            change: MarkChange::Star,
            kind: ItemKind::Song,
            item_id: "s0-0-2".to_owned(),
            error: CoreError::new(ErrorCode::Api(ErrorKind::Network), "timed out"),
            previous: Mark::Star(String::new()),
        };
        let source = notifier
            .extract_update_error(&Update::MarkFailed(failure))
            .expect("mark error");
        let (title, body) = english_error_text(&source, Some("Title 2"));
        let note = notifier
            .report_error(&title, &body, 0)
            .expect("error notification");
        assert_eq!(note.kind, NotificationKind::Error);
        assert_eq!(note.title, "The change was not saved");
        assert!(note.body.contains("Title 2"));
    }

    #[test]
    fn a_song_that_cannot_load_sends_an_error_once_per_error_change() {
        let mut notifier = NotifierState::new("");
        let err = PlayerError {
            code: PlayerErrorCode::NoPlayableStream,
            detail: String::new(),
        };
        let mut state = PlayerState {
            error: Some(err.clone()),
            ..PlayerState::default()
        };
        let source = notifier
            .extract_update_error(&Update::Player(state.clone()))
            .expect("player error");
        let (title, body) = english_error_text(&source, None);
        assert_eq!(title, "Playback failed");
        assert!(body.contains("cannot be played"));
        assert!(notifier.report_error(&title, &body, 0).is_some());

        // Repeated PlayerState updates with the same error do not extract again.
        assert_eq!(
            notifier.extract_update_error(&Update::Player(state.clone())),
            None
        );

        // Clearing the error resets the gate, while 30 s deduplication still applies.
        state.error = None;
        assert_eq!(
            notifier.extract_update_error(&Update::Player(state.clone())),
            None
        );
        state.error = Some(err);
        let source2 = notifier
            .extract_update_error(&Update::Player(state))
            .expect("new occurrence");
        let (t2, b2) = english_error_text(&source2, None);
        assert!(notifier.report_error(&t2, &b2, 1_000).is_none());
        assert!(notifier.report_error(&t2, &b2, ERROR_INTERVAL_MS).is_some());
    }

    #[test]
    fn a_server_that_does_not_answer_sends_an_error() {
        let mut notifier = NotifierState::new("");
        let mut session = SessionState {
            sync_error: Some(CoreError::new(
                ErrorCode::Api(ErrorKind::Network),
                "connection refused",
            )),
            ..SessionState::default()
        };
        let source = notifier
            .extract_update_error(&Update::Session(session.clone()))
            .expect("sync error");
        let (title, body) = english_error_text(&source, None);
        assert_eq!(title, "The server did not answer");
        assert_eq!(body, "Cannot reach the server: connection refused");
        assert!(notifier.report_error(&title, &body, 0).is_some());

        // Unchanged sync_error on next SessionState update does not extract again.
        assert_eq!(
            notifier.extract_update_error(&Update::Session(session.clone())),
            None
        );
        session.sync_error = None;
        assert_eq!(
            notifier.extract_update_error(&Update::Session(session)),
            None
        );
    }

    #[test]
    fn the_same_error_sends_once_in_thirty_seconds() {
        let mut notifier = NotifierState::new("");
        assert!(
            notifier
                .report_error("The change was not saved", "m1", 0)
                .is_some()
        );
        assert!(
            notifier
                .report_error("The change was not saved", "m1", ERROR_INTERVAL_MS - 1)
                .is_none()
        );
        // Another message still sends within the window.
        assert!(
            notifier
                .report_error("The change was not saved", "m2", ERROR_INTERVAL_MS - 1)
                .is_some()
        );
        // At 30_000 ms the first error sends again.
        assert!(
            notifier
                .report_error("The change was not saved", "m1", ERROR_INTERVAL_MS)
                .is_some()
        );
    }
}
