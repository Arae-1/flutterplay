// SPDX-License-Identifier: GPL-3.0-or-later
//! The view of the session that the Android UI reads: the phase, the server, and the reason of a failed sign in.
//! The core sends more than the UI needs (sync progress, the offline state). This module keeps what the screens use.

use flutterplay_core::{CoreError, ErrorCode, ScrobbleState, SessionPhase, SessionState};
use flutterplay_types::ErrorKind;

use crate::equalizer::EqualizerStateView;
use crate::group::{FoundGroupView, GroupEventView, GroupStateView};
use crate::notices::NoticeView;
use crate::offline::{
    DownloadsView, OfflineSettingsView, OfflineView, RootProblemView, StorageMoveFinishedView,
};
use crate::playback::{PlayerView, QueueChange, SleepView, StreamView};
use crate::sharing::PlaylistExportView;

/// Where the session is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PhaseView {
    /// No server is set up. The UI shows the sign-in screen.
    NoServer,
    /// A connect attempt runs.
    Connecting,
    /// A server is set up. The library is available.
    Ready,
}

/// Why a sign in or a start failed. The UI turns each value into a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ProblemKind {
    /// The address or the user name is missing or not valid.
    InvalidAddress,
    PasswordMissing,
    /// The server refused the user name or the password.
    WrongCredentials,
    /// No connection, a time-out, or a refused connection.
    Unreachable,
    CertificateNotTrusted,
    /// The address uses https, but the port does not speak TLS.
    NotTls,
    /// The address uses http, but the port speaks TLS.
    NeedsTls,
    TlsFailed,
    /// The server answered, but the answer is not usable.
    UnusableAnswer,
    /// The saved password cannot be read or cannot be saved in the secret store.
    PasswordNotAvailable,
    /// A failure on this device (storage, database). The detail has the reason.
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Problem {
    pub kind: ProblemKind,
    /// The English text of the lower layer. It never holds a secret. The UI shows it only as a hint for a report.
    pub detail: String,
}

/// The state of the session for the UI.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SessionView {
    pub phase: PhaseView,
    /// The address of the saved profile, or of the last form input.
    pub server_url: String,
    pub user_name: String,
    /// The connection to the server has no TLS.
    pub uses_plain_http: bool,
    /// The core reads the library from the server. Lists that the screens show can be incomplete until this is false.
    pub syncing: bool,
    /// The writes (favourites, ratings, playlist changes, plays) that wait for the server.
    #[uniffi(default = 0)]
    pub pending_writes: i32,
    /// The time of the last sync that ended without an error, as UTC text (`2026-11-20T10:00:00Z`), or `None` when never synced.
    #[uniffi(default = None)]
    pub last_sync: Option<String>,
    pub problem: Option<Problem>,
}

/// What the core tells the UI. The UI gets the updates that its screens use. Later milestones add more cases.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum CoreUpdate {
    Session {
        session: SessionView,
    },
    /// The library cache changed: a list that the screen shows can be out of date. `revision` grows with each change.
    LibraryChanged {
        revision: i64,
    },
    /// The state of the player.
    Player {
        player: PlayerView,
    },
    /// A change of the queue. The first update after the start is a `Reset`.
    Queue {
        change: QueueChange,
    },
    /// The ids of the queue entries after the current song, in the order in which they play. The shuffle sets this order.
    UpNext {
        entry_ids: Vec<u64>,
    },
    SleepTimer {
        sleep: SleepView,
    },
    /// The stream information of the file that plays. A new load sends an empty value first.
    Stream {
        stream: StreamView,
    },
    /// Something did not work, or the core did not do what the user asked. The UI shows a short message.
    Notice {
        notice: NoticeView,
    },
    /// The offline mode changed.
    Offline {
        offline: OfflineView,
    },
    /// The downloads changed: a count, a file that loads, or the reason why they stop. The update comes up to 4 times each second.
    Downloads {
        downloads: DownloadsView,
    },
    /// The equalizer settings or active preset changed.
    Equalizer {
        state: EqualizerStateView,
    },
    /// The scrobble settings changed.
    Scrobble {
        scrobble: ScrobbleView,
    },
    /// A playlist code export finished or failed.
    PlaylistExport {
        export: PlaylistExportView,
    },
    /// The bookmarks changed on the server.
    BookmarksChanged,
    /// The internet radio stations changed on the server.
    RadioStationsChanged,
    /// The state of the group changed.
    Group {
        group: GroupStateView,
    },
    /// A group event occurred (join failed, member joined/left, command refused, session ended, etc.).
    GroupEvent {
        event: GroupEventView,
    },
    /// Discovered groups on the local network changed.
    GroupsFound {
        groups: Vec<FoundGroupView>,
    },
    /// The settings of the offline files changed in the core (folder chosen or move ended).
    OfflineSettings {
        settings: OfflineSettingsView,
    },
    /// The chosen offline storage folder is not usable.
    FolderRejected {
        problem: RootProblemView,
    },
    /// A storage folder move finished or was cancelled.
    StorageMoveFinished {
        result: StorageMoveFinishedView,
    },
}

/// The state of scrobbling for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct ScrobbleView {
    pub enabled: bool,
    pub private_mode: bool,
}

impl From<&ScrobbleState> for ScrobbleView {
    fn from(state: &ScrobbleState) -> Self {
        Self {
            enabled: state.enabled,
            private_mode: state.private_mode,
        }
    }
}

impl From<SessionPhase> for PhaseView {
    fn from(phase: SessionPhase) -> Self {
        match phase {
            SessionPhase::NoServer => Self::NoServer,
            SessionPhase::Connecting => Self::Connecting,
            SessionPhase::Ready => Self::Ready,
        }
    }
}

impl From<&CoreError> for Problem {
    fn from(error: &CoreError) -> Self {
        let kind = match error.code {
            ErrorCode::Api(ErrorKind::Auth) => ProblemKind::WrongCredentials,
            ErrorCode::Api(ErrorKind::Network | ErrorKind::Offline) | ErrorCode::NoServer => {
                ProblemKind::Unreachable
            }
            ErrorCode::Api(ErrorKind::Certificate) => ProblemKind::CertificateNotTrusted,
            ErrorCode::Api(ErrorKind::NotTls) => ProblemKind::NotTls,
            ErrorCode::Api(ErrorKind::NeedsTls) => ProblemKind::NeedsTls,
            ErrorCode::Api(ErrorKind::TlsFailed) => ProblemKind::TlsFailed,
            ErrorCode::Api(ErrorKind::Http | ErrorKind::Server | ErrorKind::Parse) => {
                ProblemKind::UnusableAnswer
            }
            ErrorCode::ServerInputInvalid => ProblemKind::InvalidAddress,
            ErrorCode::PasswordMissing => ProblemKind::PasswordMissing,
            ErrorCode::PasswordNotSaved
            | ErrorCode::SecretReadFailed
            | ErrorCode::SecretWriteFailed => ProblemKind::PasswordNotAvailable,
            ErrorCode::Api(ErrorKind::Storage)
            | ErrorCode::Offline
            | ErrorCode::AppDatabaseOpenFailed
            | ErrorCode::ProfileSaveFailed
            | ErrorCode::FolderCreateFailed
            | ErrorCode::LibraryOpenFailed
            | ErrorCode::TaskFailed
            | ErrorCode::PlaysNotSaved
            | ErrorCode::NoCachedLibrary
            | ErrorCode::NotFound => ProblemKind::Internal,
        };
        Self {
            kind,
            detail: error.detail.clone(),
        }
    }
}

impl From<&SessionState> for SessionView {
    fn from(state: &SessionState) -> Self {
        Self {
            phase: state.phase.into(),
            server_url: state.server_url.clone(),
            user_name: state.user_name.clone(),
            uses_plain_http: state.uses_plain_http,
            syncing: state.syncing,
            pending_writes: state.pending_writes,
            last_sync: state.last_sync.clone(),
            problem: state.error.as_ref().map(Problem::from),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(code: ErrorCode) -> ProblemKind {
        Problem::from(&CoreError::new(code, "")).kind
    }

    #[test]
    fn each_failure_of_a_sign_in_has_its_own_kind() {
        assert_eq!(
            kind_of(ErrorCode::Api(ErrorKind::Auth)),
            ProblemKind::WrongCredentials
        );
        assert_eq!(
            kind_of(ErrorCode::Api(ErrorKind::Network)),
            ProblemKind::Unreachable
        );
        assert_eq!(
            kind_of(ErrorCode::Api(ErrorKind::Certificate)),
            ProblemKind::CertificateNotTrusted
        );
        assert_eq!(
            kind_of(ErrorCode::ServerInputInvalid),
            ProblemKind::InvalidAddress
        );
        assert_eq!(
            kind_of(ErrorCode::SecretReadFailed),
            ProblemKind::PasswordNotAvailable
        );
        assert_eq!(kind_of(ErrorCode::LibraryOpenFailed), ProblemKind::Internal);
    }

    #[test]
    fn the_view_keeps_the_detail_and_the_server() {
        let state = SessionState {
            phase: SessionPhase::NoServer,
            server_url: "http://music.example:4533".to_owned(),
            user_name: "ann".to_owned(),
            uses_plain_http: true,
            syncing: true,
            pending_writes: 3,
            last_sync: Some("2026-11-20T10:00:00Z".to_owned()),
            error: Some(CoreError::new(
                ErrorCode::Api(ErrorKind::Auth),
                "Wrong username or password",
            )),
            ..SessionState::default()
        };
        let view = SessionView::from(&state);
        assert_eq!(view.phase, PhaseView::NoServer);
        assert_eq!(view.server_url, "http://music.example:4533");
        assert!(view.uses_plain_http);
        assert!(view.syncing);
        assert_eq!(view.pending_writes, 3);
        assert_eq!(view.last_sync.as_deref(), Some("2026-11-20T10:00:00Z"));
        assert_eq!(SessionView::from(&SessionState::default()).last_sync, None);
        let problem = view.problem.expect("a problem");
        assert_eq!(problem.kind, ProblemKind::WrongCredentials);
        assert_eq!(problem.detail, "Wrong username or password");
    }
}
