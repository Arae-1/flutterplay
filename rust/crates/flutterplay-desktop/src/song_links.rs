//! `SongLinks`, the artist id and the album id of the current song, for the links of the user interface. It is the Rust port of the C++
//! class `SongLinks` (`src/ui/glue/songlinks.h`). The rule is in `flutterplay_desktop_logic::song_links`.
//!
//! The playback object gives the current song (`apply_song`) each time the song changes. A song without ids gets the ids of the core
//! (`Core::song_details`), one request for each song id. The object keeps each answer, also an empty one, so the same song is not asked
//! again. A change of the server clears the answers.
//!
//! NAMES. The C++ class `SongLinks` is still in the program, so this class is in the namespace `Flutterplay::Rust`. The class has no name in
//! QML: the playback object owns it as `currentLinks`.

use std::collections::{HashMap, HashSet};
use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use flutterplay_core::{CoreError, SongDetails, Update};
use flutterplay_desktop_logic::dispatcher::Registration;
use flutterplay_desktop_logic::search::server_changed;
use flutterplay_desktop_logic::song_links::links_of;

use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::session_watch::{Observed, observe};
use crate::runtime;
use crate::search::block_on_core;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(QString, artist_id, READ, NOTIFY = changed)]
        #[qproperty(QString, album_id, READ, NOTIFY = changed)]
        #[qproperty(i32, revision, READ, NOTIFY = revision_changed)]
        type SongLinks = super::SongLinksRust;

        #[qsignal]
        fn changed(self: Pin<&mut SongLinks>);
        #[qsignal]
        fn revision_changed(self: Pin<&mut SongLinks>);

        /// Ask for the ids of a song, once. Nothing happens when the object has the answer or asks already.
        #[qinvokable]
        fn request(self: Pin<&mut SongLinks>, song_id: &QString);
        /// The artist id of a song that `request` looked up. Empty while the answer is not there, and for a song that nobody has.
        #[qinvokable]
        fn artist_id_of(self: &SongLinks, song_id: &QString) -> QString;
        /// The album id of a song that `request` looked up. Empty while the answer is not there, and for a song that nobody has.
        #[qinvokable]
        fn album_id_of(self: &SongLinks, song_id: &QString) -> QString;

        /// Show the current song. The playback object calls this when the song changes. The ids of a song that lacks them come from
        /// the answers, or from a request.
        fn apply_song(
            self: Pin<&mut SongLinks>,
            has_song: bool,
            song_id: &QString,
            artist_id: &QString,
            album_id: &QString,
            radio: bool,
        );
    }

    impl cxx_qt::Threading for SongLinks {}
    impl cxx_qt::Initialize for SongLinks {}
}

pub use ffi::SongLinks;

/// The newest facts of the session: the object clears its answers when the server changes.
impl cxx_qt::Initialize for SongLinks {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Session(_) => observe(update),
                _ => None,
            },
            Self::apply_observed,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

/// The state of the object.
#[derive(Default)]
pub struct SongLinksRust {
    has_song: bool,
    song_id: String,
    song_artist_id: String,
    song_album_id: String,
    radio: bool,
    artist_id: QString,
    album_id: QString,
    revision: i32,
    /// The answers by song id, as (artist id, album id). An answer for a song that nobody has has empty ids.
    answers: HashMap<String, (String, String)>,
    /// The song ids with a request that has not ended.
    asked: HashSet<String>,
    epoch: Option<u64>,
    registration: Option<Registration>,
}

impl SongLinks {
    fn apply_observed(mut self: Pin<&mut Self>, observed: Observed) {
        let Some((epoch, _)) = observed.session else {
            return;
        };
        let changed = server_changed(self.rust().epoch, epoch);
        self.as_mut().rust_mut().get_mut().epoch = Some(epoch);
        if changed {
            self.reset();
        }
    }

    fn apply_song(
        mut self: Pin<&mut Self>,
        has_song: bool,
        song_id: &QString,
        artist_id: &QString,
        album_id: &QString,
        radio: bool,
    ) {
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.has_song = has_song;
            state.song_id = song_id.to_string();
            state.song_artist_id = artist_id.to_string();
            state.song_album_id = album_id.to_string();
            state.radio = radio;
        }
        self.update_links();
    }

    fn request(mut self: Pin<&mut Self>, song_id: &QString) {
        let id = song_id.to_string();
        if id.is_empty() || self.rust().answers.contains_key(&id) || self.rust().asked.contains(&id)
        {
            return;
        }
        self.as_mut().rust_mut().get_mut().asked.insert(id.clone());
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let answer: Result<SongDetails, CoreError> = match runtime::core() {
                Some(core) => block_on_core(core.song_details(vec![id.clone()])),
                None => Err(CoreError::new(
                    flutterplay_core::ErrorCode::NoServer,
                    "No server is set up.",
                )),
            };
            let _ = thread.queue(move |object| object.finish_request(id, answer));
        });
    }

    /// A request ended. A song that the core does not have, or that did not answer, keeps empty ids.
    fn finish_request(
        mut self: Pin<&mut Self>,
        id: String,
        answer: Result<SongDetails, CoreError>,
    ) {
        let ids = match answer {
            Ok(details) => details
                .found
                .first()
                .map(|song| (song.artist_id.clone(), song.album_id.clone()))
                .unwrap_or_default(),
            Err(_) => (String::new(), String::new()),
        };
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.asked.remove(&id);
            state.answers.insert(id, ids);
            state.revision += 1;
        }
        self.as_mut().revision_changed();
        self.update_links();
    }

    /// Forget the answers. The server changed, so the answers are old.
    fn reset(mut self: Pin<&mut Self>) {
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.answers.clear();
            state.asked.clear();
            state.revision += 1;
        }
        self.as_mut().revision_changed();
        self.update_links();
    }

    /// Show the ids of the current song. A song without ids asks the core once, unless an answer exists.
    fn update_links(mut self: Pin<&mut Self>) {
        let (has_song, song_id, artist, album, radio) = {
            let state = self.rust();
            (
                state.has_song,
                state.song_id.clone(),
                state.song_artist_id.clone(),
                state.song_album_id.clone(),
                state.radio,
            )
        };
        let answer = self.rust().answers.get(&song_id).cloned();
        let links = links_of(
            has_song,
            radio,
            &artist,
            &album,
            answer
                .as_ref()
                .map(|(artist, album)| (artist.as_str(), album.as_str())),
        );
        if links.ask {
            self.as_mut().request(&QString::from(song_id.as_str()));
        }
        let next_artist = QString::from(links.artist_id.as_str());
        let next_album = QString::from(links.album_id.as_str());
        if next_artist != self.rust().artist_id || next_album != self.rust().album_id {
            {
                let state = self.as_mut().rust_mut().get_mut();
                state.artist_id = next_artist;
                state.album_id = next_album;
            }
            self.as_mut().changed();
        }
    }

    fn artist_id_of(&self, song_id: &QString) -> QString {
        QString::from(self.answer_of(song_id).0.as_str())
    }

    fn album_id_of(&self, song_id: &QString) -> QString {
        QString::from(self.answer_of(song_id).1.as_str())
    }

    fn answer_of(&self, song_id: &QString) -> (String, String) {
        self.rust()
            .answers
            .get(&song_id.to_string())
            .cloned()
            .unwrap_or_default()
    }
}
