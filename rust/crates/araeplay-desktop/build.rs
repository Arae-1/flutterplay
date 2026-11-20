use cxx_qt_build::CxxQtBuilder;
use std::path::PathBuf;

fn main() {
    // The bridge includes headers of the C++ glue (for example "ui/glue/session.h"). They are in the src directory of the repository.
    let source_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../src");
    // The headers of the glue use Qt Network and Qt Sql.
    let mut builder = CxxQtBuilder::new()
        .qt_module("Network")
        .qt_module("Sql")
        .qt_module("Quick")
        .file("src/play_history_model.rs")
        .file("src/spike.rs");
    // SAFETY: the closure only adds an include directory to the compiler call.
    builder = unsafe {
        builder.cc_builder(move |cc| {
            cc.include(&source_root).flag("-std=c++20");
        })
    };
    builder.build();
}
