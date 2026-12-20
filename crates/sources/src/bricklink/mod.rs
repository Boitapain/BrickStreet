//! BrickLink Store API v1: the price guide (our main source of market prices).
//!
//! Docs: <https://static.bricklink.com/alpha/default/api_wiki.html>
//!
//! We only use one read-only endpoint:
//! `GET /items/{type}/{no}/price` — the "price guide" for an item, either
//! the **sales of the last 6 months** (`guide_type=sold`, each row has a
//! `date_ordered`) or the **lots currently for sale** (`guide_type=stock`).
//!
//! Authentication: every request is signed with OAuth 1.0a (see [`oauth`]),
//! with credentials the user creates on their BrickLink account. Tokens are
//! bound to an IP address (or `0.0.0.0` for any).
//!
//! Open questions (see `docs/spikes/sources.md`): is the API available to
//! buyer-only accounts? How long may we keep the data locally?

pub mod oauth;

use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::SourceError;
use crate::http::{HttpContext, parse_json, status_and_body};
use crate::money::{CurrencyCode, DecimalText, Money};
use crate::network::Purpose;

pub use oauth::OAuthCredentials;

/// Production base URL.
pub const BRICKLINK_BASE_URL: &str = "https://api.bricklink.com/api/store/v1";

const SOURCE: &str = "BrickLink";

/// Sold in the last 6 months, or currently for sale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideType {
    Sold,
    Stock,
}

impl GuideType {
    fn as_param(self) -> &'static str {
        match self {
            GuideType::Sold => "sold",
            GuideType::Stock => "stock",
        }
    }
}

/// New (sealed) or used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    New,
    Used,
}

impl Condition {
    fn as_param(self) -> &'static str {
        match self {
            Condition::New => "N",
            Condition::Used => "U",
        }
    }

    fn from_param(text: &str) -> Option<Self> {
        match text {
            "N" => Some(Condition::New),
            "U" => Some(Condition::Used),
            _ => None,
        }
    }
}

/// Store regions accepted by the `region` parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    Asia,
    Africa,
    NorthAmerica,
    SouthAmerica,
    MiddleEast,
    Europe,
    Eu,
    Oceania,
}

impl Region {
    fn as_param(self) -> &'static str {
        match self {
            Region::Asia => "asia",
            Region::Africa => "africa",
            Region::NorthAmerica => "north_america",
            Region::SouthAmerica => "south_america",
            Region::MiddleEast => "middle_east",
            Region::Europe => "europe",
            Region::Eu => "eu",
            Region::Oceania => "oceania",
        }
    }
}

/// What to ask the price guide for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceGuideQuery {
    /// BrickLink set number, e.g. `"75192-1"`.
    pub set_number: String,
    pub guide_type: GuideType,
    pub condition: Condition,
    /// Currency of the returned prices. `None` = the account's currency.
    pub currency: Option<CurrencyCode>,
    /// Only stores in this ISO 3166-1 alpha-2 country, e.g. `"FR"`.
    pub country_code: Option<String>,
    /// Only stores in this region (ignored if `country_code` is set? —
    /// not documented; send one or the other).
    pub region: Option<Region>,
}

impl PriceGuideQuery {
    /// Sales of the last 6 months, new, in `currency`, worldwide.
    pub fn sold_new(set_number: impl Into<String>, currency: CurrencyCode) -> Self {
        PriceGuideQuery {
            set_number: set_number.into(),
            guide_type: GuideType::Sold,
            condition: Condition::New,
            currency: Some(currency),
            country_code: None,
            region: None,
        }
    }

    fn query_pairs(&self) -> Vec<(&'static str, String)> {
        let mut pairs = vec![
            ("guide_type", self.guide_type.as_param().to_string()),
            ("new_or_used", self.condition.as_param().to_string()),
        ];
        if let Some(currency) = self.currency {
            pairs.push(("currency_code", currency.to_string()));
        }
        if let Some(country) = &self.country_code {
            pairs.push(("country_code", country.to_ascii_uppercase()));
        }
        if let Some(region) = self.region {
            pairs.push(("region", region.as_param().to_string()));
        }
        pairs
    }
}

/// One row of the price guide: a past sale (`Sold`) or a current lot (`Stock`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceDetail {
    pub quantity: u32,
    pub unit_price: Money,
    /// Only for `Stock` rows.
    pub shipping_available: Option<bool>,
    /// Only for `Sold` rows (ISO 3166-1 alpha-2).
    pub seller_country_code: Option<String>,
    pub buyer_country_code: Option<String>,
    /// Only for `Sold` rows: when the order was placed.
    pub date_ordered: Option<DateTime<Utc>>,
}

/// The price guide for one item, condition and guide type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceGuide {
    pub item_no: String,
    pub item_type: String,
    pub condition: Condition,
    pub currency: CurrencyCode,
    pub min_price: Money,
    pub max_price: Money,
    pub avg_price: Money,
    /// Average weighted by quantity.
    pub qty_avg_price: Money,
    /// The API docs' table mixes up the descriptions of these two fields;
    /// we believe `unit_quantity` = number of lots/orders and
    /// `total_quantity` = number of items. To confirm with a real response.
    pub unit_quantity: u32,
    pub total_quantity: u32,
    pub details: Vec<PriceDetail>,
}

// ----- Raw JSON shapes (private), mapped to the public types above. -----

#[derive(Debug, Deserialize)]
struct RawMeta {
    code: Option<u16>,
    message: Option<String>,
    description: Option<String>,
}

/// The docs describe `{meta: {...}, data: {...}}` but their example shows
/// `code`/`message`/`description` at the top level. We accept both.
#[derive(Debug, Deserialize)]
struct RawEnvelope {
    meta: Option<RawMeta>,
    code: Option<u16>,
    message: Option<String>,
    description: Option<String>,
    // Kept untyped until we know the call succeeded: error answers carry
    // an empty `data: {}`.
    data: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct RawItem {
    no: String,
    #[serde(rename = "type")]
    item_type: String,
}

#[derive(Debug, Deserialize)]
struct RawPriceGuide {
    item: RawItem,
    new_or_used: String,
    currency_code: String,
    min_price: DecimalText,
    max_price: DecimalText,
    avg_price: DecimalText,
    qty_avg_price: DecimalText,
    unit_quantity: u32,
    total_quantity: u32,
    #[serde(default)]
    price_detail: Vec<RawPriceDetail>,
}

#[derive(Debug, Deserialize)]
struct RawPriceDetail {
    // The docs' examples spell it "qunatity"; accept both.
    #[serde(alias = "qunatity")]
    quantity: u32,
    unit_price: DecimalText,
    shipping_available: Option<serde_json::Value>,
    seller_country_code: Option<String>,
    buyer_country_code: Option<String>,
    date_ordered: Option<String>,
}

/// Parses a price guide response body (public so the collector can re-parse
/// stored raw responses later).
pub fn parse_price_guide(body: &str) -> Result<PriceGuide, SourceError> {
    let envelope: RawEnvelope = parse_json(SOURCE, body)?;
    let (code, message, description) = match envelope.meta {
        Some(meta) => (meta.code, meta.message, meta.description),
        None => (envelope.code, envelope.message, envelope.description),
    };
    let code = code.unwrap_or(200);
    if code != 200 {
        let message = format!(
            "{} ({code}): {}",
            message.unwrap_or_default(),
            description.unwrap_or_default()
        );
        // 429 for "too many requests" is our guess; not in the docs.
        if code == 429 {
            return Err(SourceError::QuotaExceeded {
                source_name: SOURCE,
            });
        }
        return Err(SourceError::Api {
            source_name: SOURCE,
            message,
        });
    }
    let data = envelope
        .data
        .ok_or_else(|| SourceError::parse(SOURCE, "missing `data`"))?;
    let raw: RawPriceGuide =
        serde_json::from_value(data).map_err(|e| SourceError::parse(SOURCE, e))?;
    map_price_guide(raw)
}

fn map_price_guide(raw: RawPriceGuide) -> Result<PriceGuide, SourceError> {
    let currency = CurrencyCode::parse(&raw.currency_code)?;
    let condition = Condition::from_param(&raw.new_or_used).ok_or_else(|| {
        SourceError::parse(SOURCE, format!("new_or_used = {:?}", raw.new_or_used))
    })?;

    let mut details = Vec::with_capacity(raw.price_detail.len());
    for row in raw.price_detail {
        let date_ordered = match row.date_ordered {
            Some(text) => Some(
                DateTime::parse_from_rfc3339(&text)
                    .map_err(|e| SourceError::parse(SOURCE, format!("date_ordered {text:?}: {e}")))?
                    .with_timezone(&Utc),
            ),
            None => None,
        };
        // Docs say String "Y"/"N"-like in the table, example shows a boolean.
        let shipping_available = match row.shipping_available {
            Some(serde_json::Value::Bool(b)) => Some(b),
            Some(serde_json::Value::String(s)) => Some(matches!(s.as_str(), "Y" | "true" | "1")),
            _ => None,
        };
        details.push(PriceDetail {
            quantity: row.quantity,
            unit_price: row.unit_price.to_money(currency)?,
            shipping_available,
            seller_country_code: row.seller_country_code,
            buyer_country_code: row.buyer_country_code,
            date_ordered,
        });
    }

    Ok(PriceGuide {
        item_no: raw.item.no,
        item_type: raw.item.item_type,
        condition,
        currency,
        min_price: raw.min_price.to_money(currency)?,
        max_price: raw.max_price.to_money(currency)?,
        avg_price: raw.avg_price.to_money(currency)?,
        qty_avg_price: raw.qty_avg_price.to_money(currency)?,
        unit_quantity: raw.unit_quantity,
        total_quantity: raw.total_quantity,
        details,
    })
}

/// Client for the BrickLink price guide.
pub struct BrickLinkClient {
    http: HttpContext,
    base_url: String,
    credentials: OAuthCredentials,
}

impl BrickLinkClient {
    pub fn new(http: HttpContext, credentials: OAuthCredentials) -> Self {
        Self::with_base_url(http, credentials, BRICKLINK_BASE_URL)
    }

    pub fn with_base_url(
        http: HttpContext,
        credentials: OAuthCredentials,
        base_url: impl Into<String>,
    ) -> Self {
        BrickLinkClient {
            http,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            credentials,
        }
    }

    /// `GET /items/SET/{no}/price` — one call against the daily quota.
    pub async fn price_guide(&self, query: &PriceGuideQuery) -> Result<PriceGuide, SourceError> {
        let mut url = reqwest::Url::parse(&format!("{}/items/SET/", self.base_url))
            .map_err(|e| SourceError::InvalidInput(format!("bad base URL: {e}")))?;
        // `push` percent-encodes the set number for us.
        url.path_segments_mut()
            .map_err(|_| SourceError::InvalidInput("base URL cannot have a path".into()))?
            .pop_if_empty()
            .push(&query.set_number)
            .push("price");
        url.query_pairs_mut().extend_pairs(query.query_pairs());

        let header = oauth::authorization_header(
            &self.credentials,
            "GET",
            &url,
            &[],
            &oauth::generate_nonce(),
            Utc::now().timestamp(),
        );
        let request = self
            .http
            .client()
            .get(url)
            .header(reqwest::header::AUTHORIZATION, header);
        let response = self.http.send(request, Purpose::PriceSnapshot, &[]).await?;
        let host = response.url().host_str().unwrap_or("").to_string();
        let (status, body) = status_and_body(response).await?;
        match parse_price_guide(&body) {
            // An API error message in the body is more useful than the status.
            Err(e @ (SourceError::Api { .. } | SourceError::QuotaExceeded { .. })) => Err(e),
            _ if !status.is_success() => Err(SourceError::HttpStatus {
                host,
                status: status.as_u16(),
            }),
            result => result,
        }
    }
}

#[cfg(test)]
mod tests;
