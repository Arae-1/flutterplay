//! Objects for the test `tst_rustprobe` (`src/ui/autotests`). The product does not register them for QML.
//!
//! They prove the helpers of `qt_support` with the real Qt: a list model that applies `ListDiff` values (`ProbeRows`), and two objects
//! that have an enum with the same name (`ProbeAlpha`, `ProbeBeta`). The probe feeds them through the real pump and dispatcher.

use std::pin::Pin;
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{
    QByteArray, QHash, QHashPair_i32_QByteArray, QList, QModelIndex, QString, QVariant,
};
use flutterplay_core::{ListDiff, Notice, NoticeCode, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::fields::SONG_ROLES;
use flutterplay_desktop_logic::rows::{RowsModel, apply_diff};
use flutterplay_desktop_logic::runtime::{Pump, UpdateSource};
use flutterplay_queue::QueueEntry;
use flutterplay_types::{Album, Artist, Song};

use crate::qt_support::dispatcher::{global, subscribe};
use crate::qt_support::rows::rows_host;
use crate::qt_support::variant::{VariantMap, album_map, artist_map, field_variant, song_map};

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qbytearray.h");
        type QByteArray = cxx_qt_lib::QByteArray;
        include!("cxx-qt-lib/qhash_i32_QByteArray.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/core/qlist/qlist_i32.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        include!("cxx-qt-lib/core/qlist/qlist_QString.h");
        type QList_QString = cxx_qt_lib::QList<cxx_qt_lib::QString>;
        include!("cxx-qt-lib/core/qmap/qmap_QString_QVariant.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
    }

    // The names of the enums are unique in C++ (see `qt_support`). The shim classes of the test give QML the bare name "State".
    #[qenum(ProbeAlpha)]
    enum ProbeAlphaState {
        Idle,
        Busy,
        Done,
    }

    #[qenum(ProbeBeta)]
    enum ProbeBetaState {
        Idle,
        Running,
        Failed,
        Done,
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay"]
        #[base = QAbstractListModel]
        #[qproperty(i32, count, READ, NOTIFY = count_changed)]
        type ProbeRows = super::ProbeRowsRust;

        #[qsignal]
        fn count_changed(self: Pin<&mut ProbeRows>);

        /// Send a list change of the core through the real pump and dispatcher.
        #[qinvokable]
        fn post_insert(self: &ProbeRows, at: i32, count: i32);
        #[qinvokable]
        fn post_remove(self: &ProbeRows, at: i32, count: i32);
        #[qinvokable]
        fn post_move(self: &ProbeRows, from: i32, to: i32, count: i32);
        #[qinvokable]
        fn post_change(self: &ProbeRows, at: i32);
        #[qinvokable]
        fn post_reset(self: &ProbeRows, count: i32);
        /// The titles of all rows, in the order of the rows.
        #[qinvokable]
        fn titles(self: &ProbeRows) -> QList_QString;
        /// The map of a default song (kind 0), album (1), or artist (2).
        #[qinvokable]
        fn sample_map(self: &ProbeRows, kind: i32) -> QMap_QString_QVariant;

        #[cxx_override]
        fn data(self: &ProbeRows, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        fn row_count(self: &ProbeRows, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn role_names(self: &ProbeRows) -> QHash_i32_QByteArray;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        fn begin_reset_model(self: Pin<&mut ProbeRows>);
        #[inherit]
        fn end_reset_model(self: Pin<&mut ProbeRows>);
        #[inherit]
        fn index(self: &ProbeRows, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;
        #[inherit]
        #[qsignal]
        fn data_changed(
            self: Pin<&mut ProbeRows>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );
        #[inherit]
        unsafe fn begin_insert_rows(
            self: Pin<&mut ProbeRows>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_insert_rows(self: Pin<&mut ProbeRows>);
        #[inherit]
        unsafe fn begin_remove_rows(
            self: Pin<&mut ProbeRows>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_remove_rows(self: Pin<&mut ProbeRows>);
        #[inherit]
        unsafe fn begin_move_rows(
            self: Pin<&mut ProbeRows>,
            source_parent: &QModelIndex,
            source_first: i32,
            source_last: i32,
            destination_parent: &QModelIndex,
            destination_child: i32,
        ) -> bool;
        #[inherit]
        unsafe fn end_move_rows(self: Pin<&mut ProbeRows>);
    }

    impl cxx_qt::Threading for ProbeRows {}
    impl cxx_qt::Initialize for ProbeRows {}

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay"]
        #[qproperty(ProbeAlphaState, state)]
        #[qproperty(i32, level)]
        #[qproperty(i32, applied)]
        type ProbeAlpha = super::ProbeAlphaRust;

        /// Send a notice through the real pump. The object "alpha" and the object "beta" read the number after the colon.
        #[qinvokable]
        fn post_notice(self: &ProbeAlpha, who: &QString, value: i32);
    }

    impl cxx_qt::Threading for ProbeAlpha {}
    impl cxx_qt::Initialize for ProbeAlpha {}

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay"]
        #[qproperty(ProbeBetaState, state)]
        #[qproperty(i32, level)]
        type ProbeBeta = super::ProbeBetaRust;
    }

    impl cxx_qt::Threading for ProbeBeta {}
    impl cxx_qt::Initialize for ProbeBeta {}
}

pub use ffi::{ProbeAlpha, ProbeAlphaState, ProbeBeta, ProbeBetaState, ProbeRows};

impl Default for ProbeAlphaState {
    fn default() -> Self {
        Self::Idle
    }
}

impl Default for ProbeBetaState {
    fn default() -> Self {
        Self::Idle
    }
}

/// Feed the dispatcher through a real pump, as the core does. Order is kept by the channel.
struct ChannelSource(mpsc::Receiver<Update>);

impl UpdateSource for ChannelSource {
    fn next_update(&mut self) -> Option<Update> {
        self.0.recv().ok()
    }
}

fn feed(update: Update) {
    static FEED: OnceLock<(Mutex<mpsc::Sender<Update>>, Pump)> = OnceLock::new();
    let (sender, _pump) = FEED.get_or_init(|| {
        let (sender, receiver) = mpsc::channel();
        (
            Mutex::new(sender),
            Pump::spawn(ChannelSource(receiver), global()),
        )
    });
    let _ = sender
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .send(update);
}

fn queue_update(diff: ListDiff<QueueEntry>) {
    feed(Update::Queue(diff));
}

/// A new entry with a number that is never used again.
fn entry(title: Option<&str>) -> QueueEntry {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    QueueEntry {
        id,
        song: Song {
            id: format!("song-{id}"),
            title: title.map_or_else(|| format!("row {id}"), str::to_owned),
            ..Song::default()
        },
    }
}

/// The changes of a list. The pump can merge several of them while the object has no time.
struct RowsDelta(Vec<ListDiff<QueueEntry>>);

impl Delta for RowsDelta {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// A value of which only the latest counts.
struct Latest(i32);

impl Delta for Latest {
    fn merge(&mut self, newer: Self) {
        self.0 = newer.0;
    }
}

#[derive(Default)]
pub struct ProbeRowsRust {
    count: i32,
    rows: RowsModel<QueueEntry>,
    registration: Option<Registration>,
}

rows_host!(RowsAccess, ProbeRows, QueueEntry, rows);

impl cxx_qt::Initialize for ProbeRows {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Queue(diff) => Some(RowsDelta(vec![diff.clone()])),
                _ => None,
            },
            Self::apply_changes,
        );
        self.as_mut().rust_mut().registration = Some(registration);
    }
}

impl ProbeRows {
    fn apply_changes(mut self: Pin<&mut Self>, delta: RowsDelta) {
        for diff in delta.0 {
            apply_diff(&mut RowsAccess(self.as_mut()), diff);
        }
        let count = self.rust().rows.len() as i32;
        if self.rust().count != count {
            self.as_mut().rust_mut().count = count;
            self.count_changed();
        }
    }

    fn post_insert(&self, at: i32, count: i32) {
        let items = (0..count).map(|_| entry(None)).collect();
        queue_update(ListDiff::Insert {
            at: at as usize,
            items,
        });
    }

    fn post_remove(&self, at: i32, count: i32) {
        queue_update(ListDiff::Remove {
            at: at as usize,
            count: count as usize,
        });
    }

    fn post_move(&self, from: i32, to: i32, count: i32) {
        queue_update(ListDiff::Move {
            from: from as usize,
            to: to as usize,
            count: count as usize,
        });
    }

    fn post_change(&self, at: i32) {
        queue_update(ListDiff::Change {
            at: at as usize,
            item: entry(Some("changed")),
        });
    }

    fn post_reset(&self, count: i32) {
        queue_update(ListDiff::Reset((0..count).map(|_| entry(None)).collect()));
    }

    fn titles(&self) -> QList<QString> {
        let mut titles = QList::<QString>::default();
        for row in self.rust().rows.iter() {
            titles.append(QString::from(&row.song.title));
        }
        titles
    }

    fn sample_map(&self, kind: i32) -> VariantMap {
        match kind {
            0 => song_map(&Song::default()),
            1 => album_map(&Album::default()),
            _ => artist_map(&Artist::default()),
        }
    }

    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            self.rust().rows.len() as i32
        }
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(row) = index
            .is_valid()
            .then(|| self.rust().rows.get_signed(index.row()))
            .flatten()
        else {
            return QVariant::default();
        };
        // The roles are the roles of a song, and one more for the number of the entry.
        let position = usize::try_from(role - 0x0100).ok();
        match position {
            Some(position) if position < SONG_ROLES.len() => {
                flutterplay_desktop_logic::fields::role_value(&row.song, SONG_ROLES[position])
                    .map(field_variant)
                    .unwrap_or_default()
            }
            Some(position) if position == SONG_ROLES.len() => QVariant::from(&(row.id as i64)),
            _ => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut names = QHash::<QHashPair_i32_QByteArray>::default();
        for (position, name) in SONG_ROLES.iter().chain(["entryId"].iter()).enumerate() {
            names.insert(0x0100 + position as i32, QByteArray::from(*name));
        }
        names
    }
}

/// The delta of a notice that carries a number for the object `who`.
fn number_for(update: &Update, who: &str) -> Option<Latest> {
    match update {
        Update::Notice(notice) => notice
            .detail
            .strip_prefix(who)?
            .strip_prefix(':')?
            .parse()
            .ok()
            .map(Latest),
        _ => None,
    }
}

fn post_notice_for(who: &QString, value: i32) {
    feed(Update::Notice(Notice {
        code: NoticeCode::SongsSkipped,
        detail: format!("{who}:{value}"),
    }));
}

#[derive(Default)]
pub struct ProbeAlphaRust {
    state: ProbeAlphaState,
    level: i32,
    applied: i32,
    registration: Option<Registration>,
}

impl cxx_qt::Initialize for ProbeAlpha {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| number_for(update, "alpha"),
            Self::apply_value,
        );
        self.as_mut().rust_mut().registration = Some(registration);
    }
}

impl ProbeAlpha {
    fn apply_value(mut self: Pin<&mut Self>, value: Latest) {
        let applied = self.applied + 1;
        self.as_mut().set_applied(applied);
        self.as_mut().set_level(value.0);
        let state = match value.0.rem_euclid(3) {
            0 => ProbeAlphaState::Idle,
            1 => ProbeAlphaState::Busy,
            _ => ProbeAlphaState::Done,
        };
        self.set_state(state);
    }

    fn post_notice(&self, who: &QString, value: i32) {
        post_notice_for(who, value);
    }
}

#[derive(Default)]
pub struct ProbeBetaRust {
    state: ProbeBetaState,
    level: i32,
    registration: Option<Registration>,
}

impl cxx_qt::Initialize for ProbeBeta {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| number_for(update, "beta"),
            Self::apply_value,
        );
        self.as_mut().rust_mut().registration = Some(registration);
    }
}

impl ProbeBeta {
    fn apply_value(mut self: Pin<&mut Self>, value: Latest) {
        self.as_mut().set_level(value.0);
        let state = match value.0.rem_euclid(4) {
            0 => ProbeBetaState::Idle,
            1 => ProbeBetaState::Running,
            2 => ProbeBetaState::Failed,
            _ => ProbeBetaState::Done,
        };
        self.set_state(state);
    }
}
