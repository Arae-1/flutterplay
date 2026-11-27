-- Schema version 2 of the library database: the genre indexes ignore the case of the text.
-- The server writes the genre of an album or of a song in a different case than the genre list.

DROP INDEX album_genre;
DROP INDEX song_genre;
CREATE INDEX album_genre ON album(genre COLLATE NOCASE, sort_key);
CREATE INDEX song_genre ON song(genre COLLATE NOCASE, sort_key);
