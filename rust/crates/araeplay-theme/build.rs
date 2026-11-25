// Only the cxx bridge needs a build step. Without the feature `cxx`, the crate has no build step.
#[cfg(feature = "cxx")]
fn main() {
    cxx_qt_build::CxxQtBuilder::new()
        .file("src/bridge.rs")
        .build();
}

#[cfg(not(feature = "cxx"))]
fn main() {}
