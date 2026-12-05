pub mod commands;

use crate::db::{Database, DatabaseError};
use rusqlite::{params, TransactionBehavior};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Deck {
    pub id: i64,
    pub name: String,
    pub sort_order: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, thiserror::Error)]
pub enum DeckError {
    #[error("デック名は1〜100文字で入力してください。")]
    InvalidName,
    #[error("デックが見つかりません。一覧を再読み込みしてください。")]
    NotFound,
    #[error("デック一覧が変更されています。再読み込みしてから並び替えてください。")]
    InvalidOrder,
    #[error(transparent)]
    Database(#[from] DatabaseError),
}

fn validate_name(name: String) -> Result<String, DeckError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Err(DeckError::InvalidName);
    }
    Ok(name.to_owned())
}

pub async fn list(db: &Database) -> Result<Vec<Deck>, DeckError> {
    Ok(db.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT id, name, sort_order, created_at, updated_at FROM decks ORDER BY sort_order, id",
        )?;
        let rows = statement.query_map([], |row| Ok(Deck {
            id: row.get(0)?, name: row.get(1)?, sort_order: row.get(2)?,
            created_at: row.get(3)?, updated_at: row.get(4)?,
        }))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }).await?)
}

pub async fn create(db: &Database, name: String) -> Result<(), DeckError> {
    let name = validate_name(name)?;
    db.with_connection(move |connection| {
        connection.execute(
            "INSERT INTO decks(name, sort_order) SELECT ?1, COALESCE(MAX(sort_order), -1) + 1 FROM decks",
            [name],
        )?;
        Ok(())
    }).await?;
    Ok(())
}

pub async fn rename(db: &Database, id: i64, name: String) -> Result<(), DeckError> {
    let name = validate_name(name)?;
    let changed = db.with_connection(move |connection| {
        Ok(connection.execute(
            "UPDATE decks SET name = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?2",
            params![name, id],
        )?)
    }).await?;
    if changed == 0 {
        return Err(DeckError::NotFound);
    }
    Ok(())
}

pub async fn delete(db: &Database, id: i64) -> Result<(), DeckError> {
    let changed = db
        .with_connection(move |connection| {
            Ok(connection.execute("DELETE FROM decks WHERE id = ?1", [id])?)
        })
        .await?;
    if changed == 0 {
        return Err(DeckError::NotFound);
    }
    Ok(())
}

pub async fn reorder(db: &Database, ids: Vec<i64>) -> Result<(), DeckError> {
    let valid = db.with_connection(move |connection| {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing = {
            let mut statement = transaction.prepare("SELECT id FROM decks ORDER BY id")?;
            let rows = statement.query_map([], |row| row.get::<_, i64>(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        // Reject missing, duplicate and stale IDs before changing any rows.
        if sorted != existing { return Ok(false); }
        for (position, id) in ids.into_iter().enumerate() {
            transaction.execute(
                "UPDATE decks SET sort_order = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?2 AND sort_order != ?1",
                params![position as i64, id],
            )?;
        }
        transaction.commit()?;
        Ok(true)
    }).await?;
    if !valid {
        return Err(DeckError::InvalidOrder);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
