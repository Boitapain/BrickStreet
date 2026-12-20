//! Brickset API v3: catalog facts (retail prices, launch/exit dates, demand)
//! and the user's owned / wanted sets.
//!
//! Docs: <https://brickset.com/article/52664/api-version-3-documentation>
//!
//! Each method is a URL like `https://brickset.com/api/v3.asmx/getSets`.
//! Parameters may be sent in the URL or POSTed; we always **POST a form**,
//! so the API key never appears in a URL (or in a proxy log).
//!
//! Quota: 100 `getSets` calls per day per key, and it cannot be raised. Use
//! `updatedSince` + `pageSize: 500` and keep the results in the local store.

use std::fmt;

use chrono::NaiveDate;
use serde::Deserialize;

use crate::SourceError;
use crate::http::{HttpContext, parse_json, success_body};
use crate::money::{CurrencyCode, DecimalText, Money};
use crate::network::Purpose;

/// Production base URL.
pub const BRICKSET_BASE_URL: &str = "https://brickset.com/api/v3.asmx";

/// Largest page the API accepts.
pub const MAX_PAGE_SIZE: u32 = 500;

const SOURCE: &str = "Brickset";

/// The secret returned by `login`, needed for owned/wanted queries.
///
/// Wrapped in a type with a hand-written `Debug` so it is never logged.
#[derive(Clone, PartialEq, Eq)]
pub struct UserHash(String);

impl UserHash {
    pub fn new(hash: impl Into<String>) -> Self {
        UserHash(hash.into())
    }

    /// The raw value, to store it in the OS keychain. Do not log it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for UserHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("UserHash(REDACTED)")
    }
}

/// Filters for `getSets`. All optional, but the API needs at least one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GetSetsParams {
    /// Set numbers with variant, e.g. `"75192-1"`. Sent comma-separated.
    pub set_numbers: Vec<String>,
    /// Only sets changed since this day (incremental sync).
    pub updated_since: Option<NaiveDate>,
    /// 1..=500, the API default is 20.
    pub page_size: Option<u32>,
    /// Starts at 1.
    pub page_number: Option<u32>,
    /// Only the user's owned sets (needs a [`UserHash`]).
    pub owned: bool,
    /// Only the user's wanted sets (needs a [`UserHash`]).
    pub wanted: bool,
}

impl GetSetsParams {
    /// The `params` JSON string, e.g. `{"setNumber":"75192-1","pageSize":500}`.
    ///
    /// Built by hand with `serde_json::Map` so that only the fields that are
    /// set are sent, with the exact key names from the docs.
    pub fn to_json(&self) -> String {
        let mut map = serde_json::Map::new();
        if !self.set_numbers.is_empty() {
            map.insert("setNumber".into(), self.set_numbers.join(",").into());
        }
        if let Some(day) = self.updated_since {
            map.insert(
                "updatedSince".into(),
                day.format("%Y-%m-%d").to_string().into(),
            );
        }
        if let Some(size) = self.page_size {
            map.insert("pageSize".into(), size.min(MAX_PAGE_SIZE).into());
        }
        if let Some(page) = self.page_number {
            map.insert("pageNumber".into(), page.into());
        }
        if self.owned {
            map.insert("owned".into(), 1.into());
        }
        if self.wanted {
            map.insert("wanted".into(), 1.into());
        }
        serde_json::Value::Object(map).to_string()
    }

    fn is_empty(&self) -> bool {
        self.set_numbers.is_empty() && self.updated_since.is_none() && !self.owned && !self.wanted
    }
}

/// LEGO.com retail facts for one country.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RetailInfo {
    pub retail_price: Option<Money>,
    pub date_first_available: Option<NaiveDate>,
    pub date_last_available: Option<NaiveDate>,
}

/// LEGO.com facts for the four countries Brickset tracks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LegoCom {
    pub us: RetailInfo,
    pub uk: RetailInfo,
    pub ca: RetailInfo,
    pub de: RetailInfo,
}

/// The user's own data for a set (only filled when a user hash is sent).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserCollection {
    pub owned: bool,
    pub wanted: bool,
    pub qty_owned: u32,
}

/// The fields of a Brickset set that BrickStreet uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BricksetSet {
    /// `number-variant`, e.g. `"75192-1"` (same format as Rebrickable).
    pub number: String,
    pub name: String,
    pub year: i32,
    pub theme: String,
    pub subtheme: Option<String>,
    pub pieces: Option<u32>,
    pub minifigs: Option<u32>,
    pub thumbnail_url: Option<String>,
    pub image_url: Option<String>,
    pub launch_date: Option<NaiveDate>,
    pub exit_date: Option<NaiveDate>,
    /// Free text, e.g. "Retail", "Retail - limited", "LEGO exclusive".
    pub availability: Option<String>,
    pub lego_com: LegoCom,
    /// Number of Brickset members who own / want it (a demand signal).
    pub owned_by: u32,
    pub wanted_by: u32,
    pub collection: Option<UserCollection>,
}

/// One page of `getSets` results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetSetsPage {
    /// Total number of matching sets (all pages).
    pub matches: u32,
    pub sets: Vec<BricksetSet>,
}

// ----- Raw JSON shapes (private) -----

#[derive(Debug, Deserialize)]
struct RawStatus {
    status: String,
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawLogin {
    hash: String,
}

#[derive(Debug, Deserialize)]
struct RawGetSets {
    matches: u32,
    #[serde(default)]
    sets: Vec<RawSet>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawImage {
    #[serde(rename = "thumbnailURL")]
    thumbnail_url: Option<String>,
    #[serde(rename = "imageURL")]
    image_url: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRetail {
    retail_price: Option<DecimalText>,
    date_first_available: Option<String>,
    date_last_available: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawLegoCom {
    #[serde(rename = "US", default)]
    us: RawRetail,
    #[serde(rename = "UK", default)]
    uk: RawRetail,
    #[serde(rename = "CA", default)]
    ca: RawRetail,
    #[serde(rename = "DE", default)]
    de: RawRetail,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCollections {
    owned_by: Option<u32>,
    wanted_by: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawUserCollection {
    owned: Option<bool>,
    wanted: Option<bool>,
    qty_owned: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSet {
    number: String,
    number_variant: Option<u32>,
    name: String,
    year: i32,
    theme: String,
    subtheme: Option<String>,
    pieces: Option<u32>,
    minifigs: Option<u32>,
    #[serde(default)]
    image: RawImage,
    #[serde(default)]
    collections: RawCollections,
    collection: Option<RawUserCollection>,
    #[serde(rename = "LEGOCom", default)]
    lego_com: RawLegoCom,
    launch_date: Option<String>,
    exit_date: Option<String>,
    availability: Option<String>,
}

/// Brickset declares dates as .NET `DateTime` without saying how they are
/// serialised. We accept anything that *starts* with `YYYY-MM-DD`
/// (`"2017-10-01"`, `"2017-10-01T00:00:00Z"`...).
fn parse_day(text: Option<String>) -> Result<Option<NaiveDate>, SourceError> {
    let Some(text) = text.filter(|t| !t.trim().is_empty()) else {
        return Ok(None);
    };
    let prefix = text.get(..10).unwrap_or(&text);
    NaiveDate::parse_from_str(prefix, "%Y-%m-%d")
        .map(Some)
        .map_err(|e| SourceError::parse(SOURCE, format!("date {text:?}: {e}")))
}

fn non_empty(text: Option<String>) -> Option<String> {
    text.filter(|t| !t.trim().is_empty())
}

fn map_retail(raw: RawRetail, currency: CurrencyCode) -> Result<RetailInfo, SourceError> {
    Ok(RetailInfo {
        retail_price: raw.retail_price.map(|p| p.to_money(currency)).transpose()?,
        date_first_available: parse_day(raw.date_first_available)?,
        date_last_available: parse_day(raw.date_last_available)?,
    })
}

fn map_set(raw: RawSet) -> Result<BricksetSet, SourceError> {
    let variant = raw.number_variant.unwrap_or(1);
    Ok(BricksetSet {
        number: format!("{}-{variant}", raw.number),
        name: raw.name,
        year: raw.year,
        theme: raw.theme,
        subtheme: non_empty(raw.subtheme),
        pieces: raw.pieces,
        minifigs: raw.minifigs,
        thumbnail_url: non_empty(raw.image.thumbnail_url),
        image_url: non_empty(raw.image.image_url),
        launch_date: parse_day(raw.launch_date)?,
        exit_date: parse_day(raw.exit_date)?,
        availability: non_empty(raw.availability),
        lego_com: LegoCom {
            us: map_retail(raw.lego_com.us, CurrencyCode::USD)?,
            uk: map_retail(raw.lego_com.uk, CurrencyCode::GBP)?,
            ca: map_retail(raw.lego_com.ca, CurrencyCode::CAD)?,
            de: map_retail(raw.lego_com.de, CurrencyCode::EUR)?,
        },
        owned_by: raw.collections.owned_by.unwrap_or(0),
        wanted_by: raw.collections.wanted_by.unwrap_or(0),
        collection: raw.collection.map(|c| UserCollection {
            owned: c.owned.unwrap_or(false),
            wanted: c.wanted.unwrap_or(false),
            qty_owned: c.qty_owned.unwrap_or(0),
        }),
    })
}

/// Checks `{"status": "error", "message": ...}` before anything else.
fn check_status(body: &str) -> Result<(), SourceError> {
    let status: RawStatus = parse_json(SOURCE, body)?;
    if status.status == "success" {
        return Ok(());
    }
    let message = status.message.unwrap_or_else(|| status.status.clone());
    if message.to_ascii_lowercase().contains("limit exceeded") {
        return Err(SourceError::QuotaExceeded {
            source_name: SOURCE,
        });
    }
    Err(SourceError::Api {
        source_name: SOURCE,
        message,
    })
}

/// Parses a `getSets` response body.
pub fn parse_get_sets(body: &str) -> Result<GetSetsPage, SourceError> {
    check_status(body)?;
    let raw: RawGetSets = parse_json(SOURCE, body)?;
    let sets = raw
        .sets
        .into_iter()
        .map(map_set)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(GetSetsPage {
        matches: raw.matches,
        sets,
    })
}

/// Client for the Brickset API.
pub struct BricksetClient {
    http: HttpContext,
    base_url: String,
    api_key: String,
}

impl BricksetClient {
    pub fn new(http: HttpContext, api_key: impl Into<String>) -> Self {
        Self::with_base_url(http, api_key, BRICKSET_BASE_URL)
    }

    pub fn with_base_url(
        http: HttpContext,
        api_key: impl Into<String>,
        base_url: impl Into<String>,
    ) -> Self {
        BricksetClient {
            http,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            api_key: api_key.into(),
        }
    }

    /// Exchanges the user's Brickset username/password for a user hash.
    ///
    /// The password is only sent to Brickset, in a POST body over HTTPS,
    /// and is not kept. Store the returned hash in the OS keychain.
    pub async fn login(&self, username: &str, password: &str) -> Result<UserHash, SourceError> {
        let form = [
            ("apiKey", self.api_key.as_str()),
            ("username", username),
            ("password", password),
        ];
        let request = self
            .http
            .client()
            .post(format!("{}/login", self.base_url))
            .form(&form);
        let response = self.http.send(request, Purpose::Login, &[]).await?;
        let body = success_body(response).await?;
        check_status(&body)?;
        let raw: RawLogin = parse_json(SOURCE, &body)?;
        Ok(UserHash(raw.hash))
    }

    /// Calls `getSets`. **Counts against the 100/day quota.**
    ///
    /// `user_hash` is required when `params.owned` or `params.wanted` is set,
    /// and also fills each set's `collection` field.
    pub async fn get_sets(
        &self,
        params: &GetSetsParams,
        user_hash: Option<&UserHash>,
        purpose: Purpose,
    ) -> Result<GetSetsPage, SourceError> {
        if params.is_empty() {
            return Err(SourceError::InvalidInput(
                "getSets needs at least one filter".into(),
            ));
        }
        if (params.owned || params.wanted) && user_hash.is_none() {
            return Err(SourceError::InvalidInput(
                "owned/wanted queries need a Brickset user hash (login first)".into(),
            ));
        }
        let params_json = params.to_json();
        // The docs list `userHash` as a parameter of getSets; we always send
        // it (empty when we have none), as ASMX services usually expect every
        // declared parameter to be present.
        let form = [
            ("apiKey", self.api_key.as_str()),
            ("userHash", user_hash.map_or("", UserHash::expose)),
            ("params", params_json.as_str()),
        ];
        let request = self
            .http
            .client()
            .post(format!("{}/getSets", self.base_url))
            .form(&form);
        let response = self.http.send(request, purpose, &[]).await?;
        let body = success_body(response).await?;
        parse_get_sets(&body)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use wiremock::matchers::{body_string_contains, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::InMemoryObserver;

    /// FIXTURE BUILT FROM THE API DOCS (class definitions of `sets`,
    /// `image`, `collection`, `collections`, `LEGOComDetails`),
    /// NOT A CAPTURED RESPONSE. Values are illustrative. The date format
    /// (`...T00:00:00Z`) is a guess: the docs only say `DateTime`.
    const GET_SETS_FIXTURE: &str = r#"{
      "status": "success",
      "matches": 1,
      "sets": [{
        "setID": 26725,
        "number": "75192",
        "numberVariant": 1,
        "name": "Millennium Falcon",
        "year": 2017,
        "theme": "Star Wars",
        "themeGroup": "Licensed",
        "subtheme": "Ultimate Collector Series",
        "category": "Normal",
        "released": true,
        "pieces": 7541,
        "minifigs": 8,
        "image": {
          "thumbnailURL": "https://images.brickset.com/sets/small/75192-1.jpg",
          "imageURL": "https://images.brickset.com/sets/images/75192-1.jpg"
        },
        "bricksetURL": "https://brickset.com/sets/75192-1",
        "collection": {"owned": true, "wanted": false, "qtyOwned": 2, "rating": 0, "notes": ""},
        "collections": {"ownedBy": 15234, "wantedBy": 9876},
        "LEGOCom": {
          "US": {"retailPrice": 849.99, "dateFirstAvailable": "2017-10-01T00:00:00Z", "dateLastAvailable": "2026-11-30T00:00:00Z"},
          "UK": {"retailPrice": 734.99, "dateFirstAvailable": "2017-10-01T00:00:00Z"},
          "CA": {},
          "DE": {"retailPrice": 849.99}
        },
        "rating": 4.6,
        "reviewCount": 32,
        "packagingType": "Box",
        "availability": "LEGO exclusive",
        "launchDate": "2017-10-01T00:00:00Z",
        "exitDate": "2026-12-31T00:00:00Z",
        "lastUpdated": "2026-12-01T10:20:30.123Z"
      }]
    }"#;

    fn client(server: &MockServer, observer: Arc<InMemoryObserver>) -> BricksetClient {
        let http = HttpContext::new(observer).unwrap();
        BricksetClient::with_base_url(http, "SECRET-KEY", server.uri())
    }

    #[test]
    fn params_json_uses_documented_names() {
        let params = GetSetsParams {
            set_numbers: vec!["75192-1".into(), "10294-1".into()],
            updated_since: NaiveDate::from_ymd_opt(2026, 12, 1),
            page_size: Some(1000),
            page_number: Some(2),
            owned: true,
            wanted: false,
        };
        let json: serde_json::Value = serde_json::from_str(&params.to_json()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "setNumber": "75192-1,10294-1",
                "updatedSince": "2026-12-01",
                "pageSize": 500,
                "pageNumber": 2,
                "owned": 1
            })
        );
    }

    #[test]
    fn maps_all_needed_fields() {
        let page = parse_get_sets(GET_SETS_FIXTURE).unwrap();
        assert_eq!(page.matches, 1);
        let set = &page.sets[0];
        assert_eq!(set.number, "75192-1");
        assert_eq!(set.name, "Millennium Falcon");
        assert_eq!(set.year, 2017);
        assert_eq!(set.theme, "Star Wars");
        assert_eq!(set.pieces, Some(7541));
        assert_eq!(set.minifigs, Some(8));
        assert!(set.image_url.as_deref().unwrap().ends_with("75192-1.jpg"));
        assert_eq!(set.launch_date, NaiveDate::from_ymd_opt(2017, 10, 1));
        assert_eq!(set.exit_date, NaiveDate::from_ymd_opt(2026, 12, 31));
        assert_eq!(set.availability.as_deref(), Some("LEGO exclusive"));
        assert_eq!(
            set.lego_com.us.retail_price,
            Some(Money::new(84_999, CurrencyCode::USD))
        );
        assert_eq!(
            set.lego_com.uk.retail_price,
            Some(Money::new(73_499, CurrencyCode::GBP))
        );
        assert_eq!(
            set.lego_com.de.retail_price,
            Some(Money::new(84_999, CurrencyCode::EUR))
        );
        assert_eq!(set.lego_com.ca, RetailInfo::default());
        assert_eq!(
            set.lego_com.us.date_last_available,
            NaiveDate::from_ymd_opt(2026, 11, 30)
        );
        assert_eq!(set.owned_by, 15234);
        assert_eq!(set.wanted_by, 9876);
        assert_eq!(
            set.collection,
            Some(UserCollection {
                owned: true,
                wanted: false,
                qty_owned: 2
            })
        );
    }

    #[test]
    fn quota_error_is_recognised() {
        let err =
            parse_get_sets(r#"{"status":"error","message":"API limit exceeded"}"#).unwrap_err();
        assert!(matches!(err, SourceError::QuotaExceeded { .. }));
        let err = parse_get_sets(r#"{"status":"error","message":"Invalid API key"}"#).unwrap_err();
        assert!(matches!(err, SourceError::Api { .. }));
    }

    #[tokio::test]
    async fn get_sets_posts_a_form_and_keeps_key_out_of_the_journal() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/getSets"))
            .and(body_string_contains("apiKey=SECRET-KEY"))
            .and(body_string_contains("setNumber"))
            .respond_with(ResponseTemplate::new(200).set_body_string(GET_SETS_FIXTURE))
            .expect(1)
            .mount(&server)
            .await;

        let observer = Arc::new(InMemoryObserver::new());
        let params = GetSetsParams {
            set_numbers: vec!["75192-1".into()],
            ..Default::default()
        };
        let page = client(&server, observer.clone())
            .get_sets(&params, None, Purpose::CatalogSync)
            .await
            .unwrap();
        assert_eq!(page.sets[0].number, "75192-1");

        let events = observer.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].method, "POST");
        assert_eq!(events[0].redacted_path, "/getSets");
        assert!(!format!("{events:?}").contains("SECRET-KEY"));
    }

    #[tokio::test]
    async fn login_returns_a_redacted_hash() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/login"))
            .and(body_string_contains("username=alice"))
            .respond_with(
                ResponseTemplate::new(200).set_body_string(r#"{"status":"success","hash":"H4SH"}"#),
            )
            .mount(&server)
            .await;
        let hash = client(&server, Arc::new(InMemoryObserver::new()))
            .login("alice", "pw")
            .await
            .unwrap();
        assert_eq!(hash.expose(), "H4SH");
        assert_eq!(format!("{hash:?}"), "UserHash(REDACTED)");
    }

    #[tokio::test]
    async fn owned_query_without_hash_is_refused_locally() {
        let server = MockServer::start().await;
        let observer = Arc::new(InMemoryObserver::new());
        let params = GetSetsParams {
            owned: true,
            ..Default::default()
        };
        let err = client(&server, observer.clone())
            .get_sets(&params, None, Purpose::CollectionImport)
            .await
            .unwrap_err();
        assert!(matches!(err, SourceError::InvalidInput(_)));
        assert!(observer.events().is_empty(), "no request must be sent");
    }
}
