// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline storage, SQLite stores, download scheduler, write queue, and offline mode.
//!
//! The crate has no Qt or KDE types. It uses [`flutterplay_platform::Paths`] and
//! [`flutterplay_platform::Downloader`] at the platform boundaries.

pub mod offline_downloader;
pub mod offline_error;
pub mod offline_local_files;
pub mod offline_manager;
pub mod offline_mode;
pub mod offline_settings;
pub mod offline_storage;
pub mod offline_store;
#[cfg(feature = "reqwest-downloader")]
pub mod reqwest_downloader;
pub mod runtime;
pub mod write_queue;
pub mod write_queue_store;

pub use offline_downloader::{
    FileProgress, FreeSpaceFn, LyricsFetchOutcome, LyricsFetcher, LyricsRequest, OfflineDownloader,
    OfflineDownloaderEvent, Overview, StopReason, TransferMetadata, TransferMetadataListener,
    TransferState,
};
pub use offline_error::{OfflineError, OfflineErrorCode, PinError, StorageMoveError};
pub use offline_local_files::OfflineLocalFiles;
pub use offline_manager::{
    OfflineManager, OfflineManagerEvent, OfflineSnapshot, OfflineSyncOutcome, OfflineSyncReport,
};
pub use offline_mode::{OfflineMode, OfflineModeEvent, OfflineModeState};
pub use offline_settings::{OfflineQuality, OfflineSettings};
pub use offline_storage::{MoveProgress, MoveResult, OfflineStorage, RootProblem, StorageIoError};
pub use offline_store::{
    FileState, FinishedFile, NeededSong, OfflineFile, OfflineFileCounts, OfflineLyrics, OfflinePin,
    OfflineStore, PinKind, RemoteState, ServerFileInfo,
};
#[cfg(feature = "reqwest-downloader")]
pub use reqwest_downloader::ReqwestDownloader;
#[cfg(feature = "reqwest-downloader")]
pub use runtime::TokioRuntime;
pub use runtime::{AsyncRuntime, BoxFuture, Clock, LibraryHandle, system_clock, system_now_ms};
pub use write_queue::{Play, WriteQueue, WriteQueueEvent};
pub use write_queue_store::{WriteCounts, WriteKind, WriteQueueStore, WriteRow};
