use cxx_qt_build::CxxQtBuilder;

fn main() {
    CxxQtBuilder::new()
        .file("src/crypto.rs")
        .file("src/wire.rs")
        .build();
}
