//! End-to-end tests of `brickstreet catalog sync` and `brickstreet search`.
//!
//! Same isolation as `cli.rs` (temporary data folder, in-memory secrets, fixed
//! test database key), plus `BRICKSTREET_REBRICKABLE_CDN` pointing at a tiny
//! fake HTTP server started by each test, so nothing goes to the network.
//!
//! The fake server is written with the standard library only (a thread and a
//! `TcpListener`), to avoid adding test dependencies to the CLI crate. It
//! serves the dumps as plain CSV: the reader detects gzip from the content, so
//! plain CSV is read the same way (gzip itself is tested in the sources crate).

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;

use assert_cmd::Command;
use assert_cmd::cargo::cargo_bin_cmd;
use brickstreet_store::{Database, SecretKey};
use predicates::prelude::*;

const TEST_KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

const SETS_CSV: &str = "\
set_num,name,year,theme_id,num_parts,img_url
75192-1,Millennium Falcon,2017,171,7541,https://cdn.rebrickable.com/media/sets/75192-1.jpg
75375-1,Millennium Falcon,2024,158,921,
10294-1,Titanic,2021,721,9092,
bad set number,Broken,2020,721,1,
";

const THEMES_CSV: &str = "\
id,name,parent_id
158,Star Wars,
171,Ultimate Collector Series,158
721,Icons,
";

/// What the fake CDN saw and how it answers.
#[derive(Default)]
struct FakeCdn {
    /// Request lines and `If-Modified-Since` values, in order.
    requests: Vec<String>,
    /// Answer `304 Not Modified` when the request has `If-Modified-Since`.
    honour_if_modified_since: bool,
    /// Answer every request with this status and no body.
    fail_with: Option<u16>,
}

/// Starts the fake CDN on a free local port. Returns its base URL.
fn start_cdn(state: Arc<Mutex<FakeCdn>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/media/downloads", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());

            // Read the request line and the headers, up to the empty line.
            let mut request_line = String::new();
            reader.read_line(&mut request_line).unwrap();
            let mut if_modified_since = None;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line.trim().is_empty() {
                    break;
                }
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("if-modified-since")
                {
                    if_modified_since = Some(value.trim().to_string());
                }
            }

            let mut cdn = state.lock().unwrap();
            cdn.requests.push(format!(
                "{} ims={}",
                request_line.trim(),
                if_modified_since.as_deref().unwrap_or("-")
            ));
            let (status, body) = if let Some(status) = cdn.fail_with {
                (status, "")
            } else if cdn.honour_if_modified_since && if_modified_since.is_some() {
                (304, "")
            } else if request_line.contains("/media/downloads/sets.csv.gz ") {
                (200, SETS_CSV)
            } else if request_line.contains("/media/downloads/themes.csv.gz ") {
                (200, THEMES_CSV)
            } else {
                (404, "")
            };
            drop(cdn);

            let response = format!(
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    url
}

fn brickstreet(data_dir: &Path, cdn: &str) -> Command {
    let mut cmd = cargo_bin_cmd!("brickstreet");
    cmd.env("BRICKSTREET_DATA_DIR", data_dir)
        .env("BRICKSTREET_SECRET_STORE", "memory")
        .env("BRICKSTREET_TEST_DB_KEY", TEST_KEY)
        .env("BRICKSTREET_REBRICKABLE_CDN", cdn);
    cmd
}

fn open_db(data_dir: &Path) -> Database {
    let key = SecretKey::from_hex(TEST_KEY).unwrap();
    Database::open(data_dir.join("brickstreet.db"), &key).unwrap()
}

#[test]
fn search_before_sync_says_what_to_do() {
    let dir = tempfile::tempdir().unwrap();
    brickstreet(dir.path(), "http://127.0.0.1:9")
        .args(["search", "falcon"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "No results — run `brickstreet catalog sync` first",
        ));
}

#[test]
fn sync_then_search() {
    let dir = tempfile::tempdir().unwrap();
    let state = Arc::new(Mutex::new(FakeCdn::default()));
    let cdn = start_cdn(state.clone());

    brickstreet(dir.path(), &cdn)
        .args(["catalog", "sync"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Catalog synced: 3 sets (3 new, 0 updated, 0 unchanged)",
        ))
        .stdout(predicate::str::contains("1 rows could not be read"))
        .stdout(predicate::str::contains(
            "Catalog data from Rebrickable.com",
        ));

    // First sync: no condition sent, both files requested.
    {
        let cdn = state.lock().unwrap();
        assert_eq!(cdn.requests.len(), 2, "{:?}", cdn.requests);
        assert!(cdn.requests[0].starts_with("GET /media/downloads/sets.csv.gz"));
        assert!(cdn.requests[0].ends_with("ims=-"));
        assert!(cdn.requests[1].starts_with("GET /media/downloads/themes.csv.gz"));
    }

    // Search by number: theme path resolved from the parent theme.
    brickstreet(dir.path(), &cdn)
        .args(["search", "75192"])
        .assert()
        .success()
        .stdout(predicate::str::contains("SET"))
        .stdout(predicate::str::contains(
            "75192-1  Millennium Falcon  2017  Star Wars > Ultimate Collector Series  7541",
        ))
        .stdout(predicate::str::contains(
            "Catalog data from Rebrickable.com",
        ));

    // Search by name, several words without quotes, newest first.
    let output = brickstreet(dir.path(), &cdn)
        .args(["search", "millennium", "FALCON", "--limit", "5"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let newer = stdout.find("75375-1").expect(&stdout);
    let older = stdout.find("75192-1").expect(&stdout);
    assert!(newer < older, "{stdout}");

    brickstreet(dir.path(), &cdn)
        .args(["search", "zzz"])
        .assert()
        .success()
        .stdout(predicate::str::contains("No set matches"));

    // The run and the requests were recorded.
    let db = open_db(dir.path());
    let (status, calls): (String, i64) = db
        .connection()
        .query_row(
            "SELECT status, calls_used FROM collection_runs WHERE source = 'rebrickable'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!((status.as_str(), calls), ("ok", 2));
    let logged: i64 = db
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM network_log WHERE purpose = 'catalog sync' AND status = 200",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(logged, 2);
}

#[test]
fn second_sync_the_same_day_is_skipped_unless_forced() {
    let dir = tempfile::tempdir().unwrap();
    let state = Arc::new(Mutex::new(FakeCdn::default()));
    let cdn = start_cdn(state.clone());

    brickstreet(dir.path(), &cdn)
        .args(["catalog", "sync"])
        .assert()
        .success();
    brickstreet(dir.path(), &cdn)
        .args(["catalog", "sync"])
        .assert()
        .success()
        .stdout(predicate::str::contains("at most one download a day"))
        .stdout(predicate::str::contains("--force"));
    assert_eq!(state.lock().unwrap().requests.len(), 2, "no new request");

    // --force downloads again, without a condition; nothing changed.
    brickstreet(dir.path(), &cdn)
        .args(["catalog", "sync", "--force"])
        .assert()
        .success()
        .stdout(predicate::str::contains("0 new, 0 updated, 3 unchanged"));
    let cdn = state.lock().unwrap();
    assert_eq!(cdn.requests.len(), 4);
    assert!(cdn.requests[2].ends_with("ims=-"));
}

#[test]
fn not_modified_answer_keeps_the_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let state = Arc::new(Mutex::new(FakeCdn {
        honour_if_modified_since: true,
        ..FakeCdn::default()
    }));
    let cdn = start_cdn(state.clone());

    brickstreet(dir.path(), &cdn)
        .args(["catalog", "sync"])
        .assert()
        .success();

    // Pretend the last sync was two days ago, so the daily check lets us through.
    open_db(dir.path())
        .connection()
        .execute(
            "UPDATE collection_runs SET finished_at = '2000-01-01T00:00:00Z'",
            [],
        )
        .unwrap();

    brickstreet(dir.path(), &cdn)
        .args(["catalog", "sync"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "The catalog is already up to date (3 sets)",
        ));
    let cdn = state.lock().unwrap();
    // Only the conditional request for the sets file, with an HTTP date.
    assert_eq!(cdn.requests.len(), 3, "{:?}", cdn.requests);
    assert!(
        cdn.requests[2].ends_with("ims=Sat, 01 Jan 2000 00:00:00 GMT"),
        "{:?}",
        cdn.requests
    );
}

#[test]
fn failed_download_is_recorded_and_reported() {
    let dir = tempfile::tempdir().unwrap();
    let state = Arc::new(Mutex::new(FakeCdn {
        fail_with: Some(403),
        ..FakeCdn::default()
    }));
    let cdn = start_cdn(state);

    brickstreet(dir.path(), &cdn)
        .args(["catalog", "sync"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "cannot download the Rebrickable catalog",
        ))
        .stderr(predicate::str::contains("403"));

    let status: String = open_db(dir.path())
        .connection()
        .query_row(
            "SELECT status FROM collection_runs WHERE source = 'rebrickable'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(status, "failed");
}
