// SPDX-License-Identifier: GPL-3.0-or-later
//! Tokio and reqwest implementation of [`araeplay_platform::Downloader`].

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use araeplay_api::transport::{TRANSFER_TIMEOUT, USER_AGENT};
use araeplay_platform::{
    DownloadEvent, DownloadOutcome, DownloadProgress, DownloadRequest, Downloader,
};
use reqwest::redirect::{Action, Attempt, Policy};
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;

use crate::offline_downloader::{TransferMetadata, TransferMetadataListener};
use crate::offline_error::{OfflineError, OfflineErrorCode};
use crate::offline_storage::{OfflineStorage, StorageIoError, is_disk_full};

const MAX_REDIRECTS: usize = 50;
const MAX_BAD_BODY_BYTES: usize = 64 * 1024;
const MINIMUM_FILE_BYTES: u64 = 1024;
const WRITER_QUEUE_DEPTH: usize = 8;

#[derive(Debug)]
enum RedirectStop {
    TooMany,
    Insecure,
}

impl std::fmt::Display for RedirectStop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::TooMany => "Too many redirects",
            Self::Insecure => "Insecure redirect: the server redirects from https to http",
        })
    }
}

impl std::error::Error for RedirectStop {}

fn redirect_policy(attempt: Attempt<'_>) -> Action {
    if attempt.previous().len() >= MAX_REDIRECTS {
        return attempt.error(RedirectStop::TooMany);
    }
    let downgrade = attempt
        .previous()
        .last()
        .is_some_and(|prev| prev.scheme() == "https")
        && attempt.url().scheme() == "http";
    if downgrade {
        attempt.error(RedirectStop::Insecure)
    } else {
        attempt.follow()
    }
}

fn looks_like_text(content_type: &str) -> bool {
    let lower = content_type.to_ascii_lowercase();
    lower.starts_with("text/")
        || lower.contains("json")
        || lower.contains("xml")
        || lower.contains("html")
}

fn error_message_of(body: &[u8]) -> String {
    if let Ok(val) = serde_json::from_slice::<serde_json::Value>(body)
        && let Some(msg) = val
            .get("subsonic-response")
            .and_then(|r| r.get("error"))
            .and_then(|e| e.get("message"))
            .and_then(|m| m.as_str())
    {
        return msg.chars().take(200).collect();
    }
    let text = String::from_utf8_lossy(body);
    if let Some(pos) = text.find("message=\"") {
        let rest = &text[pos + 9..];
        if let Some(end) = rest.find('"') {
            return rest[..end].chars().take(200).collect();
        }
    }
    String::new()
}

fn parse_content_range(header: &str) -> Option<(u64, u64, u64)> {
    let rest = header.trim().strip_prefix("bytes ")?;
    let (range_part, total_part) = rest.split_once('/')?;
    let (first_str, last_str) = range_part.split_once('-')?;
    let first = first_str.parse::<u64>().ok()?;
    let last = last_str.parse::<u64>().ok()?;
    let total = total_part.parse::<u64>().ok()?;
    Some((first, last, total))
}

fn parse_range_start(headers: &[(String, String)]) -> Option<u64> {
    let value = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("range"))
        .map(|(_, v)| v.as_str())?;
    let rest = value.trim().strip_prefix("bytes=")?;
    let start_str = rest.split('-').next()?;
    start_str.parse::<u64>().ok()
}

type DownloadListener = Arc<dyn Fn(DownloadEvent) + Send + Sync>;

struct ActiveTask {
    cancel_tx: Option<oneshot::Sender<()>>,
}

struct SharedState {
    listener: Option<DownloadListener>,
    metadata_listener: Option<TransferMetadataListener>,
    tasks: HashMap<u64, ActiveTask>,
}

/// File transfer implementation of [`Downloader`] using `reqwest` and `tokio`.
pub struct ReqwestDownloader {
    client: reqwest::Client,
    handle: Handle,
    state: Arc<Mutex<SharedState>>,
}

impl ReqwestDownloader {
    /// Create a downloader executing transfers on `handle`.
    pub fn new(handle: Handle) -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .redirect(Policy::custom(redirect_policy))
            .no_proxy()
            .build()
            .map_err(|err| format!("The HTTP client cannot start: {err}"))?;
        Ok(Self {
            client,
            handle,
            state: Arc::new(Mutex::new(SharedState {
                listener: None,
                metadata_listener: None,
                tasks: HashMap::new(),
            })),
        })
    }

    /// Set a listener invoked with HTTP response header metadata for each transfer.
    pub fn set_metadata_listener(&self, listener: Option<TransferMetadataListener>) {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .metadata_listener = listener;
    }

    fn emit(state: &Arc<Mutex<SharedState>>, event: DownloadEvent) {
        let listener = state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .listener
            .clone();
        if let Some(cb) = listener {
            cb(event);
        }
    }

    fn emit_metadata(state: &Arc<Mutex<SharedState>>, id: u64, meta: TransferMetadata) {
        let listener = state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .metadata_listener
            .clone();
        if let Some(cb) = listener {
            cb(id, meta);
        }
    }
}

impl Downloader for ReqwestDownloader {
    fn enqueue(&self, req: DownloadRequest) {
        let (cancel_tx, cancel_rx) = oneshot::channel();
        {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.tasks.insert(
                req.id,
                ActiveTask {
                    cancel_tx: Some(cancel_tx),
                },
            );
        }
        let client = self.client.clone();
        let state = Arc::clone(&self.state);
        let handle = self.handle.clone();
        self.handle.spawn(async move {
            let outcome = run_transfer(client, handle, Arc::clone(&state), &req, cancel_rx).await;
            let was_present = {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                guard.tasks.remove(&req.id).is_some()
            };
            if was_present {
                ReqwestDownloader::emit(
                    &state,
                    DownloadEvent::Finished {
                        id: req.id,
                        outcome,
                    },
                );
            }
        });
    }

    fn cancel(&self, id: u64) {
        let cancel_tx = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.tasks.get_mut(&id).and_then(|t| t.cancel_tx.take())
        };
        if let Some(tx) = cancel_tx {
            let _ = tx.send(());
        }
    }

    fn set_listener(&self, listener: Option<DownloadListener>) {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .listener = listener;
    }
}

fn failed(error: OfflineError, retryable: bool) -> DownloadOutcome {
    DownloadOutcome::Failed {
        error: error.key(),
        retryable,
    }
}

fn storage_outcome(err: &StorageIoError) -> DownloadOutcome {
    failed(
        OfflineError::with_code(if err.disk_full {
            OfflineErrorCode::DiskFull
        } else {
            OfflineErrorCode::WriteError
        }),
        false,
    )
}

async fn run_transfer(
    client: reqwest::Client,
    handle: Handle,
    state: Arc<Mutex<SharedState>>,
    req: &DownloadRequest,
    mut cancel_rx: oneshot::Receiver<()>,
) -> DownloadOutcome {
    let mut builder = client.get(&req.url).header("User-Agent", USER_AGENT);
    for (name, value) in &req.headers {
        builder = builder.header(name.as_str(), value.as_str());
    }

    let response_res = tokio::select! {
        biased;
        _ = &mut cancel_rx => return DownloadOutcome::Cancelled,
        res = timeout(TRANSFER_TIMEOUT, builder.send()) => res,
    };
    let mut response = match response_res {
        Ok(Ok(resp)) => resp,
        Ok(Err(_)) | Err(_) => {
            return failed(OfflineError::with_code(OfflineErrorCode::Network), true);
        }
    };

    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let last_modified = response
        .headers()
        .get(reqwest::header::LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let content_range_hdr = response
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let content_length = response.content_length();

    let resume_from = parse_range_start(&req.headers);
    let resuming = req.resume && resume_from.is_some();

    if status != 200 && status != 206 {
        ReqwestDownloader::emit_metadata(
            &state,
            req.id,
            TransferMetadata {
                status,
                content_type,
                last_modified,
                expected_bytes: None,
                keep_bytes: 0,
            },
        );
        if resuming && status == 416 {
            return DownloadOutcome::Failed {
                error: "restart-from-zero".to_owned(),
                retryable: true,
            };
        }
        if status >= 400 {
            return failed(
                OfflineError::new(OfflineErrorCode::HttpError, i32::from(status)),
                true,
            );
        }
        return failed(OfflineError::with_code(OfflineErrorCode::Network), true);
    }

    if looks_like_text(&content_type) {
        let mut bad_buf = Vec::new();
        loop {
            if bad_buf.len() >= MAX_BAD_BODY_BYTES {
                break;
            }
            let chunk_res = tokio::select! {
                biased;
                _ = &mut cancel_rx => return DownloadOutcome::Cancelled,
                res = timeout(TRANSFER_TIMEOUT, response.chunk()) => res,
            };
            match chunk_res {
                Ok(Ok(Some(chunk))) => {
                    let take = (MAX_BAD_BODY_BYTES - bad_buf.len()).min(chunk.len());
                    bad_buf.extend_from_slice(&chunk[..take]);
                }
                _ => break,
            }
        }
        let message = error_message_of(&bad_buf);
        let code = if message.is_empty() {
            OfflineErrorCode::RefusedBody
        } else {
            OfflineErrorCode::ServerError
        };
        return failed(OfflineError::with_code(code), true);
    }

    let (keep, expected) = if status == 206 {
        let Some((first, _last, total)) = parse_content_range(&content_range_hdr) else {
            return DownloadOutcome::Failed {
                error: "restart-from-zero".to_owned(),
                retryable: true,
            };
        };
        let Some(expected_from) = resume_from else {
            return DownloadOutcome::Failed {
                error: "restart-from-zero".to_owned(),
                retryable: true,
            };
        };
        if !resuming || first != expected_from || total <= first {
            return DownloadOutcome::Failed {
                error: "restart-from-zero".to_owned(),
                retryable: true,
            };
        }
        (expected_from, Some(total))
    } else {
        (0, if req.resume { content_length } else { None })
    };

    let validator_to_emit = if req.resume {
        last_modified
    } else {
        String::new()
    };
    ReqwestDownloader::emit_metadata(
        &state,
        req.id,
        TransferMetadata {
            status,
            content_type,
            last_modified: validator_to_emit,
            expected_bytes: expected,
            keep_bytes: keep,
        },
    );

    let total_bytes = if status == 200 {
        content_length
    } else {
        expected
    };

    let part_path = OfflineStorage::part_path(&req.destination);
    let part_open = part_path.clone();
    let open_result = handle
        .spawn_blocking(move || -> Result<std::fs::File, StorageIoError> {
            if let Some(parent) = Path::new(&part_open).parent() {
                fs::create_dir_all(parent).map_err(|err| {
                    StorageIoError::from_io(
                        &format!("The folder {} cannot be created", parent.display()),
                        &err,
                    )
                })?;
            }
            let mut file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&part_open)
                .map_err(|err| {
                    StorageIoError::from_io(&format!("The file {part_open} cannot be opened"), &err)
                })?;
            file.set_len(keep).map_err(|err| {
                StorageIoError::from_io(&format!("The file {part_open} cannot be resized"), &err)
            })?;
            file.seek(SeekFrom::Start(keep)).map_err(|err| {
                StorageIoError::from_io(&format!("The file {part_open} cannot be sought"), &err)
            })?;
            Ok(file)
        })
        .await;

    let file = match open_result {
        Ok(Ok(file)) => file,
        Ok(Err(err)) => return storage_outcome(&err),
        Err(_) => return failed(OfflineError::with_code(OfflineErrorCode::WriteError), false),
    };

    let (chunk_tx, mut chunk_rx) = mpsc::channel::<Vec<u8>>(WRITER_QUEUE_DEPTH);
    let part_write = part_path.clone();
    let writer_handle = handle.spawn_blocking(move || -> Result<(), StorageIoError> {
        let mut file = file;
        while let Some(bytes) = chunk_rx.blocking_recv() {
            file.write_all(&bytes).map_err(|err| {
                StorageIoError::from_io(&format!("The file {part_write} cannot be written"), &err)
            })?;
        }
        file.flush().map_err(|err| {
            StorageIoError::from_io(&format!("The file {part_write} cannot be flushed"), &err)
        })?;
        Ok(())
    });

    let mut received = keep;
    let mut stream_error: Option<DownloadOutcome> = None;

    loop {
        let chunk_res = tokio::select! {
            biased;
            _ = &mut cancel_rx => {
                stream_error = Some(DownloadOutcome::Cancelled);
                break;
            }
            res = timeout(TRANSFER_TIMEOUT, response.chunk()) => res,
        };
        match chunk_res {
            Ok(Ok(Some(chunk))) => {
                if chunk.is_empty() {
                    continue;
                }
                let len = chunk.len() as u64;
                let send_res = tokio::select! {
                    biased;
                    _ = &mut cancel_rx => {
                        stream_error = Some(DownloadOutcome::Cancelled);
                        break;
                    }
                    res = chunk_tx.send(chunk.to_vec()) => res,
                };
                if send_res.is_err() {
                    break;
                }
                received += len;
                ReqwestDownloader::emit(
                    &state,
                    DownloadEvent::Progress(DownloadProgress {
                        id: req.id,
                        received_bytes: received,
                        total_bytes,
                    }),
                );
            }
            Ok(Ok(None)) => break,
            Ok(Err(_)) | Err(_) => {
                stream_error = Some(failed(
                    OfflineError::with_code(OfflineErrorCode::Network),
                    true,
                ));
                break;
            }
        }
    }

    drop(chunk_tx);
    let write_outcome = writer_handle.await;

    if let Some(outcome) = stream_error {
        return outcome;
    }

    match write_outcome {
        Ok(Ok(())) => {}
        Ok(Err(err)) => return storage_outcome(&err),
        Err(_) => return failed(OfflineError::with_code(OfflineErrorCode::WriteError), false),
    }

    if received < MINIMUM_FILE_BYTES {
        return failed(OfflineError::with_code(OfflineErrorCode::TooSmall), true);
    }
    if let Some(exp) = expected
        && received != exp
    {
        return failed(OfflineError::with_code(OfflineErrorCode::Truncated), true);
    }

    let final_dest = req.destination.clone();
    let part_commit = part_path.clone();
    let commit_result = handle
        .spawn_blocking(move || commit_part(&part_commit, &final_dest, received as i64))
        .await;
    match commit_result {
        Ok(Ok(())) => DownloadOutcome::Completed { bytes: received },
        Ok(Err(err)) => storage_outcome(&err),
        Err(_) => failed(OfflineError::with_code(OfflineErrorCode::WriteError), false),
    }
}

fn commit_part(part: &str, final_path: &str, expected_size: i64) -> Result<(), StorageIoError> {
    let storage = OfflineStorage::new("", "");
    storage
        .commit(part, final_path, expected_size)
        .map_err(|err| {
            let disk_full =
                err.disk_full || fs::metadata(part).err().as_ref().is_some_and(is_disk_full);
            StorageIoError {
                disk_full,
                message: err.message,
            }
        })
}
