//! `ArtistInfoSource`, the information about one artist for the page of the artist: the biography, the links, and the similar artists.
//! It is the Rust port of the C++ class `ArtistInfoSource` (`src/ui/glue/artistinfosource.h`). The core reads the cache and asks the
//! server (`Core::artist_info`, `Core::refresh_artist_info`). The model only decides when to ask: only while `enabled` is true, and only
//! when the cached answer is older than `ARTIST_INFO_LIFETIME_MS`.
//!
//! NAMES. The C++ class `ArtistInfoSource` is still in the program until the cutover ends, so this class is in the namespace
//! `Flutterplay::Rust`. The `session` property names the Rust `Backend` (see `home_album_list.rs`).

use std::pin::Pin;
use std::time::{SystemTime, UNIX_EPOCH};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QString, QVariant};
use flutterplay_core::{ArtistInfoView, CoreError};
use flutterplay_desktop_logic::artist_info::{is_current, should_reload_after_skipped_fetch};
use flutterplay_desktop_logic::dispatcher::Registration;

use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::session_watch::{Observed, SessionWatch, observe, seed_from_backend};
use crate::runtime;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/core/qlist/qlist_QVariant.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
    }

    // The session of the QML pages. It is the Rust object of the backend (its C++ name is Flutterplay::Backend).
    unsafe extern "C++" {
        include!("flutterplay_desktop/src/backend.cxxqt.h");
        #[namespace = "Flutterplay"]
        type Backend;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(*mut Backend, session, READ, WRITE = set_session, NOTIFY = session_changed)]
        #[qproperty(QString, artist_id, READ, WRITE = set_artist_id, NOTIFY = artist_id_changed)]
        #[qproperty(bool, enabled, READ, WRITE = set_enabled, NOTIFY = enabled_changed)]
        #[qproperty(QString, biography, READ, NOTIFY = info_changed)]
        #[qproperty(QString, last_fm_url, READ, NOTIFY = info_changed)]
        #[qproperty(QString, music_brainz_url, READ, NOTIFY = info_changed)]
        #[qproperty(QString, wikipedia_url, READ, NOTIFY = info_changed)]
        #[qproperty(QString, image_url, READ, NOTIFY = info_changed)]
        #[qproperty(QString, external_cover_id, READ, NOTIFY = info_changed)]
        #[qproperty(QString, source, READ, NOTIFY = info_changed)]
        #[qproperty(QList_QVariant, similar_artists, READ, NOTIFY = info_changed)]
        #[qproperty(bool, has_info, READ, NOTIFY = info_changed)]
        #[qproperty(bool, loading, READ, NOTIFY = loading_changed)]
        type ArtistInfoSource = super::ArtistInfoSourceRust;

        #[qsignal]
        fn session_changed(self: Pin<&mut ArtistInfoSource>);
        #[qsignal]
        fn artist_id_changed(self: Pin<&mut ArtistInfoSource>);
        #[qsignal]
        fn enabled_changed(self: Pin<&mut ArtistInfoSource>);
        #[qsignal]
        fn info_changed(self: Pin<&mut ArtistInfoSource>);
        #[qsignal]
        fn loading_changed(self: Pin<&mut ArtistInfoSource>);

        /// Set the session of the page. A null session shows nothing.
        unsafe fn set_session(self: Pin<&mut ArtistInfoSource>, session: *mut Backend);
        fn set_artist_id(self: Pin<&mut ArtistInfoSource>, artist_id: &QString);
        fn set_enabled(self: Pin<&mut ArtistInfoSource>, enabled: bool);
        /// Reload the cached answer and refresh from configured providers when expired or cleared.
        #[qinvokable]
        fn reload(self: Pin<&mut ArtistInfoSource>);
    }

    impl cxx_qt::Threading for ArtistInfoSource {}
}

pub use ffi::ArtistInfoSource;

/// The state of the object.
pub struct ArtistInfoSourceRust {
    session: *mut ffi::Backend,
    artist_id: QString,
    enabled: bool,
    biography: QString,
    last_fm_url: QString,
    music_brainz_url: QString,
    wikipedia_url: QString,
    image_url: QString,
    external_cover_id: QString,
    source: QString,
    similar_artists: QList<QVariant>,
    has_info: bool,
    loading: bool,
    /// The time of the answer that the object holds, in milliseconds since 1 January 1970. 0 when uncached.
    cached_at_ms: i64,
    /// Changes with each reload and each request. The module drops the answer of an older one.
    generation: u64,
    watch: SessionWatch,
    registration: Option<Registration>,
}

impl Default for ArtistInfoSourceRust {
    fn default() -> Self {
        Self {
            session: std::ptr::null_mut(),
            artist_id: QString::default(),
            enabled: false,
            biography: QString::default(),
            last_fm_url: QString::default(),
            music_brainz_url: QString::default(),
            wikipedia_url: QString::default(),
            image_url: QString::default(),
            external_cover_id: QString::default(),
            source: QString::default(),
            similar_artists: QList::<QVariant>::default(),
            has_info: false,
            loading: false,
            cached_at_ms: 0,
            generation: 0,
            watch: SessionWatch::default(),
            registration: None,
        }
    }
}

/// The fetch timestamp of a stored view, or 0 when nothing is stored.
fn cached_at_of(view: &ArtistInfoView) -> i64 {
    if view.stored.is_stored() {
        view.stored.fetched_at_ms
    } else {
        0
    }
}

/// The time now in milliseconds since 1 January 1970.
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

/// Run one call of the core and wait for it. The object calls this on a thread of its own.
fn block_on<T>(
    future: impl std::future::Future<Output = Result<T, CoreError>>,
) -> Result<T, String> {
    let waiter = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .map_err(|error| error.to_string())?;
    waiter.block_on(future).map_err(|error| error.to_string())
}

impl ArtistInfoSource {
    unsafe fn set_session(mut self: Pin<&mut Self>, session: *mut ffi::Backend) {
        if self.rust().session == session {
            return;
        }
        self.as_mut().rust_mut().get_mut().session = session;
        if !session.is_null() {
            // SAFETY: `session` is a live `Flutterplay::Backend` on the Qt thread.
            unsafe {
                seed_from_backend(
                    &mut self.as_mut().rust_mut().get_mut().watch,
                    session.cast(),
                );
            }
            if self.rust().registration.is_none() {
                let registration = subscribe(self.qt_thread(), observe, Self::apply_observed);
                self.as_mut().rust_mut().get_mut().registration = Some(registration);
            }
        }
        self.as_mut().session_changed();
        self.reload();
    }

    fn apply_observed(mut self: Pin<&mut Self>, observed: Observed) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .watch
            .changed_by(&observed)
        {
            self.reload();
        }
    }

    fn set_artist_id(mut self: Pin<&mut Self>, artist_id: &QString) {
        if self.rust().artist_id == *artist_id {
            return;
        }
        self.as_mut().rust_mut().get_mut().artist_id = artist_id.clone();
        self.as_mut().artist_id_changed();
        self.reload();
    }

    fn set_enabled(mut self: Pin<&mut Self>, enabled: bool) {
        if self.rust().enabled == enabled {
            return;
        }
        self.as_mut().rust_mut().get_mut().enabled = enabled;
        self.as_mut().enabled_changed();
        self.reload();
    }

    fn set_loading(mut self: Pin<&mut Self>, loading: bool) {
        if self.rust().loading != loading {
            self.as_mut().rust_mut().get_mut().loading = loading;
            self.as_mut().loading_changed();
        }
    }

    /// Show what the answer holds: the biography, the links, the portrait, and the similar artists the library has.
    fn show(mut self: Pin<&mut Self>, view: Option<ArtistInfoView>) {
        let artist_id = self.rust().artist_id.to_string();
        let (
            biography,
            last_fm_url,
            music_brainz_url,
            wikipedia_url,
            image_url,
            external_cover_id,
            source,
            similar,
        ) = match view {
            Some(view) => {
                let mut similar = QList::<QVariant>::default();
                for artist in &view.similar_artists {
                    similar.append(crate::library_model::artist_gadget(artist));
                }
                let external_cover_id =
                    if !view.stored.image_url.is_empty() && !artist_id.is_empty() {
                        flutterplay_core::external_artist_cover_id(&artist_id)
                    } else {
                        String::new()
                    };
                (
                    view.stored.biography.clone(),
                    view.stored.last_fm_url.clone(),
                    view.stored.musicbrainz_url(),
                    view.stored.wikipedia_url.clone(),
                    view.stored.image_url.clone(),
                    external_cover_id,
                    view.stored.source.clone(),
                    similar,
                )
            }
            None => (
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                QList::<QVariant>::default(),
            ),
        };
        let has_info = !biography.is_empty()
            || !last_fm_url.is_empty()
            || !music_brainz_url.is_empty()
            || !wikipedia_url.is_empty()
            || !image_url.is_empty()
            || !similar.is_empty();
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.biography = QString::from(biography.as_str());
            state.last_fm_url = QString::from(last_fm_url.as_str());
            state.music_brainz_url = QString::from(music_brainz_url.as_str());
            state.wikipedia_url = QString::from(wikipedia_url.as_str());
            state.image_url = QString::from(image_url.as_str());
            state.external_cover_id = QString::from(external_cover_id.as_str());
            state.source = QString::from(source.as_str());
            state.similar_artists = similar;
            state.has_info = has_info;
        }
        self.as_mut().info_changed();
    }

    /// Show the cached answer, then ask the server when the answer is old. Without a session, an artist, or the option, the object
    /// shows nothing and reads nothing.
    fn reload(self: Pin<&mut Self>) {
        self.start_read(true);
    }

    /// Read the cached answer from the core. When `allow_fetch` is true, an expired or missing answer then asks the server.
    fn start_read(mut self: Pin<&mut Self>, allow_fetch: bool) {
        let generation = {
            let state = self.as_mut().rust_mut().get_mut();
            state.generation += 1;
            state.generation
        };
        self.as_mut().set_loading(false);
        if !self.rust().enabled || self.rust().artist_id.is_empty() || self.rust().session.is_null()
        {
            self.as_mut().rust_mut().get_mut().cached_at_ms = 0;
            self.as_mut().show(None);
            return;
        }
        let artist_id = self.rust().artist_id.to_string();
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let result = match runtime::core() {
                Some(core) => block_on(core.artist_info(artist_id)),
                None => Err("no core is running".to_string()),
            };
            let _ = thread.queue(move |object| object.finish_read(generation, result, allow_fetch));
        });
    }

    fn finish_read(
        mut self: Pin<&mut Self>,
        generation: u64,
        result: Result<ArtistInfoView, String>,
        allow_fetch: bool,
    ) {
        if generation != self.rust().generation {
            return;
        }
        match result {
            Ok(view) => {
                let cached_at = cached_at_of(&view);
                self.as_mut().rust_mut().get_mut().cached_at_ms = cached_at;
                self.as_mut().show(Some(view));
                if allow_fetch {
                    self.fetch(cached_at);
                }
            }
            Err(error) => {
                eprintln!("flutterplay_desktop: the artist information cannot be read: {error}");
                self.as_mut().rust_mut().get_mut().cached_at_ms = 0;
                self.as_mut().show(None);
            }
        }
    }

    /// Ask the server, unless the option is off, the application is offline, or the cached answer (made at `cached_at`, 0 for none) is
    /// current. A request that runs makes the object loading until its answer comes.
    fn fetch(mut self: Pin<&mut Self>, cached_at: i64) {
        if !self.rust().enabled
            || self.rust().session.is_null()
            || self.rust().watch.is_offline()
            || self.rust().loading
        {
            return;
        }
        if is_current(cached_at, now_ms()) {
            return;
        }
        let (generation, artist_id) = {
            let state = self.as_mut().rust_mut().get_mut();
            state.generation += 1;
            (state.generation, state.artist_id.to_string())
        };
        self.as_mut().set_loading(true);
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let result = match runtime::core() {
                Some(core) => block_on(core.refresh_artist_info(artist_id)),
                None => Err("no core is running".to_string()),
            };
            let _ = thread.queue(move |object| object.finish_fetch(generation, result));
        });
    }

    fn finish_fetch(
        mut self: Pin<&mut Self>,
        generation: u64,
        result: Result<Option<ArtistInfoView>, String>,
    ) {
        if generation != self.rust().generation {
            return;
        }
        self.as_mut().set_loading(false);
        match result {
            Ok(Some(view)) => {
                self.as_mut().rust_mut().get_mut().cached_at_ms = cached_at_of(&view);
                self.show(Some(view));
            }
            // The core skipped the request because the store already has a current answer or the application is offline.
            // If this object still holds no current answer online, read the store so a concurrent or earlier fetch is shown.
            Ok(None) => {
                if should_reload_after_skipped_fetch(
                    self.rust().watch.is_offline(),
                    self.rust().cached_at_ms,
                    now_ms(),
                ) {
                    self.start_read(false);
                }
            }
            Err(error) => {
                eprintln!("flutterplay_desktop: the artist information request failed: {error}")
            }
        }
    }
}
