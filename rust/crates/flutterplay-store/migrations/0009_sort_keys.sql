-- Schema version 9 of the library cache: the columns for the sort orders by artist name and by album name.
-- artist_key: the artist name without accents and case, for the order by artist.
-- album_key: the album name without accents and case, for the order by album.
-- The new columns are empty for the rows that exist. The store fills them, and it makes all other sort keys again, when it opens the database
-- (LibraryStore::rebuildSortKeys), because SQL cannot remove accents.

ALTER TABLE album ADD COLUMN artist_key TEXT NOT NULL DEFAULT '';
ALTER TABLE song ADD COLUMN artist_key TEXT NOT NULL DEFAULT '';
ALTER TABLE song ADD COLUMN album_key TEXT NOT NULL DEFAULT '';
