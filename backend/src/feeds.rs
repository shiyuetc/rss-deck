use crate::db::{Database, DatabaseError};
use rusqlite::{params, TransactionBehavior};
use serde::Serialize;
use tauri::{State, Url};

pub mod refresh;

#[derive(Debug, Serialize)]
pub struct Feed {
    id: i64,
    url: String,
}

fn public_error(error: DatabaseError) -> String {
    eprintln!("Feed operation failed: {error}");
    "データベースの操作に失敗しました。もう一度お試しください。".into()
}

fn normalize_url(input: &str) -> Result<String, String> {
    let input = input.trim();
    let invalid =
        || "認証情報を含まない、正しい HTTP または HTTPS の URL を入力してください。".to_owned();
    let (_, authority) = input.split_once("://").ok_or_else(invalid)?;
    if authority.is_empty()
        || authority.starts_with('/')
        || input.contains('\\')
        || input.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(invalid());
    }
    let mut url = Url::parse(input).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalid());
    }
    url.set_fragment(None);
    Ok(url.into())
}

async fn list(db: &Database, deck_id: i64) -> Result<Vec<Feed>, DatabaseError> {
    db.with_connection(move |connection| {
        let mut statement = connection.prepare(
            "SELECT feeds.id, feeds.url FROM deck_feeds
             JOIN feeds ON feeds.id = deck_feeds.feed_id
             WHERE deck_feeds.deck_id = ?1 ORDER BY feeds.id",
        )?;
        let rows = statement.query_map([deck_id], |row| {
            Ok(Feed {
                id: row.get(0)?,
                url: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
    .await
}

async fn add(db: &Database, deck_id: i64, url: &str) -> Result<Feed, String> {
    let url = normalize_url(url)?;
    db.with_connection(move |connection| {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let deck_exists: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM decks WHERE id = ?1)",
            [deck_id],
            |row| row.get(0),
        )?;
        if !deck_exists {
            return Ok(None);
        }
        transaction.execute(
            "INSERT INTO feeds(url) VALUES (?1) ON CONFLICT(url) DO NOTHING",
            [&url],
        )?;
        let id = transaction.query_row("SELECT id FROM feeds WHERE url = ?1", [&url], |row| {
            row.get(0)
        })?;
        transaction.execute(
            "INSERT INTO deck_feeds(deck_id, feed_id) VALUES (?1, ?2)
             ON CONFLICT(deck_id, feed_id) DO NOTHING",
            params![deck_id, id],
        )?;
        transaction.commit()?;
        Ok(Some(Feed { id, url }))
    })
    .await
    .map_err(public_error)?
    .ok_or_else(|| "デックが見つかりません。一覧を再読み込みしてください。".into())
}

async fn remove(db: &Database, deck_id: i64, feed_id: i64) -> Result<(), DatabaseError> {
    db.with_connection(move |connection| {
        connection.execute(
            "DELETE FROM deck_feeds WHERE deck_id = ?1 AND feed_id = ?2",
            params![deck_id, feed_id],
        )?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn list_deck_feeds(db: State<'_, Database>, deck_id: i64) -> Result<Vec<Feed>, String> {
    list(&db, deck_id).await.map_err(public_error)
}

#[tauri::command]
pub async fn add_deck_feed(
    db: State<'_, Database>,
    deck_id: i64,
    url: String,
) -> Result<Feed, String> {
    add(&db, deck_id, &url).await
}

#[tauri::command]
pub async fn remove_deck_feed(
    db: State<'_, Database>,
    deck_id: i64,
    feed_id: i64,
) -> Result<(), String> {
    remove(&db, deck_id, feed_id).await.map_err(public_error)
}

#[cfg(test)]
mod tests;
