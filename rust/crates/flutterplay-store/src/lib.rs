// SPDX-License-Identifier: GPL-3.0-or-later
//! SQLite stores, migrations, library queries, and sort helpers.
//! No Qt or KDE types exist in this crate.

mod artist_info_store;
mod artist_initials;
mod error;
mod home_list_store;
mod library_store;
mod listening_stats_store;
mod migrations;
mod play_history_store;
mod play_queue_copy_store;
mod profile_store;
mod query;
mod scrobble_store;
mod sort;
mod unicode_tables;

pub use artist_info_store::{ArtistInfoStore, StoredArtistInfo};
pub use artist_initials::artist_initials;
pub use error::{StoreError, StoreResult};
pub use home_list_store::{HomeList, HomeListStore};
pub use library_store::{LibraryItem, LibraryStore, Section, sort_key};
pub use listening_stats_store::{
    DailyPlayCount, ListeningStatsReport, ListeningStatsStore, ListeningSummary, TopAlbumStat,
    TopArtistStat, TopSongStat,
};
pub use migrations::{
    LIBRARY_MIGRATIONS, PROFILE_MIGRATIONS, apply_migrations, open_sqlite, statements_of,
};
pub use play_history_store::{PlayHistoryEntry, PlayHistoryStore, same_plays};
pub use play_queue_copy_store::{PlayQueueCopy, PlayQueueCopyStore};
pub use profile_store::{ProfileStore, ScrobbleAccount};
pub use query::{LibraryEntity, LibraryQuery};
pub use scrobble_store::{PendingScrobble, ScrobbleStore};
pub use sort::{
    SortContext, SortList, SortSpec, default_sort, effective_sort, section_of,
    sort_context_from_name, sort_context_name, sort_field, sort_fields, sort_list_from_name,
    sort_list_name, sort_list_of, sort_songs, sort_text,
};
