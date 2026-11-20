// SPDX-License-Identifier: GPL-3.0-or-later
//! The library cache behind a lock. A job runs on a blocking thread of the runtime, so a database call never stops a task.

use std::sync::{Arc, Mutex, MutexGuard};

use araeplay_store::{LibraryStore, StoreResult};

use crate::types::{CoreError, ErrorCode};

pub(crate) struct LibraryDb {
    store: Arc<Mutex<LibraryStore>>,
}

impl LibraryDb {
    pub(crate) fn new(store: LibraryStore) -> Self {
        Self {
            store: Arc::new(Mutex::new(store)),
        }
    }

    /// Run a job on a blocking thread. The jobs of one task run in the order of the calls.
    pub(crate) async fn run<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut LibraryStore) -> StoreResult<R> + Send + 'static,
    ) -> Result<R, CoreError> {
        let store = Arc::clone(&self.store);
        tokio::task::spawn_blocking(move || job(&mut lock(&store)))
            .await
            .map_err(|error| CoreError::new(ErrorCode::TaskFailed, error.to_string()))?
            .map_err(storage_error)
    }

    /// Run a short job on the calling thread. Only for one indexed read, where the order against later commands matters.
    pub(crate) fn run_now<R>(
        &self,
        job: impl FnOnce(&mut LibraryStore) -> StoreResult<R>,
    ) -> Result<R, CoreError> {
        job(&mut lock(&self.store)).map_err(storage_error)
    }
}

fn lock(store: &Mutex<LibraryStore>) -> MutexGuard<'_, LibraryStore> {
    store
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn storage_error(error: araeplay_store::StoreError) -> CoreError {
    CoreError::new(
        ErrorCode::Api(araeplay_types::ErrorKind::Storage),
        error.to_string(),
    )
}
