use cxx_qt_build::CxxQtBuilder;
use std::path::PathBuf;

fn main() {
    // The bridge includes headers of the C++ shim (for example "ui/shim/backendparts.h"). They are in the src directory of the repository.
    let source_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../src");
    // The bridge uses Qt Gui (QWindow, QColor) and Qt Quick (QQuickItem, QSGNode).
    let mut builder = CxxQtBuilder::new()
        .qt_module("Gui")
        .qt_module("Quick")
        .file("src/annotations.rs")
        .file("src/playlists.rs")
        .file("src/bookmarks.rs")
        .file("src/radio.rs")
        .file("src/scrobbler.rs")
        .file("src/lyrics.rs")
        .file("src/mpris_link.rs")
        .file("src/http_api_link.rs")
        .file("src/notifier.rs")
        .file("src/tray.rs")
        .file("src/global_shortcuts.rs")
        .file("src/offline.rs")
        .file("src/offline_text.rs")
        .file("src/dynamic_theme.rs")
        .file("src/group_browser.rs")
        .file("src/group_members_model.rs")
        .file("src/group_queue_model.rs")
        .file("src/group_suggestions_model.rs")
        .file("src/group_notifier.rs")
        .file("src/group_playback.rs")
        .file("src/group_text.rs")
        .file("src/sleep_timer.rs")
        .file("src/discord.rs")
        .file("src/visualiser.rs")
        .file("src/visualiser_geometry.rs")
        .file("src/visualiser_item.rs")
        .file("src/app_entry.rs")
        .file("src/app_settings.rs")
        .file("src/app_shortcuts.rs")
        .file("src/backend.rs")
        .file("src/library_model.rs")
        .file("src/home_album_list.rs")
        .file("src/artist_info_source.rs")
        .file("src/search.rs")
        .file("src/listening_stats.rs")
        .file("src/cover.rs")
        .file("src/play_history_core.rs")
        .file("src/equalizer.rs")
        .file("src/replay_gain.rs")
        .file("src/song_links.rs")
        .file("src/queue_schedule.rs")
        .file("src/queue_sharing.rs")
        .file("src/sort_options.rs")
        .file("src/stream_format.rs")
        .file("src/playback_modes.rs")
        .file("src/play_queue_model.rs")
        .file("src/playback_controller.rs")
        .file("src/playback.rs");
    if std::env::var_os("CARGO_FEATURE_TEST_HOOKS").is_some() {
        builder = builder
            .file("src/visualiser_cost.rs")
            .file("src/probe.rs")
            .file("src/testing.rs");
    }
    builder = builder
        .cpp_file(source_root.join("ui/shim/backendparts.cpp"))
        .cpp_file(source_root.join("ui/shim/playbackparts.cpp"))
        .cpp_file(source_root.join("ui/shim/groupparts.cpp"))
        .cpp_file(source_root.join("ui/shim/groupmeta.cpp"))
        .cpp_file(source_root.join("ui/shim/lyricsparts.cpp"))
        .cpp_file(source_root.join("ui/shim/dynamictheme.cpp"))
        .cpp_file(source_root.join("ui/shim/offlineparts.cpp"))
        .cpp_file(source_root.join("ui/shim/groupsynclog.cpp"))
        .cpp_file(source_root.join("ui/shim/sortoptions.h"))
        .cpp_file(source_root.join("ui/shim/sortoptions.cpp"))
        .cpp_file(source_root.join("ui/shim/coverprovider.h"))
        .cpp_file(source_root.join("ui/shim/coverprovider.cpp"))
        .cpp_file(source_root.join("ui/shim/traywindow.cpp"))
        .cpp_file(source_root.join("ui/shim/trianglenode.cpp"));
    println!("cargo:rerun-if-changed=../../../src/ui/shim");
    // SAFETY: the closure only adds an include directory to the compiler call.
    builder = unsafe {
        builder.cc_builder(move |cc| {
            cc.include(&source_root).flag("-std=c++20");
        })
    };
    builder.build();
}
