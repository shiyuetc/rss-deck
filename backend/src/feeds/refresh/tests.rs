use super::*;
use crate::{decks, feeds};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};
use tauri::async_runtime::block_on;

fn serve(responses: Vec<String>) -> (String, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/feed", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        let mut requests = Vec::new();
        for response in responses {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = BufReader::new(&stream);
            let mut headers = String::new();
            loop {
                let mut line = String::new();
                if request.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                headers.push_str(&line);
            }
            requests.push(headers);
            stream.write_all(response.as_bytes()).unwrap();
        }
        requests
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
      <image><url>/icon.svg</url><title>Example</title><link>https://example.com/</link></image>
      <item><guid isPermaLink="false">story-1</guid><title>Original</title>
        <pubDate>Thu, 03 Dec 2026 12:00:00 GMT</pubDate></item>
      <item><title>Linked</title><link>/linked</link></item>
      <item><title>Unlinked</title><description>An item without an ID or link.</description></item>
    </channel></rss>"#;
    let (url, server) = serve(vec![
        ok(rss),
        "HTTP/1.1 200 OK\r\nContent-Type: image/svg+xml\r\nContent-Length: 6\r\nConnection: close\r\n\r\n<svg/>".into(),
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
            let result = refresh_registered(&client, &db, |_, _| {}).await.unwrap();
            assert!(matches!(result.as_slice(), [RefreshResult::Saved { .. }]));
        }
        let result = refresh_registered(&client, &db, |_, _| {}).await.unwrap();
        assert!(
            matches!(result.as_slice(), [RefreshResult::Failed { message, .. }]
            if message == &RefreshError::Parse.to_string())
        );
        let list = crate::articles::list(&db).await.unwrap();
        assert_eq!(list.articles.len(), 6);
        assert_eq!(list.feed_icons.len(), 1);
        assert_eq!(list.feed_icons.values().next().unwrap(), "data:image/svg+xml;base64,PHN2Zy8+");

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
fn shares_site_icon_failures_and_retries_without_losing_articles() {
    let rss = r#"<rss version="2.0"><channel>
      <title>Example</title><link>/site</link><description>News</description>
      <item><guid isPermaLink="false">story</guid><title>Story</title></item>
    </channel></rss>"#;
    let declared = rss.replace(
        "<item>",
        "<image><url>/missing.svg</url><title>Example</title><link>/site</link></image><item>",
    );
    let html = ok(r#"<html><head><link rel="shortcut icon" href="/brand.svg"></head></html>"#);
    let missing = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    let svg = "HTTP/1.1 200 OK\r\nContent-Type: image/svg+xml\r\nContent-Length: 6\r\nConnection: close\r\n\r\n<svg/>";
    let (url, server) = serve(vec![
        ok(&declared), missing.into(), html.clone(), missing.into(), missing.into(), ok(rss),
        ok(&declared), ok(rss),
        ok(&declared), html, svg.into(), ok(rss),
    ]);
    let directory = tempfile::tempdir().unwrap();
    block_on(async {
        let db = Database::open(directory.path().into()).await.unwrap();
        decks::create(&db, "A".into()).await.unwrap();
        let deck = decks::list(&db).await.unwrap().remove(0);
        feeds::add(&db, deck.id, &url).await.unwrap();
        feeds::add(&db, deck.id, &format!("{url}-two")).await.unwrap();
        let client = Client::builder().no_proxy().timeout(Duration::from_secs(3)).build().unwrap();

        for _ in 0..2 {
            let mut progress = Vec::new();
            let result = refresh_registered(&client, &db, |completed, total| {
                progress.push((completed, total));
            }).await.unwrap();
            assert_eq!(progress, [(0, 2), (1, 2)]);
            assert!(matches!(result.as_slice(), [RefreshResult::Saved { .. }, RefreshResult::Saved { .. }]));
            let list = crate::articles::list(&db).await.unwrap();
            assert_eq!(list.articles.len(), 2);
            assert!(list.feed_icons.is_empty());
        }
        db.with_connection(|connection| {
            assert_eq!(connection.execute("UPDATE site_icons SET checked_at = unixepoch() - 86400", [])?, 1);
            Ok(())
        }).await.unwrap();
        let result = refresh_registered(&client, &db, |_, _| {}).await.unwrap();
        assert!(matches!(result.as_slice(), [RefreshResult::Saved { .. }, RefreshResult::Saved { .. }]));
        let list = crate::articles::list(&db).await.unwrap();
        assert_eq!(list.articles.len(), 2);
        assert_eq!(list.feed_icons.len(), 2);
        assert!(list.feed_icons.values().all(|icon| icon == "data:image/svg+xml;base64,PHN2Zy8+"));
    });
    server.join().unwrap();
}

#[test]
fn reuses_http_validators_and_keeps_articles_on_not_modified() {
    let rss = r#"<rss version="2.0"><channel>
      <title>Example</title><description>News</description>
      <item><guid isPermaLink="false">story</guid><title>Original</title></item>
    </channel></rss>"#;
    let last_modified = "Sun, 06 Dec 2026 08:00:00 GMT";
    let initial = ok(rss).replacen(
        "\r\n\r\n",
        &format!("\r\nETag: \"v1\"\r\nLast-Modified: {last_modified}\r\n\r\n"),
        1,
    );
    let (url, server) = serve(vec![
        initial,
        "HTTP/1.1 304 Not Modified\r\nETag: \"v2\"\r\nConnection: close\r\n\r\n".into(),
        ok(&rss.replace("Original", "Edited")),
        ok(rss),
    ]);
    let directory = tempfile::tempdir().unwrap();
    block_on(async {
        let db = Database::open(directory.path().into()).await.unwrap();
        decks::create(&db, "A".into()).await.unwrap();
        let deck = decks::list(&db).await.unwrap().remove(0);
        feeds::add(&db, deck.id, &url).await.unwrap();
        let client = Client::builder().no_proxy().timeout(Duration::from_secs(3)).build().unwrap();

        for title in ["Original", "Original", "Edited", "Original"] {
            let results = refresh_registered(&client, &db, |_, _| {}).await.unwrap();
            assert!(matches!(results.as_slice(), [RefreshResult::Saved { .. }]));
            db.with_connection(move |connection| {
                let titles = connection.prepare("SELECT title FROM articles")?
                    .query_map([], |row| row.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                assert_eq!(titles, [title]);
                Ok(())
            }).await.unwrap();
        }
    });
    let requests = server.join().unwrap();
    let headers: Vec<_> = requests.iter().map(|request| request.to_ascii_lowercase()).collect();
    assert!(!headers[0].contains("if-none-match:"));
    assert!(headers[1].contains("if-none-match: \"v1\""));
    assert!(headers[1].contains(&format!("if-modified-since: {}", last_modified.to_ascii_lowercase())));
    assert!(headers[2].contains("if-none-match: \"v2\""));
    assert!(!headers[3].contains("if-none-match:"));
    assert!(!headers[3].contains("if-modified-since:"));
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
