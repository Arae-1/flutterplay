// SPDX-License-Identifier: GPL-3.0-or-later
//! The library for the screens: the rows, the pages, and the filters of the lists.
//! The core answers from the library cache (SQLite). The rows hold only what the screens show.
//! Each row has the letter of its section, so Kotlin does not repeat the sort rules of the core.

use flutterplay_core::{ArtistInfoView, CoreError, PageRequest};
use flutterplay_store::{
    DailyPlayCount, LibraryEntity, LibraryQuery, ListeningStatsReport, ListeningSummary,
    PlayHistoryEntry, Section, SortContext, SortSpec, TopAlbumStat, TopArtistStat, TopSongStat,
    default_sort, effective_sort as store_effective_sort, section_of, sort_field, sort_fields,
    sort_key, sort_text,
};
use flutterplay_types::{
    Album, Artist, Bookmark, Genre, InternetRadioStation, Page, Playlist, SearchResults, Song,
};

use crate::session::{Problem, ProblemKind};

/// Why a query failed. The screen shows a text for each kind.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum LibraryError {
    // The field has no name `message`: the Kotlin bindings would declare a second `message` in an exception.
    #[error("{detail}")]
    Failed { kind: ProblemKind, detail: String },
}

impl From<CoreError> for LibraryError {
    fn from(error: CoreError) -> Self {
        let Problem { kind, detail } = Problem::from(&error);
        Self::Failed { kind, detail }
    }
}

/// A sort order: the name of a field and the direction.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SortOrder {
    pub field: String,
    pub descending: bool,
}

impl From<SortSpec> for SortOrder {
    fn from(spec: SortSpec) -> Self {
        Self {
            field: spec.field,
            descending: spec.descending,
        }
    }
}

impl From<SortOrder> for SortSpec {
    fn from(order: SortOrder) -> Self {
        Self::new(order.field, order.descending)
    }
}

/// The lists that have a sort order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SortScope {
    Albums,
    ArtistAlbums,
    Artists,
    Songs,
    AlbumSongs,
    PlaylistSongs,
    SearchSongs,
    Playlists,
    History,
}

impl From<SortScope> for SortContext {
    fn from(scope: SortScope) -> Self {
        match scope {
            SortScope::Albums => Self::Albums,
            SortScope::ArtistAlbums => Self::ArtistAlbums,
            SortScope::Artists => Self::Artists,
            SortScope::Songs => Self::Songs,
            SortScope::AlbumSongs => Self::AlbumSongs,
            SortScope::PlaylistSongs => Self::PlaylistSongs,
            SortScope::SearchSongs => Self::SearchSongs,
            SortScope::Playlists => Self::Playlists,
            SortScope::History => Self::History,
        }
    }
}

/// The names of the fields that the user can choose for a list, in the order of the menu.
#[uniffi::export]
pub fn sort_choices(scope: SortScope) -> Vec<String> {
    sort_fields(scope.into())
        .iter()
        .map(|field| (*field).to_owned())
        .collect()
}

/// The order that a list has until the user chooses another one.
#[uniffi::export]
pub fn default_sort_order(scope: SortScope) -> SortOrder {
    default_sort(scope.into()).into()
}

/// Return `saved` when `scope` allows its field, else the default order of `scope`.
#[uniffi::export]
pub fn effective_sort(scope: SortScope, saved: SortOrder) -> SortOrder {
    store_effective_sort(scope.into(), &saved.into()).into()
}

/// What a list shows. An empty text means that the filter is off. An empty sort field selects the default order.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct ListFilter {
    #[uniffi(default = None)]
    pub sort: Option<SortOrder>,
    /// Songs of this album.
    #[uniffi(default = "")]
    pub album_id: String,
    /// Albums and songs of this artist, or only this artist.
    #[uniffi(default = "")]
    pub artist_id: String,
    /// Albums and songs of this genre.
    #[uniffi(default = "")]
    pub genre: String,
    /// Songs of this playlist.
    #[uniffi(default = "")]
    pub playlist_id: String,
    #[uniffi(default = false)]
    pub starred_only: bool,
    /// Only the playlists of the signed-in user (a playlist without an owner counts as owned).
    #[uniffi(default = false)]
    pub own_playlists_only: bool,
    /// Only the playlists of other users.
    #[uniffi(default = false)]
    pub shared_playlists_only: bool,
    /// Only the items that contain this text in their names.
    #[uniffi(default = "")]
    pub text: String,
    /// Only the items that have a song on the device (offline mode). The counts and the durations are those of these songs.
    #[uniffi(default = false)]
    pub playable_only: bool,
}

impl ListFilter {
    /// The query of the store for the filter. `user_name` is the signed-in user: the filter of own or shared playlists needs it.
    pub fn into_query(self, user_name: &str) -> LibraryQuery {
        let mut query = LibraryQuery::from(self.clone());
        if self.own_playlists_only || self.shared_playlists_only {
            query.playlist_owner = user_name.to_owned();
        }
        query
    }
}

impl From<ListFilter> for LibraryQuery {
    fn from(filter: ListFilter) -> Self {
        Self {
            sort: filter
                .sort
                .map(|sort| SortSpec::new(sort.field, sort.descending))
                .unwrap_or_default(),
            album_id: filter.album_id,
            artist_id: filter.artist_id,
            genre: filter.genre,
            playlist_id: filter.playlist_id,
            starred_only: filter.starred_only,
            shared_playlists_only: filter.shared_playlists_only,
            text: filter.text.trim().to_owned(),
            playable_only: filter.playable_only,
            ..Self::default()
        }
    }
}

/// The lists that have a section index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ListKind {
    Albums,
    Artists,
    Songs,
    Genres,
    Playlists,
}

impl From<ListKind> for LibraryEntity {
    fn from(kind: ListKind) -> Self {
        match kind {
            ListKind::Albums => Self::Album,
            ListKind::Artists => Self::Artist,
            ListKind::Songs => Self::Song,
            ListKind::Genres => Self::Genre,
            ListKind::Playlists => Self::Playlist,
        }
    }
}

/// The start of a section of a list sorted by name: its letter and the offset of its first row.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SectionStart {
    pub letter: String,
    pub offset: i32,
}

impl From<Section> for SectionStart {
    fn from(section: Section) -> Self {
        Self {
            letter: section.letter,
            offset: section.offset,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AlbumRow {
    pub id: String,
    pub name: String,
    pub artist_id: String,
    pub artist_name: String,
    /// 0 when the year is not known.
    pub year: i32,
    pub song_count: i32,
    pub duration_ms: i64,
    pub cover_art_id: String,
    pub starred: bool,
    pub section: String,
}

impl From<&Album> for AlbumRow {
    fn from(album: &Album) -> Self {
        Self {
            id: album.id.clone(),
            name: album.name.clone(),
            artist_id: album.artist_id.clone(),
            artist_name: album.artist_name.clone(),
            year: album.year,
            song_count: album.song_count,
            duration_ms: album.duration_ms,
            cover_art_id: album.cover_art_id.clone(),
            starred: album.is_starred(),
            section: section_of(&sort_key(&album.sort_name, &album.name)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ArtistRow {
    pub id: String,
    pub name: String,
    pub album_count: i32,
    pub cover_art_id: String,
    pub starred: bool,
    pub section: String,
}

impl From<&Artist> for ArtistRow {
    fn from(artist: &Artist) -> Self {
        Self {
            id: artist.id.clone(),
            name: artist.name.clone(),
            album_count: artist.album_count,
            cover_art_id: artist.cover_art_id.clone(),
            starred: artist.is_starred(),
            section: section_of(&sort_key(&artist.sort_name, &artist.name)),
        }
    }
}

/// Cached information about an artist and the similar artists that the library has.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ArtistInfoResult {
    pub biography: String,
    pub last_fm_url: String,
    pub musicbrainz_id: String,
    pub similar_artists: Vec<ArtistRow>,
    pub fetched_at_ms: i64,
}

impl From<&ArtistInfoView> for ArtistInfoResult {
    fn from(view: &ArtistInfoView) -> Self {
        Self {
            biography: view.stored.biography.clone(),
            last_fm_url: view.stored.last_fm_url.clone(),
            musicbrainz_id: view.stored.musicbrainz_id.clone(),
            similar_artists: view.similar_artists.iter().map(ArtistRow::from).collect(),
            fetched_at_ms: view.stored.fetched_at_ms,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SongRow {
    pub id: String,
    pub title: String,
    pub album_id: String,
    pub album_name: String,
    pub artist_id: String,
    pub artist_name: String,
    pub track_number: i32,
    pub disc_number: i32,
    pub duration_ms: i64,
    /// The id for the cover of the song: its own cover, else the cover of its album.
    pub cover_art_id: String,
    pub starred: bool,
    pub rating: i32,
    pub play_count: i32,
    pub section: String,
}

impl From<&Song> for SongRow {
    fn from(song: &Song) -> Self {
        Self {
            id: song.id.clone(),
            title: song.title.clone(),
            album_id: song.album_id.clone(),
            album_name: song.album_name.clone(),
            artist_id: song.artist_id.clone(),
            artist_name: song.artist_name.clone(),
            track_number: song.track_number,
            disc_number: song.disc_number,
            duration_ms: song.duration_ms,
            cover_art_id: song.cover_art_key().to_owned(),
            starred: song.is_starred(),
            rating: song.rating,
            play_count: i32::try_from(song.play_count).unwrap_or(i32::MAX),
            section: section_of(&sort_text(&song.title)),
        }
    }
}

/// Full details of a song for the "Song details" dialog.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SongDetailsView {
    pub song: SongRow,
    pub year: i32,
    pub genre: String,
    pub suffix: String,
    pub bit_rate: i32,
    pub size_bytes: i64,
    pub path: String,
    pub rg_track_gain: Option<f64>,
    pub rg_album_gain: Option<f64>,
    pub rg_track_peak: Option<f64>,
    pub rg_album_peak: Option<f64>,
    pub updated_at: String,
}

fn finite_option(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

impl From<&Song> for SongDetailsView {
    fn from(song: &Song) -> Self {
        Self {
            song: SongRow::from(song),
            year: song.year,
            genre: song.genre.clone(),
            suffix: song.suffix.clone(),
            bit_rate: song.bit_rate,
            size_bytes: song.size,
            path: song.path.clone(),
            rg_track_gain: finite_option(song.replay_gain_track_gain),
            rg_album_gain: finite_option(song.replay_gain_album_gain),
            rg_track_peak: finite_option(song.replay_gain_track_peak),
            rg_album_peak: finite_option(song.replay_gain_album_peak),
            updated_at: song.updated_at.clone(),
        }
    }
}

/// A bookmark of a song on the server.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BookmarkView {
    pub song: SongRow,
    pub position_ms: i64,
    pub comment: String,
    pub created_at: String,
    pub updated_at: String,
}

/// One play in the history.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PlayHistoryEntryView {
    pub played_at_ms: i64,
    pub song: SongRow,
}

impl From<&PlayHistoryEntry> for PlayHistoryEntryView {
    fn from(entry: &PlayHistoryEntry) -> Self {
        Self {
            played_at_ms: entry.played_at_ms,
            song: SongRow::from(&entry.song),
        }
    }
}

/// Summary values for a listening period.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ListeningSummaryView {
    pub total_plays: i32,
    pub total_duration_ms: i64,
    pub unique_songs: i32,
    pub unique_albums: i32,
    pub unique_artists: i32,
}

impl From<&ListeningSummary> for ListeningSummaryView {
    fn from(summary: &ListeningSummary) -> Self {
        Self {
            total_plays: summary.total_plays,
            total_duration_ms: summary.total_duration_ms,
            unique_songs: summary.unique_songs,
            unique_albums: summary.unique_albums,
            unique_artists: summary.unique_artists,
        }
    }
}

/// Play count and duration for one artist.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TopArtistStatView {
    pub artist_id: String,
    pub artist_name: String,
    pub play_count: i32,
    pub total_duration_ms: i64,
}

impl From<&TopArtistStat> for TopArtistStatView {
    fn from(stat: &TopArtistStat) -> Self {
        Self {
            artist_id: stat.artist_id.clone(),
            artist_name: stat.artist_name.clone(),
            play_count: stat.play_count,
            total_duration_ms: stat.total_duration_ms,
        }
    }
}

/// Play count and duration for one album.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TopAlbumStatView {
    pub album_id: String,
    pub album_name: String,
    pub artist_id: String,
    pub artist_name: String,
    pub cover_art_id: String,
    pub play_count: i32,
    pub total_duration_ms: i64,
}

impl From<&TopAlbumStat> for TopAlbumStatView {
    fn from(stat: &TopAlbumStat) -> Self {
        Self {
            album_id: stat.album_id.clone(),
            album_name: stat.album_name.clone(),
            artist_id: stat.artist_id.clone(),
            artist_name: stat.artist_name.clone(),
            cover_art_id: stat.cover_art_key().to_owned(),
            play_count: stat.play_count,
            total_duration_ms: stat.total_duration_ms,
        }
    }
}

/// Play count and song row for one song.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TopSongStatView {
    pub play_count: i32,
    pub song: SongRow,
}

impl From<&TopSongStat> for TopSongStatView {
    fn from(stat: &TopSongStat) -> Self {
        Self {
            play_count: stat.play_count,
            song: SongRow::from(&stat.song),
        }
    }
}

/// Play count for one local calendar day (`YYYY-MM-DD`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DailyPlayCountView {
    pub date: String,
    pub play_count: i32,
}

impl From<&DailyPlayCount> for DailyPlayCountView {
    fn from(day: &DailyPlayCount) -> Self {
        Self {
            date: day.date.clone(),
            play_count: day.play_count,
        }
    }
}

/// Complete listening statistics for a period.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ListeningStatsView {
    pub summary: ListeningSummaryView,
    pub top_artists: Vec<TopArtistStatView>,
    pub top_albums: Vec<TopAlbumStatView>,
    pub top_songs: Vec<TopSongStatView>,
    pub daily_plays: Vec<DailyPlayCountView>,
}

impl From<&ListeningStatsReport> for ListeningStatsView {
    fn from(report: &ListeningStatsReport) -> Self {
        Self {
            summary: ListeningSummaryView::from(&report.summary),
            top_artists: report
                .top_artists
                .iter()
                .map(TopArtistStatView::from)
                .collect(),
            top_albums: report
                .top_albums
                .iter()
                .map(TopAlbumStatView::from)
                .collect(),
            top_songs: report.top_songs.iter().map(TopSongStatView::from).collect(),
            daily_plays: report
                .daily_plays
                .iter()
                .map(DailyPlayCountView::from)
                .collect(),
        }
    }
}

impl From<&Bookmark> for BookmarkView {
    fn from(bookmark: &Bookmark) -> Self {
        Self {
            song: SongRow::from(&bookmark.entry),
            position_ms: bookmark.position_ms,
            comment: bookmark.comment.clone(),
            created_at: bookmark.created_at.clone(),
            updated_at: bookmark.changed_at.clone(),
        }
    }
}

/// An internet radio station on the server.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RadioStationView {
    pub id: String,
    pub name: String,
    pub stream_url: String,
    pub home_page_url: String,
    pub cover_art_id: String,
}

impl From<&InternetRadioStation> for RadioStationView {
    fn from(station: &InternetRadioStation) -> Self {
        Self {
            id: station.id.clone(),
            name: station.name.clone(),
            stream_url: station.stream_url.clone(),
            home_page_url: station.home_page_url.clone(),
            cover_art_id: station.cover_art_id.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GenreRow {
    pub name: String,
    pub song_count: i32,
    pub album_count: i32,
    pub section: String,
}

impl From<&Genre> for GenreRow {
    fn from(genre: &Genre) -> Self {
        Self {
            name: genre.name.clone(),
            song_count: genre.song_count,
            album_count: genre.album_count,
            section: section_of(&sort_text(&genre.name)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PlaylistRow {
    pub id: String,
    pub name: String,
    pub owner: String,
    /// The signed-in user owns the playlist. Only the owner can change it.
    pub owned: bool,
    /// Other users can see the playlist.
    pub is_public: bool,
    pub song_count: i32,
    pub duration_ms: i64,
    pub cover_art_id: String,
    pub section: String,
    /// True when this is a Navidrome smart playlist driven by criteria rules.
    #[uniffi(default = false)]
    pub is_smart: bool,
    /// Optional comment/description of the playlist.
    #[uniffi(default = "")]
    pub comment: String,
    /// Raw Navidrome criteria rules JSON, or empty when not a smart playlist.
    #[uniffi(default = "")]
    pub rules_json: String,
    /// True when the tracks of the playlist can be added, removed, or reordered directly.
    #[uniffi(default = true)]
    pub is_tracks_editable: bool,
}

impl PlaylistRow {
    /// The row of a playlist for the signed-in user `user_name`.
    pub fn new(playlist: &Playlist, user_name: &str) -> Self {
        Self {
            id: playlist.id.clone(),
            name: playlist.name.clone(),
            owner: playlist.owner.clone(),
            owned: playlist.is_owned_by(user_name),
            is_public: playlist.is_public,
            song_count: playlist.song_count,
            duration_ms: playlist.duration_ms,
            cover_art_id: playlist.cover_art_id.clone(),
            section: section_of(&sort_text(&playlist.name)),
            is_smart: playlist.is_smart,
            comment: playlist.comment.clone(),
            rules_json: playlist.rules_json.clone(),
            is_tracks_editable: playlist.is_tracks_editable(),
        }
    }
}

/// A range of a list, with the number of all rows of the list.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AlbumPage {
    pub rows: Vec<AlbumRow>,
    pub total: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ArtistPage {
    pub rows: Vec<ArtistRow>,
    pub total: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SongPage {
    pub rows: Vec<SongRow>,
    pub total: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GenrePage {
    pub rows: Vec<GenreRow>,
    pub total: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PlaylistPage {
    pub rows: Vec<PlaylistRow>,
    pub total: i32,
}

fn page_of<T, R: for<'a> From<&'a T>>(page: Page<T>) -> (Vec<R>, i32) {
    (page.items.iter().map(R::from).collect(), page.total_count)
}

impl From<Page<Album>> for AlbumPage {
    fn from(page: Page<Album>) -> Self {
        let (rows, total) = page_of(page);
        Self { rows, total }
    }
}

impl From<Page<Artist>> for ArtistPage {
    fn from(page: Page<Artist>) -> Self {
        let (rows, total) = page_of(page);
        Self { rows, total }
    }
}

impl From<Page<Song>> for SongPage {
    fn from(page: Page<Song>) -> Self {
        let (rows, total) = page_of(page);
        Self { rows, total }
    }
}

impl From<Page<Genre>> for GenrePage {
    fn from(page: Page<Genre>) -> Self {
        let (rows, total) = page_of(page);
        Self { rows, total }
    }
}

impl PlaylistPage {
    /// The page of playlists for the signed-in user `user_name`.
    pub fn new(page: Page<Playlist>, user_name: &str) -> Self {
        Self {
            rows: page
                .items
                .iter()
                .map(|playlist| PlaylistRow::new(playlist, user_name))
                .collect(),
            total: page.total_count,
        }
    }
}

/// The album lists of the Home page. The server makes each list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AlbumListKind {
    Recent,
    Frequent,
    Newest,
    Random,
}

impl AlbumListKind {
    /// The name of the list type in the API.
    pub(crate) fn api_name(self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::Frequent => "frequent",
            Self::Newest => "newest",
            Self::Random => "random",
        }
    }
}

/// The result of a search: at most 30 rows of each kind.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SearchView {
    pub artists: Vec<ArtistRow>,
    pub albums: Vec<AlbumRow>,
    pub songs: Vec<SongRow>,
}

impl From<SearchResults> for SearchView {
    fn from(results: SearchResults) -> Self {
        Self {
            artists: results.artists.iter().map(ArtistRow::from).collect(),
            albums: results.albums.iter().map(AlbumRow::from).collect(),
            songs: results.songs.iter().map(SongRow::from).collect(),
        }
    }
}

pub(crate) fn page_request(offset: i32, limit: i32) -> PageRequest {
    PageRequest {
        offset: offset.max(0),
        limit: limit.max(0),
    }
}

/// A query for one artist.
pub(crate) fn artist_query(id: &str) -> LibraryQuery {
    LibraryQuery {
        artist_id: id.to_owned(),
        sort: SortSpec::new(sort_field::NAME, false),
        ..LibraryQuery::default()
    }
}

#[cfg(test)]
mod tests {
    use flutterplay_core::ErrorCode;
    use flutterplay_types::ErrorKind;

    use super::*;

    #[test]
    fn a_section_is_the_first_letter_of_the_sort_key_in_upper_case() {
        assert_eq!(section_of(&sort_text("Mira Vance")), "M");
        assert_eq!(section_of(&sort_text("Ärger")), "A");
        assert_eq!(section_of(&sort_text("ñandú")), "N");
    }

    #[test]
    fn a_name_with_no_letter_at_the_start_has_the_section_hash() {
        assert_eq!(section_of(&sort_text("1999")), "#");
        assert_eq!(section_of(&sort_text("(untitled)")), "#");
        assert_eq!(section_of(""), "#");
        // A space sorts before the letters, so the row sorts at the top and has the section of the top.
        assert_eq!(section_of(&sort_text("  émile")), "#");
    }

    #[test]
    fn an_artist_has_the_section_of_its_sort_name_because_the_list_is_ordered_by_it() {
        let artist = Artist {
            name: "Johnny Cash".to_owned(),
            sort_name: "Cash, Johnny".to_owned(),
            ..Artist::default()
        };
        assert_eq!(ArtistRow::from(&artist).section, "C");
    }

    #[test]
    fn a_filter_becomes_a_query_with_a_trimmed_text() {
        let query = LibraryQuery::from(ListFilter {
            sort: Some(SortOrder {
                field: "year".to_owned(),
                descending: true,
            }),
            album_id: "al1".to_owned(),
            artist_id: "ar1".to_owned(),
            genre: "Rock".to_owned(),
            playlist_id: "pl1".to_owned(),
            starred_only: true,
            own_playlists_only: false,
            shared_playlists_only: false,
            text: "  glass ".to_owned(),
            playable_only: true,
        });
        assert_eq!(query.sort, SortSpec::new("year", true));
        assert_eq!(query.album_id, "al1");
        assert_eq!(query.artist_id, "ar1");
        assert_eq!(query.genre, "Rock");
        assert_eq!(query.playlist_id, "pl1");
        assert!(query.starred_only);
        assert_eq!(query.text, "glass");
        assert!(query.playable_only);
    }

    #[test]
    fn a_filter_with_no_sort_has_the_default_order_of_the_core() {
        let query = LibraryQuery::from(ListFilter {
            sort: None,
            album_id: String::new(),
            artist_id: String::new(),
            genre: String::new(),
            playlist_id: String::new(),
            starred_only: false,
            own_playlists_only: false,
            shared_playlists_only: false,
            text: String::new(),
            playable_only: false,
        });
        assert!(query.sort.is_empty());
        assert!(!query.playable_only);
    }

    #[test]
    fn the_filter_of_own_playlists_sets_the_owner_of_the_query() {
        let filter = |own_playlists_only, shared_playlists_only| ListFilter {
            sort: None,
            album_id: String::new(),
            artist_id: String::new(),
            genre: String::new(),
            playlist_id: String::new(),
            starred_only: false,
            own_playlists_only,
            shared_playlists_only,
            text: String::new(),
            playable_only: false,
        };
        let query = filter(true, false).into_query("ann");
        assert_eq!(query.playlist_owner, "ann");
        assert!(!query.shared_playlists_only);
        let shared = filter(false, true).into_query("ann");
        assert_eq!(shared.playlist_owner, "ann");
        assert!(shared.shared_playlists_only);
        assert!(filter(false, false).into_query("ann").playlist_owner.is_empty());
    }

    #[test]
    fn a_playlist_row_says_if_the_user_owns_it_and_if_it_is_public() {
        let playlist = |owner: &str| Playlist {
            id: "p1".to_owned(),
            name: "Mix".to_owned(),
            owner: owner.to_owned(),
            is_public: true,
            ..Playlist::default()
        };
        let own = PlaylistRow::new(&playlist("ann"), "ann");
        assert!(own.owned && own.is_public);
        assert!(!own.is_smart);
        assert!(own.is_tracks_editable);
        assert!(!PlaylistRow::new(&playlist("bob"), "ann").owned);
        // A playlist that has no owner in the cache counts as owned, as on the desktop.
        assert!(PlaylistRow::new(&playlist(""), "ann").owned);
    }

    #[test]
    fn a_smart_playlist_row_exposes_rules_metadata_and_is_not_track_editable() {
        let rules = r#"{"all":[{"is":{"loved":true}}]}"#;
        let playlist = Playlist {
            id: "sp1".to_owned(),
            name: "Loved".to_owned(),
            owner: "ann".to_owned(),
            is_public: false,
            is_smart: true,
            comment: "Favourite tracks".to_owned(),
            rules_json: rules.to_owned(),
            ..Playlist::default()
        };
        let row = PlaylistRow::new(&playlist, "ann");
        assert!(row.owned);
        assert!(row.is_smart);
        assert!(!row.is_tracks_editable);
        assert_eq!(row.comment, "Favourite tracks");
        assert_eq!(row.rules_json, rules);
    }

    #[test]
    fn the_sort_choices_come_from_the_core() {
        assert_eq!(
            sort_choices(SortScope::Artists),
            ["name", "albums", "plays", "rating"]
        );
        assert_eq!(
            default_sort_order(SortScope::ArtistAlbums),
            SortOrder {
                field: "year".to_owned(),
                descending: true
            }
        );
        assert_eq!(default_sort_order(SortScope::Songs).field, "title");
    }

    #[test]
    fn a_song_row_has_the_cover_key_and_the_section_of_its_title() {
        let song = Song {
            id: "s1".to_owned(),
            title: "Éclair".to_owned(),
            album_id: "al1".to_owned(),
            starred_at: "2026-01-01T00:00:00Z".to_owned(),
            rating: 4,
            play_count: 12,
            suffix: "flac".to_owned(),
            bit_rate: 950,
            size: 24_000_000,
            path: "/music/eclair.flac".to_owned(),
            replay_gain_track_gain: -3.25,
            ..Song::default()
        };
        let row = SongRow::from(&song);
        assert_eq!(row.cover_art_id, "al1");
        assert_eq!(row.section, "E");
        assert!(row.starred);
        assert_eq!(row.rating, 4);
        assert_eq!(row.play_count, 12);

        let details = SongDetailsView::from(&song);
        assert_eq!(details.suffix, "flac");
        assert_eq!(details.bit_rate, 950);
        assert_eq!(details.size_bytes, 24_000_000);
        assert_eq!(details.path, "/music/eclair.flac");
        assert_eq!(details.rg_track_gain, Some(-3.25));
        assert_eq!(details.rg_album_gain, None);
    }

    #[test]
    fn a_page_keeps_the_total_of_the_list() {
        let page = Page {
            items: vec![Artist {
                id: "ar1".to_owned(),
                name: "Dren".to_owned(),
                album_count: 2,
                ..Artist::default()
            }],
            total_count: 86,
        };
        let page = ArtistPage::from(page);
        assert_eq!(page.total, 86);
        assert_eq!(page.rows[0].section, "D");
        assert_eq!(page.rows[0].album_count, 2);
    }

    #[test]
    fn an_error_of_the_core_keeps_its_kind_and_its_detail() {
        let error = LibraryError::from(CoreError::new(
            ErrorCode::Api(ErrorKind::Network),
            "no route",
        ));
        assert_eq!(
            error,
            LibraryError::Failed {
                kind: ProblemKind::Unreachable,
                detail: "no route".to_owned()
            }
        );
        let error = LibraryError::from(CoreError::new(ErrorCode::NoServer, "No server"));
        assert!(matches!(
            error,
            LibraryError::Failed {
                kind: ProblemKind::Unreachable,
                ..
            }
        ));
    }

    #[test]
    fn a_list_kind_is_an_entity_of_the_store() {
        assert_eq!(LibraryEntity::from(ListKind::Albums), LibraryEntity::Album);
        assert_eq!(
            LibraryEntity::from(ListKind::Artists),
            LibraryEntity::Artist
        );
        assert_eq!(LibraryEntity::from(ListKind::Songs), LibraryEntity::Song);
        assert_eq!(LibraryEntity::from(ListKind::Genres), LibraryEntity::Genre);
        assert_eq!(
            LibraryEntity::from(ListKind::Playlists),
            LibraryEntity::Playlist
        );
    }

    #[test]
    fn a_section_start_keeps_the_letter_and_the_offset() {
        let start = SectionStart::from(Section {
            letter: "K".to_owned(),
            offset: 42,
        });
        assert_eq!((start.letter.as_str(), start.offset), ("K", 42));
    }

    #[test]
    fn the_index_and_the_rows_have_the_same_letters_for_three_thousand_albums() {
        let mut store = flutterplay_store::LibraryStore::new();
        store.open_in_memory().expect("open");
        // The names start with letters, digits, and symbols, and every fifth artist has a sort name of its own.
        let albums: Vec<Album> = (0..3000)
            .map(|i| {
                let first = ["a", "É", "m", "7", "(", "z", "~"][i % 7];
                Album {
                    id: format!("al{i:04}"),
                    name: format!("{first}{i:04}"),
                    sort_name: if i % 5 == 0 {
                        format!("q{i:04}")
                    } else {
                        String::new()
                    },
                    ..Album::default()
                }
            })
            .collect();
        store.upsert_albums(&albums, 1).expect("upsert");

        let query = LibraryQuery::for_entity(LibraryEntity::Album);
        let sections = store.sections(&query).expect("sections");
        let rows: Vec<AlbumRow> = store
            .fetch_albums(&query, 0, 3000)
            .expect("rows")
            .iter()
            .map(AlbumRow::from)
            .collect();
        assert_eq!(rows.len(), 3000);
        // Each section starts where the letter of the row changes, and nowhere else.
        let mut expected = Vec::new();
        for (offset, row) in rows.iter().enumerate() {
            if offset == 0 || rows[offset - 1].section != row.section {
                expected.push((row.section.clone(), i32::try_from(offset).expect("small")));
            }
        }
        let found: Vec<(String, i32)> = sections
            .into_iter()
            .map(SectionStart::from)
            .map(|start| (start.letter, start.offset))
            .collect();
        assert_eq!(found, expected);
        assert!(found.iter().any(|(letter, _)| letter == "#"));
    }

    #[test]
    fn a_negative_range_is_a_range_from_zero() {
        let request = page_request(-5, -1);
        assert_eq!((request.offset, request.limit), (0, 0));
    }

    #[test]
    fn search_songs_sort_choices_start_with_relevance() {
        let choices = sort_choices(SortScope::SearchSongs);
        assert_eq!(choices.first().map(String::as_str), Some("relevance"));
        assert!(choices.contains(&"title".to_owned()));
        assert_eq!(
            default_sort_order(SortScope::SearchSongs),
            SortOrder {
                field: "relevance".to_owned(),
                descending: false,
            }
        );
    }
}
