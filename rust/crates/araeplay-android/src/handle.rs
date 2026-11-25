// SPDX-License-Identifier: GPL-3.0-or-later
//! The handle of the core for Kotlin: the start, the commands that the sign-in screen needs, and the updates.

use std::sync::{Arc, Mutex, MutexGuard};

use araeplay_core::{
    Command, Core, CoreConfig, Platform, SessionPhase, SessionState, Update, system_tracker_clock,
};
use araeplay_platform::Paths;
use araeplay_store::SortSpec;
use url::Url;

use crate::library::{
    AlbumListKind, AlbumPage, AlbumRow, ArtistPage, ArtistRow, GenrePage, LibraryError, ListFilter,
    PlaylistPage, PlaylistRow, SearchView, SongPage, artist_query, page_request,
};
use crate::player::SilentPlayer;
use crate::secrets::{ForeignSecretStore, SecretBridge};
use crate::session::{CoreUpdate, SessionView};

/// The folders of the app. The core creates the folders that it needs below them.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AppPaths {
    pub data_dir: String,
    pub cache_dir: String,
    pub config_dir: String,
    pub download_dir: String,
}

impl Paths for AppPaths {
    fn data_dir(&self) -> String {
        self.data_dir.clone()
    }
    fn cache_dir(&self) -> String {
        self.cache_dir.clone()
    }
    fn config_dir(&self) -> String {
        self.config_dir.clone()
    }
    fn download_dir(&self) -> String {
        self.download_dir.clone()
    }
}

/// Kotlin implements this trait. The core calls it from a thread of its own. The method shall return fast and shall not throw.
#[uniffi::export(with_foreign)]
pub trait UpdateListener: Send + Sync {
    fn on_update(&self, update: CoreUpdate);
}

/// The core of the app. The `Application` class owns the only handle.
#[derive(uniffi::Object)]
pub struct CoreHandle {
    core: Core,
    /// The last state of the session, for the answer of `allows_request`.
    session: Arc<Mutex<SessionState>>,
}

#[uniffi::export]
impl CoreHandle {
    /// Start the core. The session of a saved profile opens by itself. The listener gets the state of the session at once.
    ///
    /// The TLS verifier shall be ready (see `tls.rs`) because the core creates its HTTP client here.
    #[uniffi::constructor]
    pub fn start(
        paths: AppPaths,
        secrets: Arc<dyn ForeignSecretStore>,
        listener: Arc<dyn UpdateListener>,
    ) -> Arc<Self> {
        let platform = Platform {
            paths: Arc::new(paths),
            secrets: Arc::new(SecretBridge(secrets)),
            player: Box::new(|_events| Arc::new(SilentPlayer)),
            secondary_player: None,
            transport: None,
            group: None,
            tracker_clock: system_tracker_clock(),
            sleep_clock: system_tracker_clock(),
        };
        let (core, mut stream) = Core::start(CoreConfig::default(), platform);
        let session = Arc::new(Mutex::new(SessionState::default()));
        let shared = Arc::clone(&session);
        std::thread::Builder::new()
            .name("araeplay-updates".to_owned())
            .spawn(move || {
                let mut sent: Option<SessionView> = None;
                while let Some(update) = stream.blocking_recv() {
                    match update {
                        Update::Session(state) => {
                            let view = SessionView::from(&state);
                            *lock(&shared) = state;
                            // The core sends a session update for each step of the sync. The UI needs only the changes of its view.
                            if sent.as_ref() != Some(&view) {
                                sent = Some(view.clone());
                                listener.on_update(CoreUpdate::Session { session: view });
                            }
                        }
                        Update::LibraryChanged { revision } => {
                            listener.on_update(CoreUpdate::LibraryChanged {
                                revision: i64::try_from(revision).unwrap_or(i64::MAX),
                            });
                        }
                        _ => {}
                    }
                }
            })
            .expect("the operating system starts the update thread");
        Arc::new(Self { core, session })
    }

    /// Test the login and save the profile and the password. With the address of a connection without TLS, the core asks
    /// for a confirmation first. `plain_http_confirmed` is the answer of the user: the core then continues at once.
    /// The core handles commands in the order of the calls. `ConfirmPlainHttp` does nothing when no connect waits.
    pub fn sign_in(
        &self,
        url: String,
        user_name: String,
        password: String,
        plain_http_confirmed: bool,
    ) {
        self.core.send(Command::Connect {
            name: String::new(),
            url,
            user_name,
            password,
        });
        if plain_http_confirmed {
            self.core.send(Command::ConfirmPlainHttp);
        }
    }

    /// Stop a connect attempt that waits for the confirmation of a connection without TLS.
    pub fn cancel_plain_http(&self) {
        self.core.send(Command::CancelPlainHttp);
    }

    /// Go back to the sign-in screen. The profile and the cache stay.
    pub fn sign_in_again(&self) {
        self.core.send(Command::SignInAgain);
    }

    /// Delete the profile, the saved password, and the cache.
    pub fn forget_server(&self) {
        self.core.send(Command::ForgetServer);
    }

    /// True when the app may send a request to the address. An https address is always allowed.
    /// An http address is allowed only when it is the address of the open session: the user confirmed it at the sign in.
    /// The OkHttp client of the player and the image loader call this before each request.
    pub fn allows_request(&self, url: String) -> bool {
        allows_request(&lock(&self.session), &url)
    }

    /// The address of a cover for a size in pixels, or `None` without a server. Each call gives a new address
    /// (a new login salt), so the caller makes the cache key of the image from the id and the size. The address
    /// holds the login token: give it to the image loader and to nothing else. Do not log it.
    pub fn cover_url(&self, cover_art_id: String, size: i32) -> Option<String> {
        self.core.cover_url(&cover_art_id, size)
    }

    /// A range of the albums of the library cache. `total` is the number of all rows that match the filter.
    pub async fn albums(
        &self,
        filter: ListFilter,
        offset: i32,
        limit: i32,
    ) -> Result<AlbumPage, LibraryError> {
        let page = self
            .core
            .albums(filter.into(), page_request(offset, limit))
            .await?;
        Ok(page.into())
    }

    pub async fn artists(
        &self,
        filter: ListFilter,
        offset: i32,
        limit: i32,
    ) -> Result<ArtistPage, LibraryError> {
        let page = self
            .core
            .artists(filter.into(), page_request(offset, limit))
            .await?;
        Ok(page.into())
    }

    pub async fn songs(
        &self,
        filter: ListFilter,
        offset: i32,
        limit: i32,
    ) -> Result<SongPage, LibraryError> {
        let page = self
            .core
            .songs(filter.into(), page_request(offset, limit))
            .await?;
        Ok(page.into())
    }

    pub async fn genres(
        &self,
        filter: ListFilter,
        offset: i32,
        limit: i32,
    ) -> Result<GenrePage, LibraryError> {
        let page = self
            .core
            .genres(filter.into(), page_request(offset, limit))
            .await?;
        Ok(page.into())
    }

    pub async fn playlists(
        &self,
        filter: ListFilter,
        offset: i32,
        limit: i32,
    ) -> Result<PlaylistPage, LibraryError> {
        let page = self
            .core
            .playlists(filter.into(), page_request(offset, limit))
            .await?;
        Ok(page.into())
    }

    /// One album of the library cache, or `None` when the cache has no album with the id.
    pub async fn album(&self, id: String) -> Result<Option<AlbumRow>, LibraryError> {
        Ok(self.core.album(id).await?.as_ref().map(AlbumRow::from))
    }

    /// One artist of the library cache, or `None` when the cache has no artist with the id.
    pub async fn artist(&self, id: String) -> Result<Option<ArtistRow>, LibraryError> {
        let page = self
            .core
            .artists(artist_query(&id), page_request(0, 1))
            .await?;
        Ok(page.items.first().map(ArtistRow::from))
    }

    /// One playlist of the library cache, or `None` when the cache has no playlist with the id.
    pub async fn playlist(&self, id: String) -> Result<Option<PlaylistRow>, LibraryError> {
        Ok(self
            .core
            .playlist(id)
            .await?
            .as_ref()
            .map(PlaylistRow::from))
    }

    /// The album list of a kind as the cache holds it. It is empty before the first refresh.
    pub async fn home_albums(&self, kind: AlbumListKind) -> Result<Vec<AlbumRow>, LibraryError> {
        let list = self.core.home_albums(kind.api_name().to_owned()).await?;
        Ok(list.albums.iter().map(AlbumRow::from).collect())
    }

    /// Ask the server for the album list of a kind. The answer is `None` when no request was needed:
    /// the cached list is young enough and `force` is false.
    pub async fn refresh_home_albums(
        &self,
        kind: AlbumListKind,
        force: bool,
    ) -> Result<Option<Vec<AlbumRow>>, LibraryError> {
        let list = self
            .core
            .refresh_home_albums(kind.api_name().to_owned(), force)
            .await?;
        Ok(list.map(|list| list.albums.iter().map(AlbumRow::from).collect()))
    }

    /// Ask the server to search. An empty text gives an empty result.
    pub async fn search(&self, text: String) -> Result<SearchView, LibraryError> {
        Ok(self.core.search(text, SortSpec::default()).await?.into())
    }
}

/// True when the address of the application text uses a connection without TLS (the core rule: no scheme means https).
#[uniffi::export]
pub fn address_uses_plain_http(url: String) -> bool {
    araeplay_core::is_plain_http(&url)
}

/// True when the core accepts the address (as typed) as the address of a server.
#[uniffi::export]
pub fn address_is_valid(url: String) -> bool {
    araeplay_core::is_valid_address(&url)
}

fn lock(session: &Mutex<SessionState>) -> MutexGuard<'_, SessionState> {
    session
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn allows_request(session: &SessionState, url: &str) -> bool {
    let Ok(url) = Url::parse(url) else {
        return false;
    };
    match url.scheme() {
        "https" => true,
        "http" => {
            session.phase == SessionPhase::Ready
                && Url::parse(&session.server_url).is_ok_and(|server| same_origin(&server, &url))
        }
        _ => false,
    }
}

/// The scheme, the host, and the port (the default port of the scheme when the address has none).
fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready(server_url: &str) -> SessionState {
        SessionState {
            phase: SessionPhase::Ready,
            server_url: server_url.to_owned(),
            ..SessionState::default()
        }
    }

    #[test]
    fn https_is_always_allowed_and_other_schemes_never() {
        let session = SessionState::default();
        assert!(allows_request(&session, "https://music.example/rest/ping"));
        assert!(!allows_request(&session, "ftp://music.example/file"));
        assert!(!allows_request(&session, "not a url"));
    }

    #[test]
    fn http_is_allowed_only_for_the_origin_of_the_open_session() {
        let session = ready("http://192.0.2.10:4533");
        assert!(allows_request(
            &session,
            "http://192.0.2.10:4533/rest/stream?id=1"
        ));
        assert!(!allows_request(
            &session,
            "http://192.0.2.10:4534/rest/stream"
        ));
        assert!(!allows_request(
            &session,
            "http://192.0.2.11:4533/rest/stream"
        ));
        assert!(allows_request(
            &session,
            "https://192.0.2.10:4533/rest/stream"
        ));
    }

    #[test]
    fn http_is_refused_without_an_open_session() {
        let mut session = ready("http://192.0.2.10:4533");
        session.phase = SessionPhase::Connecting;
        assert!(!allows_request(
            &session,
            "http://192.0.2.10:4533/rest/ping"
        ));
        assert!(!allows_request(
            &SessionState::default(),
            "http://192.0.2.10:4533/rest/ping"
        ));
    }

    #[test]
    fn the_default_port_of_the_scheme_counts() {
        let session = ready("http://music.example");
        assert!(allows_request(
            &session,
            "http://music.example:80/rest/ping"
        ));
        assert!(allows_request(&session, "http://MUSIC.example/rest/ping"));
        assert!(!allows_request(
            &session,
            "http://music.example:8080/rest/ping"
        ));
    }

    #[test]
    fn an_address_with_no_scheme_uses_https() {
        assert!(!address_uses_plain_http("music.example".to_owned()));
        assert!(address_uses_plain_http("http://music.example".to_owned()));
        assert!(address_uses_plain_http("HTTP://music.example".to_owned()));
    }

    #[test]
    fn an_address_needs_a_host() {
        assert!(address_is_valid("music.example:4533".to_owned()));
        assert!(address_is_valid("http://192.0.2.10:4533".to_owned()));
        assert!(!address_is_valid(String::new()));
        assert!(!address_is_valid("http://".to_owned()));
        assert!(!address_is_valid("ftp://music.example".to_owned()));
    }
}
