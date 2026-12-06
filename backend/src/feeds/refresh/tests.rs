use super::*;
use crate::{decks, feeds};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};
use tauri::async_runtime::block_on;

fn serve(responses: Vec<String>) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/feed", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        for response in responses {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = BufReader::new(&stream);
            loop {
                let mut line = String::new();
                if request.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    (url, server)
}

fn ok(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[test]
fn refreshes_shared_feed_once_and_preserves_articles_after_a_failed_refresh() {
    let rss = r#"<rss version="2.0"><channel>
      <title>Example</title><description>News</description><link>https://example.com/</link>
      <item><guid isPermaLink="false">story-1</guid><title>Original</title>
        <pubDate>Thu, 03 Dec 2026 12:00:00 GMT</pubDate></item>
      <item><title>Linked</title><link>/linked</link></item>
      <item><title>Unlinked</title><description>An item without an ID or link.</description></item>
    </channel></rss>"#;
    let (url, server) = serve(vec![
        ok(rss),
        ok(&rss.replace("Original", "Edited")),
        ok("<html/>"),
    ]);
    let directory = tempfile::tempdir().unwrap();
    block_on(async {
        let db = Database::open(directory.path().into()).await.unwrap();
        for name in ["A", "B"] {
            decks::create(&db, name.into()).await.unwrap();
        }
        for deck in decks::list(&db).await.unwrap() {
            feeds::add(&db, deck.id, &url).await.unwrap();
        }
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        for _ in 0..2 {
            let result = refresh_registered(&client, &db).await.unwrap();
            assert!(matches!(result.as_slice(), [RefreshResult::Saved { .. }]));
        }
        let result = refresh_registered(&client, &db).await.unwrap();
        assert!(
            matches!(result.as_slice(), [RefreshResult::Failed { message, .. }]
            if message == &RefreshError::Parse.to_string())
        );
        assert_eq!(crate::articles::list(&db).await.unwrap().len(), 6);

        db.with_connection(|connection| {
            let (title, last_fetched): (String, String) =
                connection.query_row("SELECT title, last_fetched_at FROM feeds", [], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })?;
            assert_eq!(title, "Example");
            assert!(last_fetched.ends_with('Z'));
            let count: i64 =
                connection.query_row("SELECT count(*) FROM articles", [], |row| row.get(0))?;
            assert_eq!(count, 3);
            let (story, published): (String, String) = connection.query_row(
                "SELECT title, published_at FROM articles WHERE source_id = 'story-1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            assert_eq!(story, "Edited");
            assert_eq!(published, "2026-12-03T12:00:00Z");
            let linked: String = connection.query_row(
                "SELECT url FROM articles WHERE title = 'Linked' AND source_id IS NULL",
                [],
                |row| row.get(0),
            )?;
            assert!(linked.ends_with("/linked"));
            Ok(())
        })
        .await
        .unwrap();
    });
    server.join().unwrap();
}

#[test]
fn parses_atom_and_rejects_oversized_chunked_responses() {
    let url = Url::parse("https://example.com/feed.atom").unwrap();
    let feed = parse_feed(
        br#"<feed xmlns="http://www.w3.org/2005/Atom">
      <title>Atom news</title><id>urn:feed</id><updated>2026-12-03T12:00:00Z</updated>
      <entry><id>urn:story</id><title>Story</title><link href="/story"/>
        <updated>2026-12-03T12:00:00Z</updated><summary>A summary</summary></entry>
    </feed>"#,
        &url,
    )
    .unwrap();
    assert_eq!(feed.feed_type, model::FeedType::Atom);
    assert_eq!(feed.entries[0].id, "urn:story");
    assert_eq!(
        page_url(&feed.entries[0].links).as_deref(),
        Some("https://example.com/story")
    );

    let (url, server) = serve(vec![
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n3\r\nabc\r\n3\r\ndef\r\n0\r\n\r\n".into(),
    ]);
    block_on(async {
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let response = client.get(url).send().await.unwrap();
        assert!(response.content_length().is_none());
        assert!(matches!(
            read_body(response, 5).await,
            Err(RefreshError::TooLarge)
        ));
    });
    server.join().unwrap();
}
