//! The C++ value type `Flutterplay::SortSpec` (QML name `sortSpec`) for the Rust objects: a field name and a direction.
//!
//! The struct is declared once, in C++ (`src/core/library/sortspec.h`, reached through `src/ui/shim/sortspec.h`). This module is its
//! Rust mirror. The layout is the layout of that struct: a QString, then a bool. The asserts in the shim check it.

use cxx::{ExternType, type_id};
use cxx_qt_lib::QString;
use flutterplay_store::SortSpec as StoreSortSpec;

/// A sort order of a list. An empty field gives the default order of the list.
#[repr(C)]
#[derive(Default)]
pub struct SortSpec {
    pub field: QString,
    pub descending: bool,
}

// SAFETY: the C++ struct holds a QString and a bool, and C++ can move it by a copy of the bytes (QString is trivially relocatable).
unsafe impl ExternType for SortSpec {
    type Id = type_id!("Flutterplay::SortSpec");
    type Kind = cxx::kind::Trivial;
}

impl SortSpec {
    /// The order of the store for the same field and direction.
    pub fn to_store(&self) -> StoreSortSpec {
        StoreSortSpec::new(self.field.to_string(), self.descending)
    }
}
