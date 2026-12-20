//! The encrypted database: opening, keying and configuring the connection.

use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, ErrorCode, OptionalExtension};
use zeroize::Zeroizing;

use crate::error::StoreError;
use crate::migrations;
use crate::secret::SecretKey;

/// How long a write waits if another process (e.g. the background collector)
/// holds the lock, before giving up with "database is locked".
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// An open, unlocked, migrated BrickStreet database.
///
/// The whole file (and its `-wal` journal) is encrypted with SQLCipher
/// (AES-256). Without the key it looks like random bytes.
#[derive(Debug)]
pub struct Database {
    conn: Connection,
}

impl Database {
    /// Opens (or creates) the encrypted database at `path`.
    ///
    /// Steps, in this order:
    /// 1. check that SQLCipher is really compiled in (never write plaintext);
    /// 2. give SQLCipher the key: it must be the first statement on the connection;
    /// 3. read the file once to prove the key is right;
    /// 4. enable foreign keys and WAL mode;
    /// 5. run pending migrations.
    pub fn open(path: impl AsRef<Path>, key: &SecretKey) -> Result<Self, StoreError> {
        let mut conn = Connection::open(path)?;

        ensure_sqlcipher(&conn)?;
        apply_key(&conn, key)?;
        verify_key(&conn)?;

        conn.busy_timeout(BUSY_TIMEOUT)?;
        // SQLite ignores foreign keys unless asked, on every new connection.
        conn.pragma_update(None, "foreign_keys", true)?;
        // WAL lets the app read while the collector writes.
        let mode: String =
            conn.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))?;
        debug_assert_eq!(mode.to_lowercase(), "wal");

        migrations::run(&mut conn)?;
        Ok(Self { conn })
    }

    /// Gives access to the underlying `rusqlite` connection for queries.
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Mutable access, needed to start a transaction.
    pub fn connection_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    /// The schema version currently stored in the file.
    pub fn schema_version(&self) -> Result<i64, StoreError> {
        migrations::current_version(&self.conn)
    }
}

/// Fails if the linked SQLite has no SQLCipher (`PRAGMA cipher_version` is empty).
fn ensure_sqlcipher(conn: &Connection) -> Result<(), StoreError> {
    let version: Option<String> = conn
        .query_row("PRAGMA cipher_version", [], |row| row.get(0))
        .optional()?;
    match version {
        Some(_) => Ok(()),
        None => Err(StoreError::SqlCipherMissing),
    }
}

/// Sends `PRAGMA key = "x'<64 hex chars>'"`.
///
/// The `x'...'` form passes a raw 256-bit key: SQLCipher uses it directly,
/// with no extra password stretching (our key is already random).
/// The SQL text contains the key, so it is wiped from memory afterwards.
fn apply_key(conn: &Connection, key: &SecretKey) -> Result<(), StoreError> {
    let hex = key.to_hex();
    let mut sql = Zeroizing::new(String::with_capacity(hex.len() + 20));
    sql.push_str("PRAGMA key = \"x'");
    sql.push_str(&hex);
    sql.push_str("'\";");
    conn.execute_batch(&sql)?;
    Ok(())
}

/// Reads the schema table. With a wrong key, SQLCipher cannot decrypt the
/// first page and SQLite reports "file is not a database" (SQLITE_NOTADB).
fn verify_key(conn: &Connection) -> Result<(), StoreError> {
    let result = conn.query_row("SELECT count(*) FROM sqlite_master", [], |row| {
        row.get::<_, i64>(0)
    });
    match result {
        Ok(_) => Ok(()),
        Err(rusqlite::Error::SqliteFailure(err, _)) if err.code == ErrorCode::NotADatabase => {
            Err(StoreError::WrongKeyOrNotADatabase)
        }
        Err(other) => Err(other.into()),
    }
}
