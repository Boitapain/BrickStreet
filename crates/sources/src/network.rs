//! The "Journal réseau": a record of every request the app sends.
//!
//! Principle §1 of the PRD says no user data leaves the machine except to the
//! APIs the user configured. To *prove* it, every client reports each request
//! to a [`NetworkObserver`]. The app shows these events in a screen; the CLI
//! can print them; tests can assert on them.
//!
//! The observer only ever receives **redacted** information: host, method,
//! path with secrets replaced by `REDACTED`, status code and purpose.

use std::fmt;
use std::sync::Mutex;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// Why a request was made. Shown to the user next to each request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Purpose {
    /// Log in to a service to obtain a user token / hash.
    Login,
    /// Refresh the local set catalog (names, years, retail prices, dates).
    CatalogSync,
    /// Import the user's own collection or wanted list.
    CollectionImport,
    /// Take today's market price snapshot for a set.
    PriceSnapshot,
    /// Map a set number to another site's identifier.
    IdLookup,
    /// Download daily currency exchange rates.
    ExchangeRates,
    /// Download the picture of a set, shown on its card (then kept on disk).
    SetImage,
}

impl fmt::Display for Purpose {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Purpose::Login => "login",
            Purpose::CatalogSync => "catalog sync",
            Purpose::CollectionImport => "collection import",
            Purpose::PriceSnapshot => "price snapshot",
            Purpose::IdLookup => "id lookup",
            Purpose::ExchangeRates => "exchange rates",
            Purpose::SetImage => "set image",
        };
        f.write_str(text)
    }
}

/// One outgoing request, as shown in the network journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkEvent {
    pub at: Timestamp,
    /// e.g. `api.bricklink.com`
    pub host: String,
    /// e.g. `GET`
    pub method: String,
    /// Path and query, with every secret replaced by `REDACTED`.
    pub redacted_path: String,
    /// HTTP status, or `None` if the request failed before any answer.
    pub status: Option<u16>,
    pub purpose: Purpose,
}

/// Something that wants to know about every outgoing request.
///
/// `Send + Sync` because clients are shared between async tasks.
pub trait NetworkObserver: Send + Sync {
    fn record(&self, event: NetworkEvent);
}

/// Observer that ignores everything. Handy default for tools and tests that
/// do not care about the journal.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopObserver;

impl NetworkObserver for NoopObserver {
    fn record(&self, _event: NetworkEvent) {}
}

/// Observer that keeps events in memory (a `Vec` behind a `Mutex`).
///
/// Used by tests, and a good starting point for the app before events are
/// persisted in the database.
#[derive(Debug, Default)]
pub struct InMemoryObserver {
    events: Mutex<Vec<NetworkEvent>>,
}

impl InMemoryObserver {
    pub fn new() -> Self {
        Self::default()
    }

    /// A copy of all events recorded so far, oldest first.
    pub fn events(&self) -> Vec<NetworkEvent> {
        // If another thread panicked while holding the lock we still want the
        // data, so we recover it from the "poisoned" lock.
        self.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl NetworkObserver for InMemoryObserver {
    fn record(&self, event: NetworkEvent) {
        self.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(event);
    }
}

/// Query parameter names whose *values* are always secret, whatever the source.
const SECRET_PARAM_NAMES: &[&str] = &[
    "apikey",
    "key",
    "userhash",
    "user_token",
    "token",
    "password",
    "authorization",
    "oauth_consumer_key",
    "oauth_token",
    "oauth_signature",
];

/// Builds the path + query string shown in the journal for `url`, hiding:
/// 1. the value of any query parameter listed in `SECRET_PARAM_NAMES`;
/// 2. any path segment or query value equal to one of `secrets`
///    (for example a Rebrickable `user_token` that lives *in the path*).
///
/// We compare whole segments/values rather than doing a text search, so a
/// short secret can never mangle unrelated parts of the URL.
pub fn redact_url(url: &reqwest::Url, secrets: &[&str]) -> String {
    let is_secret = |text: &str| {
        let decoded = percent_encoding::percent_decode_str(text).decode_utf8_lossy();
        secrets
            .iter()
            .any(|secret| !secret.is_empty() && (text == *secret || decoded == *secret))
    };

    let path: Vec<&str> = url
        .path()
        .split('/')
        .map(|segment| {
            if is_secret(segment) {
                "REDACTED"
            } else {
                segment
            }
        })
        .collect();
    let mut out = path.join("/");

    let shown: Vec<String> = url
        .query_pairs()
        .map(|(name, value)| {
            let hidden = SECRET_PARAM_NAMES.contains(&name.to_ascii_lowercase().as_str())
                || is_secret(&value);
            if hidden {
                format!("{name}=REDACTED")
            } else {
                format!("{name}={value}")
            }
        })
        .collect();
    if !shown.is_empty() {
        out.push('?');
        out.push_str(&shown.join("&"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_known_secret_parameters() {
        let url =
            reqwest::Url::parse("https://brickset.com/api/v3.asmx/getSets?apiKey=abc123&params=x")
                .unwrap();
        assert_eq!(
            redact_url(&url, &[]),
            "/api/v3.asmx/getSets?apiKey=REDACTED&params=x"
        );
    }

    #[test]
    fn redacts_secrets_inside_the_path() {
        let url = reqwest::Url::parse("https://rebrickable.com/api/v3/users/tok-999/sets/?page=2")
            .unwrap();
        assert_eq!(
            redact_url(&url, &["tok-999"]),
            "/api/v3/users/REDACTED/sets/?page=2"
        );
    }

    #[test]
    fn short_secrets_do_not_mangle_the_path() {
        let url = reqwest::Url::parse("https://x.org/api/t/sets/?q=t").unwrap();
        assert_eq!(redact_url(&url, &["t"]), "/api/REDACTED/sets/?q=REDACTED");
    }

    #[test]
    fn in_memory_observer_keeps_events_in_order() {
        let observer = InMemoryObserver::new();
        for status in [200, 404] {
            observer.record(NetworkEvent {
                at: Timestamp::now(),
                host: "example.org".into(),
                method: "GET".into(),
                redacted_path: "/".into(),
                status: Some(status),
                purpose: Purpose::CatalogSync,
            });
        }
        let statuses: Vec<_> = observer.events().iter().map(|e| e.status).collect();
        assert_eq!(statuses, vec![Some(200), Some(404)]);
    }
}
