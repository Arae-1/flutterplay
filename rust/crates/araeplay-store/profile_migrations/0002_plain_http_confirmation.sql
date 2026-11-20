-- Schema version 2 of the application database: the address for which the user confirmed plain HTTP.
-- NULL means that there is no confirmation.

ALTER TABLE profile ADD COLUMN plain_http_confirmed_url TEXT;
