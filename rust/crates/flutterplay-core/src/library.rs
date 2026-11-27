// SPDX-License-Identifier: GPL-3.0-or-later
//! The library cache. One thread owns the one connection. The sync, the queries, and the write queue use the same jobs queue.

use std::sync::Arc;

use flutterplay_offline::LibraryHandle;
use flutterplay_store::{LibraryStore, StoreResult};

use crate::types::{CoreError, ErrorCode};

pub(crate) struct LibraryDb {
    handle: Arc<LibraryHandle>,
}

impl LibraryDb {
    pub(crate) fn new(store: LibraryStore) -> Self {
        Self {
            handle: Arc::new(LibraryHandle::new(store)),
        }
    }

    /// The handle for the write queue. It runs its jobs on the same thread.
    pub(crate) fn handle(&self) -> Arc<LibraryHandle> {
        Arc::clone(&self.handle)
    }

    /// Run a job on the thread of the store. The jobs run in the order of the calls.
    pub(crate) async fn run<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut LibraryStore) -> StoreResult<R> + Send + 'static,
    ) -> Result<R, CoreError> {
        self.handle
            .run(job)
            .await
            .ok_or_else(task_failed)?
            .map_err(storage_error)
    }

    /// Run a short job and wait for it on the calling thread. Use it only for one indexed read, when the order against later commands matters.
    pub(crate) fn run_now<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut LibraryStore) -> StoreResult<R> + Send + 'static,
    ) -> Result<R, CoreError> {
        self.handle
            .run_blocking(job)
            .ok_or_else(task_failed)?
            .map_err(storage_error)
    }
}

fn task_failed() -> CoreError {
    CoreError::new(ErrorCode::TaskFailed, "The library thread has ended.")
}

pub(crate) fn storage_error(error: flutterplay_store::StoreError) -> CoreError {
    CoreError::new(
        ErrorCode::Api(flutterplay_types::ErrorKind::Storage),
        error.to_string(),
    )
}
