//! Brick Owl API: second price source, and fallback for users without
//! BrickLink API access.
//!
//! Docs: <https://www.brickowl.com/api_docs>
//!
//! - Base URL `https://api.brickowl.com/v1/`, key sent as
//!   `Authorization: Bearer KEY` (so it never appears in a URL).
//! - Per-endpoint daily quotas, reset at 00:00 UTC: `id_lookup` 10,000,
//!   `price_history` 8,000, `availability` 2,000. Plus 600 requests/minute
//!   per IP; over that, HTTP 429 with `Retry-After`.
//! - Prices are in **GBP** and refreshed every 24 h: one call per set per day
//!   is enough.
//! - Displayed data must link back to Brick Owl
//!   (`https://www.brickowl.com/boid/{boid}`), see [`boid_url`].
//!
//! **Unconfirmed shapes.** The docs list parameters but *not* the response
//! fields of these endpoints. So:
//! - `id_lookup` is parsed leniently (several plausible shapes accepted);
//! - `price_history` and `availability` are returned as raw JSON, to be
//!   mapped to typed structs after the first call with a real key.

use serde::Deserialize;

use crate::SourceError;
use crate::http::{HttpContext, parse_json, status_and_body};
use crate::network::Purpose;

/// Production base URL.
pub const BRICKOWL_BASE_URL: &str = "https://api.brickowl.com/v1";

const SOURCE: &str = "Brick Owl";

/// Link to show next to any Brick Owl data (required by their terms).
pub fn boid_url(boid: &str) -> String {
    format!("https://www.brickowl.com/boid/{boid}")
}

/// Condition filter accepted by `catalog/availability`.
///
/// The codes come from the docs; the meanings in comments are our reading
/// of Brick Owl's condition names (to confirm).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvailabilityCondition {
    /// `new`: any new condition.
    New,
    /// `news`: new, sealed.
    NewSealed,
    /// `newc`: new, complete.
    NewComplete,
    /// `newi`: new, incomplete.
    NewIncomplete,
    /// `usedc`: used, complete.
    UsedComplete,
    /// `usedi`: used, incomplete.
    UsedIncomplete,
    /// `usedn`: used, like new.
    UsedLikeNew,
    /// `usedg`: used, good.
    UsedGood,
    /// `useda`: used, acceptable.
    UsedAcceptable,
    /// `other`.
    Other,
}

impl AvailabilityCondition {
    fn as_param(self) -> &'static str {
        match self {
            AvailabilityCondition::New => "new",
            AvailabilityCondition::NewSealed => "news",
            AvailabilityCondition::NewComplete => "newc",
            AvailabilityCondition::NewIncomplete => "newi",
            AvailabilityCondition::UsedComplete => "usedc",
            AvailabilityCondition::UsedIncomplete => "usedi",
            AvailabilityCondition::UsedLikeNew => "usedn",
            AvailabilityCondition::UsedGood => "usedg",
            AvailabilityCondition::UsedAcceptable => "useda",
            AvailabilityCondition::Other => "other",
        }
    }
}

/// Raw JSON answer from an endpoint whose fields are not documented yet.
#[derive(Debug, Clone, PartialEq)]
pub struct RawJson {
    pub boid: String,
    pub json: serde_json::Value,
}

/// `id_lookup` shapes we accept (the real one is not documented).
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawIdLookup {
    /// `{"boids": ["1234-56", ...]}` — what we expect.
    Object { boids: Vec<String> },
    /// `["1234-56", ...]`
    List(Vec<String>),
}

/// Extracts BOIDs from an `id_lookup` body.
pub fn parse_id_lookup(body: &str) -> Result<Vec<String>, SourceError> {
    let raw: RawIdLookup = parse_json(SOURCE, body)?;
    Ok(match raw {
        RawIdLookup::Object { boids } => boids,
        RawIdLookup::List(boids) => boids,
    })
}

/// Error body shape seen in the docs' changelog (`{"error": "..."}`),
/// unconfirmed.
#[derive(Debug, Deserialize)]
struct RawError {
    error: String,
}

/// Client for the Brick Owl catalog endpoints.
pub struct BrickOwlClient {
    http: HttpContext,
    base_url: String,
    api_key: String,
}

impl BrickOwlClient {
    pub fn new(http: HttpContext, api_key: impl Into<String>) -> Self {
        Self::with_base_url(http, api_key, BRICKOWL_BASE_URL)
    }

    pub fn with_base_url(
        http: HttpContext,
        api_key: impl Into<String>,
        base_url: impl Into<String>,
    ) -> Self {
        BrickOwlClient {
            http,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            api_key: api_key.into(),
        }
    }

    /// Sends a GET to `/{endpoint}` with query `params`, returns the body.
    async fn get(
        &self,
        endpoint: &str,
        params: &[(&str, &str)],
        purpose: Purpose,
    ) -> Result<String, SourceError> {
        let request = self
            .http
            .client()
            .get(format!("{}/{endpoint}", self.base_url))
            .query(params)
            .bearer_auth(&self.api_key);
        let response = self.http.send(request, purpose, &[]).await?;
        let host = response.url().host_str().unwrap_or("").to_string();
        let (status, body) = status_and_body(response).await?;
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(SourceError::QuotaExceeded {
                source_name: SOURCE,
            });
        }
        if !status.is_success() {
            if let Ok(err) = serde_json::from_str::<RawError>(&body) {
                return Err(SourceError::Api {
                    source_name: SOURCE,
                    message: err.error,
                });
            }
            return Err(SourceError::HttpStatus {
                host,
                status: status.as_u16(),
            });
        }
        Ok(body)
    }

    /// `GET catalog/id_lookup?id={set_number}&type=Set&id_type=set_number`
    ///
    /// Maps a set number (e.g. `"75192-1"`) to Brick Owl IDs (BOIDs). The
    /// docs say several BOIDs may come back. Store the mapping: it rarely
    /// changes, and the docs ask to refresh it only occasionally.
    pub async fn lookup_set(&self, set_number: &str) -> Result<Vec<String>, SourceError> {
        let body = self
            .get(
                "catalog/id_lookup",
                &[
                    ("id", set_number),
                    ("type", "Set"),
                    ("id_type", "set_number"),
                ],
                Purpose::IdLookup,
            )
            .await?;
        parse_id_lookup(&body)
    }

    /// `GET catalog/price_history?boid=...` — sale prices in GBP.
    /// Response fields are not documented: returned raw for now.
    pub async fn price_history(&self, boid: &str) -> Result<RawJson, SourceError> {
        let body = self
            .get(
                "catalog/price_history",
                &[("boid", boid)],
                Purpose::PriceSnapshot,
            )
            .await?;
        Ok(RawJson {
            boid: boid.to_string(),
            json: parse_json(SOURCE, &body)?,
        })
    }

    /// `GET catalog/availability?boid=...&country=..` — lots for sale that
    /// ship to `country` (ISO 3166-1 alpha-2). Returned raw for now.
    pub async fn availability(
        &self,
        boid: &str,
        country: &str,
        condition: Option<AvailabilityCondition>,
    ) -> Result<RawJson, SourceError> {
        let country = country.to_ascii_uppercase();
        let mut params = vec![("boid", boid), ("country", country.as_str())];
        if let Some(condition) = condition {
            params.push(("condition", condition.as_param()));
        }
        let body = self
            .get("catalog/availability", &params, Purpose::PriceSnapshot)
            .await?;
        Ok(RawJson {
            boid: boid.to_string(),
            json: parse_json(SOURCE, &body)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::InMemoryObserver;

    fn client(server: &MockServer, observer: Arc<InMemoryObserver>) -> BrickOwlClient {
        let http = HttpContext::new(observer).unwrap();
        BrickOwlClient::with_base_url(http, "OWL-KEY", server.uri())
    }

    #[test]
    fn id_lookup_accepts_plausible_shapes() {
        assert_eq!(
            parse_id_lookup(r#"{"boids":["1-2","3-4"]}"#).unwrap(),
            vec!["1-2", "3-4"]
        );
        assert_eq!(parse_id_lookup(r#"["5-6"]"#).unwrap(), vec!["5-6"]);
        assert!(parse_id_lookup(r#"{"unexpected":true}"#).is_err());
    }

    #[tokio::test]
    async fn lookup_sends_documented_params_and_bearer_key() {
        let server = MockServer::start().await;
        // FIXTURE GUESSED (response shape not documented), NOT CAPTURED.
        Mock::given(method("GET"))
            .and(path("/catalog/id_lookup"))
            .and(query_param("id", "75192-1"))
            .and(query_param("type", "Set"))
            .and(query_param("id_type", "set_number"))
            .and(header("authorization", "Bearer OWL-KEY"))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"boids":["548112-21"]}"#))
            .expect(1)
            .mount(&server)
            .await;
        let observer = Arc::new(InMemoryObserver::new());
        let boids = client(&server, observer.clone())
            .lookup_set("75192-1")
            .await
            .unwrap();
        assert_eq!(boids, vec!["548112-21"]);
        let events = observer.events();
        assert_eq!(events[0].purpose, Purpose::IdLookup);
        assert!(!format!("{events:?}").contains("OWL-KEY"));
    }

    #[tokio::test]
    async fn price_history_and_availability_come_back_raw() {
        let server = MockServer::start().await;
        // FIXTURES GUESSED (response fields not documented), NOT CAPTURED.
        Mock::given(method("GET"))
            .and(path("/catalog/price_history"))
            .and(query_param("boid", "548112-21"))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"anything":[1,2]}"#))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/catalog/availability"))
            .and(query_param("boid", "548112-21"))
            .and(query_param("country", "FR"))
            .and(query_param("condition", "new"))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"lots":[]}"#))
            .mount(&server)
            .await;
        let client = client(&server, Arc::new(InMemoryObserver::new()));
        let history = client.price_history("548112-21").await.unwrap();
        assert_eq!(history.json["anything"][1], 2);
        let lots = client
            .availability("548112-21", "fr", Some(AvailabilityCondition::New))
            .await
            .unwrap();
        assert!(lots.json["lots"].is_array());
    }

    #[tokio::test]
    async fn rate_limit_maps_to_quota_error() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "60"))
            .mount(&server)
            .await;
        let err = client(&server, Arc::new(InMemoryObserver::new()))
            .price_history("1")
            .await
            .unwrap_err();
        assert!(matches!(err, SourceError::QuotaExceeded { .. }));
    }

    #[test]
    fn boid_link_format() {
        assert_eq!(
            boid_url("548112-21"),
            "https://www.brickowl.com/boid/548112-21"
        );
    }
}
