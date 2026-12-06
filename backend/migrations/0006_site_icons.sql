CREATE TABLE site_icons (
    site_key TEXT PRIMARY KEY,
    icon_data TEXT,
    checked_at INTEGER NOT NULL
);

ALTER TABLE feeds ADD COLUMN icon_site_key TEXT REFERENCES site_icons(site_key);
