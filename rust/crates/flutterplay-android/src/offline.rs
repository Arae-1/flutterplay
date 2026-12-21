// SPDX-License-Identifier: GPL-3.0-or-later
//! The view of the offline files for the Android UI: the offline mode, the downloads, the pins, and the state of each song.
//! The core sends more than the UI needs. This module keeps what the screens use (OFFLINE_DESIGN.md section 12).

use flutterplay_core::{
    DownloadsState, ExportTarget, FileProgress, OfflineKind, OfflineState, PinError, PinKind,
    StopReason, StoredOfflineSettings,
};
use flutterplay_offline::{
    FileState, MoveProgress, NeededSong, OfflinePin, RootProblem, StorageMoveError,
};

/// One audio file resolved for export into `MediaStore.Downloads`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ExportTargetView {
    pub song_id: String,
    pub url: String,
    pub fallback_url: String,
    pub relative_dir: String,
    pub file_name: String,
    pub mime_type: String,
}

impl From<ExportTarget> for ExportTargetView {
    fn from(target: ExportTarget) -> Self {
        Self {
            song_id: target.song_id,
            url: target.url,
            fallback_url: target.fallback_url,
            relative_dir: target.relative_dir,
            file_name: target.file_name,
            mime_type: target.mime_type,
        }
    }
}

/// What a pin holds. The names are the same as the ones of the core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PinKindView {
    Song,
    Album,
    Playlist,
}

impl From<PinKindView> for PinKind {
    fn from(kind: PinKindView) -> Self {
        match kind {
            PinKindView::Song => Self::Song,
            PinKindView::Album => Self::Album,
            PinKindView::Playlist => Self::Playlist,
        }
    }
}

impl From<PinKind> for PinKindView {
    fn from(kind: PinKind) -> Self {
        match kind {
            PinKind::Song => Self::Song,
            PinKind::Album => Self::Album,
            PinKind::Playlist => Self::Playlist,
        }
    }
}

/// The offline mode of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum OfflineKindView {
    /// The requests go to the server.
    Online,
    /// The user chose offline mode.
    Manual,
    /// The server cannot be reached. A probe ends the state by itself.
    Automatic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct OfflineView {
    pub kind: OfflineKindView,
    /// A probe of the server runs.
    pub probing: bool,
}

impl From<OfflineState> for OfflineView {
    fn from(state: OfflineState) -> Self {
        Self {
            kind: match state.kind {
                OfflineKind::Online => OfflineKindView::Online,
                OfflineKind::Manual => OfflineKindView::Manual,
                OfflineKind::Automatic => OfflineKindView::Automatic,
            },
            probing: state.probing,
        }
    }
}

/// Why the downloads do not run. `None` means that they run, or that no file waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum StopReasonView {
    None,
    NoServer,
    NoStorage,
    Moving,
    /// The app is offline.
    NotAllowed,
    UserPaused,
    DiskFull,
    WriteError,
    /// The network rule of the app holds the downloads ("Download only on Wi-Fi" on a metered network).
    Metered,
}

impl From<StopReason> for StopReasonView {
    fn from(reason: StopReason) -> Self {
        match reason {
            StopReason::None => Self::None,
            StopReason::NoServer => Self::NoServer,
            StopReason::NoStorage => Self::NoStorage,
            StopReason::Moving => Self::Moving,
            StopReason::NotAllowed => Self::NotAllowed,
            StopReason::UserPaused => Self::UserPaused,
            StopReason::DiskFull => Self::DiskFull,
            StopReason::WriteError => Self::WriteError,
            StopReason::Metered => Self::Metered,
        }
    }
}

/// A file that is in transfer or waits for a retry.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ActiveFileView {
    pub song_id: String,
    pub bytes_done: i64,
    /// 0 when the size is not known.
    pub bytes_total: i64,
}

impl From<&FileProgress> for ActiveFileView {
    fn from(file: &FileProgress) -> Self {
        Self {
            song_id: file.song_id.clone(),
            bytes_done: file.bytes_done,
            bytes_total: file.bytes_total.max(0),
        }
    }
}

/// Progress of moving offline files to another storage folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Record)]
pub struct MoveProgressView {
    pub files_done: i32,
    pub files_total: i32,
    pub bytes_done: i64,
    pub bytes_total: i64,
}

impl From<MoveProgress> for MoveProgressView {
    fn from(p: MoveProgress) -> Self {
        Self {
            files_done: p.files_done,
            files_total: p.files_total,
            bytes_done: p.bytes_done,
            bytes_total: p.bytes_total,
        }
    }
}

/// Stored offline settings returned by the core after a folder choice or storage move.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct OfflineSettingsView {
    pub storage_directory: String,
    pub quality_key: String,
    pub storage_chosen: bool,
}

impl From<&StoredOfflineSettings> for OfflineSettingsView {
    fn from(s: &StoredOfflineSettings) -> Self {
        Self {
            storage_directory: s.storage_directory.clone(),
            quality_key: s.quality_key.clone(),
            storage_chosen: s.storage_chosen,
        }
    }
}

/// Problem found when validating a chosen offline storage folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RootProblemView {
    None,
    NotAbsolute,
    NotADirectory,
    CannotCreate,
    NotWritable,
}

impl From<RootProblem> for RootProblemView {
    fn from(p: RootProblem) -> Self {
        match p {
            RootProblem::None => Self::None,
            RootProblem::NotAbsolute => Self::NotAbsolute,
            RootProblem::NotADirectory => Self::NotADirectory,
            RootProblem::CannotCreate => Self::CannotCreate,
            RootProblem::NotWritable => Self::NotWritable,
        }
    }
}

/// Reason why moving the offline storage folder failed or did not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum StorageMoveErrorView {
    None,
    NotAbsolute,
    SameFolder,
    Nested,
    NotUsable,
    CopyFailed,
    OldNotRemoved,
}

impl From<StorageMoveError> for StorageMoveErrorView {
    fn from(e: StorageMoveError) -> Self {
        match e {
            StorageMoveError::None => Self::None,
            StorageMoveError::NotAbsolute => Self::NotAbsolute,
            StorageMoveError::SameFolder => Self::SameFolder,
            StorageMoveError::Nested => Self::Nested,
            StorageMoveError::NotUsable => Self::NotUsable,
            StorageMoveError::CopyFailed => Self::CopyFailed,
            StorageMoveError::OldNotRemoved => Self::OldNotRemoved,
        }
    }
}

/// Outcome of a storage folder move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct StorageMoveFinishedView {
    pub ok: bool,
    pub cancelled: bool,
    pub error: StorageMoveErrorView,
}

/// The state of the downloads.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DownloadsView {
    /// The files that wait.
    pub queued: i32,
    /// The files in transfer.
    pub downloading: i32,
    pub ready: i32,
    pub failed: i32,
    pub waiting_for_retry: i32,
    pub ready_bytes: i64,
    /// The bytes of the files that are not ready.
    pub pending_bytes: i64,
    /// The bytes that the files in transfer have loaded.
    pub active_bytes_done: i64,
    pub active: Vec<ActiveFileView>,
    pub stop_reason: StopReasonView,
    pub paused: bool,
    pub moving: bool,
    pub move_progress: MoveProgressView,
    pub storage_chosen: bool,
    /// Grows when the pins or the sync change. The pin list reads its rows again.
    pub revision: i64,
}

impl From<&DownloadsState> for DownloadsView {
    fn from(state: &DownloadsState) -> Self {
        let overview = &state.overview;
        Self {
            queued: overview.queued,
            downloading: overview.downloading,
            ready: overview.ready,
            failed: overview.failed,
            waiting_for_retry: overview.waiting_for_retry,
            ready_bytes: overview.ready_bytes,
            pending_bytes: overview.pending_bytes,
            active_bytes_done: overview.active_bytes_done,
            active: state.active.iter().map(ActiveFileView::from).collect(),
            stop_reason: state.stop_reason.into(),
            paused: state.paused,
            moving: state.moving,
            move_progress: state.move_progress.into(),
            storage_chosen: state.storage_chosen,
            revision: i64::try_from(state.revision).unwrap_or(i64::MAX),
        }
    }
}

/// A pin and the state of its songs.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PinRow {
    pub kind: PinKindView,
    pub id: String,
    pub name: String,
    pub cover_art_id: String,
    pub song_count: i32,
    /// The songs that are on the device.
    pub playable_count: i32,
    pub pending_count: i32,
    pub failed_count: i32,
    /// The songs that the server does not have any more.
    pub missing_count: i32,
    pub bytes: i64,
}

impl From<&OfflinePin> for PinRow {
    fn from(pin: &OfflinePin) -> Self {
        Self {
            kind: pin.kind.into(),
            id: pin.item_id.clone(),
            name: pin.name.clone(),
            cover_art_id: pin.cover_art_id.clone(),
            song_count: pin.song_count,
            playable_count: pin.playable_count,
            pending_count: pin.pending_count,
            failed_count: pin.failed_count,
            missing_count: pin.missing_count,
            bytes: pin.bytes,
        }
    }
}

/// The state of a song that a pin needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SongOfflineState {
    /// The song waits for the download.
    Waiting,
    Downloading,
    /// The file is on the device.
    Ready,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SongStateRow {
    pub song_id: String,
    pub state: SongOfflineState,
}

impl From<&NeededSong> for SongOfflineState {
    fn from(song: &NeededSong) -> Self {
        match song.state {
            FileState::Queued => Self::Waiting,
            FileState::Downloading => Self::Downloading,
            // A file that was downloaded and is gone from the disk is queued again by the core. Until then it cannot play.
            FileState::Ready if song.has_file => Self::Ready,
            FileState::Ready => Self::Waiting,
            FileState::Failed => Self::Failed,
        }
    }
}

/// Why a pin did not start. The UI chooses its text from this value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PinFailReason {
    /// The server did not answer.
    Unreachable,
    /// The server does not have the item.
    NotFound,
    /// The server refused the request, or its answer was not usable.
    ServerRefused,
    /// The library cache or the disk failed.
    Storage,
    /// The session ended before the pin started.
    NoServer,
    /// The new songs do not fit in the download limit.
    OverLimit,
}

impl PinFailReason {
    /// The reason of a failed pin. `None` for a pin that needs no message: it worked, or it repeats a pin that runs.
    pub fn of(error: PinError) -> Option<Self> {
        match error {
            PinError::None | PinError::Busy => None,
            PinError::NoServer => Some(Self::NoServer),
            PinError::Unreachable => Some(Self::Unreachable),
            PinError::NotFound => Some(Self::NotFound),
            PinError::ServerError => Some(Self::ServerRefused),
            PinError::Database => Some(Self::Storage),
            PinError::OverLimit => Some(Self::OverLimit),
        }
    }
}

#[cfg(test)]
mod tests {
    use flutterplay_core::Overview;

    use super::*;

    #[test]
    fn the_kinds_of_a_pin_map_both_ways() {
        for kind in [PinKind::Song, PinKind::Album, PinKind::Playlist] {
            assert_eq!(PinKind::from(PinKindView::from(kind)), kind);
        }
    }

    #[test]
    fn the_offline_mode_keeps_its_kind_and_the_probe_flag() {
        let view = OfflineView::from(OfflineState {
            kind: OfflineKind::Automatic,
            probing: true,
        });
        assert_eq!(view.kind, OfflineKindView::Automatic);
        assert!(view.probing);
        assert_eq!(
            OfflineView::from(OfflineState::default()).kind,
            OfflineKindView::Online
        );
    }

    #[test]
    fn the_downloads_view_has_the_counts_the_files_and_the_stop_reason() {
        let state = DownloadsState {
            overview: Overview {
                queued: 3,
                downloading: 1,
                ready: 5,
                failed: 2,
                waiting_for_retry: 1,
                ready_bytes: 500,
                pending_bytes: 400,
                active_bytes_done: 30,
            },
            active: vec![FileProgress {
                song_id: "s1".to_owned(),
                bytes_done: 30,
                bytes_total: -1,
                ..FileProgress::default()
            }],
            stop_reason: StopReason::DiskFull,
            paused: true,
            revision: 7,
            ..DownloadsState::default()
        };
        let view = DownloadsView::from(&state);
        assert_eq!((view.queued, view.downloading, view.ready), (3, 1, 5));
        assert_eq!((view.failed, view.waiting_for_retry), (2, 1));
        assert_eq!((view.ready_bytes, view.pending_bytes), (500, 400));
        assert_eq!(view.active_bytes_done, 30);
        assert_eq!(
            view.active,
            vec![ActiveFileView {
                song_id: "s1".to_owned(),
                bytes_done: 30,
                bytes_total: 0,
            }]
        );
        assert_eq!(view.stop_reason, StopReasonView::DiskFull);
        assert!(view.paused);
        assert_eq!(view.revision, 7);
    }

    #[test]
    fn a_pin_row_has_the_counts_of_the_pin() {
        let row = PinRow::from(&OfflinePin {
            kind: PinKind::Playlist,
            item_id: "p1".to_owned(),
            name: "Mix".to_owned(),
            cover_art_id: "c1".to_owned(),
            song_count: 10,
            playable_count: 4,
            pending_count: 5,
            failed_count: 1,
            missing_count: 2,
            bytes: 99,
            ..OfflinePin::default()
        });
        assert_eq!(row.kind, PinKindView::Playlist);
        assert_eq!((row.id.as_str(), row.name.as_str()), ("p1", "Mix"));
        assert_eq!(row.cover_art_id, "c1");
        assert_eq!(
            (row.song_count, row.playable_count, row.pending_count),
            (10, 4, 5)
        );
        assert_eq!((row.failed_count, row.missing_count, row.bytes), (1, 2, 99));
    }

    #[test]
    fn a_song_is_ready_only_when_its_file_is_on_the_device() {
        let state = |state, has_file| {
            SongOfflineState::from(&NeededSong {
                state,
                has_file,
                ..NeededSong::default()
            })
        };
        assert_eq!(state(FileState::Queued, false), SongOfflineState::Waiting);
        assert_eq!(
            state(FileState::Downloading, false),
            SongOfflineState::Downloading
        );
        assert_eq!(state(FileState::Ready, true), SongOfflineState::Ready);
        assert_eq!(state(FileState::Ready, false), SongOfflineState::Waiting);
        assert_eq!(state(FileState::Failed, false), SongOfflineState::Failed);
    }

    #[test]
    fn a_pin_error_that_needs_no_message_gives_no_failure() {
        assert_eq!(PinFailReason::of(PinError::None), None);
        assert_eq!(PinFailReason::of(PinError::Busy), None);
        assert_eq!(
            PinFailReason::of(PinError::Unreachable),
            Some(PinFailReason::Unreachable)
        );
        assert_eq!(
            PinFailReason::of(PinError::NotFound),
            Some(PinFailReason::NotFound)
        );
        assert_eq!(
            PinFailReason::of(PinError::ServerError),
            Some(PinFailReason::ServerRefused)
        );
        assert_eq!(
            PinFailReason::of(PinError::Database),
            Some(PinFailReason::Storage)
        );
        assert_eq!(
            PinFailReason::of(PinError::NoServer),
            Some(PinFailReason::NoServer)
        );
        assert_eq!(
            PinFailReason::of(PinError::OverLimit),
            Some(PinFailReason::OverLimit)
        );
    }

    #[test]
    fn move_progress_and_error_views_map_cleanly() {
        let progress = MoveProgressView::from(MoveProgress {
            files_done: 2,
            files_total: 5,
            bytes_done: 1024,
            bytes_total: 4096,
        });
        assert_eq!(progress.files_done, 2);
        assert_eq!(progress.files_total, 5);
        assert_eq!(progress.bytes_done, 1024);
        assert_eq!(progress.bytes_total, 4096);

        assert_eq!(
            RootProblemView::from(RootProblem::NotWritable),
            RootProblemView::NotWritable
        );
        assert_eq!(
            StorageMoveErrorView::from(StorageMoveError::SameFolder),
            StorageMoveErrorView::SameFolder
        );
        assert_eq!(
            StorageMoveErrorView::from(StorageMoveError::Nested),
            StorageMoveErrorView::Nested
        );
    }
}
