// SPDX-License-Identifier: GPL-3.0-or-later
//! Injected storage locations for core data, cache, configuration, and downloads.

/// Supplies platform directory paths or content URIs to the core.
pub trait Paths: Send + Sync {
    fn data_dir(&self) -> String;
    fn cache_dir(&self) -> String;
    fn config_dir(&self) -> String;
    fn download_dir(&self) -> String;
}
