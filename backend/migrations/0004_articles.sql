ALTER TABLE feeds ADD COLUMN title TEXT;
ALTER TABLE feeds ADD COLUMN description TEXT;
ALTER TABLE feeds ADD COLUMN site_url TEXT;
ALTER TABLE feeds ADD COLUMN last_fetched_at TEXT;

CREATE TABLE articles (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    feed_id INTEGER NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
    article_key TEXT NOT NULL,
    source_id TEXT,
    title TEXT,
    url TEXT,
    summary TEXT,
    published_at TEXT,
    updated_at TEXT,
    UNIQUE (feed_id, article_key)
);
