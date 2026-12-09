// SPDX-License-Identifier: GPL-3.0-or-later
//! Multi-provider metadata resolver for artist information, external portraits, and Cover Art Archive fallback.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flutterplay_api::{ApiTransport, Gate, HttpTransport, SubsonicClient, Url};
use flutterplay_types::{
    ApiError, ApiResult, Artist, ArtistInfo, ErrorKind, MetadataConfig, MetadataProvider,
};

use crate::library::LibraryDb;
use crate::queries::ARTIST_INFO_SIMILAR_COUNT;

use super::coverartarchive::CoverArtArchiveClient;
use super::listenbrainz::ListenBrainzClient;
use super::musicbrainz::{MusicBrainzArtist, MusicBrainzClient};
use super::theaudiodb::TheAudioDbClient;
use super::wikipedia::{WikipediaClient, title_from_wikipedia_url};
use super::{DEFAULT_TIMEOUT, checked_web_address, is_valid_image_payload, metadata_image_get};

/// Synthetic cover art ID prefix for external artist portrait URLs backed by `ArtistInfoStore`.
pub const EXTERNAL_ARTIST_COVER_PREFIX: &str = "ext:artist:";

/// Synthetic cover art ID prefix for Cover Art Archive album artwork backed by `LibraryStore`.
pub const CAA_ALBUM_COVER_PREFIX: &str = "caa:album:";

/// Build the synthetic cover art ID for an artist's external portrait (`ext:artist:<artist_id>`).
pub fn external_artist_cover_id(artist_id: &str) -> String {
    if artist_id.is_empty() {
        String::new()
    } else {
        format!("{EXTERNAL_ARTIST_COVER_PREFIX}{artist_id}")
    }
}

/// Build the synthetic cover art ID for an album's Cover Art Archive cover (`caa:album:<album_id>`).
pub fn caa_album_cover_id(album_id: &str) -> String {
    if album_id.is_empty() {
        String::new()
    } else {
        format!("{CAA_ALBUM_COVER_PREFIX}{album_id}")
    }
}

/// Coordinates external metadata providers with isolated transports and respects [`MetadataConfig`].
pub(crate) struct MetadataResolver {
    musicbrainz: Arc<MusicBrainzClient>,
    wikipedia: Arc<WikipediaClient>,
    listenbrainz: Arc<ListenBrainzClient>,
    coverartarchive: Arc<CoverArtArchiveClient>,
    theaudiodb: Arc<TheAudioDbClient>,
    /// Isolated transport for fetching external image URLs (Wikimedia, TheAudioDB, etc.)
    /// without ever leaking Navidrome credentials or touching the Subsonic API observer.
    image_transport: Arc<ApiTransport>,
    allow_plain_http_images: bool,
    image_timeout: Duration,
    /// In-memory cache of resolved Cover Art Archive URLs keyed by normalized `(album, artist)`.
    cover_url_cache: Mutex<HashMap<(String, String), Option<String>>>,
}

impl MetadataResolver {
    const MAX_COVER_URL_CACHE_ENTRIES: usize = 1024;

    pub(crate) fn new(transport: Arc<dyn HttpTransport>) -> Self {
        Self {
            musicbrainz: Arc::new(MusicBrainzClient::new(Arc::clone(&transport))),
            wikipedia: Arc::new(WikipediaClient::new(Arc::clone(&transport))),
            listenbrainz: Arc::new(ListenBrainzClient::new(Arc::clone(&transport))),
            coverartarchive: Arc::new(CoverArtArchiveClient::new(Arc::clone(&transport))),
            theaudiodb: Arc::new(TheAudioDbClient::new(Arc::clone(&transport))),
            image_transport: ApiTransport::new(transport),
            allow_plain_http_images: false,
            image_timeout: DEFAULT_TIMEOUT,
            cover_url_cache: Mutex::new(HashMap::new()),
        }
    }

    /// Resolve artist metadata across all enabled providers in configured priority order.
    pub(crate) async fn resolve_artist_info(
        &self,
        artist_id: &str,
        artist_name: &str,
        config: &MetadataConfig,
        subsonic: &SubsonicClient,
        library: &LibraryDb,
    ) -> ApiResult<ArtistInfo> {
        let mut info = ArtistInfo::default();
        let mut sources: Vec<&'static str> = Vec::new();
        let mut mb_artist: Option<MusicBrainzArtist> = None;
        let mut searched_mbid = false;
        let mut looked_up_mb = false;
        let mut any_succeeded = false;
        let mut first_error: Option<ApiError> = None;

        for provider in config.active_providers() {
            match provider {
                MetadataProvider::Subsonic => {
                    let needs_subsonic = info.biography.is_empty()
                        || info.last_fm_url.is_empty()
                        || info.musicbrainz_id.is_empty()
                        || info.similar_artists.is_empty();
                    if !needs_subsonic {
                        continue;
                    }
                    match subsonic
                        .get_artist_info(artist_id, ARTIST_INFO_SIMILAR_COUNT)
                        .await
                    {
                        Ok(sub) => {
                            any_succeeded = true;
                            let mut contributed = false;
                            if info.biography.is_empty() && !sub.biography.is_empty() {
                                info.biography = sub.biography;
                                contributed = true;
                            }
                            if info.last_fm_url.is_empty() && !sub.last_fm_url.is_empty() {
                                info.last_fm_url = sub.last_fm_url;
                                contributed = true;
                            }
                            if info.musicbrainz_id.is_empty() && !sub.musicbrainz_id.is_empty() {
                                info.musicbrainz_id = sub.musicbrainz_id;
                                contributed = true;
                            }
                            if info.similar_artists.is_empty() && !sub.similar_artists.is_empty() {
                                info.similar_artists = sub.similar_artists;
                                contributed = true;
                            }
                            if contributed {
                                push_source(&mut sources, MetadataProvider::Subsonic.id());
                            }
                        }
                        Err(err) => {
                            if first_error.is_none() {
                                first_error = Some(err);
                            }
                        }
                    }
                }

                MetadataProvider::MusicBrainz => {
                    let needs_mb = info.musicbrainz_id.is_empty()
                        || info.wikipedia_url.is_empty()
                        || info.last_fm_url.is_empty();
                    if !needs_mb {
                        continue;
                    }
                    let mut contributed = false;
                    if info.musicbrainz_id.is_empty() && !searched_mbid && !artist_name.is_empty() {
                        searched_mbid = true;
                        if let Some(mbid) = self.musicbrainz.search_artist(artist_name).await {
                            info.musicbrainz_id = mbid;
                            contributed = true;
                            any_succeeded = true;
                        }
                    }
                    if !info.musicbrainz_id.is_empty() && !looked_up_mb {
                        looked_up_mb = true;
                        if let Some(found) =
                            self.musicbrainz.lookup_artist(&info.musicbrainz_id).await
                        {
                            any_succeeded = true;
                            if info.wikipedia_url.is_empty()
                                && let Some(ref url) = found.wikipedia_url
                            {
                                info.wikipedia_url = url.clone();
                                contributed = true;
                            }
                            if info.last_fm_url.is_empty()
                                && let Some(ref url) = found.last_fm_url
                            {
                                info.last_fm_url = url.clone();
                                contributed = true;
                            }
                            mb_artist = Some(found);
                        }
                    }
                    if contributed {
                        push_source(&mut sources, MetadataProvider::MusicBrainz.id());
                    }
                }

                MetadataProvider::Wikipedia => {
                    let needs_wiki = info.biography.is_empty()
                        || info.wikipedia_url.is_empty()
                        || info.image_url.is_empty();
                    if !needs_wiki {
                        continue;
                    }

                    // Ensure we have MBID + MusicBrainz url-rels if we don't yet have a Wikidata QID or Wikipedia URL.
                    if mb_artist.is_none() && info.wikipedia_url.is_empty() {
                        if info.musicbrainz_id.is_empty()
                            && !searched_mbid
                            && !artist_name.is_empty()
                        {
                            searched_mbid = true;
                            if let Some(mbid) = self.musicbrainz.search_artist(artist_name).await {
                                info.musicbrainz_id = mbid;
                                any_succeeded = true;
                            }
                        }
                        if !info.musicbrainz_id.is_empty() && !looked_up_mb {
                            looked_up_mb = true;
                            mb_artist = self.musicbrainz.lookup_artist(&info.musicbrainz_id).await;
                        }
                    }

                    let mut title: Option<String> = mb_artist
                        .as_ref()
                        .and_then(|a| a.wikipedia_url.as_deref())
                        .or_else(|| {
                            (!info.wikipedia_url.is_empty()).then_some(info.wikipedia_url.as_str())
                        })
                        .and_then(title_from_wikipedia_url);
                    let mut p18_fallback: Option<String> = None;

                    if let Some(qid) = mb_artist.as_ref().and_then(|a| a.wikidata_id.as_deref())
                        && let Some(entity) = self.wikipedia.fetch_from_wikidata(qid).await
                    {
                        any_succeeded = true;
                        if let Some(enwiki) = entity.enwiki_title {
                            title = Some(enwiki);
                        }
                        p18_fallback = entity.p18_image_url;
                    }

                    let mut contributed = false;
                    if let Some(page_title) = title
                        && let Some(summary) = self.wikipedia.fetch_page_summary(&page_title).await
                    {
                        any_succeeded = true;
                        if info.biography.is_empty() && !summary.biography.is_empty() {
                            info.biography = summary.biography;
                            contributed = true;
                        }
                        if info.wikipedia_url.is_empty() && !summary.wikipedia_url.is_empty() {
                            info.wikipedia_url = summary.wikipedia_url;
                            contributed = true;
                        }
                        if info.image_url.is_empty() && !summary.image_url.is_empty() {
                            info.image_url = summary.image_url;
                            contributed = true;
                        }
                    }

                    if info.image_url.is_empty()
                        && let Some(p18_url) = p18_fallback
                    {
                        info.image_url = p18_url;
                        contributed = true;
                    }

                    if contributed {
                        push_source(&mut sources, MetadataProvider::Wikipedia.id());
                    }
                }

                MetadataProvider::ListenBrainz => {
                    if !info.similar_artists.is_empty() {
                        continue;
                    }
                    if info.musicbrainz_id.is_empty() && !searched_mbid && !artist_name.is_empty() {
                        searched_mbid = true;
                        if let Some(mbid) = self.musicbrainz.search_artist(artist_name).await {
                            info.musicbrainz_id = mbid;
                            any_succeeded = true;
                        }
                    }
                    if info.musicbrainz_id.is_empty() {
                        continue;
                    }
                    let hits = self
                        .listenbrainz
                        .similar_artists(&info.musicbrainz_id)
                        .await;
                    if hits.is_empty() {
                        continue;
                    }
                    any_succeeded = true;
                    let names: Vec<String> = hits.into_iter().map(|h| h.name).collect();
                    let seed_id = artist_id.to_owned();
                    let limit = usize::try_from(ARTIST_INFO_SIMILAR_COUNT).unwrap_or(20);
                    let matched: Vec<Artist> = library
                        .run(move |store| {
                            store.match_artists_by_names_nocase(&names, &seed_id, limit)
                        })
                        .await
                        .unwrap_or_default();
                    if !matched.is_empty() {
                        info.similar_artists = matched;
                        push_source(&mut sources, MetadataProvider::ListenBrainz.id());
                    }
                }

                MetadataProvider::TheAudioDb => {
                    let needs_tadb = info.biography.is_empty()
                        || info.image_url.is_empty()
                        || info.musicbrainz_id.is_empty();
                    if !needs_tadb {
                        continue;
                    }
                    let mbid =
                        (!info.musicbrainz_id.is_empty()).then_some(info.musicbrainz_id.as_str());
                    if let Some(found) = self
                        .theaudiodb
                        .lookup_artist(artist_name, mbid, &config.theaudiodb_api_key)
                        .await
                    {
                        any_succeeded = true;
                        let mut contributed = false;
                        if info.biography.is_empty() && !found.biography.is_empty() {
                            info.biography = found.biography;
                            contributed = true;
                        }
                        if info.image_url.is_empty() && !found.image_url.is_empty() {
                            info.image_url = found.image_url;
                            contributed = true;
                        }
                        if info.musicbrainz_id.is_empty() && !found.musicbrainz_id.is_empty() {
                            info.musicbrainz_id = found.musicbrainz_id;
                            contributed = true;
                        }
                        if contributed {
                            push_source(&mut sources, MetadataProvider::TheAudioDb.id());
                        }
                    }
                }

                MetadataProvider::CoverArtArchive => {
                    // Album cover art provider; handled in cover art resolution.
                }
            }
        }

        info.source = sources.join(",");
        if !any_succeeded && let Some(err) = first_error {
            return Err(err);
        }
        Ok(info)
    }

    /// Fetch album cover art from Cover Art Archive by looking up the release-group MBID via MusicBrainz.
    pub(crate) async fn fetch_album_cover_from_caa(
        &self,
        album_title: &str,
        artist_name: &str,
        size: i32,
    ) -> Option<Vec<u8>> {
        let rg_mbid = self
            .musicbrainz
            .search_release_group(album_title, artist_name)
            .await?;
        self.coverartarchive
            .fetch_release_group_front(&rg_mbid, size)
            .await
    }

    /// Resolve and verify the public Cover Art Archive `front-500` URL for `(album_title, artist_name)`.
    /// Results are cached in memory by normalized `(album, artist)` so repeated queries do not hit the network.
    pub(crate) async fn resolve_album_cover_url(
        &self,
        album_title: &str,
        artist_name: &str,
    ) -> Option<String> {
        let album = album_title.trim();
        let artist = artist_name.trim();
        if album.is_empty() {
            return None;
        }
        let key = (album.to_lowercase(), artist.to_lowercase());
        {
            let cache = self
                .cover_url_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(cached) = cache.get(&key) {
                return cached.clone();
            }
        }

        let resolved = match self.musicbrainz.search_release_group(album, artist).await {
            Some(rg_mbid) => {
                self.coverartarchive
                    .verify_release_group_front_url(&rg_mbid, 500)
                    .await
            }
            None => None,
        };

        let mut cache = self
            .cover_url_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if cache.len() >= Self::MAX_COVER_URL_CACHE_ENTRIES {
            cache.clear();
        }
        cache.insert(key, resolved.clone());
        resolved
    }

    /// Fetch an external artist portrait image URL through an isolated transport (no Subsonic credentials).
    pub(crate) async fn fetch_external_image(&self, raw_url: &str) -> ApiResult<Vec<u8>> {
        let Some(valid) = checked_web_address(raw_url) else {
            return Err(ApiError::new(
                ErrorKind::Server,
                "Invalid external image URL.",
                0,
            ));
        };
        let url = Url::parse(&valid)
            .map_err(|_| ApiError::new(ErrorKind::Server, "Invalid external image URL.", 0))?;
        if !self.allow_plain_http_images && url.scheme() != "https" {
            return Err(ApiError::new(
                ErrorKind::Server,
                "External image URL must use HTTPS.",
                0,
            ));
        }
        let request = metadata_image_get(url, self.image_timeout);
        let response = self.image_transport.fetch(request, Gate::Respect).await?;
        let content_type = response.header("Content-Type").unwrap_or_default();
        if response.status != 200 || !is_valid_image_payload(content_type, &response.body) {
            return Err(ApiError::new(
                ErrorKind::Server,
                format!("External image host did not return a valid image ({content_type})."),
                0,
            ));
        }
        Ok(response.body)
    }
}

fn push_source(sources: &mut Vec<&'static str>, id: &'static str) {
    if !sources.contains(&id) {
        sources.push(id);
    }
}

#[cfg(test)]
impl MetadataResolver {
    /// Test constructor with zero MusicBrainz rate-limit delay and optional plain-HTTP image support.
    pub(crate) fn for_test(transport: Arc<dyn HttpTransport>, allow_plain_http: bool) -> Self {
        Self {
            musicbrainz: Arc::new(MusicBrainzClient::for_test(
                Arc::clone(&transport),
                MusicBrainzClient::DEFAULT_BASE_URL,
                allow_plain_http,
                Duration::ZERO,
            )),
            wikipedia: Arc::new(WikipediaClient::for_test(
                Arc::clone(&transport),
                WikipediaClient::DEFAULT_WIKIDATA_BASE_URL,
                WikipediaClient::DEFAULT_WIKIPEDIA_BASE_URL,
                allow_plain_http,
            )),
            listenbrainz: Arc::new(ListenBrainzClient::for_test(
                Arc::clone(&transport),
                ListenBrainzClient::DEFAULT_BASE_URL,
                allow_plain_http,
            )),
            coverartarchive: Arc::new(CoverArtArchiveClient::for_test(
                Arc::clone(&transport),
                CoverArtArchiveClient::DEFAULT_BASE_URL,
                allow_plain_http,
            )),
            theaudiodb: Arc::new(TheAudioDbClient::for_test(
                Arc::clone(&transport),
                TheAudioDbClient::DEFAULT_BASE_URL,
                allow_plain_http,
            )),
            image_transport: ApiTransport::new(transport),
            allow_plain_http_images: allow_plain_http,
            image_timeout: DEFAULT_TIMEOUT,
            cover_url_cache: Mutex::new(HashMap::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::RecordingTransport;
    use flutterplay_types::ServerProfile;

    const MBID: &str = "a74b1b7f-71a5-4011-9441-d0b5e4122711";

    fn setup_library(artists: &[(&str, &str)]) -> LibraryDb {
        let mut store = flutterplay_store::LibraryStore::new();
        store.open_in_memory().expect("open db");
        let list: Vec<Artist> = artists
            .iter()
            .map(|(id, name)| Artist {
                id: (*id).to_owned(),
                name: (*name).to_owned(),
                ..Artist::default()
            })
            .collect();
        store.upsert_artists(&list, 1).expect("seed artists");
        LibraryDb::new(store)
    }

    fn subsonic_client(transport: Arc<dyn HttpTransport>) -> SubsonicClient {
        SubsonicClient::new(
            ServerProfile::new("https://music.example", "user"),
            "password",
            ApiTransport::new(transport),
        )
    }

    fn seed_external_routes(transport: &RecordingTransport) {
        transport.route(
            "",
            r#"{"artists":[{"id":"a74b1b7f-71a5-4011-9441-d0b5e4122711","name":"Radiohead","score":100}]}"#,
        );
        transport.route(
            MBID,
            r#"{
                "id": "a74b1b7f-71a5-4011-9441-d0b5e4122711",
                "relations": [
                    {"type": "wikidata", "url": {"resource": "https://www.wikidata.org/wiki/Q44190"}},
                    {"type": "last.fm", "url": {"resource": "https://www.last.fm/music/Radiohead"}}
                ]
            }"#,
        );
        transport.route(
            "api.php",
            r#"{
                "entities": {
                    "Q44190": {
                        "sitelinks": {"enwiki": {"title": "Radiohead"}},
                        "claims": {
                            "P18": [{"mainsnak": {"datavalue": {"value": "Radiohead.jpg"}}}]
                        }
                    }
                }
            }"#,
        );
        transport.route(
            "Radiohead",
            r#"{
                "extract": "Wikipedia biography of Radiohead.",
                "thumbnail": {"source": "https://upload.wikimedia.org/wikipedia/commons/rh.jpg"},
                "content_urls": {"desktop": {"page": "https://en.wikipedia.org/wiki/Radiohead"}}
            }"#,
        );
        transport.route(
            "json",
            r#"[
                {"name": "Radiohead", "artist_mbid": "a74b1b7f-71a5-4011-9441-d0b5e4122711", "score": 9999},
                {"name": "thom yorke", "artist_mbid": "8ed2e0b3-aa4c-4e13-bec3-dc7393ed4d6b", "score": 1200},
                {"name": "Not In Library", "artist_mbid": "11111111-1111-4111-8111-111111111111", "score": 900},
                {"name": "Blur", "artist_mbid": "ba853904-ae25-4ebb-89d6-c44cfbd71bd2", "score": 500}
            ]"#,
        );
    }

    #[tokio::test]
    async fn subsonic_first_fills_gaps_from_external_providers_and_records_sources() {
        let transport = RecordingTransport::ok();
        transport.route(
            "getArtistInfo2",
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","artistInfo2":{"biography":"Subsonic bio.","musicBrainzId":"a74b1b7f-71a5-4011-9441-d0b5e4122711"}}}"#,
        );
        seed_external_routes(&transport);

        let db = setup_library(&[("ar1", "Radiohead"), ("ar2", "Thom Yorke"), ("ar3", "Blur")]);
        let resolver = MetadataResolver::for_test(transport.clone(), false);
        let subsonic = subsonic_client(transport);
        let config = MetadataConfig::default();

        let info = resolver
            .resolve_artist_info("ar1", "Radiohead", &config, &subsonic, &db)
            .await
            .expect("resolved");

        assert_eq!(info.biography, "Subsonic bio.");
        assert_eq!(info.musicbrainz_id, MBID);
        assert_eq!(info.last_fm_url, "https://www.last.fm/music/Radiohead");
        assert_eq!(
            info.wikipedia_url,
            "https://en.wikipedia.org/wiki/Radiohead"
        );
        assert_eq!(
            info.image_url,
            "https://upload.wikimedia.org/wikipedia/commons/rh.jpg"
        );
        let similar_ids: Vec<&str> = info.similar_artists.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(similar_ids, vec!["ar2", "ar3"]);
        assert_eq!(info.source, "subsonic,musicbrainz,wikipedia,listenbrainz");
    }

    #[tokio::test]
    async fn wikipedia_first_overrides_subsonic_biography() {
        let transport = RecordingTransport::ok();
        transport.route(
            "getArtistInfo2",
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","artistInfo2":{"biography":"Subsonic bio."}}}"#,
        );
        seed_external_routes(&transport);

        let db = setup_library(&[("ar1", "Radiohead"), ("ar2", "Thom Yorke")]);
        let resolver = MetadataResolver::for_test(transport.clone(), false);
        let subsonic = subsonic_client(transport);
        let config = MetadataConfig {
            provider_order: vec![
                MetadataProvider::MusicBrainz,
                MetadataProvider::Wikipedia,
                MetadataProvider::ListenBrainz,
                MetadataProvider::Subsonic,
            ],
            ..MetadataConfig::default()
        };

        let info = resolver
            .resolve_artist_info("ar1", "Radiohead", &config, &subsonic, &db)
            .await
            .expect("resolved");

        assert_eq!(info.biography, "Wikipedia biography of Radiohead.");
        assert_eq!(info.source, "musicbrainz,wikipedia,listenbrainz");
    }

    #[tokio::test]
    async fn external_image_fetch_uses_isolated_transport_without_subsonic_credentials() {
        let transport = RecordingTransport::ok();
        transport.route_typed("rh.jpg", "GIF89a-portrait-data", "image/jpeg");
        let resolver = MetadataResolver::new(transport.clone());

        let bytes = resolver
            .fetch_external_image("https://upload.wikimedia.org/wikipedia/commons/rh.jpg")
            .await
            .expect("image bytes");
        assert!(bytes.starts_with(b"GIF89a"));

        let requests = transport.requests_of("rh.jpg");
        assert_eq!(requests.len(), 1);
        assert!(requests[0].follow_redirects);
        assert!(requests[0].url.query().is_none());
        assert!(requests[0].headers.iter().all(|(k, _)| {
            !k.eq_ignore_ascii_case("authorization") && !k.eq_ignore_ascii_case("cookie")
        }));
    }

    #[tokio::test]
    async fn resolve_album_cover_url_verifies_front_art_and_caches_by_album_and_artist() {
        let transport = RecordingTransport::ok();
        transport.route(
            "",
            r#"{
                "release-groups": [
                    {"id": "b1392450-e666-3926-a536-22c65f834433", "title": "OK Computer", "score": 100}
                ]
            }"#,
        );
        transport.route_typed("front-500", "GIF89a-fake-image", "image/gif");

        let resolver = MetadataResolver::for_test(transport.clone(), false);
        let expected =
            "https://coverartarchive.org/release-group/b1392450-e666-3926-a536-22c65f834433/front-500";

        let first = resolver
            .resolve_album_cover_url("OK Computer", "Radiohead")
            .await;
        assert_eq!(first.as_deref(), Some(expected));
        assert_eq!(transport.requests_of("").len(), 1);
        assert_eq!(transport.requests_of("front-500").len(), 1);

        // Second lookup with different casing/whitespace hits the in-memory cache without network calls.
        let second = resolver
            .resolve_album_cover_url(" ok computer ", "RADIOHEAD")
            .await;
        assert_eq!(second.as_deref(), Some(expected));
        assert_eq!(transport.requests_of("").len(), 1);
        assert_eq!(transport.requests_of("front-500").len(), 1);
    }

    #[tokio::test]
    async fn resolve_album_cover_url_returns_none_when_cover_art_archive_has_no_front_art() {
        let transport = RecordingTransport::ok();
        transport.route(
            "",
            r#"{
                "release-groups": [
                    {"id": "b1392450-e666-3926-a536-22c65f834433", "title": "OK Computer", "score": 100}
                ]
            }"#,
        );
        transport.route_status("front-500", "Not Found", 404);

        let resolver = MetadataResolver::for_test(transport.clone(), false);
        assert!(
            resolver
                .resolve_album_cover_url("OK Computer", "Radiohead")
                .await
                .is_none()
        );
        // Cached negative result does not re-query.
        assert!(
            resolver
                .resolve_album_cover_url("OK Computer", "Radiohead")
                .await
                .is_none()
        );
        assert_eq!(transport.requests_of("").len(), 1);
    }
}
