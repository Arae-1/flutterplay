// SPDX-License-Identifier: GPL-3.0-or-later
//! The handle of the core for Kotlin: the start, the commands that the sign-in screen needs, and the updates.

use std::sync::{Arc, Mutex, MutexGuard};

use araeplay_core::{
    Command, Core, CoreConfig, Platform, SessionPhase, SessionState, Update, system_tracker_clock,
};
use araeplay_platform::Paths;
use araeplay_queue::RepeatMode;
use araeplay_store::SortSpec;
use url::Url;

use crate::library::{
    AlbumListKind, AlbumPage, AlbumRow, ArtistPage, ArtistRow, GenrePage, LibraryError, ListFilter,
    ListKind, PlaylistPage, PlaylistRow, SearchView, SectionStart, SongPage, artist_query,
    page_request,
};
use crate::playback::{
    MarkKind, PlayerView, QueueChange, RepeatView, SleepModeView, SleepView, StreamFormatView,
    StreamView,
};
use crate::player::{AudioBridge, ForeignAudioPlayer};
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
        player: Arc<dyn ForeignAudioPlayer>,
        listener: Arc<dyn UpdateListener>,
    ) -> Arc<Self> {
        let platform = Platform {
            paths: Arc::new(paths),
            secrets: Arc::new(SecretBridge(secrets)),
            player: Box::new(move |events| AudioBridge::attach(player, events)),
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
                let mut sent_player: Option<PlayerView> = None;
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
                        Update::Player(state) => {
                            let view = PlayerView::from(&state);
                            if sent_player.as_ref() != Some(&view) {
                                sent_player = Some(view.clone());
                                listener.on_update(CoreUpdate::Player { player: view });
                            }
                        }
                        Update::Queue(diff) => listener.on_update(CoreUpdate::Queue {
                            change: QueueChange::from(diff),
                        }),
                        Update::QueueOrder(entry_ids) => {
                            listener.on_update(CoreUpdate::UpNext { entry_ids });
                        }
                        Update::SleepTimer(state) => listener.on_update(CoreUpdate::SleepTimer {
                            sleep: SleepView::from(&state),
                        }),
                        Update::StreamInfo(info) => listener.on_update(CoreUpdate::Stream {
                            stream: StreamView::from(&info),
                        }),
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

    /// Remove the confirmation of the plain HTTP address from the saved profile and go back to the sign-in screen.
    /// The password stays in the secret store. The next sign in to the address asks for the confirmation again.
    pub fn revoke_plain_http(&self) {
        self.core.send(Command::RevokePlainHttp);
    }

    /// Set the maximum bit rate of the streams in kilobits per second. 0 means no limit. The core accepts the values
    /// 0, 64, 96, 128, 192, 256, and 320 and ignores any other value. The next stream address of the player has the limit.
    /// The core does not keep the value: the app sets it at each start.
    pub fn set_max_stream_bit_rate(&self, kbps: i32) {
        self.core.send(Command::SetMaxStreamBitRate(kbps));
    }

    /// Set the format that the server transcodes the streams to. The next stream address of the player has the format.
    /// `ServerDefault` adds no format to the address. The server transcodes a song of another format.
    /// The core does not keep the value: the app sets it at each start.
    pub fn set_stream_format(&self, format: StreamFormatView) {
        self.core.send(Command::SetStreamFormat(format.into()));
    }

    /// True when the app may send a request to the address. An https address is always allowed.
    /// An http address is allowed only when it is the address of the open session: the user confirmed it at the sign in.
    /// The OkHttp client of the player and the image loader call this before each request.
    pub fn allows_request(&self, url: String) -> bool {
        allows_request(&lock(&self.session), &url)
    }

    /// Replace the queue with the songs (ids of the library cache) and play the song at `start`.
    pub fn play_songs(&self, song_ids: Vec<String>, start: u32) {
        self.core.send(Command::Play {
            song_ids,
            start: start as usize,
        });
    }

    /// Replace the queue with the songs of a list and play the song at `row` of the list. A list of more than
    /// `MAX_LIST_SONGS` songs gives the window of that size around the row. With the shuffle on, the queue plays the
    /// songs in shuffled order and starts with the song at `row`.
    pub async fn play_list(&self, filter: ListFilter, row: i32) -> Result<(), LibraryError> {
        let (song_ids, start) = self.list_song_ids(filter, row).await?;
        if !song_ids.is_empty() {
            self.core.send(Command::Play {
                song_ids,
                start: start.max(0) as usize,
            });
        }
        Ok(())
    }

    /// Turn the shuffle mode on, replace the queue with the songs of a list, and play a random song of the list.
    /// A list of more than `MAX_LIST_SONGS` songs gives its first `MAX_LIST_SONGS` songs.
    pub async fn shuffle_list(&self, filter: ListFilter) -> Result<(), LibraryError> {
        let (song_ids, _) = self.list_song_ids(filter, 0).await?;
        if !song_ids.is_empty() {
            self.core.send(Command::PlayShuffled { song_ids });
        }
        Ok(())
    }

    /// Put the songs of a list after the song that plays now.
    pub async fn queue_list_next(&self, filter: ListFilter) -> Result<(), LibraryError> {
        let (song_ids, _) = self.list_song_ids(filter, 0).await?;
        if !song_ids.is_empty() {
            self.core.send(Command::QueuePlayNext { song_ids });
        }
        Ok(())
    }

    /// Put the songs of a list at the end of the queue.
    pub async fn queue_list_end(&self, filter: ListFilter) -> Result<(), LibraryError> {
        let (song_ids, _) = self.list_song_ids(filter, 0).await?;
        if !song_ids.is_empty() {
            self.core.send(Command::QueueAppend { song_ids });
        }
        Ok(())
    }

    pub fn pause(&self) {
        self.core.send(Command::Pause);
    }

    pub fn resume(&self) {
        self.core.send(Command::Resume);
    }

    pub fn toggle_play_pause(&self) {
        self.core.send(Command::TogglePlayPause);
    }

    pub fn next(&self) {
        self.core.send(Command::Next);
    }

    pub fn previous(&self) {
        self.core.send(Command::Previous);
    }

    pub fn seek(&self, position_ms: i64) {
        self.core.send(Command::Seek { position_ms });
    }

    pub fn set_shuffle(&self, shuffle: bool) {
        self.core.send(Command::SetShuffle(shuffle));
    }

    pub fn set_repeat(&self, repeat: RepeatView) {
        self.core.send(Command::SetRepeat(RepeatMode::from(repeat)));
    }

    pub fn set_speed(&self, speed: f64) {
        self.core.send(Command::SetSpeed(speed));
    }

    /// Start the sleep timer for a time in minutes, or for the end of the song, the album, or the queue.
    /// `Off` cancels the timer. The minutes count only for `Time`.
    pub fn start_sleep_timer(&self, mode: SleepModeView, minutes: i32) {
        self.core.send(match mode {
            SleepModeView::Off => Command::CancelSleepTimer,
            SleepModeView::Time => Command::StartSleepTimer { minutes },
            end => Command::StartSleepTimerAtEnd(end.into()),
        });
    }

    /// Play the entry at a row of the queue.
    pub fn play_index(&self, row: u32) {
        self.core.send(Command::PlayIndex(row as usize));
    }

    pub fn queue_play_next(&self, song_ids: Vec<String>) {
        self.core.send(Command::QueuePlayNext { song_ids });
    }

    pub fn queue_append(&self, song_ids: Vec<String>) {
        self.core.send(Command::QueueAppend { song_ids });
    }

    pub fn queue_remove(&self, entry_ids: Vec<u64>) {
        self.core.send(Command::QueueRemove { entry_ids });
    }

    /// Move the entry, so that it ends at row `to` of the queue.
    pub fn queue_move(&self, entry_id: u64, to: u32) {
        self.core.send(Command::QueueMove {
            entry_id,
            to: to as usize,
        });
    }

    pub fn queue_clear(&self) {
        self.core.send(Command::QueueClear);
    }

    /// Mark a song, an album, or an artist as a favourite, or take the mark away.
    pub fn set_favourite(&self, kind: MarkKind, id: String, favourite: bool) {
        let kind = kind.into();
        self.core.send(if favourite {
            Command::Star { kind, id }
        } else {
            Command::Unstar { kind, id }
        });
    }

    /// Set the rating of a song from 1 to 5. A rating of 0 takes the rating away.
    pub fn set_rating(&self, song_id: String, rating: i32) {
        self.core.send(Command::SetRating { song_id, rating });
    }

    pub fn playlist_add_songs(&self, playlist_id: String, song_ids: Vec<String>) {
        self.core.send(Command::PlaylistAddSongs {
            id: playlist_id,
            song_ids,
        });
    }

    /// Create a private playlist with the songs.
    pub fn playlist_create(&self, name: String, song_ids: Vec<String>) {
        self.core.send(Command::PlaylistCreate {
            name,
            public: false,
            song_ids,
        });
    }

    /// Create a private playlist with the songs of the queue.
    pub fn playlist_create_from_queue(&self, name: String) {
        self.core.send(Command::PlaylistCreateFromQueue {
            name,
            public: false,
        });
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

    /// The sections of a list: the letter and the offset of the first row of each, in the order of the list.
    /// The answer is empty when the list is not sorted by name. The rows of the same list have the same letters in `section`.
    pub async fn sections(
        &self,
        kind: ListKind,
        filter: ListFilter,
    ) -> Result<Vec<SectionStart>, LibraryError> {
        let sections = self.core.sections(kind.into(), filter.into()).await?;
        Ok(sections.into_iter().map(SectionStart::from).collect())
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

impl CoreHandle {
    /// The ids of the songs of a list, and the row of the start in them (see `list_window`).
    async fn list_song_ids(
        &self,
        filter: ListFilter,
        row: i32,
    ) -> Result<(Vec<String>, i32), LibraryError> {
        let query: araeplay_store::LibraryQuery = filter.into();
        let total = self
            .core
            .songs(query.clone(), page_request(0, 1))
            .await?
            .total_count;
        let (first, start) = list_window(total, row);
        let page = self
            .core
            .songs(query, page_request(first, MAX_LIST_SONGS))
            .await?;
        Ok((
            page.items.iter().map(|song| song.id.clone()).collect(),
            start,
        ))
    }
}

/// The most songs that one list gives to the queue.
const MAX_LIST_SONGS: i32 = 5000;

/// The first row to read and the row of the song to start with, for a list of `total` songs.
fn list_window(total: i32, row: i32) -> (i32, i32) {
    let row = row.clamp(0, (total - 1).max(0));
    if total <= MAX_LIST_SONGS {
        return (0, row);
    }
    let first = (row - MAX_LIST_SONGS / 2).clamp(0, total - MAX_LIST_SONGS);
    (first, row - first)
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
    fn a_short_list_starts_at_its_row_and_a_long_list_gives_a_window() {
        assert_eq!(list_window(10, 4), (0, 4));
        assert_eq!(list_window(10, 40), (0, 9));
        assert_eq!(list_window(0, 3), (0, 0));
        assert_eq!(list_window(9000, 100), (0, 100));
        assert_eq!(list_window(9000, 4500), (2000, 2500));
        assert_eq!(list_window(9000, 8999), (4000, 4999));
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

    /// Collects the updates that the core sends to Kotlin.
    #[derive(Default)]
    struct Collector(Mutex<Vec<CoreUpdate>>);

    impl UpdateListener for Collector {
        fn on_update(&self, update: CoreUpdate) {
            self.0.lock().expect("lock").push(update);
        }
    }

    impl Collector {
        /// The state of the player and the play order, as the last updates give them.
        fn last_player(&self) -> Option<PlayerView> {
            self.0
                .lock()
                .expect("lock")
                .iter()
                .rev()
                .find_map(|update| match update {
                    CoreUpdate::Player { player } => Some(player.clone()),
                    _ => None,
                })
        }

        fn last_up_next(&self) -> Option<Vec<u64>> {
            self.0
                .lock()
                .expect("lock")
                .iter()
                .rev()
                .find_map(|update| match update {
                    CoreUpdate::UpNext { entry_ids } => Some(entry_ids.clone()),
                    _ => None,
                })
        }
    }

    /// A player that does nothing. It reports the capabilities of the player of Android through the bridge.
    struct SilentPlayer;

    impl ForeignAudioPlayer for SilentPlayer {
        fn attach(&self, _events: Arc<crate::player::PlayerEventSink>) {}
        fn load(&self, _request: crate::player::LoadSpec) {}
        fn set_paused(&self, _paused: bool) {}
        fn seek(&self, _position_ms: u64) {}
        fn set_speed(&self, _speed: f64) {}
        fn set_pitch_correction(&self, _enabled: bool) {}
        fn set_volume(&self, _volume: f32) {}
        fn set_next(&self, _next: Option<crate::player::NextTrackSpec>) {}
        fn can_seek_to(&self, _position_ms: u64) -> bool {
            false
        }
    }

    struct NoSecrets;

    #[async_trait::async_trait]
    impl ForeignSecretStore for NoSecrets {
        async fn get(&self, _key: String) -> Result<Option<String>, crate::secrets::SecretFailure> {
            Ok(None)
        }
        async fn put(
            &self,
            _key: String,
            _secret: String,
        ) -> Result<(), crate::secrets::SecretFailure> {
            Ok(())
        }
        async fn delete(&self, _key: String) -> Result<(), crate::secrets::SecretFailure> {
            Ok(())
        }
    }

    fn wait_for(what: &str, mut condition: impl FnMut() -> bool) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !condition() {
            assert!(
                std::time::Instant::now() < end,
                "timeout while waiting for: {what}"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn the_shuffle_command_changes_the_player_state_and_the_up_next_order() {
        let directory =
            std::env::temp_dir().join(format!("araeplay-shuffle-{}", std::process::id()));
        let folder = |name: &str| directory.join(name).display().to_string();
        let paths = AppPaths {
            data_dir: folder("data"),
            cache_dir: folder("cache"),
            config_dir: folder("config"),
            download_dir: folder("downloads"),
        };
        let collector = Arc::new(Collector::default());
        let handle = CoreHandle::start(
            paths,
            Arc::new(NoSecrets),
            Arc::new(SilentPlayer),
            collector.clone(),
        );
        let songs: Vec<araeplay_types::Song> = (0..20)
            .map(|number| araeplay_types::Song {
                id: format!("song-{number}"),
                title: format!("Song {number}"),
                ..araeplay_types::Song::default()
            })
            .collect();
        handle.core.send(Command::PlaySongs { songs, start: 0 });
        wait_for("the order of the rows", || {
            collector
                .last_up_next()
                .is_some_and(|order| order.len() == 19)
        });
        let rows = collector.last_up_next().expect("an order");
        assert!(rows.windows(2).all(|pair| pair[0] < pair[1]));

        handle.set_shuffle(true);
        wait_for("the shuffle", || {
            collector.last_player().is_some_and(|player| player.shuffle)
                && collector.last_up_next().is_some_and(|order| order != rows)
        });
        let mut sorted = collector.last_up_next().expect("an order");
        sorted.sort_unstable();
        assert_eq!(sorted, rows);

        handle.set_shuffle(false);
        wait_for("the shuffle off", || {
            collector
                .last_player()
                .is_some_and(|player| !player.shuffle)
                && collector.last_up_next().is_some_and(|order| order == rows)
        });
        let _ = std::fs::remove_dir_all(&directory);
    }
}
