mod error;
mod migrations;

pub use error::DatabaseError;

use std::{path::PathBuf, sync::Arc, time::Duration};

use rusqlite::Connection;
use tauri::async_runtime::{spawn_blocking, Mutex};

pub const DATABASE_FILENAME: &str = "rss-deck.sqlite3";

/// Backend-only handle. Connections never cross the Tauri IPC boundary.
#[derive(Clone)]
pub struct Database {
    connection: Arc<Mutex<Connection>>,
}

impl Database {
    /// The caller supplies Tauri's app_data_dir, or an isolated directory in tests.
    pub async fn open(data_directory: PathBuf) -> Result<Self, DatabaseError> {
        let connection = spawn_blocking(move || {
            std::fs::create_dir_all(&data_directory)?;
            let mut connection = Connection::open(data_directory.join(DATABASE_FILENAME))?;
            connection.busy_timeout(Duration::from_secs(5))?;
            connection.pragma_update(None, "foreign_keys", true)?;
            // Validate and migrate before changing persistent journal settings.
            migrations::apply(&mut connection, migrations::MIGRATIONS)?;
            let mode: String =
                connection.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
            if !mode.eq_ignore_ascii_case("wal") {
                return Err(DatabaseError::WalUnavailable(mode));
            }
            connection.pragma_update(None, "synchronous", "FULL")?;
            Ok::<_, DatabaseError>(connection)
        })
        .await??;
        Ok(Self {
            connection: Arc::new(Mutex::new(connection)),
        })
    }

    /// Await the queue without occupying a blocking worker, then run synchronous SQL off the UI.
    /// Return owned data only. Keep complete transactions inside one operation.
    pub async fn with_connection<T, F>(&self, operation: F) -> Result<T, DatabaseError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, DatabaseError> + Send + 'static,
    {
        let mut connection = Arc::clone(&self.connection).lock_owned().await;
        spawn_blocking(move || operation(&mut connection)).await?
    }
}

#[cfg(test)]
mod tests;
