-- Schema version 3 of the application database: the name that the user gave to the server.
-- NULL means that the user gave no name.

ALTER TABLE profile ADD COLUMN name TEXT;
