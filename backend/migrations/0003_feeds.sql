CREATE TABLE feeds (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    url TEXT NOT NULL UNIQUE
);

CREATE TABLE deck_feeds (
    deck_id INTEGER NOT NULL REFERENCES decks(id) ON DELETE CASCADE,
    feed_id INTEGER NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
    PRIMARY KEY (deck_id, feed_id)
);
CREATE INDEX deck_feeds_feed_id ON deck_feeds(feed_id);

CREATE TRIGGER delete_unregistered_feed AFTER DELETE ON deck_feeds
WHEN NOT EXISTS (SELECT 1 FROM deck_feeds WHERE feed_id = OLD.feed_id)
BEGIN
    DELETE FROM feeds WHERE id = OLD.feed_id;
END;
