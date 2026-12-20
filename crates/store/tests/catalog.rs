//! Integration tests of the catalog repository, on a real encrypted database
//! in a temporary folder (deleted at the end of each test).

use brickstreet_core::SetNum;
use brickstreet_store::repo::catalog::{
    self, CatalogSet, SyncOutcome, UpsertStats, finish_sync, last_sync, start_sync,
};
use brickstreet_store::{Database, KEY_LEN, SecretKey};
use tempfile::TempDir;

fn open_db() -> (TempDir, Database) {
    let dir = tempfile::tempdir().unwrap();
    let key = SecretKey::from_bytes([7; KEY_LEN]);
    let db = Database::open(dir.path().join("test.db"), &key).unwrap();
    (dir, db)
}

fn set(num: &str, name: &str, year: i32, theme: &str, pieces: u32) -> CatalogSet {
    CatalogSet {
        set_num: SetNum::parse(num).unwrap(),
        name: name.into(),
        year: Some(year),
        theme: Some(theme.into()),
        pieces: Some(pieces),
        image_url: None,
    }
}

fn sample() -> Vec<CatalogSet> {
    vec![
        set(
            "75192-1",
            "Millennium Falcon",
            2017,
            "Star Wars > Ultimate Collector Series",
            7541,
        ),
        set(
            "10179-1",
            "Millennium Falcon - UCS",
            2007,
            "Star Wars",
            5195,
        ),
        set("75375-1", "Millennium Falcon", 2024, "Star Wars", 921),
        set("10294-1", "Titanic", 2021, "Icons", 9092),
        set(
            "75192-2",
            "Millennium Falcon (re-release)",
            2019,
            "Star Wars",
            7541,
        ),
        set("751920-1", "Not a real set", 2010, "Test", 1),
    ]
}

fn numbers(sets: &[CatalogSet]) -> Vec<&str> {
    sets.iter().map(|s| s.set_num.as_str()).collect()
}

#[test]
fn upsert_counts_inserted_updated_unchanged() {
    let (_dir, db) = open_db();
    let conn = db.connection();

    let first = catalog::upsert_sets(conn, sample()).unwrap();
    assert_eq!(
        first,
        UpsertStats {
            inserted: 6,
            updated: 0,
            unchanged: 0
        }
    );
    assert_eq!(catalog::count(conn).unwrap(), 6);

    // Same data again: nothing changes.
    let again = catalog::upsert_sets(conn, sample()).unwrap();
    assert_eq!(again.unchanged, 6);
    assert_eq!(again.total(), 6);

    // One renamed set and one new set.
    let mut changed = sample();
    changed[3].name = "Titanic (renamed)".into();
    changed.push(set("40000-1", "New set", 2026, "Icons", 10));
    let third = catalog::upsert_sets(conn, changed).unwrap();
    assert_eq!(
        third,
        UpsertStats {
            inserted: 1,
            updated: 1,
            unchanged: 5
        }
    );
    let titanic = catalog::get(conn, &SetNum::parse("10294").unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(titanic.name, "Titanic (renamed)");
    assert_eq!(titanic.theme.as_deref(), Some("Icons"));
    assert_eq!(titanic.pieces, Some(9092));
}

#[test]
fn upsert_many_rows_quickly() {
    let (_dir, db) = open_db();
    let many = (1..=20_000).map(|i| set(&format!("{i}-1"), "Generic set", 2000, "Town", 10));
    let start = std::time::Instant::now();
    let stats = catalog::upsert_sets(db.connection(), many).unwrap();
    assert_eq!(stats.inserted, 20_000);
    // One transaction and one prepared statement: well under a few seconds
    // even in a debug build. Row-by-row commits would take minutes.
    assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
}

#[test]
fn get_unknown_set_is_none() {
    let (_dir, db) = open_db();
    assert_eq!(
        catalog::get(db.connection(), &SetNum::parse("75192").unwrap()).unwrap(),
        None
    );
}

#[test]
fn search_by_number_puts_the_exact_match_first() {
    let (_dir, db) = open_db();
    let conn = db.connection();
    catalog::upsert_sets(conn, sample()).unwrap();

    // "75192" means 75192-1; other numbers starting with 75192 follow, newest first.
    let found = catalog::search(conn, "75192", 10).unwrap();
    assert_eq!(numbers(&found), ["75192-1", "75192-2", "751920-1"]);

    // With the variant typed in.
    let found = catalog::search(conn, "75192-2", 10).unwrap();
    assert_eq!(numbers(&found)[0], "75192-2");

    // A prefix of a number.
    let found = catalog::search(conn, "1029", 10).unwrap();
    assert_eq!(numbers(&found), ["10294-1"]);
}

#[test]
fn search_by_name_words_ignores_case_and_sorts_newest_first() {
    let (_dir, db) = open_db();
    let conn = db.connection();
    catalog::upsert_sets(conn, sample()).unwrap();

    let found = catalog::search(conn, "millennium FALCON", 10).unwrap();
    assert_eq!(
        numbers(&found),
        ["75375-1", "75192-2", "75192-1", "10179-1"]
    );

    // Every word must match; word order does not matter.
    let found = catalog::search(conn, "falcon ucs", 10).unwrap();
    assert_eq!(numbers(&found), ["10179-1"]);

    // The limit is respected.
    assert_eq!(catalog::search(conn, "falcon", 2).unwrap().len(), 2);

    // Wildcards typed by the user are not wildcards.
    assert!(catalog::search(conn, "%", 10).unwrap().is_empty());
    assert!(
        catalog::search(conn, "nothing like this", 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn last_sync_only_counts_successful_runs() {
    let (_dir, db) = open_db();
    let conn = db.connection();
    assert_eq!(last_sync(conn).unwrap(), None);

    let failed = start_sync(conn).unwrap();
    finish_sync(conn, failed, SyncOutcome::Failed, 1).unwrap();
    let _crashed = start_sync(conn).unwrap(); // never finished
    assert_eq!(last_sync(conn).unwrap(), None);

    let ok = start_sync(conn).unwrap();
    finish_sync(conn, ok, SyncOutcome::Ok, 2).unwrap();
    let when = last_sync(conn).unwrap().expect("a successful sync");
    let age = jiff::Timestamp::now().as_second() - when.as_second();
    assert!((0..60).contains(&age), "{when}");

    let (source, calls, status): (String, i64, String) = conn
        .query_row(
            "SELECT source, calls_used, status FROM collection_runs WHERE id = ?1",
            [ok],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        (source.as_str(), calls, status.as_str()),
        ("rebrickable", 2, "ok")
    );
}
