// SPDX-License-Identifier: GPL-3.0-or-later
//! Sort fields, sort specifications, sort key normalization, and in-memory song sorting.

use std::cmp::Ordering;

use flutterplay_types::Song;

use crate::unicode_tables::{CASE_FOLD, COMBINING_CLASS, NFD_DATA, NFD_ENTRIES, NONSPACING_MARKS};

/// A sort order of a list: a field name and a direction.
/// An empty or unknown field selects the default order of the list.
/// Items that have no value (year 0 or empty date) come last in both directions.
/// Equal items keep a fixed tie order. A list therefore never changes order between two reads.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SortSpec {
    pub field: String,
    pub descending: bool,
}

impl SortSpec {
    /// Create a sort specification from a field name and direction.
    pub fn new(field: impl Into<String>, descending: bool) -> Self {
        Self {
            field: field.into(),
            descending,
        }
    }

    /// Return true when no field is set.
    pub fn is_empty(&self) -> bool {
        self.field.is_empty()
    }
}

/// The kinds of list that keep one saved sort order each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortList {
    Albums,
    Artists,
    Songs,
    Playlists,
    History,
}

/// The places where a list shows. A context knows its allowed fields and its default order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortContext {
    /// All albums, and favorite albums.
    Albums,
    /// Albums of one artist.
    ArtistAlbums,
    Artists,
    /// All songs, songs of a genre, and favorite songs.
    Songs,
    AlbumSongs,
    PlaylistSongs,
    SearchSongs,
    Playlists,
    /// Plays of the user, newest first.
    History,
}

/// Field names used in `SortSpec::field`.
pub mod sort_field {
    /// Albums, artists, playlists.
    pub const NAME: &str = "name";
    /// Play history: the time of the play.
    pub const TIME: &str = "time";
    /// Songs.
    pub const TITLE: &str = "title";
    /// Albums, songs.
    pub const ARTIST: &str = "artist";
    /// Songs: the album name, then the disc and track number.
    pub const ALBUM: &str = "album";
    pub const YEAR: &str = "year";
    /// Albums: the date of the first scan. Songs: the date of their album.
    pub const ADDED: &str = "added";
    /// Albums and artists: the plays of their songs.
    pub const PLAYS: &str = "plays";
    pub const RATING: &str = "rating";
    /// Artists: the number of albums.
    pub const ALBUMS: &str = "albums";
    /// Playlists: the number of songs.
    pub const SONGS: &str = "songs";
    pub const DURATION: &str = "duration";
    /// Playlists: the date of the last change.
    pub const CHANGED: &str = "changed";
    /// Songs: the order of the album (disc, track) or of the playlist (position).
    pub const ORDER: &str = "order";
    /// Search results: the order of the server. This field never sorts in the library.
    pub const RELEVANCE: &str = "relevance";
    /// Songs: a new random order at each read. For the queue, not for a view.
    pub const RANDOM: &str = "random";
}

struct ContextInfo {
    context: SortContext,
    name: &'static str,
    list: SortList,
}

const CONTEXTS: &[ContextInfo] = &[
    ContextInfo {
        context: SortContext::Albums,
        name: "albums",
        list: SortList::Albums,
    },
    ContextInfo {
        context: SortContext::ArtistAlbums,
        name: "artistAlbums",
        list: SortList::Albums,
    },
    ContextInfo {
        context: SortContext::Artists,
        name: "artists",
        list: SortList::Artists,
    },
    ContextInfo {
        context: SortContext::Songs,
        name: "songs",
        list: SortList::Songs,
    },
    ContextInfo {
        context: SortContext::AlbumSongs,
        name: "albumSongs",
        list: SortList::Songs,
    },
    ContextInfo {
        context: SortContext::PlaylistSongs,
        name: "playlistSongs",
        list: SortList::Songs,
    },
    ContextInfo {
        context: SortContext::SearchSongs,
        name: "searchSongs",
        list: SortList::Songs,
    },
    ContextInfo {
        context: SortContext::Playlists,
        name: "playlists",
        list: SortList::Playlists,
    },
    ContextInfo {
        context: SortContext::History,
        name: "history",
        list: SortList::History,
    },
];

struct ListInfo {
    list: SortList,
    name: &'static str,
}

const LISTS: &[ListInfo] = &[
    ListInfo {
        list: SortList::Albums,
        name: "albums",
    },
    ListInfo {
        list: SortList::Artists,
        name: "artists",
    },
    ListInfo {
        list: SortList::Songs,
        name: "songs",
    },
    ListInfo {
        list: SortList::Playlists,
        name: "playlists",
    },
    ListInfo {
        list: SortList::History,
        name: "history",
    },
];

fn info_of(context: SortContext) -> &'static ContextInfo {
    CONTEXTS
        .iter()
        .find(|info| info.context == context)
        .unwrap_or(&CONTEXTS[0])
}

fn combining_class(code: u32) -> u8 {
    match COMBINING_CLASS.binary_search_by_key(&code, |&(cp, _)| cp) {
        Ok(index) => COMBINING_CLASS[index].1,
        Err(_) => 0,
    }
}

fn is_nonspacing_mark(code: u32) -> bool {
    NONSPACING_MARKS
        .binary_search_by(|&(first, last)| {
            if code < first {
                Ordering::Greater
            } else if code > last {
                Ordering::Less
            } else {
                Ordering::Equal
            }
        })
        .is_ok()
}

fn case_fold(code: u32) -> u32 {
    match CASE_FOLD.binary_search_by_key(&code, |&(from, _)| from) {
        Ok(index) => CASE_FOLD[index].1,
        Err(_) => code,
    }
}

fn decompose_code_point(code: u32, out: &mut Vec<u32>) {
    const S_BASE: u32 = 0xAC00;
    const L_BASE: u32 = 0x1100;
    const V_BASE: u32 = 0x1161;
    const T_BASE: u32 = 0x11A7;
    const V_COUNT: u32 = 21;
    const T_COUNT: u32 = 28;
    const N_COUNT: u32 = V_COUNT * T_COUNT;
    const S_COUNT: u32 = 19 * N_COUNT;

    if (S_BASE..S_BASE + S_COUNT).contains(&code) {
        let s_index = code - S_BASE;
        let l = L_BASE + s_index / N_COUNT;
        let v = V_BASE + (s_index % N_COUNT) / T_COUNT;
        let t = s_index % T_COUNT;
        out.push(l);
        out.push(v);
        if t > 0 {
            out.push(T_BASE + t);
        }
        return;
    }

    if let Ok(index) = NFD_ENTRIES.binary_search_by_key(&code, |&(cp, _, _)| cp) {
        let (_, offset, len) = NFD_ENTRIES[index];
        let start = offset as usize;
        let end = start + len as usize;
        out.extend_from_slice(&NFD_DATA[start..end]);
    } else {
        out.push(code);
    }
}

/// The letter of the section of a row in a list sorted by name: the first letter of its sort key, in upper case.
/// The store orders the rows by the same key, so the rows of one section are next to each other in the list.
/// A key that starts with a character that is not a letter has the section `#`.
/// The rows of the screens and the section index of the store both use this function, so they cannot disagree.
pub fn section_of(sort_key: &str) -> String {
    sort_key
        .chars()
        .next()
        .filter(|first| first.is_alphabetic())
        .map_or_else(|| "#".to_owned(), |first| first.to_uppercase().collect())
}

/// Return text for sorting. Remove accents and fold case, so that SQLite compares plain bytes.
/// The library stores this text in columns `sort_key`, `artist_key`, and `album_key`.
pub fn sort_text(text: &str) -> String {
    let mut decomposed = Vec::with_capacity(text.len());
    for ch in text.chars() {
        decompose_code_point(ch as u32, &mut decomposed);
    }

    // Reorder contiguous combining marks by canonical combining class, matching Unicode NFD.
    let mut i = 0;
    while i < decomposed.len() {
        if combining_class(decomposed[i]) == 0 {
            i += 1;
            continue;
        }
        let start = i;
        while i < decomposed.len() && combining_class(decomposed[i]) != 0 {
            i += 1;
        }
        decomposed[start..i].sort_by_key(|&cp| combining_class(cp));
    }

    let mut plain = String::with_capacity(text.len());
    for code in decomposed {
        if !is_nonspacing_mark(code) {
            let folded = case_fold(code);
            if let Some(ch) = char::from_u32(folded) {
                plain.push(ch);
            }
        }
    }
    plain
}

/// Return the kind of list that a context belongs to.
pub fn sort_list_of(context: SortContext) -> SortList {
    info_of(context).list
}

/// Return the name of a kind of list.
pub fn sort_list_name(list: SortList) -> &'static str {
    LISTS
        .iter()
        .find(|info| info.list == list)
        .map(|info| info.name)
        .unwrap_or("")
}

/// Parse a list name into `SortList`.
pub fn sort_list_from_name(name: &str) -> Option<SortList> {
    LISTS
        .iter()
        .find(|info| info.name == name)
        .map(|info| info.list)
}

/// Return the name of a sort context.
pub fn sort_context_name(context: SortContext) -> &'static str {
    info_of(context).name
}

/// Parse a context name into `SortContext`.
pub fn sort_context_from_name(name: &str) -> Option<SortContext> {
    CONTEXTS
        .iter()
        .find(|info| info.name == name)
        .map(|info| info.context)
}

/// Return the fields that the user can choose in a context, in menu order.
pub fn sort_fields(context: SortContext) -> &'static [&'static str] {
    use sort_field::*;
    match context {
        SortContext::Albums => &[NAME, ARTIST, YEAR, ADDED, PLAYS, RATING],
        SortContext::ArtistAlbums => &[NAME, YEAR, ADDED, PLAYS, RATING],
        SortContext::Artists => &[NAME, ALBUMS, PLAYS, RATING],
        SortContext::Songs => &[TITLE, ARTIST, ALBUM, YEAR, DURATION, ADDED, PLAYS, RATING],
        SortContext::AlbumSongs => &[ORDER, TITLE, ARTIST, DURATION, PLAYS, RATING],
        SortContext::PlaylistSongs => &[
            ORDER, TITLE, ARTIST, ALBUM, YEAR, DURATION, ADDED, PLAYS, RATING,
        ],
        SortContext::SearchSongs => &[
            RELEVANCE, TITLE, ARTIST, ALBUM, YEAR, DURATION, PLAYS, RATING,
        ],
        SortContext::Playlists => &[NAME, SONGS, DURATION, CHANGED],
        SortContext::History => &[TIME, TITLE, ARTIST, ALBUM, YEAR, DURATION],
    }
}

/// Return the default order for a context.
pub fn default_sort(context: SortContext) -> SortSpec {
    use sort_field::*;
    match context {
        SortContext::Albums => SortSpec::new(NAME, false),
        SortContext::ArtistAlbums => SortSpec::new(YEAR, true),
        SortContext::Artists => SortSpec::new(NAME, false),
        SortContext::Songs => SortSpec::new(TITLE, false),
        SortContext::AlbumSongs | SortContext::PlaylistSongs => SortSpec::new(ORDER, false),
        SortContext::SearchSongs => SortSpec::new(RELEVANCE, false),
        SortContext::Playlists => SortSpec::new(NAME, false),
        SortContext::History => SortSpec::new(TIME, true),
    }
}

/// Return the saved order when the context allows its field, else the default order.
pub fn effective_sort(context: SortContext, saved: &SortSpec) -> SortSpec {
    if sort_fields(context).contains(&saved.field.as_str()) {
        saved.clone()
    } else {
        default_sort(context)
    }
}

struct SongEntry<'a> {
    song: &'a Song,
    title: String,
    artist: String,
    album: String,
}

fn compare_text(a: &str, b: &str) -> Ordering {
    // SQLite compares text with memcmp on the UTF-8 bytes.
    a.as_bytes().cmp(b.as_bytes())
}

fn apply_direction(ordering: Ordering, descending: bool) -> Ordering {
    if descending {
        ordering.reverse()
    } else {
        ordering
    }
}

fn compare_album_position(a: &Song, b: &Song) -> Ordering {
    compare_text(&a.album_id, &b.album_id)
        .then_with(|| a.disc_number.cmp(&b.disc_number))
        .then_with(|| a.track_number.cmp(&b.track_number))
}

fn compare_songs(a: &SongEntry<'_>, b: &SongEntry<'_>, spec: &SortSpec) -> Ordering {
    let by_title_then_id =
        || compare_text(&a.title, &b.title).then_with(|| compare_text(&a.song.id, &b.song.id));

    match spec.field.as_str() {
        sort_field::TITLE => apply_direction(compare_text(&a.title, &b.title), spec.descending)
            .then_with(|| compare_text(&a.song.id, &b.song.id)),
        sort_field::ARTIST => apply_direction(compare_text(&a.artist, &b.artist), spec.descending)
            .then_with(|| compare_text(&a.album, &b.album))
            .then_with(|| compare_album_position(a.song, b.song))
            .then_with(by_title_then_id),
        sort_field::ALBUM => apply_direction(compare_text(&a.album, &b.album), spec.descending)
            .then_with(|| compare_album_position(a.song, b.song))
            .then_with(|| compare_text(&a.song.id, &b.song.id)),
        sort_field::YEAR => {
            // A song without a year comes last in both directions.
            (a.song.year == 0)
                .cmp(&(b.song.year == 0))
                .then_with(|| apply_direction(a.song.year.cmp(&b.song.year), spec.descending))
                .then_with(by_title_then_id)
        }
        sort_field::DURATION => {
            apply_direction(a.song.duration_ms.cmp(&b.song.duration_ms), spec.descending)
                .then_with(by_title_then_id)
        }
        sort_field::PLAYS => {
            apply_direction(a.song.play_count.cmp(&b.song.play_count), spec.descending)
                .then_with(by_title_then_id)
        }
        sort_field::RATING => apply_direction(a.song.rating.cmp(&b.song.rating), spec.descending)
            .then_with(by_title_then_id),
        _ => Ordering::Equal,
    }
}

fn is_song_field(field: &str) -> bool {
    matches!(
        field,
        sort_field::TITLE
            | sort_field::ARTIST
            | sort_field::ALBUM
            | sort_field::YEAR
            | sort_field::DURATION
            | sort_field::PLAYS
            | sort_field::RATING
    )
}

/// Sort songs in memory with the same order as the library query for the same field.
/// The field `relevance` keeps the list order. Descending reverses it.
pub fn sort_songs(songs: &mut Vec<Song>, spec: &SortSpec) {
    if spec.field == sort_field::RELEVANCE {
        if spec.descending {
            songs.reverse();
        }
        return;
    }
    if !is_song_field(&spec.field) {
        return;
    }

    let mut indices: Vec<(usize, String, String, String)> = songs
        .iter()
        .enumerate()
        .map(|(index, song)| {
            (
                index,
                sort_text(&song.title),
                sort_text(&song.artist_name),
                sort_text(&song.album_name),
            )
        })
        .collect();

    indices.sort_by(|left, right| {
        let a = SongEntry {
            song: &songs[left.0],
            title: left.1.clone(),
            artist: left.2.clone(),
            album: left.3.clone(),
        };
        let b = SongEntry {
            song: &songs[right.0],
            title: right.1.clone(),
            artist: right.2.clone(),
            album: right.3.clone(),
        };
        compare_songs(&a, &b, spec)
    });

    let original = std::mem::take(songs);
    songs.reserve(original.len());
    let mut slots: Vec<Option<Song>> = original.into_iter().map(Some).collect();
    for (index, _, _, _) in indices {
        if let Some(song) = slots[index].take() {
            songs.push(song);
        }
    }
}
