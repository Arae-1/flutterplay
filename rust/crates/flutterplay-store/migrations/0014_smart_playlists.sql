-- Smart playlist metadata and raw Navidrome criteria rules.
ALTER TABLE playlist ADD COLUMN is_smart INTEGER NOT NULL DEFAULT 0;
ALTER TABLE playlist ADD COLUMN comment TEXT NOT NULL DEFAULT '';
ALTER TABLE playlist ADD COLUMN rules_json TEXT NOT NULL DEFAULT '';
