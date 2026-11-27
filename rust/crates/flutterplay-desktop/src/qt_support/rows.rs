//! The `RowsHost` of a cxx-qt list model.
//!
//! The model declares the calls of `QAbstractItemModel` in its bridge (`begin_insert_rows`, `end_insert_rows`, `begin_remove_rows`,
//! `end_remove_rows`, `begin_move_rows`, `end_move_rows`, `begin_reset_model`, `end_reset_model`, `index`, `data_changed`).
//! The macro `rows_host!` then makes a host type for the model. `apply_diff` of `flutterplay_desktop_logic::rows` works on the host.

/// Make `$host`, a wrapper of `Pin<&mut $object>` that is a `RowsHost<$row>`. The rows are the field `$field` of the Rust struct of the model.
/// The bridge of the model has to declare the inherited calls with the names of the list above.
macro_rules! rows_host {
    ($host:ident, $object:ty, $row:ty, $field:ident) => {
        pub struct $host<'a>(pub ::std::pin::Pin<&'a mut $object>);

        impl ::flutterplay_desktop_logic::rows::RowsHost<$row> for $host<'_> {
            fn rows(&self) -> &::flutterplay_desktop_logic::rows::RowsModel<$row> {
                &::cxx_qt::CxxQtType::rust(&*self.0).$field
            }

            fn rows_mut(&mut self) -> &mut ::flutterplay_desktop_logic::rows::RowsModel<$row> {
                &mut ::cxx_qt::CxxQtType::rust_mut(self.0.as_mut())
                    .get_mut()
                    .$field
            }

            fn begin_reset_model(&mut self) {
                self.0.as_mut().begin_reset_model();
            }

            fn end_reset_model(&mut self) {
                self.0.as_mut().end_reset_model();
            }

            fn begin_insert_rows(&mut self, first: usize, last: usize) {
                // SAFETY: `apply_diff` calls `end_insert_rows` after the change of the rows.
                unsafe {
                    self.0.as_mut().begin_insert_rows(
                        &::cxx_qt_lib::QModelIndex::default(),
                        first as i32,
                        last as i32,
                    );
                }
            }

            fn end_insert_rows(&mut self) {
                // SAFETY: `begin_insert_rows` came before.
                unsafe { self.0.as_mut().end_insert_rows() };
            }

            fn begin_remove_rows(&mut self, first: usize, last: usize) {
                // SAFETY: `apply_diff` calls `end_remove_rows` after the change of the rows.
                unsafe {
                    self.0.as_mut().begin_remove_rows(
                        &::cxx_qt_lib::QModelIndex::default(),
                        first as i32,
                        last as i32,
                    );
                }
            }

            fn end_remove_rows(&mut self) {
                // SAFETY: `begin_remove_rows` came before.
                unsafe { self.0.as_mut().end_remove_rows() };
            }

            fn begin_move_rows(&mut self, first: usize, last: usize, destination: usize) -> bool {
                let none = ::cxx_qt_lib::QModelIndex::default();
                // SAFETY: `apply_diff` calls `end_move_rows` after the change of the rows when this call returns true.
                unsafe {
                    self.0.as_mut().begin_move_rows(
                        &none,
                        first as i32,
                        last as i32,
                        &none,
                        destination as i32,
                    )
                }
            }

            fn end_move_rows(&mut self) {
                // SAFETY: `begin_move_rows` came before and returned true.
                unsafe { self.0.as_mut().end_move_rows() };
            }

            fn rows_changed(&mut self, first: usize, last: usize) {
                let none = ::cxx_qt_lib::QModelIndex::default();
                let top = self.0.as_ref().index(first as i32, 0, &none);
                let bottom = self.0.as_ref().index(last as i32, 0, &none);
                self.0
                    .as_mut()
                    .data_changed(&top, &bottom, &::cxx_qt_lib::QList::<i32>::default());
            }
        }
    };
}

pub(crate) use rows_host;
