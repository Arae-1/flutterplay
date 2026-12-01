-- Schema version 13 of the library cache: multi-provider metadata fields for artist_info.
-- wikipedia_url: the Wikipedia page address of the artist, or empty.
-- image_url: the external artist portrait address, or empty.
-- source: comma-separated provider identifiers that supplied the data, or empty.

ALTER TABLE artist_info ADD COLUMN wikipedia_url TEXT NOT NULL DEFAULT '';
ALTER TABLE artist_info ADD COLUMN image_url TEXT NOT NULL DEFAULT '';
ALTER TABLE artist_info ADD COLUMN source TEXT NOT NULL DEFAULT '';
