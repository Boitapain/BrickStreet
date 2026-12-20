//! Minimal Rebrickable API v3 client, for collection import only.
//!
//! - Auth: every call sends `Authorization: key {api_key}`.
//! - `POST /api/v3/users/_token/` (form `username`, `password`) returns a
//!   `user_token`, which then appears **in the URL path** of user calls.
//!   That is why we pass it to the journal as a secret to redact.
//! - `GET /api/v3/users/{user_token}/sets/?page=N&page_size=M` lists the
//!   sets in all of the user's set lists, paginated.
//!
//! The official docs page (`/api/v3/docs/`) could not be read during the
//! spike (blocked for automated clients), so response shapes below follow
//! the usual Rebrickable pagination format and are **unconfirmed**.

use std::fmt;

use serde::Deserialize;

use crate::SourceError;
use crate::http::{HttpContext, parse_json, success_body};
use crate::network::Purpose;

/// Production base URL.
pub const REBRICKABLE_BASE_URL: &str = "https://rebrickable.com";

const SOURCE: &str = "Rebrickable";

/// Secret token identifying the user; hidden from `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct UserToken(String);

impl UserToken {
    pub fn new(token: impl Into<String>) -> Self {
        UserToken(token.into())
    }

    /// The raw value, to store in the OS keychain. Do not log it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for UserToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("UserToken(REDACTED)")
    }
}

/// One set in the user's lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSet {
    pub set_num: String,
    pub name: String,
    pub year: i32,
    pub theme_id: u32,
    pub num_parts: u32,
    pub quantity: u32,
    pub list_id: Option<u64>,
}

/// One page of `users/{token}/sets/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSetsPage {
    /// Total number of entries across pages.
    pub count: u32,
    /// `true` when another page follows.
    pub has_next: bool,
    pub results: Vec<UserSet>,
}

#[derive(Debug, Deserialize)]
struct RawToken {
    user_token: String,
}

#[derive(Debug, Deserialize)]
struct RawSetInfo {
    set_num: String,
    name: String,
    year: i32,
    theme_id: u32,
    num_parts: u32,
}

#[derive(Debug, Deserialize)]
struct RawUserSet {
    list_id: Option<u64>,
    quantity: u32,
    set: RawSetInfo,
}

#[derive(Debug, Deserialize)]
struct RawPage {
    count: u32,
    next: Option<String>,
    results: Vec<RawUserSet>,
}

/// Parses a `users/{token}/sets/` body.
pub fn parse_user_sets(body: &str) -> Result<UserSetsPage, SourceError> {
    let raw: RawPage = parse_json(SOURCE, body)?;
    Ok(UserSetsPage {
        count: raw.count,
        has_next: raw.next.is_some(),
        results: raw
            .results
            .into_iter()
            .map(|r| UserSet {
                set_num: r.set.set_num,
                name: r.set.name,
                year: r.set.year,
                theme_id: r.set.theme_id,
                num_parts: r.set.num_parts,
                quantity: r.quantity,
                list_id: r.list_id,
            })
            .collect(),
    })
}

/// Client for the few Rebrickable API calls we need.
///
/// It does **not** throttle by itself: call `CallBudget::rebrickable()`
/// (1 request/second) before each method.
pub struct RebrickableClient {
    http: HttpContext,
    base_url: String,
    api_key: String,
}

impl RebrickableClient {
    pub fn new(http: HttpContext, api_key: impl Into<String>) -> Self {
        Self::with_base_url(http, api_key, REBRICKABLE_BASE_URL)
    }

    pub fn with_base_url(
        http: HttpContext,
        api_key: impl Into<String>,
        base_url: impl Into<String>,
    ) -> Self {
        RebrickableClient {
            http,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            api_key: api_key.into(),
        }
    }

    fn auth_header(&self) -> String {
        format!("key {}", self.api_key)
    }

    /// `POST /api/v3/users/_token/` — trades username/password for a token.
    pub async fn user_token(
        &self,
        username: &str,
        password: &str,
    ) -> Result<UserToken, SourceError> {
        let request = self
            .http
            .client()
            .post(format!("{}/api/v3/users/_token/", self.base_url))
            .header(reqwest::header::AUTHORIZATION, self.auth_header())
            .form(&[("username", username), ("password", password)]);
        let response = self.http.send(request, Purpose::Login, &[]).await?;
        let body = success_body(response).await?;
        let raw: RawToken = parse_json(SOURCE, &body)?;
        Ok(UserToken(raw.user_token))
    }

    /// `GET /api/v3/users/{user_token}/sets/?page=..&page_size=..`
    /// Pages start at 1.
    pub async fn user_sets(
        &self,
        token: &UserToken,
        page: u32,
        page_size: u32,
    ) -> Result<UserSetsPage, SourceError> {
        let mut url = reqwest::Url::parse(&format!("{}/api/v3/users/", self.base_url))
            .map_err(|e| SourceError::InvalidInput(format!("bad base URL: {e}")))?;
        url.path_segments_mut()
            .map_err(|_| SourceError::InvalidInput("base URL cannot have a path".into()))?
            .pop_if_empty()
            .push(token.expose())
            .push("sets")
            .push(""); // keep the trailing slash Rebrickable uses
        url.query_pairs_mut()
            .append_pair("page", &page.to_string())
            .append_pair("page_size", &page_size.to_string());

        let request = self
            .http
            .client()
            .get(url)
            .header(reqwest::header::AUTHORIZATION, self.auth_header());
        let response = self
            .http
            .send(request, Purpose::CollectionImport, &[token.expose()])
            .await?;
        let body = success_body(response).await?;
        parse_user_sets(&body)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use wiremock::matchers::{body_string_contains, header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::InMemoryObserver;

    /// FIXTURE BUILT FROM THE USUAL REBRICKABLE v3 PAGINATION SHAPE
    /// (docs page unreadable during the spike), NOT A CAPTURED RESPONSE.
    const USER_SETS_FIXTURE: &str = r#"{
      "count": 3,
      "next": "https://rebrickable.com/api/v3/users/TOKEN/sets/?page=2&page_size=2",
      "previous": null,
      "results": [
        {"list_id": 12, "quantity": 1, "include_spares": true,
         "set": {"set_num": "75192-1", "name": "Millennium Falcon", "year": 2017,
                 "theme_id": 171, "num_parts": 7541,
                 "set_img_url": "https://cdn.rebrickable.com/media/sets/75192-1.jpg",
                 "set_url": "https://rebrickable.com/sets/75192-1/", "last_modified_dt": "2024-01-01T00:00:00Z"}},
        {"list_id": 12, "quantity": 2, "include_spares": true,
         "set": {"set_num": "10294-1", "name": "Titanic", "year": 2021,
                 "theme_id": 721, "num_parts": 9092,
                 "set_img_url": null, "set_url": "https://rebrickable.com/sets/10294-1/",
                 "last_modified_dt": "2024-01-01T00:00:00Z"}}
      ]
    }"#;

    fn client(server: &MockServer, observer: Arc<InMemoryObserver>) -> RebrickableClient {
        let http = HttpContext::new(observer).unwrap();
        RebrickableClient::with_base_url(http, "RB-KEY", server.uri())
    }

    #[tokio::test]
    async fn token_then_sets() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/v3/users/_token/"))
            .and(header("authorization", "key RB-KEY"))
            .and(body_string_contains("username=alice"))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"user_token":"u-t0k3n"}"#))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/users/u-t0k3n/sets/"))
            .and(query_param("page", "1"))
            .and(query_param("page_size", "2"))
            .and(header("authorization", "key RB-KEY"))
            .respond_with(ResponseTemplate::new(200).set_body_string(USER_SETS_FIXTURE))
            .expect(1)
            .mount(&server)
            .await;

        let observer = Arc::new(InMemoryObserver::new());
        let client = client(&server, observer.clone());
        let token = client.user_token("alice", "pw").await.unwrap();
        assert_eq!(format!("{token:?}"), "UserToken(REDACTED)");

        let page = client.user_sets(&token, 1, 2).await.unwrap();
        assert_eq!(page.count, 3);
        assert!(page.has_next);
        assert_eq!(page.results[1].set_num, "10294-1");
        assert_eq!(page.results[1].quantity, 2);

        // The token lives in the path, so it must be redacted in the journal.
        let events = observer.events();
        assert_eq!(events.len(), 2);
        assert_eq!(
            events[1].redacted_path,
            "/api/v3/users/REDACTED/sets/?page=1&page_size=2"
        );
        let all = format!("{events:?}");
        assert!(!all.contains("u-t0k3n") && !all.contains("RB-KEY"));
    }

    #[tokio::test]
    async fn http_errors_are_reported() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429))
            .mount(&server)
            .await;
        let err = client(&server, Arc::new(InMemoryObserver::new()))
            .user_sets(&UserToken::new("t"), 1, 100)
            .await
            .unwrap_err();
        assert!(matches!(err, SourceError::HttpStatus { status: 429, .. }));
    }
}
