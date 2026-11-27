-- Schema version 5 of the library cache.
-- offline_file.part_validator: the value of the header "Last-Modified" that the server sent with the part of the file that a download wrote.
--   A download that goes on after a stop sends it as "If-Range", so the server sends the rest only when the file has not changed.
--   Empty when there is no part, or when the server sent no value.

ALTER TABLE offline_file ADD COLUMN part_validator TEXT NOT NULL DEFAULT '';
