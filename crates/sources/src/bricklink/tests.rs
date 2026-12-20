//! BrickLink client tests against a local mock server (no real network).

use std::collections::HashMap;
use std::sync::Arc;

use wiremock::matchers::{header_exists, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::InMemoryObserver;

/// FIXTURE BUILT FROM THE API DOCS, NOT A CAPTURED RESPONSE.
/// Shape follows the "Price Guide" resource of api_wiki.html, with the
/// `meta` envelope described in the docs' "Response" section.
const SOLD_FIXTURE: &str = r#"{
  "meta": {"description": "OK", "message": "OK", "code": 200},
  "data": {
    "item": {"no": "75192-1", "type": "SET"},
    "new_or_used": "N",
    "currency_code": "EUR",
    "min_price": "640.0000",
    "max_price": "899.9900",
    "avg_price": "731.2533",
    "qty_avg_price": "725.5000",
    "unit_quantity": 3,
    "total_quantity": 4,
    "price_detail": [
      {"quantity": 1, "unit_price": "640.0000", "seller_country_code": "DE",
       "buyer_country_code": "FR", "date_ordered": "2026-11-02T14:05:31.000Z"},
      {"quantity": 2, "unit_price": "699.9950", "seller_country_code": "FR",
       "buyer_country_code": "FR", "date_ordered": "2026-10-20T08:00:00.000Z"},
      {"qunatity": 1, "unit_price": "899.9900", "seller_country_code": "NL",
       "buyer_country_code": "BE", "date_ordered": "2026-07-01T19:14:37.000Z"}
    ]
  }
}"#;

/// FIXTURE BUILT FROM THE API DOCS, NOT A CAPTURED RESPONSE.
/// "Current items for sale" rows, with the envelope at the top level as in
/// the docs' example.
const STOCK_FIXTURE: &str = r#"{
  "code": 200, "message": "OK", "description": "OK",
  "data": {
    "item": {"no": "75192-1", "type": "SET"},
    "new_or_used": "U",
    "currency_code": "USD",
    "min_price": "500.0000", "max_price": "550.0000",
    "avg_price": "525.0000", "qty_avg_price": "525.0000",
    "unit_quantity": 2, "total_quantity": 2,
    "price_detail": [
      {"quantity": 1, "unit_price": "500.0000", "shipping_available": true},
      {"quantity": 1, "unit_price": "550.0000", "shipping_available": false}
    ]
  }
}"#;

/// FIXTURE BUILT FROM THE API DOCS (error codes section), NOT CAPTURED.
const ERROR_FIXTURE: &str = r#"{
  "meta": {"description": "consumer: not registered", "message": "BAD_OAUTH_REQUEST", "code": 401},
  "data": {}
}"#;

fn credentials() -> OAuthCredentials {
    OAuthCredentials {
        consumer_key: "CONSUMERKEY".into(),
        consumer_secret: "CONSUMERSECRET".into(),
        token: "TOKENVALUE".into(),
        token_secret: "TOKENSECRET".into(),
    }
}

fn client(server: &MockServer, observer: Arc<InMemoryObserver>) -> BrickLinkClient {
    let http = HttpContext::new(observer).unwrap();
    BrickLinkClient::with_base_url(http, credentials(), server.uri())
}

/// Splits `OAuth a="1", b="2"` into a map (values still percent-encoded).
fn header_params(header: &str) -> HashMap<String, String> {
    header
        .trim_start_matches("OAuth ")
        .split(", ")
        .filter_map(|part| part.split_once('='))
        .map(|(k, v)| (k.to_string(), v.trim_matches('"').to_string()))
        .collect()
}

#[tokio::test]
async fn sold_price_guide_is_parsed_and_signed() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/items/SET/75192-1/price"))
        .and(query_param("guide_type", "sold"))
        .and(query_param("new_or_used", "N"))
        .and(query_param("currency_code", "EUR"))
        .and(query_param("country_code", "FR"))
        .and(header_exists("authorization"))
        .respond_with(ResponseTemplate::new(200).set_body_string(SOLD_FIXTURE))
        .expect(1)
        .mount(&server)
        .await;

    let observer = Arc::new(InMemoryObserver::new());
    let mut query = PriceGuideQuery::sold_new("75192-1", CurrencyCode::EUR);
    query.country_code = Some("fr".into());
    let guide = client(&server, observer.clone())
        .price_guide(&query)
        .await
        .unwrap();

    assert_eq!(guide.item_no, "75192-1");
    assert_eq!(guide.condition, Condition::New);
    assert_eq!(guide.min_price, Money::new(64_000, CurrencyCode::EUR));
    assert_eq!(guide.avg_price.minor_units, 73_125);
    assert_eq!(guide.details.len(), 3);
    // "699.9950" rounds half away from zero to 700.00
    assert_eq!(guide.details[1].unit_price.minor_units, 70_000);
    assert_eq!(guide.details[1].quantity, 2);
    // misspelled "qunatity" from the docs' example is accepted
    assert_eq!(guide.details[2].quantity, 1);
    assert_eq!(
        guide.details[0].date_ordered.unwrap().to_rfc3339(),
        "2026-11-02T14:05:31+00:00"
    );
    assert_eq!(guide.details[0].buyer_country_code.as_deref(), Some("FR"));

    // Re-compute the signature from the request the server received: it must
    // match, i.e. the query parameters were signed.
    let requests = server.received_requests().await.unwrap();
    let header = requests[0].headers["authorization"]
        .to_str()
        .unwrap()
        .to_string();
    let params = header_params(&header);
    assert_eq!(params["oauth_consumer_key"], "CONSUMERKEY");
    // wiremock rebuilds the URL with host "localhost"; put back the real
    // host and port the client signed.
    let seen = &requests[0].url;
    let signed_url = reqwest::Url::parse(&format!(
        "{}{}?{}",
        server.uri(),
        seen.path(),
        seen.query().unwrap_or("")
    ))
    .unwrap();
    let expected = oauth::authorization_header(
        &credentials(),
        "GET",
        &signed_url,
        &[],
        &params["oauth_nonce"],
        params["oauth_timestamp"].parse().unwrap(),
    );
    assert_eq!(header, expected);

    // The journal has the call, without any secret.
    let events = observer.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].purpose, Purpose::PriceSnapshot);
    assert_eq!(events[0].status, Some(200));
    assert!(
        events[0]
            .redacted_path
            .starts_with("/items/SET/75192-1/price?guide_type=sold")
    );
    assert!(!format!("{events:?}").contains("TOKEN"));
}

#[tokio::test]
async fn stock_price_guide_has_shipping_flag() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/items/SET/75192-1/price"))
        .and(query_param("guide_type", "stock"))
        .and(query_param("new_or_used", "U"))
        .and(query_param("region", "europe"))
        .respond_with(ResponseTemplate::new(200).set_body_string(STOCK_FIXTURE))
        .mount(&server)
        .await;

    let query = PriceGuideQuery {
        set_number: "75192-1".into(),
        guide_type: GuideType::Stock,
        condition: Condition::Used,
        currency: None,
        country_code: None,
        region: Some(Region::Europe),
    };
    let guide = client(&server, Arc::new(InMemoryObserver::new()))
        .price_guide(&query)
        .await
        .unwrap();
    assert_eq!(guide.currency, CurrencyCode::USD);
    assert_eq!(guide.condition, Condition::Used);
    assert_eq!(guide.details[0].shipping_available, Some(true));
    assert_eq!(guide.details[0].date_ordered, None);
}

#[tokio::test]
async fn api_error_message_is_surfaced() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(401).set_body_string(ERROR_FIXTURE))
        .mount(&server)
        .await;
    let err = client(&server, Arc::new(InMemoryObserver::new()))
        .price_guide(&PriceGuideQuery::sold_new("75192-1", CurrencyCode::EUR))
        .await
        .unwrap_err();
    match err {
        SourceError::Api { message, .. } => assert!(message.contains("BAD_OAUTH_REQUEST")),
        other => panic!("unexpected error {other:?}"),
    }
}

#[tokio::test]
async fn non_json_error_becomes_http_status() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503).set_body_string("<html>down</html>"))
        .mount(&server)
        .await;
    let err = client(&server, Arc::new(InMemoryObserver::new()))
        .price_guide(&PriceGuideQuery::sold_new("75192-1", CurrencyCode::EUR))
        .await
        .unwrap_err();
    assert!(matches!(err, SourceError::HttpStatus { status: 503, .. }));
}
