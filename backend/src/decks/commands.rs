use super::{Deck, DeckError};
use crate::db::Database;
use tauri::State;

fn public_error(error: DeckError) -> String {
    match error {
        DeckError::Database(error) => {
            eprintln!("Deck operation failed: {error}");
            "データベースの操作に失敗しました。もう一度お試しください。".into()
        }
        other => other.to_string(),
    }
}

#[tauri::command]
pub async fn list_decks(db: State<'_, Database>) -> Result<Vec<Deck>, String> {
    super::list(&db).await.map_err(public_error)
}

#[tauri::command]
pub async fn create_deck(db: State<'_, Database>, name: String) -> Result<(), String> {
    super::create(&db, name).await.map_err(public_error)
}

#[tauri::command]
pub async fn rename_deck(db: State<'_, Database>, id: i64, name: String) -> Result<(), String> {
    super::rename(&db, id, name).await.map_err(public_error)
}

#[tauri::command]
pub async fn delete_deck(db: State<'_, Database>, id: i64) -> Result<(), String> {
    super::delete(&db, id).await.map_err(public_error)
}

#[tauri::command]
pub async fn reorder_decks(db: State<'_, Database>, ids: Vec<i64>) -> Result<(), String> {
    super::reorder(&db, ids).await.map_err(public_error)
}
