// SPDX-License-Identifier: GPL-3.0-or-later
//! Platform file download trait and plain types.

use std::sync::Arc;

/// Request to transfer one file to a destination path or URI.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DownloadRequest {
    pub id: u64,
    pub url: String,
    pub destination: String,
    pub headers: Vec<(String, String)>,
    pub resume: bool,
    pub expected_bytes: Option<u64>,
}

/// Byte progress of one active transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DownloadProgress {
    pub id: u64,
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
}

/// Final result of one transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadOutcome {
    Completed { bytes: u64 },
    Failed { error: String, retryable: bool },
    Cancelled,
}

/// Event emitted by a downloader implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadEvent {
    Progress(DownloadProgress),
    Finished { id: u64, outcome: DownloadOutcome },
}

/// Queues and cancels file transfers on the platform.
pub trait Downloader: Send + Sync {
    fn enqueue(&self, req: DownloadRequest);
    fn cancel(&self, id: u64);
    fn set_listener(&self, listener: Option<Arc<dyn Fn(DownloadEvent) + Send + Sync>>);
}
