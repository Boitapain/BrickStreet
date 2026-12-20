//! Shared HTTP plumbing: one `reqwest::Client` plus the network observer.
//!
//! Every client in this crate sends its requests through [`HttpContext::send`]
//! so that *no request can skip the network journal*.

use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use serde::de::DeserializeOwned;

use crate::SourceError;
use crate::network::{NetworkEvent, NetworkObserver, Purpose, redact_url};

/// Identifies BrickStreet to the APIs. Brick Owl requires a User-Agent that
/// is unique to the tool; the others appreciate it.
pub const USER_AGENT: &str = concat!(
    "BrickStreet/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/Boitapain/BrickStreet)"
);

/// An HTTP client that reports every request to a [`NetworkObserver`].
///
/// Cheap to clone: `reqwest::Client` and `Arc` are both reference-counted,
/// so all clones share one connection pool and one observer.
#[derive(Clone)]
pub struct HttpContext {
    client: reqwest::Client,
    observer: Arc<dyn NetworkObserver>,
}

impl HttpContext {
    /// Creates a context with sensible defaults (30 s timeout, our User-Agent).
    pub fn new(observer: Arc<dyn NetworkObserver>) -> Result<Self, SourceError> {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self { client, observer })
    }

    /// Sends `request`, records it in the journal, and returns the response.
    ///
    /// `secrets` are extra strings to hide from the journal when they appear
    /// in the URL path (see [`redact_url`]). Secrets sent in headers or in a
    /// form body never reach the journal in the first place.
    pub(crate) async fn send(
        &self,
        request: reqwest::RequestBuilder,
        purpose: Purpose,
        secrets: &[&str],
    ) -> Result<reqwest::Response, SourceError> {
        let request = request.build()?;
        let host = request.url().host_str().unwrap_or("").to_string();
        let method = request.method().to_string();
        let redacted_path = redact_url(request.url(), secrets);

        let result = self.client.execute(request).await;

        self.observer.record(NetworkEvent {
            at: Timestamp::now(),
            host,
            method,
            redacted_path,
            status: result.as_ref().ok().map(|r| r.status().as_u16()),
            purpose,
        });
        Ok(result?)
    }

    /// Gives access to the inner client so modules can *build* requests.
    /// Building does not send anything; only [`HttpContext::send`] does.
    pub(crate) fn client(&self) -> &reqwest::Client {
        &self.client
    }
}

/// Reads the body of a response as text, failing on non-2xx statuses.
pub(crate) async fn success_body(response: reqwest::Response) -> Result<String, SourceError> {
    let status = response.status();
    let host = response.url().host_str().unwrap_or("").to_string();
    if !status.is_success() {
        return Err(SourceError::HttpStatus {
            host,
            status: status.as_u16(),
        });
    }
    Ok(response.text().await?)
}

/// Reads the status and the body, whatever the status. Used by APIs that put
/// a useful error message in the body of 4xx answers.
pub(crate) async fn status_and_body(
    response: reqwest::Response,
) -> Result<(reqwest::StatusCode, String), SourceError> {
    let status = response.status();
    Ok((status, response.text().await?))
}

/// Parses JSON text into `T`, turning serde errors into [`SourceError::Parse`].
pub(crate) fn parse_json<T: DeserializeOwned>(
    source_name: &'static str,
    body: &str,
) -> Result<T, SourceError> {
    serde_json::from_str(body).map_err(|e| SourceError::parse(source_name, e))
}
