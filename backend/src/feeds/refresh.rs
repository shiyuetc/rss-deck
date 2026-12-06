use crate::db::{Database, DatabaseError};
use feed_rs::{model, parser};
use reqwest::{redirect, Client, Response};
use rusqlite::{params, TransactionBehavior};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{fmt::Write, time::Duration};
use tauri::{
    async_runtime::{spawn_blocking, Mutex},
    State, Url,
};

const MAX_FEED_BYTES: usize = 5 * 1024 * 1024;

#[derive(Default)]
pub struct RefreshState(Mutex<()>);

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum RefreshResult {
    Saved { feed_id: i64 },
    Failed { feed_id: i64, message: String },
    Unregistered { feed_id: i64 },
}

#[derive(Debug, thiserror::Error)]
enum RefreshError {
    #[error("フィードの取得がタイムアウトしました。")]
    Timeout,
    #[error("フィードの取得に失敗しました（HTTP {0}）。")]
    HttpStatus(u16),
    #[error("フィードの通信に失敗しました。")]
    Network,
    #[error("フィードのサイズが上限（5 MiB）を超えています。")]
    TooLarge,
    #[error("RSS または Atom フィードとして解析できませんでした。")]
    Parse,
    #[error("フィードの保存に失敗しました。")]
    Database(#[from] DatabaseError),
}

fn network_error(error: reqwest::Error) -> RefreshError {
    if error.is_timeout() {
        RefreshError::Timeout
    } else {
        RefreshError::Network
    }
}

async fn read_body(mut response: Response, limit: usize) -> Result<Vec<u8>, RefreshError> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(RefreshError::TooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(network_error)? {
        if chunk.len() > limit - body.len() {
            return Err(RefreshError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn parse_feed(body: &[u8], url: &Url) -> Result<model::Feed, RefreshError> {
    let feed = parser::Builder::new()
        .base_uri(Some(url.as_str()))
        // Preserve the distinction between a source ID and a missing ID.
        .id_generator(|_, _, _| String::new())
        .build()
        .parse(body)
        .map_err(|_| RefreshError::Parse)?;
    match feed.feed_type {
        model::FeedType::JSON => Err(RefreshError::Parse),
        _ => Ok(feed),
    }
}

fn page_url(links: &[model::Link]) -> Option<String> {
    links
        .iter()
        .filter(|link| matches!(link.rel.as_deref(), None | Some("alternate")))
        .filter_map(|link| Url::parse(&link.href).ok())
        .find(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.username().is_empty()
                && url.password().is_none()
        })
        .map(Into::into)
}

fn article_key(
    source_id: Option<&str>,
    url: Option<&str>,
    fallback_fields: &[Option<&str>],
) -> String {
    if let Some(id) = source_id {
        return format!("id:{id}");
    }
    if let Some(url) = url {
        return format!("url:{url}");
    }
    // Length prefixes keep field boundaries unambiguous in the hash input.
    let mut hash = Sha256::new();
    for field in fallback_fields {
        let value = field.unwrap_or_default().trim();
        hash.update((value.len() as u64).to_be_bytes());
        hash.update(value);
    }
    let mut key = String::with_capacity(5 + 64);
    key.push_str("hash:");
    for byte in hash.finalize() {
        write!(&mut key, "{byte:02x}").expect("writing to a String is infallible");
    }
    key
}

async fn save_feed(db: &Database, feed_id: i64, feed: model::Feed) -> Result<bool, DatabaseError> {
    db.with_connection(move |connection| {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let updated = transaction.execute(
            "UPDATE feeds SET title = COALESCE(?1, title), description = COALESCE(?2, description),
             site_url = COALESCE(?3, site_url), last_fetched_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE id = ?4",
            params![feed.title.map(|title| title.content), feed.description.map(|text| text.content), page_url(&feed.links), feed_id],
        )?;
        // A feed can be unregistered while its HTTP request is in flight.
        if updated == 0 {
            return Ok(false);
        }
        {
            let mut upsert = transaction.prepare(
                "INSERT INTO articles(feed_id, article_key, source_id, title, url, summary, published_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(feed_id, article_key) DO UPDATE SET
                   title = COALESCE(excluded.title, articles.title),
                   url = COALESCE(excluded.url, articles.url),
                   summary = COALESCE(excluded.summary, articles.summary),
                   published_at = COALESCE(excluded.published_at, articles.published_at),
                   updated_at = COALESCE(excluded.updated_at, articles.updated_at)",
            )?;
            for entry in feed.entries {
                let id = entry.id.trim();
                let source_id = (!id.is_empty()).then_some(id);
                let url = page_url(&entry.links);
                let title = entry.title.map(|text| text.content);
                let summary = entry.summary.map(|text| text.content);
                let published = entry.published.map(|date| date.timestamp().to_string());
                let updated = entry.updated.map(|date| date.timestamp().to_string());
                let content = entry.content.and_then(|content| content.body);
                let key = article_key(source_id, url.as_deref(), &[
                    title.as_deref(), published.as_deref().or(updated.as_deref()),
                    summary.as_deref().or(content.as_deref()),
                ]);
                upsert.execute(params![feed_id, key, source_id, title, url, summary, published, updated])?;
            }
        }
        transaction.commit()?;
        Ok(true)
    }).await
}

async fn refresh_one(
    client: &Client,
    db: &Database,
    feed_id: i64,
    url: String,
) -> Result<bool, RefreshError> {
    let response = client.get(url).send().await.map_err(network_error)?;
    if !response.status().is_success() {
        return Err(RefreshError::HttpStatus(response.status().as_u16()));
    }
    let final_url = response.url().clone();
    let body = read_body(response, MAX_FEED_BYTES).await?;
    let feed = spawn_blocking(move || parse_feed(&body, &final_url))
        .await
        .map_err(|_| RefreshError::Parse)??;
    Ok(save_feed(db, feed_id, feed).await?)
}

async fn refresh_registered(
    client: &Client,
    db: &Database,
) -> Result<Vec<RefreshResult>, DatabaseError> {
    let feeds = db
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT id, url FROM feeds WHERE EXISTS
             (SELECT 1 FROM deck_feeds WHERE deck_feeds.feed_id = feeds.id) ORDER BY id",
            )?;
            let rows = statement.query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .await?;

    let mut results = Vec::with_capacity(feeds.len());
    // Bound concurrency and continue refreshing other feeds when one fails.
    for (feed_id, url) in feeds {
        results.push(match refresh_one(client, db, feed_id, url).await {
            Ok(true) => RefreshResult::Saved { feed_id },
            Ok(false) => RefreshResult::Unregistered { feed_id },
            Err(error) => {
                if let RefreshError::Database(source) = &error {
                    eprintln!("Failed to save feed {feed_id}: {source}");
                }
                RefreshResult::Failed {
                    feed_id,
                    message: error.to_string(),
                }
            }
        });
    }
    Ok(results)
}

#[tauri::command]
pub async fn refresh_feeds(
    db: State<'_, Database>,
    state: State<'_, RefreshState>,
) -> Result<Vec<RefreshResult>, String> {
    let _refresh = state.0.try_lock().map_err(|_| "フィードを更新中です。")?;
    let client = Client::builder()
        .user_agent(concat!("RSS-Deck/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .redirect(redirect::Policy::limited(5))
        .referer(false)
        .build()
        .map_err(|_| "HTTP クライアントを初期化できませんでした。")?;
    refresh_registered(&client, &db)
        .await
        .map_err(super::public_error)
}

#[cfg(test)]
mod tests;
