//! End-to-end tests of the `brickstreet` binary.
//!
//! Every command runs with:
//! - `BRICKSTREET_DATA_DIR` = a fresh temporary folder (deleted after the test);
//! - `BRICKSTREET_SECRET_STORE=memory`, so the real OS keychain is never touched;
//! - `BRICKSTREET_TEST_DB_KEY` = a fixed key, so each process (and the test
//!   itself) can open the same encrypted database.

use std::path::Path;

use assert_cmd::Command;
use assert_cmd::cargo::cargo_bin_cmd;
use brickstreet_store::rusqlite::params;
use brickstreet_store::{Database, SecretKey};
use predicates::prelude::*;
use tempfile::TempDir;

/// A fixed, test-only database key (64 hex characters).
const TEST_KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

/// `brickstreet` with the test environment, isolated in `data_dir`.
fn brickstreet(data_dir: &Path) -> Command {
    let mut cmd = cargo_bin_cmd!("brickstreet");
    cmd.env("BRICKSTREET_DATA_DIR", data_dir)
        .env("BRICKSTREET_SECRET_STORE", "memory")
        .env("BRICKSTREET_TEST_DB_KEY", TEST_KEY);
    cmd
}

/// A temporary data folder whose database already has sets in the catalog
/// (the watchlist only accepts sets that are in the catalog).
fn data_dir_with_catalog() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let key = SecretKey::from_hex(TEST_KEY).unwrap();
    let db = Database::open(dir.path().join("brickstreet.db"), &key).unwrap();
    for (set_num, name) in [("75192-1", "Millennium Falcon"), ("10294-1", "Titanic")] {
        db.connection()
            .execute(
                "INSERT INTO sets (set_num, name, updated_at) VALUES (?1, ?2, '2026-12-20T00:00:00Z')",
                params![set_num, name],
            )
            .unwrap();
    }
    dir
}

#[test]
fn version_is_the_workspace_version() {
    let dir = tempfile::tempdir().unwrap();
    brickstreet(dir.path())
        .arg("--version")
        .assert()
        .success()
        .stdout(format!("brickstreet {}\n", env!("CARGO_PKG_VERSION")));
}

#[test]
fn watch_add_list_remove() {
    let dir = data_dir_with_catalog();

    brickstreet(dir.path())
        .args([
            "watch",
            "add",
            "75192",
            "--below",
            "650",
            "--currency",
            "EUR",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Now watching 75192-1"))
        .stdout(predicate::str::contains("below 650.00 EUR"));

    brickstreet(dir.path())
        .args(["watch", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("75192-1"))
        .stdout(predicate::str::contains("Millennium Falcon"))
        .stdout(predicate::str::contains("650.00 EUR"));

    brickstreet(dir.path())
        .args(["watch", "remove", "75192-1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Stopped watching 75192-1"));

    brickstreet(dir.path())
        .args(["watch", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("No watched sets"));
}

#[test]
fn watch_add_twice_updates_the_targets() {
    let dir = data_dir_with_catalog();
    brickstreet(dir.path())
        .args(["watch", "add", "10294", "--below", "600"])
        .assert()
        .success();
    brickstreet(dir.path())
        .args(["watch", "add", "10294", "--above", "900,50"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Updated 10294-1"));
    brickstreet(dir.path())
        .args(["watch", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("900.50 EUR"))
        .stdout(predicate::str::contains("600.00").not());
}

#[test]
fn watch_rejects_bad_input() {
    let dir = data_dir_with_catalog();

    // Not in the catalog: the message tells the user what to do.
    brickstreet(dir.path())
        .args(["watch", "add", "99999"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("catalog sync"));

    // Not a set number at all: refused by the argument parser.
    brickstreet(dir.path())
        .args(["watch", "add", "75 192"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("not a set number"));

    // Not an amount.
    brickstreet(dir.path())
        .args(["watch", "add", "75192", "--below", "cheap"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--below"));

    // Removing a set that is not watched is an error.
    brickstreet(dir.path())
        .args(["watch", "remove", "75192"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("not in the watchlist"));
}
