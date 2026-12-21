//! The cover art for the image provider `image://cover/`. The rules of the cover cache (the offline file first, then the cache, then the
//! server) are in the core (`Core::cover_art`). The decoding and the scaling of the image need `QImage`, so they stay in the C++ shim
//! (`src/ui/shim/coverprovider.{h,cpp}`). The shim calls these functions on a thread of its own: they wait for the answer of the core.

use std::future::Future;
use std::sync::OnceLock;

use crate::runtime;

#[cxx_qt::bridge]
mod ffi {
    #[namespace = "Flutterplay::Cover"]
    extern "Rust" {
        /// The bytes of the image of a cover at a size (0 for the original size). With `use_offline_file` the offline file is read
        /// first. Empty when the cover has no image. Blocks until the core answers: do not call it on the GUI thread.
        fn cover_art_bytes(cover_art_id: &str, size: i32, use_offline_file: bool) -> Vec<u8>;
        /// The path of the offline file of a cover. Empty when the offline cache holds no file for it.
        fn cover_offline_path(cover_art_id: &str) -> String;
    }
}

/// Shared fallback single-thread runtime used only when the core runtime handle is unavailable.
fn fallback_runtime() -> Option<&'static tokio::runtime::Runtime> {
    static FALLBACK: OnceLock<Option<tokio::runtime::Runtime>> = OnceLock::new();
    FALLBACK
        .get_or_init(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .build()
                .ok()
        })
        .as_ref()
}

fn block_on_core<F: Future>(future: F) -> Option<F::Output> {
    if let Some(handle) = runtime::core_handle() {
        Some(handle.block_on(future))
    } else {
        fallback_runtime().map(|rt| rt.block_on(future))
    }
}

fn cover_art_bytes(cover_art_id: &str, size: i32, use_offline_file: bool) -> Vec<u8> {
    let Some(core) = runtime::core() else {
        return Vec::new();
    };
    let Some(result) = block_on_core(core.cover_art(cover_art_id.to_string(), size, use_offline_file)) else {
        return Vec::new();
    };
    match result {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("flutterplay_desktop: the cover {cover_art_id} cannot be read: {error}");
            Vec::new()
        }
    }
}

fn cover_offline_path(cover_art_id: &str) -> String {
    let Some(core) = runtime::core() else {
        return String::new();
    };
    match block_on_core(core.cover_art_offline_file(cover_art_id.to_string())) {
        Some(path) => path.unwrap_or_default(),
        None => String::new(),
    }
}
