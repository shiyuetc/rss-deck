use rusqlite::{Connection, TransactionBehavior};

use super::DatabaseError;

pub(super) const APPLICATION_ID: i32 = 0x5253_444B;

pub(super) struct Migration {
    pub version: i32,
    pub sql: &'static str,
}

pub(super) const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        sql: include_str!("../../migrations/0001_database_identity.sql"),
    },
    Migration {
        version: 2,
        sql: include_str!("../../migrations/0002_decks.sql"),
    },
    Migration {
        version: 3,
        sql: include_str!("../../migrations/0003_feeds.sql"),
    },
    Migration {
        version: 4,
        sql: include_str!("../../migrations/0004_articles.sql"),
    },
    Migration {
        version: 5,
        sql: include_str!("../../migrations/0005_feed_icons.sql"),
    },
    Migration {
        version: 6,
        sql: include_str!("../../migrations/0006_site_icons.sql"),
    },
    Migration {
        version: 7,
        sql: include_str!("../../migrations/0007_feed_http_validators.sql"),
    },
];

pub(super) fn apply(
    connection: &mut Connection,
    migrations: &[Migration],
) -> Result<(), DatabaseError> {
    for (index, migration) in migrations.iter().enumerate() {
        if migration.version != (index + 1) as i32 {
            return Err(DatabaseError::InvalidMigrationSequence);
        }
    }

    // Lock before reading the version: concurrent app instances cannot both migrate.
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: i32 = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let supported = migrations.last().map_or(0, |migration| migration.version);
    if version > supported {
        return Err(DatabaseError::NewerSchema {
            found: version,
            supported,
        });
    }
    let application_id: i32 =
        transaction.pragma_query_value(None, "application_id", |row| row.get(0))?;
    let table_count: i64 = transaction.query_row(
        "SELECT count(*) FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%'",
        [],
        |row| row.get(0),
    )?;
    if version < 0
        || (version == 0 && (application_id != 0 || table_count != 0))
        || (version > 0 && application_id != APPLICATION_ID)
    {
        return Err(DatabaseError::ForeignDatabase);
    }

    for migration in migrations
        .iter()
        .filter(|migration| migration.version > version)
    {
        // Only embedded, reviewed SQL is executed as a batch. Runtime values must be bound.
        transaction.execute_batch(migration.sql)?;
        transaction.pragma_update(None, "user_version", migration.version)?;
    }
    transaction.commit()?;
    Ok(())
}
