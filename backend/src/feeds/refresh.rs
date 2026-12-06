use crate::db::{Database, DatabaseError};
use base64::{engine::general_purpose::STANDARD, Engine};
use feed_rs::{model, parser};
use reqwest::{redirect, Client, Response};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{fmt::Write, time::Duration};
use tauri::{
    async_runtime::{spawn_blocking, Mutex},
    State, Url,
};

const MAX_FEED_BYTES: usize = 5 * 1024 * 1024;
const MAX_ICON_BYTES: usize = 128 * 1024;
const MAX_SITE_BYTES: usize = 512 * 1024;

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

async fn download_icon(client: &Client, url: &Url) -> Option<String> {
    let response = client
        .get(url.clone())
        .timeout(Duration::from_secs(3))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .map(|value| value.trim().to_ascii_lowercase());
    let body = read_body(response, MAX_ICON_BYTES).await.ok()?;
    let mime = match body.as_slice() {
        bytes if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => "image/png",
        [0, 0, 1, 0, ..] => "image/x-icon",
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        bytes if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        _ if content_type.as_deref() == Some("image/svg+xml") && !body.is_empty() => "image/svg+xml",
        _ => return None,
    };
    Some(format!("data:{mime};base64,{}", STANDARD.encode(body)))
}

async fn refresh_icon(
    client: &Client,
    db: &Database,
    feed_id: i64,
    declared: Option<Url>,
    site: Option<Url>,
) -> Result<(), DatabaseError> {
    if let Some(url) = declared.as_ref() {
        if refresh_declared_icon(client, db, feed_id, url).await? {
            return Ok(());
        }
    } else {
        db.with_connection(move |connection| {
            connection.execute(
                "UPDATE feeds SET icon_url = NULL, icon_data = NULL, icon_checked_at = NULL
                 WHERE id = ?1 AND icon_url IS NOT NULL",
                [feed_id],
            )?;
            Ok(())
        }).await?;
    }

    if let Some(site) = site {
        refresh_site_icon(client, db, feed_id, site, declared.as_ref()).await?;
    }
    Ok(())
}

fn declared_icon(feed: &model::Feed, feed_url: &Url) -> Option<Url> {
    feed
        .icon
        .iter()
        .chain(feed.logo.iter())
        .find_map(|image| resolve_icon_url(feed_url, &image.uri))
}

fn resolve_icon_url(base: &Url, href: &str) -> Option<Url> {
    let mut url = base.join(href).ok()?;
    if href.trim().is_empty() || !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty() || url.password().is_some()
    {
        return None;
    }
    url.set_fragment(None);
    Some(url)
}

async fn refresh_declared_icon(
    client: &Client,
    db: &Database,
    feed_id: i64,
    url: &Url,
) -> Result<bool, DatabaseError> {
    let icon_url = url.to_string();
    let cached = db.with_connection(move |connection| {
        Ok(connection.query_row(
            "SELECT icon_data, icon_checked_at FROM feeds
             WHERE icon_url = ?1 AND (icon_data IS NOT NULL OR icon_checked_at > unixepoch() - 86400)
             ORDER BY icon_data IS NULL, icon_checked_at DESC LIMIT 1",
            [icon_url],
            |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, i64>(1)?)),
        ).optional()?)
    }).await?;
    let (data, checked_at) = match cached {
        Some((data, checked_at)) => (data, Some(checked_at)),
        None => (download_icon(client, url).await, None),
    };
    let has_icon = data.is_some();
    let icon_url = url.to_string();
    db.with_connection(move |connection| {
        connection.execute(
            "UPDATE feeds SET icon_url = ?2, icon_data = ?3, icon_checked_at = COALESCE(?4, unixepoch()),
             icon_site_key = CASE WHEN ?3 IS NULL THEN icon_site_key ELSE NULL END
             WHERE id = ?1",
            params![feed_id, icon_url, data, checked_at],
        )?;
        Ok(())
    }).await?;
    Ok(has_icon)
}

async fn refresh_site_icon(
    client: &Client,
    db: &Database,
    feed_id: i64,
    site: Url,
    failed_icon: Option<&Url>,
) -> Result<(), DatabaseError> {
    // An HTTP-to-HTTPS change on the same host reuses the site's image.
    let host = site.host_str().expect("an HTTP URL has a host");
    let key = match site.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    };
    let cache_key = key.clone();
    let cached = db.with_connection(move |connection| {
        Ok(connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM site_icons WHERE site_key = ?1
             AND (icon_data IS NOT NULL OR checked_at > unixepoch() - 86400))",
            [cache_key],
            |row| row.get::<_, bool>(0),
        )?)
    }).await?;
    let result = if cached { None } else { Some(discover_site_icon(client, site, failed_icon).await) };
    db.with_connection(move |connection| {
        let transaction = connection.transaction()?;
        if let Some(data) = result {
            transaction.execute(
                "INSERT INTO site_icons(site_key, icon_data, checked_at) VALUES (?1, ?2, unixepoch())
                 ON CONFLICT(site_key) DO UPDATE SET icon_data = excluded.icon_data,
                 checked_at = excluded.checked_at",
                params![key, data],
            )?;
        }
        transaction.execute("UPDATE feeds SET icon_site_key = ?2 WHERE id = ?1", params![feed_id, key])?;
        transaction.commit()?;
        Ok(())
    }).await
}

async fn discover_site_icon(client: &Client, site: Url, failed_icon: Option<&Url>) -> Option<String> {
    let mut base = site;
    let mut candidate = None;
    if let Ok(response) = client.get(base.clone()).timeout(Duration::from_secs(3)).send().await {
        if response.status().is_success() {
            base = response.url().clone();
            if let Ok(body) = read_body(response, MAX_SITE_BYTES).await {
                candidate = site_icon_link(&base, &body);
            }
        }
    }
    if let Some(url) = candidate.as_ref().filter(|url| Some(*url) != failed_icon) {
        if let Some(icon) = download_icon(client, url).await {
            return Some(icon);
        }
    }
    let fallback = base.join("/favicon.ico").ok()?;
    if candidate.as_ref() == Some(&fallback) || failed_icon == Some(&fallback) {
        return None;
    }
    download_icon(client, &fallback).await
}

fn site_icon_link(page: &Url, body: &[u8]) -> Option<Url> {
    let html = scraper::Html::parse_document(&String::from_utf8_lossy(body));
    let bases = scraper::Selector::parse("head base[href]").expect("valid selector");
    let links = scraper::Selector::parse("head link[rel][href]").expect("valid selector");
    let base = html.select(&bases).next()
        .and_then(|element| resolve_icon_url(page, element.attr("href")?));
    html.select(&links).find_map(|element| {
        let rel = element.attr("rel")?;
        if !rel.split_ascii_whitespace().any(|part| part.eq_ignore_ascii_case("icon")) {
            return None;
        }
        resolve_icon_url(base.as_ref().unwrap_or(page), element.attr("href")?)
    })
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
    let parse_url = final_url.clone();
    let feed = spawn_blocking(move || parse_feed(&body, &parse_url))
        .await
        .map_err(|_| RefreshError::Parse)??;
    let declared = declared_icon(&feed, &final_url);
    let site = page_url(&feed.links).and_then(|url| Url::parse(&url).ok());
    if !save_feed(db, feed_id, feed).await? {
        return Ok(false);
    }
    if let Err(error) = refresh_icon(client, db, feed_id, declared, site).await {
        eprintln!("Failed to cache icon for feed {feed_id}: {error}");
    }
    Ok(true)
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
