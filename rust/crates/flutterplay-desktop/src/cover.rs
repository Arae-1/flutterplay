//! The cover art for the image provider `image://cover/`. The rules of the cover cache (the offline file first, then the cache, then the
//! server) are in the core (`Core::cover_art`). The decoding and the scaling of the image need `QImage`, so they stay in the C++ shim
//! (`src/ui/shim/coverprovider.{h,cpp}`). The shim calls these functions on a thread of its own: they wait for the answer of the core.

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

/// A single-thread runtime that waits for one call of the core.
fn waiter() -> Option<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .ok()
}

fn cover_art_bytes(cover_art_id: &str, size: i32, use_offline_file: bool) -> Vec<u8> {
    let (Some(core), Some(waiter)) = (runtime::core(), waiter()) else {
        return Vec::new();
    };
    match waiter.block_on(core.cover_art(cover_art_id.to_string(), size, use_offline_file)) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("flutterplay_desktop: the cover {cover_art_id} cannot be read: {error}");
            Vec::new()
        }
    }
}

fn cover_offline_path(cover_art_id: &str) -> String {
    let (Some(core), Some(waiter)) = (runtime::core(), waiter()) else {
        return String::new();
    };
    waiter
        .block_on(core.cover_art_offline_file(cover_art_id.to_string()))
        .unwrap_or_default()
}
