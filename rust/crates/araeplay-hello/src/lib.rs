//! The smallest crate that C++ calls through cxx and cxx-qt.

// Links the crate that gives all cxx bridges the same build of cxx. See its Cargo.toml.
use araeplay_cxx_unify as _;

use cxx_qt_lib::QString;

#[cxx::bridge(namespace = "araeplay::hello")]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        #[namespace = ""]
        type QString = cxx_qt_lib::QString;
    }

    extern "Rust" {
        /// Return a greeting for `name`.
        fn greeting(name: &QString) -> QString;
    }
}

fn greeting(name: &QString) -> QString {
    QString::from(&format!("Hello, {name}"))
}

#[cfg(test)]
mod tests {
    use super::{QString, greeting};

    #[test]
    fn greeting_has_the_name() {
        assert_eq!(
            greeting(&QString::from("araeplay")).to_string(),
            "Hello, araeplay"
        );
    }
}
