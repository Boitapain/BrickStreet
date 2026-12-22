//! End-to-end collection against fake API servers (`wiremock`).
//!
//! The JSON and XML bodies come from the sources crate's fixtures, which were
//! BUILT FROM THE API DOCS, not captured from real responses.

use brickstreet_collector::clients::{Clients, Endpoints};
use brickstreet_collector::collect;
use brickstreet_core::{CurrencyCode, SetNum, Source};
use brickstreet_store::repo::network_log::RunOutcome;
use brickstreet_store::repo::{snapshots, watchlist};
use brickstreet_store::{Database, MemoryStore, SecretKey, SecretName, SecretStore};
use jiff::Timestamp;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const ECB_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<gesmes:Envelope xmlns:gesmes="http://www.gesmes.org/xml/2002-08-01" xmlns="http://www.ecb.int/vocabulary/2002-08-01/eurofxref">
  <Cube><Cube time='2026-12-18'>
    <Cube currency='USD' rate='1.0412'/>
    <Cube currency='GBP' rate='0.83518'/>
  </Cube></Cube>
</gesmes:Envelope>"#;

const BRICKSET_JSON: &str = r#"{
  "status": "success", "matches": 1,
  "sets": [{
    "setID": 26725, "number": "75192", "numberVariant": 1,
    "name": "Millennium Falcon", "year": 2017, "theme": "Star Wars",
    "pieces": 7541, "minifigs": 8,
    "collections": {"ownedBy": 15234, "wantedBy": 9876},
    "LEGOCom": {
      "US": {"retailPrice": 849.99, "dateFirstAvailable": "2017-10-01T00:00:00Z"},
      "UK": {"retailPrice": 734.99},
      "CA": {},
      "DE": {"retailPrice": 849.99}
    },
    "launchDate": "2017-10-01T00:00:00Z",
    "exitDate": "2026-12-31T00:00:00Z"
  }]
}"#;

fn bricklink_json(new_or_used: &str, with_sales: bool) -> String {
    let details = if with_sales {
        r#"[
          {"quantity": 1, "unit_price": "640.0000", "buyer_country_code": "FR", "date_ordered": "2026-11-02T14:05:31.000Z"},
          {"quantity": 2, "unit_price": "699.9950", "buyer_country_code": "FR", "date_ordered": "2026-10-20T08:00:00.000Z"}
        ]"#
    } else {
        "[]"
    };
    format!(
        r#"{{"meta": {{"description": "OK", "message": "OK", "code": 200}},
           "data": {{"item": {{"no": "75192-1", "type": "SET"}}, "new_or_used": "{new_or_used}",
             "currency_code": "EUR", "min_price": "640.0000", "max_price": "899.9900",
             "avg_price": "731.2533", "qty_avg_price": "725.5000",
             "unit_quantity": 3, "total_quantity": 4, "price_detail": {details}}}}}"#
    )
}

/// A fresh encrypted database with the Millennium Falcon in the catalog and the watchlist.
fn database(dir: &tempfile::TempDir) -> Database {
    let db = Database::open(dir.path().join("test.db"), &SecretKey::generate().unwrap()).unwrap();
    db.connection()
        .execute(
            "INSERT INTO sets (set_num, name, year, updated_at) VALUES ('75192-1', 'Millennium Falcon', 2017, '2026-12-01T00:00:00Z')",
            [],
        )
        .unwrap();
    let set = SetNum::parse("75192").unwrap();
    watchlist::add(db.connection(), &set, CurrencyCode::EUR, None, None).unwrap();
    db
}

async fn fake_servers() -> (MockServer, Endpoints) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/ecb"))
        .respond_with(ResponseTemplate::new(200).set_body_string(ECB_XML))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/brickset/getSets"))
        .respond_with(ResponseTemplate::new(200).set_body_string(BRICKSET_JSON))
        .mount(&server)
        .await;
    for (code, guide) in [("N", "sold"), ("N", "stock"), ("U", "sold"), ("U", "stock")] {
        Mock::given(method("GET"))
            .and(path("/bricklink/items/SET/75192-1/price"))
            .and(query_param("guide_type", guide))
            .and(query_param("new_or_used", code))
            .respond_with(
                ResponseTemplate::new(200).set_body_string(bricklink_json(code, guide == "sold")),
            )
            .mount(&server)
            .await;
    }
    let endpoints = Endpoints {
        brickset: format!("{}/brickset", server.uri()),
        bricklink: format!("{}/bricklink", server.uri()),
        brickowl: format!("{}/brickowl", server.uri()),
        ecb: format!("{}/ecb", server.uri()),
    };
    (server, endpoints)
}

fn secrets_with(names: &[SecretName]) -> MemoryStore {
    let store = MemoryStore::default();
    for name in names {
        store.set(name.as_str(), "fake-test-value").unwrap();
    }
    store
}

fn count(db: &Database, table: &str) -> i64 {
    db.connection()
        .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
}

fn report_for(report: &collect::RunReport, source: Source) -> &collect::SourceReport {
    report.sources.iter().find(|r| r.source == source).unwrap()
}

#[tokio::test]
async fn collects_once_per_day_without_duplicates() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    let (_server, endpoints) = fake_servers().await;
    let secrets = secrets_with(&[
        SecretName::BricksetApiKey,
        SecretName::BricklinkConsumerKey,
        SecretName::BricklinkConsumerSecret,
        SecretName::BricklinkToken,
        SecretName::BricklinkTokenSecret,
    ]);
    let clients = Clients::from_secrets(&secrets, &endpoints).unwrap();
    let now: Timestamp = "2026-12-20T09:00:00Z".parse().unwrap();

    let first = collect::run(db.connection(), &clients, now).await.unwrap();

    assert_eq!(report_for(&first, Source::Ecb).outcome, RunOutcome::Ok);
    assert_eq!(report_for(&first, Source::Brickset).outcome, RunOutcome::Ok);
    assert_eq!(
        report_for(&first, Source::BrickLink).outcome,
        RunOutcome::Ok
    );
    assert_eq!(
        report_for(&first, Source::BrickOwl).outcome,
        RunOutcome::Skipped
    );
    assert_eq!(report_for(&first, Source::BrickLink).calls, 4);
    assert_eq!(count(&db, "price_snapshots"), 4, "sold+stock x new+used");
    assert_eq!(count(&db, "sales"), 4, "2 dated sales x 2 conditions");
    assert_eq!(count(&db, "retail_prices"), 3, "US, UK and DE have a price");
    assert_eq!(count(&db, "exchange_rates"), 2);
    let falcon = SetNum::parse("75192").unwrap();
    assert_eq!(
        snapshots::set_dates(db.connection(), &falcon).unwrap(),
        (
            Some(jiff::civil::date(2017, 10, 1)),
            Some(jiff::civil::date(2026, 12, 31))
        ),
        "Brickset launch and exit dates are saved"
    );
    let logged = count(&db, "network_log");
    assert_eq!(logged, 6, "1 ECB + 1 Brickset + 4 BrickLink requests");

    // Same day, second run (e.g. a manual `brickstreet collect`): nothing new, no call.
    let second = collect::run(db.connection(), &clients, now).await.unwrap();
    for source in [Source::Ecb, Source::Brickset, Source::BrickLink] {
        assert_eq!(
            report_for(&second, source).calls,
            0,
            "{source:?} called twice"
        );
    }
    assert_eq!(count(&db, "price_snapshots"), 4);
    assert_eq!(count(&db, "sales"), 4);
    assert_eq!(count(&db, "network_log"), logged);

    // Next day: new snapshots, but the same BrickLink sales are not duplicated.
    let tomorrow: Timestamp = "2026-12-21T09:00:00Z".parse().unwrap();
    collect::run(db.connection(), &clients, tomorrow)
        .await
        .unwrap();
    assert_eq!(count(&db, "price_snapshots"), 8);
    assert_eq!(
        count(&db, "sales"),
        4,
        "sales seen again must not be duplicated"
    );
}

#[tokio::test]
async fn sources_without_keys_are_skipped_not_failed() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    let (_server, endpoints) = fake_servers().await;
    let clients = Clients::from_secrets(&MemoryStore::default(), &endpoints).unwrap();

    let report = collect::run(db.connection(), &clients, Timestamp::now())
        .await
        .unwrap();

    assert_eq!(report_for(&report, Source::Ecb).outcome, RunOutcome::Ok);
    for source in [Source::Brickset, Source::BrickLink, Source::BrickOwl] {
        let line = report_for(&report, source);
        assert_eq!(line.outcome, RunOutcome::Skipped);
        assert!(
            line.detail
                .as_deref()
                .unwrap()
                .contains("brickstreet keys set")
        );
    }
    assert_eq!(count(&db, "price_snapshots"), 0);
}

#[tokio::test]
async fn a_failing_source_does_not_stop_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/ecb"))
        .respond_with(ResponseTemplate::new(200).set_body_string(ECB_XML))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/brickset/getSets"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    let endpoints = Endpoints {
        brickset: format!("{}/brickset", server.uri()),
        bricklink: format!("{}/bricklink", server.uri()),
        brickowl: format!("{}/brickowl", server.uri()),
        ecb: format!("{}/ecb", server.uri()),
    };
    let secrets = secrets_with(&[SecretName::BricksetApiKey]);
    let clients = Clients::from_secrets(&secrets, &endpoints).unwrap();

    let report = collect::run(db.connection(), &clients, Timestamp::now())
        .await
        .unwrap();

    assert_eq!(report_for(&report, Source::Ecb).outcome, RunOutcome::Ok);
    assert_ne!(
        report_for(&report, Source::Brickset).outcome,
        RunOutcome::Ok
    );
    assert_eq!(count(&db, "exchange_rates"), 2);
}
