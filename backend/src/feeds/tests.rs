use super::*;
use crate::decks;
use tauri::async_runtime::block_on;

#[test]
fn validates_http_urls_and_normalizes_the_request_address() {
    for invalid in [
        "example.com/feed",
        "https:example.com/feed",
        "https:///example.com/feed",
        "file:///feed.xml",
        "https://user:password@example.com/feed",
        "https://example.com/f e e d",
        "https://example.com:invalid/feed",
    ] {
        assert!(normalize_url(invalid).is_err(), "{invalid}");
    }
    assert_eq!(
        normalize_url(" HTTPS://Example.COM:443/feed?format=rss#top ").unwrap(),
        "https://example.com/feed?format=rss"
    );
}

#[test]
fn shares_feeds_between_decks_and_removes_only_the_requested_registration() {
    let directory = tempfile::tempdir().unwrap();
    block_on(async {
        let db = Database::open(directory.path().into()).await.unwrap();
        decks::create(&db, "A".into()).await.unwrap();
        decks::create(&db, "B".into()).await.unwrap();
        let decks = decks::list(&db).await.unwrap();
        let (a, b) = (decks[0].id, decks[1].id);
        let url = "https://example.com/rss";

        assert!(list(&db, a).await.unwrap().is_empty());
        assert!(add(&db, b + 1, "https://example.com/unknown")
            .await
            .is_err());
        let feed = add(&db, a, url).await.unwrap();
        let repeated = add(&db, a, "https://EXAMPLE.com:443/rss#top")
            .await
            .unwrap();
        assert_eq!(repeated.id, feed.id);
        assert_eq!(list(&db, a).await.unwrap().len(), 1);
        assert!(list(&db, b).await.unwrap().is_empty());
        assert_eq!(add(&db, b, url).await.unwrap().id, feed.id);

        remove(&db, a, feed.id).await.unwrap();
        drop(db);
        let db = Database::open(directory.path().into()).await.unwrap();
        assert!(list(&db, a).await.unwrap().is_empty());
        assert_eq!(list(&db, b).await.unwrap()[0].url, url);
        decks::delete(&db, b).await.unwrap();
        assert!(list(&db, b).await.unwrap().is_empty());
        assert_eq!(
            db.with_connection(|connection| {
                Ok(connection
                    .query_row("SELECT count(*) FROM feeds", [], |row| row.get::<_, i64>(0))?)
            })
            .await
            .unwrap(),
            0
        );
    });
}
