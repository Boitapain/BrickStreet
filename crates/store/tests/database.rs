//! Integration tests for the encrypted database. Each test uses its own
//! temporary directory, deleted automatically at the end.

use std::fs;
use std::path::Path;

use brickstreet_store::rusqlite::params;
use brickstreet_store::{
    Database, KEY_LEN, MemoryStore, SCHEMA_VERSION, SecretKey, StoreError, load_or_create_db_key,
};

/// A string we look for in the raw file to prove it is encrypted.
const CANARY: &str = "BRICKSTREET-PLAINTEXT-CANARY-75192";

fn insert_set(db: &Database, set_num: &str, name: &str) {
    db.connection()
        .execute(
            "INSERT INTO sets (set_num, name, year, updated_at) VALUES (?1, ?2, 2017, '2026-12-20T00:00:00Z')",
            params![set_num, name],
        )
        .unwrap();
}

fn set_name(db: &Database, set_num: &str) -> String {
    db.connection()
        .query_row(
            "SELECT name FROM sets WHERE set_num = ?1",
            [set_num],
            |row| row.get(0),
        )
        .unwrap()
}

/// Reads the database file and its WAL journal (if any) as raw bytes.
fn raw_bytes(path: &Path) -> Vec<u8> {
    let mut bytes = fs::read(path).unwrap();
    let wal = path.with_extension("db-wal");
    if let Ok(more) = fs::read(wal) {
        bytes.extend(more);
    }
    bytes
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[test]
fn encrypted_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let key = SecretKey::from_bytes([1; KEY_LEN]);

    {
        let db = Database::open(&path, &key).unwrap();
        insert_set(&db, "75192-1", "Millennium Falcon");
    } // db dropped here: connection closed

    let db = Database::open(&path, &key).unwrap();
    assert_eq!(set_name(&db, "75192-1"), "Millennium Falcon");
}

#[test]
fn wrong_key_fails_with_clear_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");

    {
        let db = Database::open(&path, &SecretKey::from_bytes([1; KEY_LEN])).unwrap();
        insert_set(&db, "10497-1", "Galaxy Explorer");
    }

    let err = Database::open(&path, &SecretKey::from_bytes([2; KEY_LEN])).unwrap_err();
    assert!(
        matches!(err, StoreError::WrongKeyOrNotADatabase),
        "unexpected error: {err:?}"
    );
    assert!(err.to_string().contains("wrong key"));
}

#[test]
fn raw_file_does_not_contain_plaintext() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let key = SecretKey::from_bytes([3; KEY_LEN]);

    let db = Database::open(&path, &key).unwrap();
    insert_set(&db, "21330-1", CANARY);

    // Check while the connection is open (data may still be in the WAL)...
    let bytes = raw_bytes(&path);
    assert!(!bytes.is_empty());
    assert!(
        !contains(&bytes, CANARY.as_bytes()),
        "canary found in open db"
    );
    drop(db);

    // ...and after closing (data checkpointed into the main file).
    let bytes = raw_bytes(&path);
    assert!(
        !contains(&bytes, CANARY.as_bytes()),
        "canary found in closed db"
    );
    // A plain SQLite file starts with this header; an encrypted one does not.
    assert!(!bytes.starts_with(b"SQLite format 3"));
    // Table names are encrypted too.
    assert!(!contains(&bytes, b"price_snapshots"));
}

/// Control experiment: the same search DOES find the canary in a plain,
/// unencrypted SQLite file. Without this, the test above could pass simply
/// because the search is broken.
#[test]
fn control_plain_sqlite_file_contains_plaintext() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plain.db");
    {
        // No PRAGMA key: SQLCipher behaves like ordinary SQLite.
        let conn = brickstreet_store::rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE t (name TEXT)").unwrap();
        conn.execute("INSERT INTO t (name) VALUES (?1)", [CANARY])
            .unwrap();
    }
    let bytes = raw_bytes(&path);
    assert!(bytes.starts_with(b"SQLite format 3"));
    assert!(contains(&bytes, CANARY.as_bytes()));
}

#[test]
fn migrations_are_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let key = SecretKey::from_bytes([4; KEY_LEN]);

    let count_tables = |db: &Database| -> i64 {
        db.connection()
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table'",
                [],
                |r| r.get(0),
            )
            .unwrap()
    };

    let db = Database::open(&path, &key).unwrap();
    assert_eq!(db.schema_version().unwrap(), SCHEMA_VERSION);
    let tables = count_tables(&db);
    // 9 tables in migration 1, plus exchange_rates, external_ids and
    // collector_state in migration 2 (collection_runs is rebuilt, not added).
    assert!(tables >= 12, "{tables} tables");
    drop(db);

    // Opening again runs the migration runner again: nothing must change.
    for _ in 0..2 {
        let db = Database::open(&path, &key).unwrap();
        assert_eq!(db.schema_version().unwrap(), SCHEMA_VERSION);
        assert_eq!(count_tables(&db), tables);
    }
}

#[test]
fn newer_schema_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let key = SecretKey::from_bytes([5; KEY_LEN]);

    {
        let db = Database::open(&path, &key).unwrap();
        db.connection()
            .pragma_update(None, "user_version", 999)
            .unwrap();
    }
    let err = Database::open(&path, &key).unwrap_err();
    assert!(matches!(err, StoreError::SchemaTooNew { found: 999, .. }));
}

#[test]
fn foreign_keys_and_checks_are_enforced() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(
        dir.path().join("test.db"),
        &SecretKey::from_bytes([6; KEY_LEN]),
    )
    .unwrap();

    // A lot for a set that is not in the catalog is rejected (foreign key).
    let unknown_set = db.connection().execute(
        "INSERT INTO lots (set_num, condition, qty, unit_cost_minor, currency, purchased_on)
         VALUES ('99999-1', 'N', 1, 1000, 'EUR', '2026-12-01')",
        [],
    );
    assert!(unknown_set.is_err());

    insert_set(&db, "75192-1", "Millennium Falcon");

    // Money must be an integer: STRICT tables refuse a float.
    let float_money = db.connection().execute(
        "INSERT INTO lots (set_num, condition, qty, unit_cost_minor, currency, purchased_on)
         VALUES ('75192-1', 'N', 1, 849.99, 'EUR', '2026-12-01')",
        [],
    );
    assert!(float_money.is_err());

    // A valid lot is accepted.
    db.connection()
        .execute(
            "INSERT INTO lots (set_num, condition, qty, unit_cost_minor, currency, purchased_on)
             VALUES ('75192-1', 'N', 1, 84999, 'EUR', '2026-12-01')",
            [],
        )
        .unwrap();
}

#[test]
fn key_from_memory_store_opens_the_same_db() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let store = MemoryStore::new();

    {
        let key = load_or_create_db_key(&store).unwrap();
        let db = Database::open(&path, &key).unwrap();
        insert_set(&db, "42115-1", "Lamborghini Sian");
    }

    // Second "app launch": the key comes back from the store.
    let key = load_or_create_db_key(&store).unwrap();
    let db = Database::open(&path, &key).unwrap();
    assert_eq!(set_name(&db, "42115-1"), "Lamborghini Sian");
}

#[test]
fn passphrase_key_opens_the_db() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let salt = [9u8; 16];

    {
        let key = SecretKey::from_passphrase("my long passphrase", &salt).unwrap();
        let db = Database::open(&path, &key).unwrap();
        insert_set(&db, "10305-1", "Lion Knights' Castle");
    }

    let key = SecretKey::from_passphrase("my long passphrase", &salt).unwrap();
    let db = Database::open(&path, &key).unwrap();
    assert_eq!(set_name(&db, "10305-1"), "Lion Knights' Castle");

    let wrong = SecretKey::from_passphrase("not my passphrase", &salt).unwrap();
    assert!(Database::open(&path, &wrong).is_err());
}

/// Prints the bundled library versions (run with `-- --nocapture` to see them)
/// and checks that SQLCipher uses the vendored OpenSSL as its crypto provider.
#[test]
fn reports_crypto_provider_and_versions() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(
        dir.path().join("test.db"),
        &SecretKey::from_bytes([7; KEY_LEN]),
    )
    .unwrap();
    let conn = db.connection();
    let text = |sql: &str| -> String { conn.query_row(sql, [], |row| row.get(0)).unwrap() };

    let sqlite = text("SELECT sqlite_version()");
    let cipher = text("PRAGMA cipher_version");
    let provider = text("PRAGMA cipher_provider");
    let provider_version = text("PRAGMA cipher_provider_version");
    println!("SQLite {sqlite}, SQLCipher {cipher}, provider {provider} {provider_version}");

    assert_eq!(provider, "openssl");
}
