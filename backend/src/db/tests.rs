use super::{
    migrations::{self, Migration},
    Database, DatabaseError, DATABASE_FILENAME,
};
use rusqlite::{params, Connection};
use tauri::async_runtime::block_on;

fn temporary_directory() -> tempfile::TempDir {
    tempfile::tempdir().expect("create isolated test directory")
}

#[test]
fn initializes_file_and_connection_settings() {
    let directory = temporary_directory();
    block_on(async {
        let nested = directory.path().join("nested");
        let db = Database::open(nested.clone()).await.unwrap();
        assert!(nested.join(DATABASE_FILENAME).is_file());
        db.with_connection(|connection| {
            let version: i32 =
                connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
            let foreign_keys: i32 =
                connection.pragma_query_value(None, "foreign_keys", |row| row.get(0))?;
            let timeout: i32 =
                connection.pragma_query_value(None, "busy_timeout", |row| row.get(0))?;
            let synchronous: i32 =
                connection.pragma_query_value(None, "synchronous", |row| row.get(0))?;
            let journal: String =
                connection.pragma_query_value(None, "journal_mode", |row| row.get(0))?;
            let tables: i32 = connection.query_row(
                "SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
                [],
                |row| row.get(0),
            )?;
            assert_eq!(
                (version, foreign_keys, timeout, synchronous, tables),
                (4, 1, 5000, 2, 4)
            );
            assert_eq!(journal, "wal");
            Ok(())
        })
        .await
        .unwrap();
    });
}

#[test]
fn reopens_existing_database_and_preserves_bound_data() {
    let directory = temporary_directory();
    block_on(async {
        let db = Database::open(directory.path().to_path_buf())
            .await
            .unwrap();
        db.with_connection(|connection| {
            connection.execute_batch("CREATE TABLE test_values (value TEXT NOT NULL)")?;
            connection.execute(
                "INSERT INTO test_values(value) VALUES (?1)",
                params!["日本語 '); DROP TABLE test_values; --"],
            )?;
            Ok(())
        })
        .await
        .unwrap();
        drop(db);
        let reopened = Database::open(directory.path().to_path_buf())
            .await
            .unwrap();
        let value = reopened
            .with_connection(|connection| {
                Ok(
                    connection.query_row("SELECT value FROM test_values", [], |row| {
                        row.get::<_, String>(0)
                    })?,
                )
            })
            .await
            .unwrap();
        assert_eq!(value, "日本語 '); DROP TABLE test_values; --");
    });
}

#[test]
fn applies_pending_migrations_in_order_only_once() {
    let directory = temporary_directory();
    let mut connection = Connection::open(directory.path().join(DATABASE_FILENAME)).unwrap();
    migrations::apply(&mut connection, &migrations::MIGRATIONS[..1]).unwrap();
    let upgrades = [
        Migration { version: 1, sql: migrations::MIGRATIONS[0].sql },
        Migration { version: 2, sql: "CREATE TABLE test_migration (value INTEGER); INSERT INTO test_migration VALUES (1);" },
        Migration { version: 3, sql: "ALTER TABLE test_migration ADD COLUMN note TEXT; CREATE INDEX test_value_index ON test_migration(value); INSERT INTO test_migration VALUES (2, 'second');" },
    ];
    migrations::apply(&mut connection, &upgrades).unwrap();
    migrations::apply(&mut connection, &upgrades).unwrap();
    assert_eq!(
        connection
            .query_row("SELECT sum(value) FROM test_migration", [], |row| row
                .get::<_, i32>(0))
            .unwrap(),
        3
    );
    assert_eq!(
        connection
            .pragma_query_value(None, "user_version", |row| row.get::<_, i32>(0))
            .unwrap(),
        3
    );
}

#[test]
fn migration_failure_rolls_back_all_pending_changes_and_version() {
    let directory = temporary_directory();
    let mut connection = Connection::open(directory.path().join(DATABASE_FILENAME)).unwrap();
    migrations::apply(&mut connection, &migrations::MIGRATIONS[..1]).unwrap();
    let upgrades = [
        Migration {
            version: 1,
            sql: migrations::MIGRATIONS[0].sql,
        },
        Migration {
            version: 2,
            sql: "CREATE TABLE test_partial (value INTEGER);",
        },
        Migration {
            version: 3,
            sql: "INSERT INTO nonexistent_table VALUES (1);",
        },
    ];
    assert!(migrations::apply(&mut connection, &upgrades).is_err());
    assert_eq!(
        connection
            .pragma_query_value(None, "user_version", |row| row.get::<_, i32>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        connection
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name = ?1",
                ["test_partial"],
                |row| row.get::<_, i32>(0)
            )
            .unwrap(),
        0
    );
}

#[test]
fn rejects_newer_schema_without_modifying_data() {
    let directory = temporary_directory();
    let path = directory.path().join(DATABASE_FILENAME);
    let mut connection = Connection::open(&path).unwrap();
    migrations::apply(&mut connection, migrations::MIGRATIONS).unwrap();
    connection.pragma_update(None, "user_version", 99).unwrap();
    drop(connection);
    assert!(matches!(
        block_on(Database::open(directory.path().to_path_buf())),
        Err(DatabaseError::NewerSchema { found: 99, .. })
    ));
    let connection = Connection::open(path).unwrap();
    assert_eq!(
        connection
            .pragma_query_value(None, "user_version", |row| row.get::<_, i32>(0))
            .unwrap(),
        99
    );
}

#[test]
fn rejects_foreign_or_corrupt_databases_without_recreating_them() {
    let directory = temporary_directory();
    let path = directory.path().join(DATABASE_FILENAME);
    let connection = Connection::open(&path).unwrap();
    connection
        .execute_batch("CREATE TABLE unrelated (value TEXT)")
        .unwrap();
    drop(connection);
    let original = std::fs::read(&path).unwrap();
    assert!(matches!(
        block_on(Database::open(directory.path().to_path_buf())),
        Err(DatabaseError::ForeignDatabase)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), original);

    let corrupt = temporary_directory();
    let path = corrupt.path().join(DATABASE_FILENAME);
    std::fs::write(&path, b"not a SQLite database").unwrap();
    assert!(block_on(Database::open(corrupt.path().to_path_buf())).is_err());
    assert_eq!(std::fs::read(path).unwrap(), b"not a SQLite database");
}

#[test]
fn rejects_invalid_migration_order_and_invalid_directory() {
    let directory = temporary_directory();
    let mut connection = Connection::open(directory.path().join(DATABASE_FILENAME)).unwrap();
    assert!(matches!(
        migrations::apply(
            &mut connection,
            &[Migration {
                version: 2,
                sql: "SELECT 1;"
            }]
        ),
        Err(DatabaseError::InvalidMigrationSequence)
    ));
    let file = directory.path().join("not-a-directory");
    std::fs::write(&file, b"occupied").unwrap();
    assert!(matches!(
        block_on(Database::open(file)),
        Err(DatabaseError::Io(_))
    ));
}

#[test]
fn enforces_foreign_keys_and_rolls_back_failed_transactions() {
    let directory = temporary_directory();
    block_on(async {
        let db = Database::open(directory.path().to_path_buf())
            .await
            .unwrap();
        db.with_connection(|connection| {
            connection.execute_batch("CREATE TABLE test_parent(id INTEGER PRIMARY KEY); CREATE TABLE test_child(parent_id INTEGER REFERENCES test_parent(id));")?;
            Ok(())
        }).await.unwrap();
        assert!(db
            .with_connection(|connection| {
                let transaction = connection.transaction()?;
                transaction.execute("INSERT INTO test_parent(id) VALUES (?1)", [1])?;
                transaction.execute("INSERT INTO test_child(parent_id) VALUES (?1)", [999])?;
                transaction.commit()?;
                Ok(())
            })
            .await
            .is_err());
        assert_eq!(
            db.with_connection(|connection| Ok(connection.query_row(
                "SELECT count(*) FROM test_parent",
                [],
                |row| row.get::<_, i32>(0)
            )?))
            .await
            .unwrap(),
            0
        );
    });
}

#[test]
fn serializes_concurrent_operations_off_the_calling_thread() {
    let directory = temporary_directory();
    block_on(async {
        let db = Database::open(directory.path().to_path_buf())
            .await
            .unwrap();
        db.with_connection(|connection| {
            connection.execute_batch("CREATE TABLE test_counter(value INTEGER NOT NULL); INSERT INTO test_counter VALUES (0);")?;
            Ok(())
        }).await.unwrap();
        let caller = std::thread::current().id();
        let mut tasks = Vec::new();
        for _ in 0..16 {
            let db = db.clone();
            tasks.push(tauri::async_runtime::spawn(async move {
                db.with_connection(move |connection| {
                    assert_ne!(std::thread::current().id(), caller);
                    let transaction = connection.transaction()?;
                    let value: i32 =
                        transaction
                            .query_row("SELECT value FROM test_counter", [], |row| row.get(0))?;
                    transaction.execute("UPDATE test_counter SET value = ?1", [value + 1])?;
                    transaction.commit()?;
                    Ok(())
                })
                .await
            }));
        }
        for task in tasks {
            task.await.unwrap().unwrap();
        }
        assert_eq!(
            db.with_connection(|connection| Ok(connection.query_row(
                "SELECT value FROM test_counter",
                [],
                |row| row.get::<_, i32>(0)
            )?))
            .await
            .unwrap(),
            16
        );
    });
}

#[test]
fn upgrades_version_two_and_preserves_decks_on_reopen() {
    let directory = temporary_directory();
    let mut connection = Connection::open(directory.path().join(DATABASE_FILENAME)).unwrap();
    migrations::apply(&mut connection, &migrations::MIGRATIONS[..2]).unwrap();
    connection
        .execute("INSERT INTO decks(name, sort_order) VALUES (?1, 0)", ["Existing deck"])
        .unwrap();
    drop(connection);
    block_on(async {
        let db = Database::open(directory.path().into()).await.unwrap();
        drop(db);
        let db = Database::open(directory.path().into()).await.unwrap();
        assert_eq!(
            crate::decks::list(&db).await.unwrap()[0].name,
            "Existing deck"
        );
    });
}
