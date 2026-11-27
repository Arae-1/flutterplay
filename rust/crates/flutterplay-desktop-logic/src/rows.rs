//! The rows of a list model and the rules that tell Qt about a change.
//!
//! A Qt model has to call `beginInsertRows` before it changes the rows and `endInsertRows` after it. This module has the order and
//! the arguments of these calls in one place. A cxx-qt model gives the calls through the trait `RowsHost`. The function `apply_diff`
//! then applies one `ListDiff` of the core. The module has no Qt type, so `cargo test` checks the order of the calls.

use flutterplay_core::ListDiff;

/// The rows of a model.
#[derive(Debug, Clone, PartialEq)]
pub struct RowsModel<T> {
    pub(crate) items: Vec<T>,
}

impl<T> Default for RowsModel<T> {
    fn default() -> Self {
        Self { items: Vec::new() }
    }
}

impl<T> RowsModel<T> {
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn get(&self, row: usize) -> Option<&T> {
        self.items.get(row)
    }

    /// The row of a Qt index. `None` for a negative number or a number outside the list.
    pub fn get_signed(&self, row: i32) -> Option<&T> {
        usize::try_from(row)
            .ok()
            .and_then(|row| self.items.get(row))
    }

    pub fn as_slice(&self) -> &[T] {
        &self.items
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.items.iter()
    }
}

/// A Qt model that holds a `RowsModel`. The calls of `begin_` and `end_` are the calls of `QAbstractItemModel` for the top level.
/// Rows are numbers from 0. `last` is the last row of a range, as in Qt.
pub trait RowsHost<T> {
    fn rows(&self) -> &RowsModel<T>;
    fn rows_mut(&mut self) -> &mut RowsModel<T>;
    fn begin_reset_model(&mut self);
    fn end_reset_model(&mut self);
    fn begin_insert_rows(&mut self, first: usize, last: usize);
    fn end_insert_rows(&mut self);
    fn begin_remove_rows(&mut self, first: usize, last: usize);
    fn end_remove_rows(&mut self);
    /// `destination` is the row before which the rows go, counted before the move. Returns false when Qt refuses the move.
    fn begin_move_rows(&mut self, first: usize, last: usize, destination: usize) -> bool;
    fn end_move_rows(&mut self);
    /// The data of the rows `first` to `last` changed (`dataChanged` for all roles).
    fn rows_changed(&mut self, first: usize, last: usize);
}

/// Apply one change of the core to the rows. A change that does not fit the rows does nothing, as `ListDiff::apply` does.
pub fn apply_diff<T, H: RowsHost<T>>(host: &mut H, diff: ListDiff<T>) {
    let len = host.rows().len();
    match diff {
        ListDiff::Reset(items) => {
            host.begin_reset_model();
            host.rows_mut().items = items;
            host.end_reset_model();
        }
        ListDiff::Insert { at, items } if at <= len && !items.is_empty() => {
            host.begin_insert_rows(at, at + items.len() - 1);
            host.rows_mut().items.splice(at..at, items);
            host.end_insert_rows();
        }
        ListDiff::Remove { at, count } if count > 0 && at + count <= len => {
            host.begin_remove_rows(at, at + count - 1);
            host.rows_mut().items.drain(at..at + count);
            host.end_remove_rows();
        }
        // `to` is the row of the first moved row after the move (the rule of `QList::move`).
        ListDiff::Move { from, to, count }
            if count > 0 && from != to && from + count <= len && to + count <= len =>
        {
            // Qt wants the row before which the rows go, counted before the move.
            let destination = if to > from { to + count } else { to };
            if host.begin_move_rows(from, from + count - 1, destination) {
                let items = &mut host.rows_mut().items;
                let moved: Vec<T> = items.drain(from..from + count).collect();
                items.splice(to..to, moved);
                host.end_move_rows();
            }
        }
        ListDiff::Change { at, item } if at < len => {
            host.rows_mut().items[at] = item;
            host.rows_changed(at, at);
        }
        _ => {}
    }
}

/// Replace the data of all rows by the data of a list of the same length, and tell Qt with one `dataChanged` for the whole range.
/// Nothing happens for another length or for an empty list.
pub fn refresh_all<T, H: RowsHost<T>>(host: &mut H, items: Vec<T>) {
    let len = host.rows().len();
    if len == 0 || items.len() != len {
        return;
    }
    host.rows_mut().items = items;
    host.rows_changed(0, len - 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A host that writes each call to a log and checks the rules of Qt: the rows change between begin and end, and a range is valid.
    #[derive(Default)]
    struct Recorder {
        rows: RowsModel<i32>,
        log: Vec<String>,
        open: Option<&'static str>,
        len_at_begin: usize,
        refuse_moves: bool,
    }

    impl Recorder {
        fn with(items: Vec<i32>) -> Self {
            Self {
                rows: RowsModel { items },
                ..Self::default()
            }
        }

        fn begin(&mut self, kind: &'static str, text: String) {
            assert!(
                self.open.is_none(),
                "a call of begin inside a call of begin"
            );
            self.open = Some(kind);
            self.len_at_begin = self.rows.len();
            self.log.push(text);
        }

        fn end(&mut self, kind: &'static str) {
            assert_eq!(self.open.take(), Some(kind), "end without begin");
            self.log.push(format!("end {kind}"));
        }
    }

    impl RowsHost<i32> for Recorder {
        fn rows(&self) -> &RowsModel<i32> {
            &self.rows
        }
        fn rows_mut(&mut self) -> &mut RowsModel<i32> {
            &mut self.rows
        }
        fn begin_reset_model(&mut self) {
            self.begin("reset", "begin reset".into());
        }
        fn end_reset_model(&mut self) {
            self.assert_open("reset");
            self.open = None;
            self.log.push("end reset".into());
        }
        fn begin_insert_rows(&mut self, first: usize, last: usize) {
            assert!(first <= last && first <= self.rows.len());
            self.begin("insert", format!("begin insert {first}..{last}"));
        }
        fn end_insert_rows(&mut self) {
            assert!(self.rows.len() > self.len_at_begin);
            self.end("insert");
        }
        fn begin_remove_rows(&mut self, first: usize, last: usize) {
            assert!(first <= last && last < self.rows.len());
            self.begin("remove", format!("begin remove {first}..{last}"));
        }
        fn end_remove_rows(&mut self) {
            assert!(self.rows.len() < self.len_at_begin);
            self.end("remove");
        }
        fn begin_move_rows(&mut self, first: usize, last: usize, destination: usize) -> bool {
            assert!(last < self.rows.len() && destination <= self.rows.len());
            assert!(destination < first || destination > last + 1);
            if self.refuse_moves {
                return false;
            }
            self.begin(
                "move",
                format!("begin move {first}..{last} to {destination}"),
            );
            true
        }
        fn end_move_rows(&mut self) {
            assert_eq!(self.rows.len(), self.len_at_begin);
            self.end("move");
        }
        fn rows_changed(&mut self, first: usize, last: usize) {
            assert!(self.open.is_none() && last < self.rows.len());
            self.log.push(format!("changed {first}..{last}"));
        }
    }

    impl Recorder {
        fn assert_open(&self, kind: &str) {
            assert_eq!(self.open, Some(kind));
        }
    }

    fn items(host: &Recorder) -> Vec<i32> {
        host.rows.as_slice().to_vec()
    }

    #[test]
    fn an_insert_tells_qt_before_and_after_the_change() {
        let mut host = Recorder::with(vec![1, 2, 3]);
        apply_diff(
            &mut host,
            ListDiff::Insert {
                at: 1,
                items: vec![8, 9],
            },
        );
        assert_eq!(items(&host), [1, 8, 9, 2, 3]);
        assert_eq!(host.log, ["begin insert 1..2", "end insert"]);
    }

    #[test]
    fn an_insert_at_the_end_is_allowed_and_after_the_end_is_not() {
        let mut host = Recorder::with(vec![1]);
        apply_diff(
            &mut host,
            ListDiff::Insert {
                at: 1,
                items: vec![2],
            },
        );
        apply_diff(
            &mut host,
            ListDiff::Insert {
                at: 5,
                items: vec![3],
            },
        );
        apply_diff(
            &mut host,
            ListDiff::Insert {
                at: 0,
                items: vec![],
            },
        );
        assert_eq!(items(&host), [1, 2]);
        assert_eq!(host.log.len(), 2);
    }

    #[test]
    fn a_remove_gives_the_first_and_the_last_row() {
        let mut host = Recorder::with(vec![1, 2, 3, 4]);
        apply_diff(&mut host, ListDiff::Remove { at: 1, count: 2 });
        assert_eq!(items(&host), [1, 4]);
        assert_eq!(host.log, ["begin remove 1..2", "end remove"]);
    }

    #[test]
    fn a_move_down_gives_the_row_after_the_end_of_the_target() {
        let mut host = Recorder::with(vec![1, 2, 3, 4, 5]);
        apply_diff(
            &mut host,
            ListDiff::Move {
                from: 0,
                to: 3,
                count: 2,
            },
        );
        assert_eq!(items(&host), [3, 4, 5, 1, 2]);
        assert_eq!(host.log, ["begin move 0..1 to 5", "end move"]);
    }

    #[test]
    fn a_move_up_gives_the_final_row() {
        let mut host = Recorder::with(vec![1, 2, 3, 4, 5]);
        apply_diff(
            &mut host,
            ListDiff::Move {
                from: 3,
                to: 1,
                count: 1,
            },
        );
        assert_eq!(items(&host), [1, 4, 2, 3, 5]);
        assert_eq!(host.log, ["begin move 3..3 to 1", "end move"]);
    }

    #[test]
    fn the_moves_give_the_same_rows_as_the_core_rule() {
        for from in 0..5usize {
            for to in 0..5usize {
                for count in 1..=2usize {
                    let mut expected: Vec<i32> = (0..5).collect();
                    let mut host = Recorder::with(expected.clone());
                    apply_diff(&mut host, ListDiff::Move { from, to, count });
                    if from + count <= 5 && to + count <= 5 {
                        ListDiff::Move { from, to, count }.apply(&mut expected);
                    }
                    assert_eq!(items(&host), expected, "{from} {to} {count}");
                }
            }
        }
    }

    #[test]
    fn a_refused_move_leaves_the_rows() {
        let mut host = Recorder::with(vec![1, 2, 3]);
        host.refuse_moves = true;
        apply_diff(
            &mut host,
            ListDiff::Move {
                from: 0,
                to: 2,
                count: 1,
            },
        );
        assert_eq!(items(&host), [1, 2, 3]);
        assert!(host.log.is_empty());
    }

    #[test]
    fn a_change_and_a_reset_tell_qt() {
        let mut host = Recorder::with(vec![1, 2]);
        apply_diff(&mut host, ListDiff::Change { at: 1, item: 7 });
        apply_diff(&mut host, ListDiff::Change { at: 2, item: 7 });
        apply_diff(&mut host, ListDiff::Reset(vec![4]));
        assert_eq!(items(&host), [4]);
        assert_eq!(host.log, ["changed 1..1", "begin reset", "end reset"]);
    }

    #[test]
    fn a_change_that_does_not_fit_does_nothing() {
        let mut host = Recorder::with(vec![1, 2]);
        apply_diff(&mut host, ListDiff::Remove { at: 1, count: 2 });
        apply_diff(&mut host, ListDiff::Remove { at: 0, count: 0 });
        apply_diff(
            &mut host,
            ListDiff::Move {
                from: 0,
                to: 0,
                count: 1,
            },
        );
        assert_eq!(items(&host), [1, 2]);
        assert!(host.log.is_empty());
    }

    #[test]
    fn refresh_all_sends_one_signal_for_the_whole_range() {
        let mut host = Recorder::with(vec![1, 2, 3]);
        refresh_all(&mut host, vec![4, 5, 6]);
        refresh_all(&mut host, vec![7]);
        assert_eq!(items(&host), [4, 5, 6]);
        assert_eq!(host.log, ["changed 0..2"]);
    }
}
