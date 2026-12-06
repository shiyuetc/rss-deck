use crate::db::{Database, DatabaseError};
use base64::{engine::general_purpose::STANDARD, Engine};
use feed_rs::{model, parser};
use reqwest::{header, redirect, Client, Response, StatusCode};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{fmt::Write, sync::Mutex as StateMutex, time::{Duration, SystemTime}};
use tauri::{
    async_runtime::{spawn_blocking, Mutex},
    AppHandle, Emitter, Manager, State, Url,
};

const MAX_FEED_BYTES: usize = 5 * 1024 * 1024;
const MAX_ICON_BYTES: usize = 128 * 1024;
const MAX_SITE_BYTES: usize = 512 * 1024;
const REFRESH_INTERVAL: Duration = Duration::from_secs(5 * 60);

pub struct RefreshState {
    client: Client,
    running: Mutex<()>,
    status: StateMutex<RefreshStatus>,
}

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct RefreshStatus {
    refreshing: bool,
    completed: usize,
    total: usize,
    failed: usize,
    error: bool,
    last_updated_at: Option<i64>,
    next_update_at: Option<i64>,
}

impl RefreshState {
    pub fn new(last_updated_at: Option<i64>) -> Result<Self, reqwest::Error> {
        let client = Client::builder()
            .user_agent(concat!("RSS-Deck/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .redirect(redirect::Policy::limited(5))
            .referer(false)
            .build()?;
        Ok(Self {
            client,
            running: Mutex::new(()),
            status: StateMutex::new(RefreshStatus { last_updated_at, ..Default::default() }),
        })
    }

    fn update_status(&self, app: &AppHandle, update: impl FnOnce(&mut RefreshStatus)) {
        let mut status = self.status.lock().unwrap_or_else(|error| error.into_inner());
        let previous = status.clone();
        update(&mut status);
        if *status != previous {
            if let Err(error) = app.emit("feed-refresh-status", status.clone()) {
                eprintln!("Failed to notify the window of feed refresh status: {error}");
            }
        }
    }
}

#[derive(Clone, Serialize)]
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

struct HttpValidators {
    etag: Option<String>,
    last_modified: Option<String>,
}

impl HttpValidators {
    fn from_response(response: &Response) -> Self {
        let read = |name| response.headers().get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        Self {
            etag: read(header::ETAG),
            last_modified: read(header::LAST_MODIFIED),
        }
    }

    fn is_present(&self) -> bool {
        self.etag.is_some() || self.last_modified.is_some()
    }
}

struct RegisteredFeed {
    id: i64,
    url: String,
    validators: HttpValidators,
    icon_url: Option<String>,
    site_url: Option<String>,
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

async fn save_feed(
    db: &Database,
    feed_id: i64,
    feed: model::Feed,
    validators: HttpValidators,
) -> Result<bool, DatabaseError> {
    db.with_connection(move |connection| {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let updated = transaction.execute(
            "UPDATE feeds SET title = COALESCE(?1, title), description = COALESCE(?2, description),
             site_url = COALESCE(?3, site_url), last_fetched_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
             http_etag = ?4, http_last_modified = ?5 WHERE id = ?6",
            params![feed.title.map(|title| title.content), feed.description.map(|text| text.content),
                page_url(&feed.links), validators.etag, validators.last_modified, feed_id],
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
    registered: RegisteredFeed,
) -> Result<bool, RefreshError> {
    let feed_id = registered.id;
    let mut request = client.get(registered.url);
    if let Some(etag) = &registered.validators.etag {
        request = request.header(header::IF_NONE_MATCH, etag.as_str());
    }
    if let Some(last_modified) = &registered.validators.last_modified {
        request = request.header(header::IF_MODIFIED_SINCE, last_modified.as_str());
    }
    let response = request.send().await.map_err(network_error)?;
    let validators = HttpValidators::from_response(&response);
    let (declared, site) = if response.status() == StatusCode::NOT_MODIFIED
        && registered.validators.is_present()
    {
        let updated = db.with_connection(move |connection| {
            Ok(connection.execute(
                "UPDATE feeds SET last_fetched_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                 http_etag = COALESCE(?2, http_etag), http_last_modified = COALESCE(?3, http_last_modified)
                 WHERE id = ?1",
                params![feed_id, validators.etag, validators.last_modified],
            )? > 0)
        }).await?;
        if !updated {
            return Ok(false);
        }
        (
            registered.icon_url.and_then(|url| Url::parse(&url).ok()),
            registered.site_url.and_then(|url| Url::parse(&url).ok()),
        )
    } else {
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
        if !save_feed(db, feed_id, feed, validators).await? {
            return Ok(false);
        }
        (declared, site)
    };
    if let Err(error) = refresh_icon(client, db, feed_id, declared, site).await {
        eprintln!("Failed to cache icon for feed {feed_id}: {error}");
    }
    Ok(true)
}

async fn refresh_registered(
    client: &Client,
    db: &Database,
    mut progress: impl FnMut(usize, usize),
) -> Result<Vec<RefreshResult>, DatabaseError> {
    let feeds = db
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT id, url, http_etag, http_last_modified, icon_url, site_url FROM feeds WHERE EXISTS
             (SELECT 1 FROM deck_feeds WHERE deck_feeds.feed_id = feeds.id) ORDER BY id",
            )?;
            let rows = statement.query_map([], |row| {
                Ok(RegisteredFeed {
                    id: row.get(0)?,
                    url: row.get(1)?,
                    validators: HttpValidators { etag: row.get(2)?, last_modified: row.get(3)? },
                    icon_url: row.get(4)?,
                    site_url: row.get(5)?,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .await?;

    let total = feeds.len();
    let mut results = Vec::with_capacity(total);
    if total > 0 {
        progress(0, total);
    }
    // Bound concurrency and continue refreshing other feeds when one fails.
    for feed in feeds {
        let feed_id = feed.id;
        results.push(match refresh_one(client, db, feed).await {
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
        if results.len() < total {
            progress(results.len(), total);
        }
    }
    Ok(results)
}

fn unix_millis(time: SystemTime) -> i64 {
    time.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

async fn run_refresh(
    app: &AppHandle,
    state: &RefreshState,
    db: &Database,
    next_update_at: Option<i64>,
) -> Result<Vec<RefreshResult>, String> {
    let Ok(_refresh) = state.running.try_lock() else {
        if let Some(next_update_at) = next_update_at {
            state.update_status(app, |status| status.next_update_at = Some(next_update_at));
            return Ok(Vec::new());
        }
        return Err("フィードを更新中です。".into());
    };

    let results = refresh_registered(&state.client, db, |completed, total| {
        state.update_status(app, |status| {
            status.refreshing = true;
            status.completed = completed;
            status.total = total;
            status.next_update_at = next_update_at.or(status.next_update_at);
        });
    }).await;

    state.update_status(app, |status| {
        status.refreshing = false;
        status.next_update_at = next_update_at.or(status.next_update_at);
        status.error = results.is_err();
        if let Ok(results) = &results {
            status.failed = results.iter().filter(|result| matches!(result, RefreshResult::Failed { .. })).count();
            if results.iter().any(|result| matches!(result, RefreshResult::Saved { .. })) {
                status.last_updated_at = Some(unix_millis(SystemTime::now()));
            }
        }
    });
    results.map_err(super::public_error)
}

#[tauri::command]
pub async fn get_refresh_status(state: State<'_, RefreshState>) -> Result<RefreshStatus, String> {
    Ok(state.status.lock().unwrap_or_else(|error| error.into_inner()).clone())
}

pub async fn run_automatic_refresh(app: AppHandle) {
    let state = app.state::<RefreshState>();
    let db = app.state::<Database>();
    let mut timer = tokio::time::interval(REFRESH_INTERVAL);
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        let scheduled = timer.tick().await;
        let now = tokio::time::Instant::now();
        let overdue = now.saturating_duration_since(scheduled);
        let interval_ms = REFRESH_INTERVAL.as_millis() as u64;
        let remaining = Duration::from_millis(interval_ms - overdue.as_millis() as u64 % interval_ms);
        let next_update_at = unix_millis(SystemTime::now() + remaining);
        match run_refresh(&app, &state, &db, Some(next_update_at)).await {
            Ok(results) if !results.is_empty() => {
                if let Err(error) = app.emit("feeds-refreshed", results) {
                    eprintln!("Failed to notify the window of automatic refresh: {error}");
                }
            }
            Ok(_) => {}
            Err(error) => eprintln!("Automatic feed refresh failed: {error}"),
        }
    }
}

#[tauri::command]
pub async fn refresh_feeds(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, RefreshState>,
) -> Result<Vec<RefreshResult>, String> {
    run_refresh(&app, &state, &db, None).await
}

#[cfg(test)]
mod tests;
