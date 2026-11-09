-- Schema version 4 of the library cache: the update time of the file of a song.
-- updated_at: the update time of the file on the server (native API "updatedAt"). Empty when it is not known.
--   The offline cache uses it, with the size and the suffix, to find a file that the server has changed.
-- The rows that exist have no value. The sync of the library skips the content when the last scan time of the server did not change.
-- So the line below makes the next sync read all songs again, once, and fill the column.

ALTER TABLE song ADD COLUMN updated_at TEXT NOT NULL DEFAULT '';
DELETE FROM sync_state WHERE key = 'last_scan';
