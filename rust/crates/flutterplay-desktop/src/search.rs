//! `Search`, the search of the library: the artists, albums, and songs that hold a text. It is the Rust port of the C++ class `Search`
//! (`src/ui/glue/search.h`). The core asks the server (`Core::search`), or reads the offline cache when the application is offline.
//! The rules that need no Qt are in `flutterplay_desktop_logic::search`.
//!
//! A new search replaces the running one: the answer of the old search is dropped. The results stay until the next search ends or
//! `clear` runs. The results clear when the server changes. The songs keep the order of the server until the sort changes; the
//! object sorts them again then, and it sends no request.
//!
//! NAMES. The C++ class `Search` is still in the program until the cutover ends, so this class is in the namespace `Flutterplay::Rust`.
//! The enum `SearchState` has the bare name `State` in QML through the shim `SearchEnums` (src/ui/shim/enums.h).

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QString, QVariant};
use flutterplay_core::{CoreError, ErrorCode};
use flutterplay_desktop_logic::annotations::{MarkApplied, apply_to_results};
use flutterplay_desktop_logic::backend::message_of;
use flutterplay_desktop_logic::dispatcher::Registration;
use flutterplay_desktop_logic::search::server_changed;
use flutterplay_store::sort_songs;
use flutterplay_types::SearchResults;

use crate::backend::translate;
use crate::library_model::{album_gadget, artist_gadget, song_gadget};
use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::marks::{self, MarkRegistration};
use crate::qt_support::session_watch::{Observed, SessionWatch, observe};
use crate::runtime;
use crate::sort_spec::SortSpec;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/core/qlist/qlist_QVariant.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
    }

    // The value type of the sort (src/ui/shim/sortspec.h).
    #[namespace = "Flutterplay"]
    unsafe extern "C++" {
        include!("ui/shim/sortspec.h");
        type SortSpec = super::SortSpec;
    }

    #[qenum(Search)]
    enum SearchState {
        Idle,
        Searching,
        Done,
        Failed,
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(QString, query, READ, NOTIFY = query_changed)]
        #[qproperty(SearchState, state, READ, NOTIFY = state_changed)]
        #[qproperty(QString, error_message, READ, NOTIFY = state_changed)]
        #[qproperty(QList_QVariant, artists, READ = artists_list, NOTIFY = results_changed)]
        #[qproperty(QList_QVariant, albums, READ = albums_list, NOTIFY = results_changed)]
        #[qproperty(QList_QVariant, songs, READ = songs_list, NOTIFY = results_changed)]
        #[qproperty(SortSpec, song_sort, READ, WRITE = set_song_sort, NOTIFY = song_sort_changed)]
        type Search = super::SearchRust;

        #[qsignal]
        fn query_changed(self: Pin<&mut Search>);
        #[qsignal]
        fn state_changed(self: Pin<&mut Search>);
        #[qsignal]
        fn results_changed(self: Pin<&mut Search>);
        #[qsignal]
        fn song_sort_changed(self: Pin<&mut Search>);

        /// Search for the text. A text of only white space does the same as `clear`.
        #[qinvokable]
        fn search(self: Pin<&mut Search>, text: &QString);
        /// Clear the text and the results.
        #[qinvokable]
        fn clear(self: Pin<&mut Search>);

        fn artists_list(self: &Search) -> QList_QVariant;
        fn albums_list(self: &Search) -> QList_QVariant;
        fn songs_list(self: &Search) -> QList_QVariant;
        fn set_song_sort(self: Pin<&mut Search>, sort: &SortSpec);
    }

    impl cxx_qt::Threading for Search {}
    impl cxx_qt::Initialize for Search {}
}

pub use ffi::{Search, SearchState};

impl Default for SearchState {
    fn default() -> Self {
        Self::Idle
    }
}

/// The state of `Search`.
#[derive(Default)]
pub struct SearchRust {
    query: QString,
    state: SearchState,
    error_message: QString,
    results: SearchResults,
    song_sort: SortSpec,
    /// Changes with each search and each clear. The object drops the answer of an older search.
    run: u64,
    /// The number of the server that the object saw last.
    epoch: Option<u64>,
    watch: SessionWatch,
    registration: Option<Registration>,
    /// The marks of the items that the user sets (stars and ratings). The results follow them at once.
    marks: Option<MarkRegistration>,
}

impl cxx_qt::Initialize for Search {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(self.qt_thread(), observe, Self::apply_observed);
        let thread = self.qt_thread();
        let marks = marks::subscribe(move |mark| {
            let mark = mark.clone();
            let _ = thread.queue(move |object| object.apply_mark(mark));
        });
        let state = self.as_mut().rust_mut().get_mut();
        state.registration = Some(registration);
        state.marks = Some(marks);
    }
}

/// The answer of a search: the results, or the error of the core.
type Answer = Result<SearchResults, CoreError>;

impl Search {
    /// The server changed: the results belong to the old server, so they clear. The first number is the baseline.
    fn apply_observed(mut self: Pin<&mut Self>, observed: Observed) {
        self.as_mut()
            .rust_mut()
            .get_mut()
            .watch
            .changed_by(&observed);
        let Some((epoch, _)) = observed.session else {
            return;
        };
        let changed = server_changed(self.rust().epoch, epoch);
        self.as_mut().rust_mut().get_mut().epoch = Some(epoch);
        if changed {
            self.clear();
        }
    }

    /// A mark of an item changes the copy in the results. The change signal goes out once for a change.
    fn apply_mark(mut self: Pin<&mut Self>, mark: MarkApplied) {
        let changed = apply_to_results(&mut self.as_mut().rust_mut().get_mut().results, &mark);
        if changed {
            self.as_mut().results_changed();
        }
    }

    fn set_state(mut self: Pin<&mut Self>, state: SearchState, error: QString) {
        let state_object = self.as_mut().rust_mut().get_mut();
        if state_object.state != state || state_object.error_message != error {
            state_object.state = state;
            state_object.error_message = error;
            self.as_mut().state_changed();
        }
    }

    fn search(mut self: Pin<&mut Self>, text: &QString) {
        let query = text.to_string().trim().to_string();
        // Without a running core there is no server: the search clears at once, as the C++ class does.
        if query.is_empty() || runtime::core().is_none() {
            self.clear();
            return;
        }
        if self.rust().query.to_string() != query {
            self.as_mut().rust_mut().get_mut().query = QString::from(query.as_str());
            self.as_mut().query_changed();
        }
        self.as_mut()
            .set_state(SearchState::Searching, QString::default());
        let run = {
            let state = self.as_mut().rust_mut().get_mut();
            state.run += 1;
            state.run
        };
        let sort = self.rust().song_sort.to_store();
        self.spawn_read(run, query, sort);
    }

    /// Run the search on a thread of its own. The answer comes back to the object with `run`.
    fn spawn_read(
        self: Pin<&mut Self>,
        run: u64,
        query: String,
        sort: flutterplay_store::SortSpec,
    ) {
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let answer: Answer = match runtime::core() {
                Some(core) => block_on_core(core.search(query, sort)),
                None => Err(CoreError::new(ErrorCode::NoServer, "No server is set up.")),
            };
            let _ = thread.queue(move |object| object.finish_search(run, answer));
        });
    }

    fn finish_search(mut self: Pin<&mut Self>, run: u64, answer: Answer) {
        if run != self.rust().run {
            return;
        }
        match answer {
            Ok(results) => {
                self.as_mut().rust_mut().get_mut().results = results;
                self.as_mut().results_changed();
                self.set_state(SearchState::Done, QString::default());
            }
            // Without a server a search does nothing: the object is clear, as in C++.
            Err(error) if error.code == ErrorCode::NoServer => self.clear(),
            Err(error) => {
                let message = message_of(&error);
                let text = translate(message.text, &message.detail, message.number);
                self.set_state(SearchState::Failed, text);
            }
        }
    }

    fn clear(mut self: Pin<&mut Self>) {
        let had_query = {
            let state = self.as_mut().rust_mut().get_mut();
            state.run += 1;
            let had = !state.query.is_empty();
            state.query = QString::default();
            state.results = SearchResults::default();
            had
        };
        if had_query {
            self.as_mut().query_changed();
        }
        self.as_mut().results_changed();
        self.set_state(SearchState::Idle, QString::default());
    }

    fn set_song_sort(mut self: Pin<&mut Self>, sort: &SortSpec) {
        {
            let state = self.as_mut().rust_mut().get_mut();
            if state.song_sort.field == sort.field && state.song_sort.descending == sort.descending
            {
                return;
            }
            state.song_sort = SortSpec {
                field: sort.field.clone(),
                descending: sort.descending,
            };
        }
        self.as_mut().song_sort_changed();
        if self.rust().state != SearchState::Done {
            return;
        }
        if self.rust().watch.is_offline() {
            // The library cache picks the first results in the new order, so it reads again.
            let run = {
                let state = self.as_mut().rust_mut().get_mut();
                state.run += 1;
                state.run
            };
            let query = self.rust().query.to_string();
            let sort = self.rust().song_sort.to_store();
            self.spawn_read(run, query, sort);
        } else {
            self.as_mut().results_changed();
        }
    }

    fn artists_list(&self) -> QList<QVariant> {
        let mut list = QList::<QVariant>::default();
        for artist in &self.rust().results.artists {
            list.append(artist_gadget(artist));
        }
        list
    }

    fn albums_list(&self) -> QList<QVariant> {
        let mut list = QList::<QVariant>::default();
        for album in &self.rust().results.albums {
            list.append(album_gadget(album));
        }
        list
    }

    /// The songs in the order of the sort. The server order is kept for the sort "relevance".
    fn songs_list(&self) -> QList<QVariant> {
        let mut songs = self.rust().results.songs.clone();
        sort_songs(&mut songs, &self.rust().song_sort.to_store());
        let mut list = QList::<QVariant>::default();
        for song in &songs {
            list.append(song_gadget(song));
        }
        list
    }
}

/// Run one call of the core and keep its error. The object calls this on a thread of its own.
pub(crate) fn block_on_core<T>(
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
