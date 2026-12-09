//! The rules of the object `Backend` and of its parts: the texts that the core gives as codes, the view of the session, the changes
//! between two views, the offline mode, and the small value helpers of the C++ class `Session`.
//!
//! The Qt object calls these functions. It holds no rule of its own. The core sends codes and values (section 9 of the plan). This module
//! turns a code into a `Message`. The Qt side makes the translated text from the `Message` (the shim `src/ui/shim/texts.cpp`).

use flutterplay_core::{
    CoreError, ErrorCode, OfflineKind, OfflineState, SessionPhase, SessionState, SyncPhase,
};
use flutterplay_types::ErrorKind;

use crate::dispatcher::Delta;

/// The text that the user interface shows for a state of the core. The `u8` value of a variant is the number that the shim for the
/// texts gets. Keep the numbers and the `switch` of `src/ui/shim/texts.cpp` the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Text {
    /// "Cannot reach the server: %1"
    Network = 0,
    /// "The certificate of the server is not trusted: %1"
    Certificate,
    /// "The server does not answer with HTTPS. Try http:// instead."
    NotTls,
    /// "Secure connection failed: %1"
    TlsFailed,
    /// "The server may need HTTPS. Try https:// instead."
    NeedsTls,
    /// "The server refused the user name or the password."
    Auth,
    /// "The server answered with the error %1." (the number)
    Http,
    /// "The server reported an error: %1"
    Server,
    /// "The answer of the server is not valid. Check that the address is the one of a Navidrome server."
    Parse,
    /// "The library cache failed: %1"
    Storage,
    /// "The application is offline."
    Offline,
    /// "The application database cannot be opened: %1"
    AppDatabaseOpenFailed,
    /// "The password of this server is not saved. Enter it to sign in."
    PasswordNotSaved,
    /// "The saved password cannot be read from the wallet: %1"
    SecretReadFailed,
    /// "The password could not be saved in the wallet: %1"
    SecretWriteFailed,
    /// "Enter the address of the server and the user name. The address starts with http:// or https://."
    ServerInputInvalid,
    /// "Enter the password."
    PasswordMissing,
    /// "The server profile cannot be saved: %1"
    ProfileSaveFailed,
    /// "The folder %1 cannot be created."
    FolderCreateFailed,
    /// "The library cache cannot be opened: %1"
    LibraryOpenFailed,
    /// "The server cannot be reached, and there is no copy of its library on this computer yet. Check the connection and sign in again."
    NoCachedLibrary,
    /// The detail of the core as it is. For a code that the C++ class `Session` never showed.
    Detail,
    /// "Checking for changes…"
    CheckingForChanges,
    /// "Reading artists…"
    ReadingArtists,
    /// "Reading albums…"
    ReadingAlbums,
    /// "Reading songs…"
    ReadingSongs,
    /// "Reading genres…"
    ReadingGenres,
    /// "Reading playlists…"
    ReadingPlaylists,
    /// "Reading favorites…"
    ReadingFavorites,
}

/// A text with the values that fill its places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub text: Text,
    /// The text for the place `%1`.
    pub detail: String,
    /// The number for the place `%1` of `Text::Http`.
    pub number: i32,
}

impl Message {
    fn plain(text: Text) -> Self {
        Self {
            text,
            detail: String::new(),
            number: 0,
        }
    }

    fn with_detail(text: Text, detail: &str) -> Self {
        Self {
            text,
            detail: detail.to_owned(),
            number: 0,
        }
    }
}

/// The text for an error of the core (`describe()` and the texts of `Session` in the C++ code).
pub fn message_of(error: &CoreError) -> Message {
    let detail = error.detail.as_str();
    match error.code {
        ErrorCode::Api(kind) => match kind {
            ErrorKind::Network => Message::with_detail(Text::Network, detail),
            ErrorKind::Certificate => Message::with_detail(Text::Certificate, detail),
            ErrorKind::NotTls => Message::plain(Text::NotTls),
            ErrorKind::TlsFailed => Message::with_detail(Text::TlsFailed, detail),
            ErrorKind::NeedsTls => Message::plain(Text::NeedsTls),
            ErrorKind::Auth => Message::plain(Text::Auth),
            ErrorKind::Http => Message {
                number: error.api_code,
                ..Message::plain(Text::Http)
            },
            ErrorKind::Server => Message::with_detail(Text::Server, detail),
            ErrorKind::Parse => Message::plain(Text::Parse),
            ErrorKind::Storage => Message::with_detail(Text::Storage, detail),
            ErrorKind::Offline => Message::plain(Text::Offline),
        },
        ErrorCode::AppDatabaseOpenFailed => {
            Message::with_detail(Text::AppDatabaseOpenFailed, detail)
        }
        ErrorCode::PasswordNotSaved => Message::plain(Text::PasswordNotSaved),
        ErrorCode::SecretReadFailed => Message::with_detail(Text::SecretReadFailed, detail),
        ErrorCode::SecretWriteFailed => Message::with_detail(Text::SecretWriteFailed, detail),
        ErrorCode::ServerInputInvalid => Message::plain(Text::ServerInputInvalid),
        ErrorCode::PasswordMissing => Message::plain(Text::PasswordMissing),
        ErrorCode::ProfileSaveFailed => Message::with_detail(Text::ProfileSaveFailed, detail),
        ErrorCode::FolderCreateFailed => Message::with_detail(Text::FolderCreateFailed, detail),
        ErrorCode::LibraryOpenFailed => Message::with_detail(Text::LibraryOpenFailed, detail),
        ErrorCode::NoCachedLibrary => Message::plain(Text::NoCachedLibrary),
        ErrorCode::NoServer
        | ErrorCode::Offline
        | ErrorCode::TaskFailed
        | ErrorCode::PlaysNotSaved
        | ErrorCode::NotFound => Message::with_detail(Text::Detail, detail),
    }
}

/// The text of the step of the sync. `None` when no sync runs.
pub fn sync_text(phase: SyncPhase) -> Option<Text> {
    match phase {
        SyncPhase::Idle => None,
        SyncPhase::Checking => Some(Text::CheckingForChanges),
        SyncPhase::Artists => Some(Text::ReadingArtists),
        SyncPhase::Albums => Some(Text::ReadingAlbums),
        SyncPhase::Songs => Some(Text::ReadingSongs),
        SyncPhase::Genres => Some(Text::ReadingGenres),
        SyncPhase::Playlists => Some(Text::ReadingPlaylists),
        SyncPhase::Starred => Some(Text::ReadingFavorites),
    }
}

/// The progress of the step from 0 to 1, or -1 when it is not known.
pub fn sync_progress(done: i32, total: i32) -> f64 {
    if total > 0 {
        f64::from(done) / f64::from(total)
    } else {
        -1.0
    }
}

/// The state of the session as the properties of `Backend` show it.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionView {
    pub phase: SessionPhase,
    pub server_url: String,
    pub profile_name: String,
    pub server_name: String,
    pub user_name: String,
    pub uses_plain_http: bool,
    pub awaiting_plain_http: bool,
    pub error: Option<Message>,
    pub syncing: bool,
    pub sync_phase: SyncPhase,
    pub sync_progress: f64,
    pub sync_error: Option<Message>,
    pub sync_needs_sign_in: bool,
    /// The time of the last sync in milliseconds since 1 January 1970. `None` when the library has no finished sync.
    pub last_sync_ms: Option<i64>,
    /// The cache of the library is open. The C++ class gave a library object exactly while the state was `Ready`.
    pub library_open: bool,
}

impl Default for SessionView {
    fn default() -> Self {
        Self::of(&SessionState::default())
    }
}

impl SessionView {
    pub fn of(state: &SessionState) -> Self {
        Self {
            phase: state.phase,
            server_url: state.server_url.clone(),
            profile_name: state.profile_name.clone(),
            server_name: state.server_name.clone(),
            user_name: state.user_name.clone(),
            uses_plain_http: state.uses_plain_http,
            awaiting_plain_http: state.awaiting_plain_http,
            error: state.error.as_ref().map(message_of),
            syncing: state.syncing,
            sync_phase: state.sync_phase,
            sync_progress: sync_progress(state.sync_done, state.sync_total),
            sync_error: state.sync_error.as_ref().map(message_of),
            sync_needs_sign_in: state.sync_needs_sign_in(),
            last_sync_ms: state.last_sync.as_deref().and_then(parse_utc_ms),
            library_open: state.phase == SessionPhase::Ready,
        }
    }
}

/// The signals that a change of the view needs. One flag for each signal of `Backend` that a state change makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Changes {
    pub state: bool,
    pub profile: bool,
    pub error: bool,
    pub plain_http_confirmation: bool,
    pub syncing: bool,
    pub sync_status: bool,
    pub sync_error: bool,
    pub last_sync_time: bool,
    pub library: bool,
    /// A sync ended without an error.
    pub sync_finished: bool,
}

impl Changes {
    pub fn any(self) -> bool {
        self != Self::default()
    }
}

/// What changed from `old` to `new`.
pub fn changes(old: &SessionView, new: &SessionView, epoch_changed: bool) -> Changes {
    let sync_ended = old.sync_phase != SyncPhase::Idle && new.sync_phase == SyncPhase::Idle;
    Changes {
        state: old.phase != new.phase,
        profile: old.server_url != new.server_url
            || old.profile_name != new.profile_name
            || old.server_name != new.server_name
            || old.user_name != new.user_name
            || old.uses_plain_http != new.uses_plain_http,
        error: old.error != new.error,
        plain_http_confirmation: old.awaiting_plain_http != new.awaiting_plain_http,
        syncing: old.syncing != new.syncing,
        sync_status: old.sync_phase != new.sync_phase || old.sync_progress != new.sync_progress,
        sync_error: old.sync_error != new.sync_error
            || old.sync_needs_sign_in != new.sync_needs_sign_in,
        last_sync_time: old.last_sync_ms != new.last_sync_ms,
        library: epoch_changed || old.library_open != new.library_open,
        sync_finished: sync_ended && new.sync_error.is_none(),
    }
}

/// One state of the session that goes to `Backend`. The newest state replaces an older one that the object did not read yet.
#[derive(Debug, Clone)]
pub struct SessionDelta {
    pub state: SessionState,
}

impl Delta for SessionDelta {
    fn merge(&mut self, newer: Self) {
        *self = newer;
    }
}

/// The value of `Backend.library` and `Backend.writeQueue` changes when the epoch of the server changes. The object keeps the last epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Epoch(pub u64);

/// The number of writes that wait for the server, for `WriteQueue.pendingCount`.
pub fn pending_count(state: &SessionState) -> i32 {
    state.pending_writes
}

/// The signals of `OfflineMode` that follow a change of its state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OfflineSignals {
    pub state: bool,
    pub probing: bool,
    /// `Some(true)` when the user chose offline mode, `Some(false)` when it ended.
    pub manual_offline: Option<bool>,
    /// The state went from `Online` to `Automatic`: requests failed.
    pub went_offline: bool,
    /// The state went from an offline state to `Online`: the server answered.
    pub went_online: bool,
}

impl OfflineSignals {
    pub fn any(self) -> bool {
        self != Self::default()
    }
}

/// The signals from `old` to `new`. The core sends no event for these, so the object derives them from the two states, as the C++ class
/// sent them: `manualOfflineChanged` when the manual state starts or ends, `wentOffline` when requests failed, `wentOnline` when the
/// server answered.
pub fn offline_signals(old: OfflineState, new: OfflineState) -> OfflineSignals {
    let was_manual = old.kind == OfflineKind::Manual;
    let is_manual = new.kind == OfflineKind::Manual;
    OfflineSignals {
        state: old.kind != new.kind,
        probing: old.probing != new.probing,
        manual_offline: (was_manual != is_manual).then_some(is_manual),
        went_offline: old.kind == OfflineKind::Online && new.kind == OfflineKind::Automatic,
        went_online: old.kind != OfflineKind::Online && new.kind == OfflineKind::Online,
    }
}

/// Format a duration as "m:ss" or "h:mm:ss" (`formatDuration` of the C++ code).
pub fn format_duration(duration_ms: i64) -> String {
    let total_seconds = duration_ms.max(0) / 1000;
    let hours = total_seconds / 3600;
    let minutes = (total_seconds / 60) % 60;
    let seconds = total_seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Read a UTC time as `QDateTime::toString(Qt::ISODate)` writes it (`2026-11-20T10:00:00Z`) into milliseconds since 1 January 1970.
/// `None` for a text of another form.
pub fn parse_utc_ms(text: &str) -> Option<i64> {
    let text = text.strip_suffix('Z')?;
    let (date, time) = text.split_once('T')?;
    let mut date = date.split('-');
    let year: i64 = date.next()?.parse().ok()?;
    let month: i64 = date.next()?.parse().ok()?;
    let day: i64 = date.next()?.parse().ok()?;
    let mut time = time.split(':');
    let hour: i64 = time.next()?.parse().ok()?;
    let minute: i64 = time.next()?.parse().ok()?;
    let second: i64 = time.next()?.parse().ok()?;
    if date.next().is_some()
        || time.next().is_some()
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..24).contains(&hour)
        || !(0..60).contains(&minute)
        || !(0..61).contains(&second)
    {
        return None;
    }
    // Days since 1970-01-01 of a civil date (proleptic Gregorian calendar).
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    Some(((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000)
}

/// The offline state that the object shows at once after the user chose the manual mode (`manual`) or left it. It is the rule of the
/// C++ class `OfflineMode`: `setManualOffline` makes the manual state at once, and `goOnline` leaves it for the automatic state. The
/// probe of the server runs in the core and sends the answer later.
pub fn manual_choice(old: OfflineState, manual: bool) -> OfflineState {
    let kind = if manual {
        OfflineKind::Manual
    } else if old.kind == OfflineKind::Manual {
        OfflineKind::Automatic
    } else {
        old.kind
    };
    OfflineState {
        kind,
        probing: old.probing,
    }
}

/// The value of the enum `ApiError::Kind` of the C++ class for a kind of the Rust error. Zero is the C++ kind `None`, which has no
/// Rust kind. The order must match `src/testing/apierror.h`.
pub fn api_error_kind_code(kind: ErrorKind) -> i32 {
    match kind {
        ErrorKind::Network => 1,
        ErrorKind::Certificate => 2,
        ErrorKind::NotTls => 3,
        ErrorKind::TlsFailed => 4,
        ErrorKind::NeedsTls => 5,
        ErrorKind::Http => 6,
        ErrorKind::Auth => 7,
        ErrorKind::Server => 8,
        ErrorKind::Parse => 9,
        ErrorKind::Storage => 10,
        ErrorKind::Offline => 11,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(code: ErrorCode, detail: &str) -> CoreError {
        CoreError::new(code, detail)
    }

    #[test]
    fn an_api_error_gets_the_text_of_its_kind_with_the_detail() {
        let message = message_of(&error(ErrorCode::Api(ErrorKind::Certificate), "expired"));
        assert_eq!(message.text, Text::Certificate);
        assert_eq!(message.detail, "expired");
        let message = message_of(&error(ErrorCode::Api(ErrorKind::NotTls), "x"));
        assert_eq!(message.text, Text::NotTls);
        assert!(message.detail.is_empty());
    }

    #[test]
    fn an_http_error_gives_the_status_number() {
        let mut http = error(ErrorCode::Api(ErrorKind::Http), "");
        http.api_code = 502;
        let message = message_of(&http);
        assert_eq!((message.text, message.number), (Text::Http, 502));
    }

    #[test]
    fn the_codes_of_the_session_keep_their_texts() {
        let cases = [
            (ErrorCode::PasswordNotSaved, Text::PasswordNotSaved),
            (ErrorCode::ServerInputInvalid, Text::ServerInputInvalid),
            (ErrorCode::PasswordMissing, Text::PasswordMissing),
            (ErrorCode::NoCachedLibrary, Text::NoCachedLibrary),
            (ErrorCode::SecretReadFailed, Text::SecretReadFailed),
            (ErrorCode::SecretWriteFailed, Text::SecretWriteFailed),
            (
                ErrorCode::AppDatabaseOpenFailed,
                Text::AppDatabaseOpenFailed,
            ),
            (ErrorCode::LibraryOpenFailed, Text::LibraryOpenFailed),
            (ErrorCode::FolderCreateFailed, Text::FolderCreateFailed),
            (ErrorCode::ProfileSaveFailed, Text::ProfileSaveFailed),
            (ErrorCode::TaskFailed, Text::Detail),
        ];
        for (code, text) in cases {
            assert_eq!(message_of(&error(code, "d")).text, text, "{code:?}");
        }
    }

    #[test]
    fn the_step_of_the_sync_has_a_text_unless_it_is_idle() {
        assert_eq!(sync_text(SyncPhase::Idle), None);
        assert_eq!(sync_text(SyncPhase::Starred), Some(Text::ReadingFavorites));
        assert_eq!(
            sync_text(SyncPhase::Checking),
            Some(Text::CheckingForChanges)
        );
    }

    #[test]
    fn the_progress_is_a_fraction_or_minus_one() {
        assert_eq!(sync_progress(1, 4), 0.25);
        assert_eq!(sync_progress(3, 0), -1.0);
        assert_eq!(sync_progress(0, -1), -1.0);
    }

    fn ready_state() -> SessionState {
        SessionState {
            phase: SessionPhase::Ready,
            server_url: "http://a".into(),
            user_name: "ann".into(),
            ..SessionState::default()
        }
    }

    #[test]
    fn the_library_is_open_exactly_while_the_state_is_ready() {
        assert!(SessionView::of(&ready_state()).library_open);
        assert!(!SessionView::default().library_open);
        let connecting = SessionState {
            phase: SessionPhase::Connecting,
            ..ready_state()
        };
        assert!(!SessionView::of(&connecting).library_open);
    }

    #[test]
    fn a_new_view_names_the_signals_that_the_c_plus_plus_class_sent() {
        let old = SessionView::default();
        let new = SessionView::of(&ready_state());
        let found = changes(&old, &new, true);
        assert!(found.state && found.profile && found.library);
        assert!(!found.error && !found.syncing && !found.sync_error && !found.sync_finished);
        assert!(!changes(&new, &new, false).any());
    }

    #[test]
    fn a_sync_that_ends_without_an_error_sends_sync_finished() {
        let running = SessionView::of(&SessionState {
            sync_phase: SyncPhase::Songs,
            syncing: true,
            ..ready_state()
        });
        let done = SessionView::of(&ready_state());
        assert!(changes(&running, &done, false).sync_finished);
        let failed = SessionView::of(&SessionState {
            sync_error: Some(error(ErrorCode::Api(ErrorKind::Network), "x")),
            ..ready_state()
        });
        let found = changes(&running, &failed, false);
        assert!(!found.sync_finished);
        assert!(found.sync_error);
    }

    #[test]
    fn a_refused_login_in_the_sync_asks_to_sign_in() {
        let view = SessionView::of(&SessionState {
            sync_error: Some(error(ErrorCode::Api(ErrorKind::Auth), "")),
            ..ready_state()
        });
        assert!(view.sync_needs_sign_in);
        assert_eq!(
            view.sync_error.map(|message| message.text),
            Some(Text::Auth)
        );
    }

    #[test]
    fn the_session_delta_keeps_the_newest_state() {
        let mut delta = SessionDelta {
            state: SessionState::default(),
        };
        delta.merge(SessionDelta {
            state: ready_state(),
        });
        assert_eq!(delta.state.phase, SessionPhase::Ready);
    }

    fn offline(kind: OfflineKind, probing: bool) -> OfflineState {
        OfflineState { kind, probing }
    }

    #[test]
    fn the_offline_signals_follow_the_states() {
        let online = offline(OfflineKind::Online, false);
        let manual = offline(OfflineKind::Manual, false);
        let automatic = offline(OfflineKind::Automatic, false);
        let chosen = offline_signals(online, manual);
        assert!(chosen.state);
        assert_eq!(chosen.manual_offline, Some(true));
        assert!(!chosen.went_offline && !chosen.went_online);
        let left = offline_signals(manual, automatic);
        assert_eq!(left.manual_offline, Some(false));
        assert!(!left.went_offline);
        assert!(offline_signals(online, automatic).went_offline);
        assert!(offline_signals(automatic, online).went_online);
        assert!(offline_signals(manual, online).went_online);
        let probe = offline_signals(automatic, offline(OfflineKind::Automatic, true));
        assert!(probe.probing && !probe.state);
        assert!(!offline_signals(online, online).any());
    }

    #[test]
    fn a_duration_has_minutes_and_seconds_or_hours() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(-5), "0:00");
        assert_eq!(format_duration(61_999), "1:01");
        assert_eq!(format_duration(3_600_000), "1:00:00");
        assert_eq!(format_duration(3_723_000), "1:02:03");
    }

    #[test]
    fn a_utc_text_gives_milliseconds() {
        assert_eq!(parse_utc_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_utc_ms("2026-11-20T10:00:00Z"),
            Some(1_795_168_800_000)
        );
        assert_eq!(parse_utc_ms("2000-02-29T23:59:59Z"), Some(951_868_799_000));
        assert_eq!(parse_utc_ms("1969-12-31T23:59:59Z"), Some(-1000));
        assert_eq!(parse_utc_ms("2026-11-20 10:00:00"), None);
        assert_eq!(parse_utc_ms("2026-13-20T10:00:00Z"), None);
        assert_eq!(parse_utc_ms(""), None);
    }

    #[test]
    fn a_manual_choice_shows_at_once_and_leaving_it_goes_automatic() {
        let online = OfflineState {
            kind: OfflineKind::Online,
            probing: false,
        };
        let manual = manual_choice(online, true);
        assert_eq!(manual.kind, OfflineKind::Manual);
        // Leaving the manual mode goes to the automatic state, as the C++ class does, until the probe answers.
        assert_eq!(manual_choice(manual, false).kind, OfflineKind::Automatic);
        // A choice that changes nothing keeps the state.
        assert_eq!(manual_choice(manual, true).kind, OfflineKind::Manual);
        assert_eq!(manual_choice(online, false).kind, OfflineKind::Online);
        let automatic = OfflineState {
            kind: OfflineKind::Automatic,
            probing: true,
        };
        assert_eq!(manual_choice(automatic, false), automatic);
    }

    #[test]
    fn the_error_kind_codes_follow_the_order_of_the_cxx_enum() {
        let codes = [
            ErrorKind::Network,
            ErrorKind::Certificate,
            ErrorKind::NotTls,
            ErrorKind::TlsFailed,
            ErrorKind::NeedsTls,
            ErrorKind::Http,
            ErrorKind::Auth,
            ErrorKind::Server,
            ErrorKind::Parse,
            ErrorKind::Storage,
            ErrorKind::Offline,
        ]
        .map(api_error_kind_code);
        assert_eq!(codes, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
    }
}
