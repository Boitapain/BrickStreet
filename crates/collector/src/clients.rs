//! The API clients of one collection run, built from the keys the user saved.
//!
//! A source without its keys is **skipped**, not an error: most users will
//! only configure some sources (Brick Owl without BrickLink, for example).
//! The reason is recorded in `collection_runs` and printed by the CLI.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use brickstreet_core::Source;
use brickstreet_sources::bricklink::{BRICKLINK_BASE_URL, BrickLinkClient, OAuthCredentials};
use brickstreet_sources::brickowl::{BRICKOWL_BASE_URL, BrickOwlClient};
use brickstreet_sources::brickset::{BRICKSET_BASE_URL, BricksetClient};
use brickstreet_sources::ecb::{ECB_DAILY_URL, EcbClient};
use brickstreet_sources::{HttpContext, NetworkEvent, NetworkObserver};
use brickstreet_store::{SecretName, SecretStore};

use crate::CollectError;

/// Where each API lives. Production URLs by default; tests point them at a
/// local `wiremock` server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub brickset: String,
    pub bricklink: String,
    pub brickowl: String,
    pub ecb: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints {
            brickset: BRICKSET_BASE_URL.to_string(),
            bricklink: BRICKLINK_BASE_URL.to_string(),
            brickowl: BRICKOWL_BASE_URL.to_string(),
            ecb: ECB_DAILY_URL.to_string(),
        }
    }
}

/// Keeps the network events of the run until the collector writes them to
/// the `network_log` table.
///
/// The clients report events from async code through `&self`, while the
/// database connection cannot be shared between threads: so events wait
/// here (behind a `Mutex`) and the collector drains them after each source.
#[derive(Debug, Default)]
pub struct Journal {
    events: Mutex<Vec<NetworkEvent>>,
}

impl Journal {
    /// Removes and returns the events recorded so far, oldest first.
    pub fn take(&self) -> Vec<NetworkEvent> {
        let mut events = self
            .events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        std::mem::take(&mut *events)
    }
}

impl NetworkObserver for Journal {
    fn record(&self, event: NetworkEvent) {
        self.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(event);
    }
}

/// The clients available for this run. `None` = skipped, see [`Clients::skip_reason`].
pub struct Clients {
    pub brickset: Option<BricksetClient>,
    pub bricklink: Option<BrickLinkClient>,
    pub brickowl: Option<BrickOwlClient>,
    /// The ECB needs no key, so it is always there.
    pub ecb: EcbClient,
    /// Why a source is skipped (missing keys...), for people.
    skipped: BTreeMap<Source, String>,
    /// Every request of every client lands here.
    journal: Arc<Journal>,
}

impl Clients {
    /// Builds the clients from the keys in `secrets`.
    ///
    /// Only reads the keychain: no network call happens here. Secret values
    /// go straight into the clients and are never logged.
    pub fn from_secrets(
        secrets: &dyn SecretStore,
        endpoints: &Endpoints,
    ) -> Result<Clients, CollectError> {
        let journal = Arc::new(Journal::default());
        let http = HttpContext::new(journal.clone())?;
        let mut skipped = BTreeMap::new();

        // Reads several secrets; on success returns their values in order,
        // otherwise records which ones are missing.
        let mut read =
            |source: Source, names: &[SecretName]| -> Result<Option<Vec<String>>, CollectError> {
                let mut values = Vec::new();
                let mut missing = Vec::new();
                for name in names {
                    match secrets.get(name.as_str())? {
                        Some(value) if !value.trim().is_empty() => {
                            values.push(value.trim().to_string())
                        }
                        _ => missing.push(name.as_str()),
                    }
                }
                if missing.is_empty() {
                    return Ok(Some(values));
                }
                let first = missing[0];
                skipped.insert(
                    source,
                    format!(
                        "no API key ({}); add it with `brickstreet keys set {first}`",
                        missing.join(", ")
                    ),
                );
                Ok(None)
            };

        let brickset = read(Source::Brickset, &[SecretName::BricksetApiKey])?.map(|mut v| {
            BricksetClient::with_base_url(http.clone(), v.remove(0), &endpoints.brickset)
        });
        let bricklink = read(
            Source::BrickLink,
            &[
                SecretName::BricklinkConsumerKey,
                SecretName::BricklinkConsumerSecret,
                SecretName::BricklinkToken,
                SecretName::BricklinkTokenSecret,
            ],
        )?
        .map(|v| {
            let [consumer_key, consumer_secret, token, token_secret]: [String; 4] =
                v.try_into().unwrap_or_default();
            let credentials = OAuthCredentials {
                consumer_key,
                consumer_secret,
                token,
                token_secret,
            };
            BrickLinkClient::with_base_url(http.clone(), credentials, &endpoints.bricklink)
        });
        let brickowl = read(Source::BrickOwl, &[SecretName::BrickowlApiKey])?.map(|mut v| {
            BrickOwlClient::with_base_url(http.clone(), v.remove(0), &endpoints.brickowl)
        });
        let ecb = EcbClient::with_url(http, &endpoints.ecb);

        Ok(Clients {
            brickset,
            bricklink,
            brickowl,
            ecb,
            skipped,
            journal,
        })
    }

    /// Why `source` is skipped in this run, or `None` if it will be collected.
    pub fn skip_reason(&self, source: Source) -> Option<&str> {
        self.skipped.get(&source).map(String::as_str)
    }

    /// The journal that receives the network events of these clients.
    pub fn journal(&self) -> &Journal {
        &self.journal
    }
}
