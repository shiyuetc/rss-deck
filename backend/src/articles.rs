use crate::db::{Database, DatabaseError};
use serde::Serialize;
use tauri::State;

#[derive(Serialize)]
pub struct DeckArticle {
    deck_id: i64,
    id: i64,
    feed_title: String,
    title: Option<String>,
    summary: Option<String>,
    date: Option<String>,
    url: Option<String>,
}

pub(crate) async fn list(db: &Database) -> Result<Vec<DeckArticle>, DatabaseError> {
    db.with_connection(|connection| {
        let mut statement = connection.prepare(
            "WITH ranked AS (
                 SELECT deck_feeds.deck_id, articles.id, COALESCE(feeds.title, feeds.url) AS feed_title,
                        articles.title, articles.summary, COALESCE(articles.published_at, articles.updated_at) AS date,
                        articles.url,
                        ROW_NUMBER() OVER (
                            PARTITION BY deck_feeds.deck_id ORDER BY
                            julianday(COALESCE(articles.published_at, articles.updated_at)) DESC, articles.id DESC
                        ) AS position
                 FROM deck_feeds
                 JOIN feeds ON feeds.id = deck_feeds.feed_id
                 JOIN articles ON articles.feed_id = feeds.id
             )
             SELECT deck_id, id, feed_title, title, summary, date, url
             FROM ranked WHERE position <= 50 ORDER BY deck_id, position",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(DeckArticle {
                deck_id: row.get(0)?,
                id: row.get(1)?,
                feed_title: row.get(2)?,
                title: row.get(3)?,
                summary: row.get(4)?,
                date: row.get(5)?,
                url: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
    .await
}

#[tauri::command]
pub async fn open_article_url(url: String) -> Result<(), String> {
    let url = tauri::Url::parse(&url)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.host().is_some())
        .ok_or_else(|| "元記事のURLが無効です。".to_owned())?;
    open::that_detached(url.as_str()).map_err(|_| "元記事を開けませんでした。".into())
}

#[tauri::command]
pub async fn list_deck_articles(db: State<'_, Database>) -> Result<Vec<DeckArticle>, String> {
    list(&db).await.map_err(|error| {
        eprintln!("Failed to list deck articles: {error}");
        "記事一覧を読み込めませんでした。".into()
    })
}
