//! End-to-end tests of `brickstreet keys` and `brickstreet status`.
//!
//! Same isolation as `tests/cli.rs`: a temporary data folder, the in-memory
//! secret store (the real OS keychain is never touched) and a fixed test
//! database key.
//!
//! The memory store forgets everything when a process exits, so a key set by
//! one `brickstreet` process is not visible to the next one. The
//! "set, then list, then remove" round trip is therefore tested through the
//! library (`brickstreet_cli::commands::keys`) with one shared context; the
//! binary tests check each command on its own.

use std::path::Path;

use assert_cmd::Command;
use assert_cmd::cargo::cargo_bin_cmd;
use brickstreet_cli::AppContext;
use brickstreet_cli::commands::keys;
use brickstreet_store::{Database, MemoryStore, SecretKey, SecretName};
use predicates::prelude::*;

/// A fixed, test-only database key (64 hex characters).
const TEST_KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

/// A fake API key. Tests check that it never appears in any output.
const FAKE_SECRET: &str = "not-a-real-key-7f3a9c";

/// `brickstreet` with the test environment, isolated in `data_dir`.
fn brickstreet(data_dir: &Path) -> Command {
    let mut cmd = cargo_bin_cmd!("brickstreet");
    cmd.env("BRICKSTREET_DATA_DIR", data_dir)
        .env("BRICKSTREET_SECRET_STORE", "memory")
        .env("BRICKSTREET_TEST_DB_KEY", TEST_KEY);
    cmd
}

#[test]
fn keys_set_reads_stdin_and_never_prints_the_value() {
    let dir = tempfile::tempdir().unwrap();
    brickstreet(dir.path())
        .args(["keys", "set", "brickset_api_key"])
        .write_stdin(format!("  {FAKE_SECRET}  \n"))
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Saved Brickset API key in memory (test mode).",
        ))
        .stdout(predicate::str::contains(FAKE_SECRET).not())
        .stderr(predicate::str::contains(FAKE_SECRET).not());
}

#[test]
fn keys_set_refuses_an_empty_value() {
    let dir = tempfile::tempdir().unwrap();
    brickstreet(dir.path())
        .args(["keys", "set", "brickowl_api_key"])
        .write_stdin("   \n")
        .assert()
        .failure()
        .stderr(predicate::str::contains("empty"));
}

#[test]
fn keys_set_refuses_unknown_names_and_the_database_key() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["ebay_key", "database-key"] {
        brickstreet(dir.path())
            .args(["keys", "set", name])
            .write_stdin(format!("{FAKE_SECRET}\n"))
            .assert()
            .failure()
            // The error lists the valid names.
            .stderr(predicate::str::contains("brickset_api_key"));
    }
}

#[test]
fn keys_list_on_an_empty_store_shows_everything_missing() {
    let dir = tempfile::tempdir().unwrap();
    let output = brickstreet(dir.path())
        .args(["keys", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("bricklink_token_secret"))
        .stdout(predicate::str::contains("0/9 keys configured"))
        .get_output()
        .stdout
        .clone();
    let text = String::from_utf8(output).unwrap();
    assert_eq!(text.matches("missing").count(), 9, "{text}");
    // `keys list` must not create a database.
    assert!(!dir.path().join("brickstreet.db").exists());
}

#[test]
fn keys_set_list_remove_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = AppContext::new(dir.path().to_path_buf(), Box::new(MemoryStore::new()));

    keys::save(
        &ctx,
        SecretName::BricksetApiKey,
        &format!(" {FAKE_SECRET}\n"),
    )
    .unwrap();
    // Stored trimmed.
    let stored = ctx.secrets().get("brickset_api_key").unwrap().unwrap();
    assert_eq!(stored.as_str(), FAKE_SECRET);

    let text = keys::list_text(&ctx).unwrap();
    let brickset_line = text
        .lines()
        .find(|line| line.starts_with("brickset_api_key"))
        .unwrap();
    assert!(brickset_line.ends_with("configured"), "{text}");
    assert!(text.contains("1/9 keys configured"), "{text}");
    assert!(
        !text.contains(FAKE_SECRET),
        "the list must never show a value"
    );
    // Not even a part of it.
    assert!(!text.contains(&FAKE_SECRET[..6]));

    assert!(keys::delete(&ctx, SecretName::BricksetApiKey).unwrap());
    assert!(!keys::delete(&ctx, SecretName::BricksetApiKey).unwrap());
    assert!(
        keys::list_text(&ctx)
            .unwrap()
            .contains("0/9 keys configured")
    );
}

#[test]
fn keys_remove_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    brickstreet(dir.path())
        .args(["keys", "remove", "rebrickable_api_key"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "The Rebrickable API key was not set; nothing to remove.",
        ));
}

#[test]
fn status_on_an_empty_database() {
    let dir = tempfile::tempdir().unwrap();
    brickstreet(dir.path())
        .arg("status")
        .assert()
        .success()
        .stdout(predicate::str::contains("Keys:        0/9 configured"))
        .stdout(predicate::str::contains("Catalog:     0 sets"))
        .stdout(predicate::str::contains("No watched sets"))
        .stdout(predicate::str::contains("None yet"))
        .stdout(predicate::str::contains("No requests."));
}

#[test]
fn status_on_a_seeded_database() {
    let dir = tempfile::tempdir().unwrap();
    {
        let key = SecretKey::from_hex(TEST_KEY).unwrap();
        let db = Database::open(dir.path().join("brickstreet.db"), &key).unwrap();
        db.connection()
            .execute_batch(
                "INSERT INTO sets (set_num, name, updated_at) VALUES
                    ('75192-1', 'Millennium Falcon', '2026-01-01T00:00:00Z'),
                    ('10294-1', 'Titanic', '2026-01-01T00:00:00Z');
                 INSERT INTO watchlist (set_num, currency, created_at)
                    VALUES ('75192-1', 'EUR', '2026-01-01T00:00:00Z');
                 INSERT INTO price_snapshots
                    (set_num, source, condition, kind, currency, avg_minor, sample_size,
                     observed_at, collected_at)
                    VALUES ('75192-1', 'bricklink', 'N', 'sold', 'EUR', 50000, 3,
                            '2026-06-01', '2026-06-01T08:00:00Z');
                 INSERT INTO collection_runs (started_at, finished_at, source, calls_used, status)
                    VALUES ('2026-06-01T08:00:00Z', '2026-06-01T08:05:00Z', 'bricklink', 42, 'ok');",
            )
            .unwrap();
    }

    brickstreet(dir.path())
        .arg("status")
        .assert()
        .success()
        .stdout(predicate::str::contains("Catalog:     2 sets"))
        .stdout(predicate::str::contains("Watchlist (1 sets)"))
        .stdout(predicate::str::contains("75192-1"))
        .stdout(predicate::str::contains("last snapshot 2026-06-01"))
        .stdout(predicate::str::contains("BrickLink"))
        .stdout(predicate::str::contains("42 calls"));

    let output = brickstreet(dir.path())
        .args(["status", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let json: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(json["catalog_sets"], 2);
    assert_eq!(json["watched"][0]["set_num"], "75192-1");
    assert_eq!(json["watched"][0]["snapshots"], 1);
    assert_eq!(json["last_runs"][0]["source"], "bricklink");
    assert_eq!(json["last_runs"][0]["calls_used"], 42);
    assert_eq!(json["keys"].as_array().unwrap().len(), 9);
    assert_eq!(json["keys"][0]["configured"], false);
}
