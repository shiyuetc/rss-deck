use crate::db::{Database, DatabaseError};
use serde::Serialize;
use std::collections::BTreeMap;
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
    feed_id: i64,
}

#[derive(Serialize)]
pub struct DeckArticles {
    pub(crate) articles: Vec<DeckArticle>,
    pub(crate) feed_icons: BTreeMap<i64, String>,
}

pub(crate) async fn list(db: &Database) -> Result<DeckArticles, DatabaseError> {
    db.with_connection(|connection| {
        let mut statement = connection.prepare(
            "WITH ranked AS (
                 SELECT deck_feeds.deck_id, articles.id, COALESCE(feeds.title, feeds.url) AS feed_title,
                        articles.title, articles.summary, COALESCE(articles.published_at, articles.updated_at) AS date,
                        articles.url, feeds.id AS feed_id,
                        ROW_NUMBER() OVER (
                            PARTITION BY deck_feeds.deck_id ORDER BY
                            julianday(COALESCE(articles.published_at, articles.updated_at)) DESC, articles.id DESC
                        ) AS position
                 FROM deck_feeds
                 JOIN feeds ON feeds.id = deck_feeds.feed_id
                 JOIN articles ON articles.feed_id = feeds.id
             )
             SELECT deck_id, id, feed_title, title, summary, date, url, feed_id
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
                feed_id: row.get(7)?,
            })
        })?;
        let articles = rows.collect::<Result<Vec<_>, _>>()?;
        let mut statement = connection.prepare(
            "SELECT feeds.id, COALESCE(feeds.icon_data, site_icons.icon_data)
             FROM feeds LEFT JOIN site_icons ON site_icons.site_key = feeds.icon_site_key
             WHERE (feeds.icon_data IS NOT NULL OR site_icons.icon_data IS NOT NULL)
             AND EXISTS (SELECT 1 FROM deck_feeds WHERE feed_id = feeds.id)",
        )?;
        let icons = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(DeckArticles {
            articles,
            feed_icons: icons.collect::<Result<BTreeMap<_, _>, _>>()?,
        })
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
pub async fn list_deck_articles(db: State<'_, Database>) -> Result<DeckArticles, String> {
    list(&db).await.map_err(|error| {
        eprintln!("Failed to list deck articles: {error}");
        "記事一覧を読み込めませんでした。".into()
    })
}
