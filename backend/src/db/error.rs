#[derive(Debug, thiserror::Error)]
pub enum DatabaseError {
    #[error("database filesystem error: {0}")]
    Io(#[from] std::io::Error),
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("database worker failed: {0}")]
    Worker(#[from] tauri::Error),
    #[error("database schema version {found} is newer than supported version {supported}")]
    NewerSchema { found: i32, supported: i32 },
    #[error("invalid migration sequence: versions must be consecutive starting at 1")]
    InvalidMigrationSequence,
    #[error("database belongs to a different application or has an invalid schema header")]
    ForeignDatabase,
    #[error("SQLite did not enable WAL mode (reported {0})")]
    WalUnavailable(String),
}
