//! `ListeningStats`, the statistics of the plays of one period: the totals, the top lists, and the plays of each day. It is the Rust port
//! of the C++ class `ListeningStats` (`src/ui/glue/listeningstats.h`). The core reads the history (`Core::listening_stats`). The object
//! makes the bounds of the period at local midnight (the C++ shim `periodSince`) and reads again when the library changes, when the
//! server changes, or when the period changes. The rules are in `flutterplay_desktop_logic::listening_stats`.
//!
//! NAMES. The C++ class `ListeningStats` is still in the program until the cutover ends, so this class is in the namespace
//! `Flutterplay::Rust`. The enum `ListeningStatsPeriod` has the bare name `Period` in QML through the shim `ListeningStatsEnums`.

use std::pin::Pin;
#[cfg(any(test, feature = "test-hooks"))]
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QString, QVariant};
use flutterplay_core::{CoreError, ErrorCode, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::listening_stats::{
    Period, daily_play_fields, top_album_fields, top_artist_fields, top_song_fields,
};
use flutterplay_store::ListeningStatsReport;

use ffi::{
    daily_play_gadget, format_duration, period_since, top_album_gadget, top_artist_gadget,
    top_song_gadget,
};

use crate::library_model::song_gadget;
use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::session_watch::{Observed, SessionWatch, observe};
use crate::qt_support::variant::map_of;
use crate::runtime;

/// The number of entries of each top list (kDefaultTopLimit in C++).
const TOP_LIMIT: i32 = 10;

/// A test clock: when it holds a time, the object uses it for the bounds of the period. The test platform sets it (testing.rs).
#[cfg(any(test, feature = "test-hooks"))]
static CLOCK: Mutex<Option<i64>> = Mutex::new(None);

/// Set the time that the bounds of the period use (test only). `None` returns to the system clock.
#[cfg(any(test, feature = "test-hooks"))]
pub fn set_test_clock(now_ms: Option<i64>) {
    *CLOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = now_ms;
}

fn now_ms() -> i64 {
    #[cfg(any(test, feature = "test-hooks"))]
    if let Some(now) = *CLOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
    {
        return now;
    }
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/core/qlist/qlist_QVariant.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
        include!("cxx-qt-lib/core/qmap/qmap_QString_QVariant.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
    }

    // The statistics of the page (src/ui/shim/liststats.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/liststats.h");
        #[rust_name = "period_since"]
        fn periodSince(now_ms: i64, days: i32) -> i64;
        #[rust_name = "format_duration"]
        fn formatListeningTime(duration_ms: i64) -> QString;
        #[rust_name = "top_artist_gadget"]
        fn topArtistStat(fields: &QMap_QString_QVariant) -> QVariant;
        #[rust_name = "top_album_gadget"]
        fn topAlbumStat(fields: &QMap_QString_QVariant) -> QVariant;
        #[rust_name = "top_song_gadget"]
        fn topSongStat(fields: &QMap_QString_QVariant) -> QVariant;
        #[rust_name = "daily_play_gadget"]
        fn dailyPlayCount(fields: &QMap_QString_QVariant) -> QVariant;
    }

    #[qenum(ListeningStats)]
    enum ListeningStatsPeriod {
        AllTime,
        Last7Days,
        Last30Days,
        Last365Days,
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(ListeningStatsPeriod, period, READ, WRITE = set_period, NOTIFY = period_changed)]
        #[qproperty(i32, total_plays, READ, NOTIFY = stats_changed)]
        #[qproperty(i64, total_duration_ms, READ, NOTIFY = stats_changed)]
        #[qproperty(i32, unique_songs, READ, NOTIFY = stats_changed)]
        #[qproperty(i32, unique_albums, READ, NOTIFY = stats_changed)]
        #[qproperty(i32, unique_artists, READ, NOTIFY = stats_changed)]
        #[qproperty(QList_QVariant, top_artists, READ, NOTIFY = stats_changed)]
        #[qproperty(QList_QVariant, top_albums, READ, NOTIFY = stats_changed)]
        #[qproperty(QList_QVariant, top_songs, READ, NOTIFY = stats_changed)]
        #[qproperty(QList_QVariant, daily_plays, READ, NOTIFY = stats_changed)]
        #[qproperty(bool, loading, READ, NOTIFY = loading_changed)]
        #[qproperty(bool, loaded, READ, NOTIFY = loaded_changed)]
        type ListeningStats = super::ListeningStatsRust;

        #[qsignal]
        fn period_changed(self: Pin<&mut ListeningStats>);
        #[qsignal]
        fn stats_changed(self: Pin<&mut ListeningStats>);
        #[qsignal]
        fn loading_changed(self: Pin<&mut ListeningStats>);
        #[qsignal]
        fn loaded_changed(self: Pin<&mut ListeningStats>);

        /// Reload the statistics of the current period from the library cache.
        #[qinvokable]
        fn refresh(self: Pin<&mut ListeningStats>);
        /// Format a listening time as a translated text.
        #[qinvokable]
        fn format_listening_time(self: &ListeningStats, duration_ms: i64) -> QString;

        fn set_period(self: Pin<&mut ListeningStats>, period: ListeningStatsPeriod);
    }

    impl cxx_qt::Threading for ListeningStats {}
    impl cxx_qt::Initialize for ListeningStats {}
}

pub use ffi::{ListeningStats, ListeningStatsPeriod};

impl Default for ListeningStatsPeriod {
    fn default() -> Self {
        Self::AllTime
    }
}

impl ListeningStatsPeriod {
    /// The rule of the period. A generated qenum is a wrapper, so the rule compares the values.
    fn rule(self) -> Period {
        if self == Self::Last7Days {
            Period::Last7Days
        } else if self == Self::Last30Days {
            Period::Last30Days
        } else if self == Self::Last365Days {
            Period::Last365Days
        } else {
            Period::AllTime
        }
    }
}

/// The state of the object.
#[derive(Default)]
pub struct ListeningStatsRust {
    period: ListeningStatsPeriod,
    total_plays: i32,
    total_duration_ms: i64,
    unique_songs: i32,
    unique_albums: i32,
    unique_artists: i32,
    top_artists: QList<QVariant>,
    top_albums: QList<QVariant>,
    top_songs: QList<QVariant>,
    daily_plays: QList<QVariant>,
    loading: bool,
    loaded: bool,
    /// Changes with each refresh. The object drops the answer of an older one.
    generation: u64,
    watch: SessionWatch,
    registration: Option<Registration>,
}

/// What the subscription sends: a change of the session or the offline mode, and a change of the library.
#[derive(Default)]
struct Change {
    observed: Observed,
    library: bool,
}

impl Delta for Change {
    fn merge(&mut self, newer: Self) {
        self.observed.merge(newer.observed);
        self.library |= newer.library;
    }
}

impl cxx_qt::Initialize for ListeningStats {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::LibraryChanged { .. } => Some(Change {
                    observed: Observed::default(),
                    library: true,
                }),
                other => observe(other).map(|observed| Change {
                    observed,
                    library: false,
                }),
            },
            Self::apply_change,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
        self.refresh();
    }
}

/// The gadgets of one list of the report, as a `QList` of `QVariant` values.
fn gadgets(items: impl Iterator<Item = QVariant>) -> QList<QVariant> {
    let mut list = QList::<QVariant>::default();
    for item in items {
        list.append(item);
    }
    list
}

impl ListeningStats {
    fn apply_change(mut self: Pin<&mut Self>, change: Change) {
        let reload = {
            let state = self.as_mut().rust_mut().get_mut();
            state.watch.changed_by(&change.observed) | change.library
        };
        if reload {
            self.refresh();
        }
    }

    fn set_period(mut self: Pin<&mut Self>, period: ListeningStatsPeriod) {
        if self.rust().period == period {
            return;
        }
        self.as_mut().rust_mut().get_mut().period = period;
        self.as_mut().period_changed();
        self.refresh();
    }

    fn set_loading(mut self: Pin<&mut Self>, loading: bool) {
        if self.rust().loading != loading {
            self.as_mut().rust_mut().get_mut().loading = loading;
            self.as_mut().loading_changed();
        }
    }

    fn set_loaded(mut self: Pin<&mut Self>, loaded: bool) {
        if self.rust().loaded != loaded {
            self.as_mut().rust_mut().get_mut().loaded = loaded;
            self.as_mut().loaded_changed();
        }
    }

    /// Show the report. The totals and the lists change together.
    fn apply_report(mut self: Pin<&mut Self>, report: &ListeningStatsReport) {
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.total_plays = report.summary.total_plays;
            state.total_duration_ms = report.summary.total_duration_ms;
            state.unique_songs = report.summary.unique_songs;
            state.unique_albums = report.summary.unique_albums;
            state.unique_artists = report.summary.unique_artists;
            state.top_artists = gadgets(
                report
                    .top_artists
                    .iter()
                    .map(|stat| top_artist_gadget(&map_of(top_artist_fields(stat)))),
            );
            state.top_albums = gadgets(
                report
                    .top_albums
                    .iter()
                    .map(|stat| top_album_gadget(&map_of(top_album_fields(stat)))),
            );
            state.top_songs = gadgets(report.top_songs.iter().map(|stat| {
                let mut fields = map_of(top_song_fields(stat));
                fields.insert(QString::from("song"), song_gadget(&stat.song));
                top_song_gadget(&fields)
            }));
            state.daily_plays = gadgets(
                report
                    .daily_plays
                    .iter()
                    .map(|day| daily_play_gadget(&map_of(daily_play_fields(day)))),
            );
        }
        self.as_mut().stats_changed();
    }

    /// Clear the totals and the lists. The object shows nothing until the next report.
    fn clear_report(mut self: Pin<&mut Self>) {
        self.as_mut().apply_report(&ListeningStatsReport::default());
    }

    /// Read the report of the period. Without a server there is nothing to read: the report clears.
    fn refresh(mut self: Pin<&mut Self>) {
        let (generation, period) = {
            let state = self.as_mut().rust_mut().get_mut();
            state.generation += 1;
            (state.generation, state.period)
        };
        let now = now_ms();
        let (since, until) = match period.rule().days() {
            None => (0, 0),
            Some(days) => (period_since(now, days), now),
        };
        self.as_mut().set_loading(true);
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let answer: Result<ListeningStatsReport, CoreError> = match runtime::core() {
                Some(core) => block_on_core(core.listening_stats(since, until, TOP_LIMIT)),
                None => Err(CoreError::new(ErrorCode::NoServer, "No server is set up.")),
            };
            let _ = thread.queue(move |object| object.finish_refresh(generation, answer));
        });
    }

    fn finish_refresh(
        mut self: Pin<&mut Self>,
        generation: u64,
        answer: Result<ListeningStatsReport, CoreError>,
    ) {
        if generation != self.rust().generation {
            return;
        }
        self.as_mut().set_loading(false);
        match answer {
            Ok(report) => {
                self.as_mut().apply_report(&report);
                self.as_mut().set_loaded(true);
            }
            Err(error) if error.code == ErrorCode::NoServer => {
                self.as_mut().clear_report();
                self.as_mut().set_loaded(false);
            }
            Err(error) => {
                eprintln!("flutterplay_desktop: the listening statistics cannot be read: {error}");
            }
        }
    }

    fn format_listening_time(&self, duration_ms: i64) -> QString {
        format_duration(duration_ms)
    }
}

/// Run one call of the core on a thread of its own and keep its error.
fn block_on_core<T>(
    future: impl std::future::Future<Output = Result<T, CoreError>>,
) -> Result<T, CoreError> {
    match tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    {
        Ok(waiter) => waiter.block_on(future),
        Err(error) => Err(CoreError::new(ErrorCode::TaskFailed, error.to_string())),
    }
}
