//! The one ordered list of schema changes for `jarvis.db`.
//!
//! The database version is SQLite's `PRAGMA user_version`: the number of
//! entries of [`MIGRATIONS`] already applied. Every store opens the file
//! through [`migrate`], so they all see the same, complete schema.
//!
//! Rules: never edit or reorder an entry that has shipped; add a new one at
//! the end. Entries must be safe on a database made by older code (the first
//! two ran as separate schemes before this list existed), so they either use
//! `IF NOT EXISTS` or create things only the old code never created.

use rusqlite::{Connection, TransactionBehavior};

/// Memory: conversations, messages, notes and the full-text index.
const MEMORY: &str = "
CREATE TABLE IF NOT EXISTS conversations (
    id INTEGER PRIMARY KEY,
    started_ms INTEGER NOT NULL,
    ended_ms INTEGER,
    summary TEXT NOT NULL DEFAULT '',
    tags TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS messages (
    id INTEGER PRIMARY KEY,
    conversation_id INTEGER NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    at_ms INTEGER NOT NULL,
    role TEXT NOT NULL,
    content TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS messages_by_conversation ON messages(conversation_id);
CREATE TABLE IF NOT EXISTS notes (
    id INTEGER PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    modified_ms INTEGER NOT NULL,
    at_ms INTEGER NOT NULL,
    summary TEXT NOT NULL,
    tags TEXT NOT NULL
);
CREATE VIRTUAL TABLE IF NOT EXISTS memory_fts USING fts5(
    kind UNINDEXED,
    item UNINDEXED,
    body,
    summary,
    tags,
    tokenize = 'porter unicode61'
);
";

/// Timers, alarms and reminders. AUTOINCREMENT so an id the user heard is
/// never given to a new one.
const REMINDERS: &str = "
CREATE TABLE IF NOT EXISTS reminders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    text TEXT NOT NULL,
    due_ms INTEGER NOT NULL
);
";

/// Version `n` of the database is the result of the first `n` entries.
pub const MIGRATIONS: &[&str] = &[MEMORY, REMINDERS];

/// Bring the database up to the latest version. Safe to call on every start
/// and from several connections: it does nothing when already current. All
/// pending steps run in one transaction, so a failure leaves the database
/// exactly as it was.
pub fn migrate(db: &mut Connection) -> rusqlite::Result<()> {
    migrate_with(db, MIGRATIONS)
}

fn migrate_with(db: &mut Connection, migrations: &[&str]) -> rusqlite::Result<()> {
    // IMMEDIATE takes the write lock first, so two connections cannot both
    // decide the same step is pending.
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let applied = usize::try_from(version).unwrap_or(0);
    if applied > migrations.len() {
        return Err(rusqlite::Error::ToSqlConversionFailure(
            format!(
                "the database is version {version}, newer than this Jarvis understands ({})",
                migrations.len()
            )
            .into(),
        ));
    }
    if applied == migrations.len() {
        return Ok(());
    }
    for sql in &migrations[applied..] {
        tx.execute_batch(sql)?;
    }
    tx.pragma_update(None, "user_version", migrations.len() as i64)?;
    tx.commit()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables(db: &Connection) -> Vec<String> {
        db.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE '%\\_%' ESCAPE '\\' ORDER BY name")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn version(db: &Connection) -> i64 {
        db.pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap()
    }

    /// The layout the old code made: memory at user_version 1, with its
    /// original (non-IF-NOT-EXISTS) schema, and reminders created apart.
    fn old_database(with_memory: bool, with_reminders: bool) -> Connection {
        let db = Connection::open_in_memory().unwrap();
        if with_memory {
            db.execute_batch(&MEMORY.replace(" IF NOT EXISTS", ""))
                .unwrap();
            db.pragma_update(None, "user_version", 1).unwrap();
            db.execute(
                "INSERT INTO conversations (started_ms, summary) VALUES (5, 'kept')",
                [],
            )
            .unwrap();
        }
        if with_reminders {
            db.execute_batch(REMINDERS).unwrap();
            db.execute(
                "INSERT INTO reminders (kind, text, due_ms) VALUES ('timer', 'tea', 9)",
                [],
            )
            .unwrap();
        }
        db
    }

    fn count(db: &Connection, table: &str) -> i64 {
        db.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn a_new_database_gets_everything() {
        let mut db = Connection::open_in_memory().unwrap();
        migrate(&mut db).unwrap();
        assert_eq!(version(&db), MIGRATIONS.len() as i64);
        assert_eq!(
            tables(&db),
            ["conversations", "messages", "notes", "reminders"]
        );
    }

    #[test]
    fn running_twice_changes_nothing() {
        let mut db = old_database(true, true);
        migrate(&mut db).unwrap();
        migrate(&mut db).unwrap();
        assert_eq!(version(&db), MIGRATIONS.len() as i64);
        assert_eq!(count(&db, "conversations"), 1);
    }

    #[test]
    fn databases_from_the_old_schemes_keep_their_data() {
        // (has memory, has reminders): both, memory only, reminders only.
        for (memory, reminders) in [(true, true), (true, false), (false, true)] {
            let mut db = old_database(memory, reminders);
            migrate(&mut db).unwrap();
            assert_eq!(version(&db), MIGRATIONS.len() as i64);
            assert_eq!(count(&db, "conversations"), i64::from(memory));
            assert_eq!(count(&db, "reminders"), i64::from(reminders));
            // Every table is there and usable.
            db.execute(
                "INSERT INTO reminders (kind, text, due_ms) VALUES ('alarm', 'x', 1)",
                [],
            )
            .unwrap();
            db.execute("INSERT INTO memory_fts (kind, item, body, summary, tags) VALUES ('note', 1, 'b', 's', 't')", [])
                .unwrap();
        }
    }

    #[test]
    fn a_failed_migration_leaves_the_old_data_and_version() {
        let mut db = old_database(true, true);
        let broken = [
            MEMORY,
            REMINDERS,
            "CREATE TABLE extra (x INTEGER); NOT SQL;",
        ];
        assert!(migrate_with(&mut db, &broken).is_err());
        assert_eq!(version(&db), 1, "still the old version");
        assert_eq!(count(&db, "conversations"), 1);
        assert_eq!(count(&db, "reminders"), 1);
        assert!(!tables(&db).contains(&"extra".to_string()), "rolled back");
    }

    #[test]
    fn a_database_from_a_newer_jarvis_is_refused_untouched() {
        let mut db = old_database(true, true);
        db.pragma_update(None, "user_version", MIGRATIONS.len() as i64 + 1)
            .unwrap();
        assert!(migrate(&mut db).is_err());
        assert_eq!(count(&db, "conversations"), 1);
    }
}
