//! European Central Bank daily reference rates (no key needed).
//!
//! The ECB publishes, every working day around 16:00 CET, a small XML file
//! giving how many units of ~30 currencies one euro buys. We use it to show
//! prices in the user's currency. The ECB says the rates are "for information
//! purposes only", which is how the app must present converted prices.
//!
//! Shape of the file (abridged):
//!
//! ```xml
//! <gesmes:Envelope ...>
//!   <Cube>
//!     <Cube time='2026-12-18'>
//!       <Cube currency='USD' rate='1.0412'/>
//!       <Cube currency='GBP' rate='0.83518'/>
//!     </Cube>
//!   </Cube>
//! </gesmes:Envelope>
//! ```

use std::collections::BTreeMap;

use jiff::civil::Date;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::SourceError;
use crate::http::{HttpContext, success_body};
use crate::money::{CurrencyCode, Money, parse_decimal_scaled};
use crate::network::Purpose;

/// Official URL of the daily file.
pub const ECB_DAILY_URL: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml";

/// Rates are stored as integers: units of currency per 1 EUR, times 10^8.
/// The ECB publishes at most 5 significant decimals, so nothing is lost.
const RATE_DECIMALS: u32 = 8;

/// One day of ECB reference rates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EcbRates {
    /// The day the rates apply to (not the day we downloaded them).
    pub date: Date,
    /// Units of currency for 1 EUR, scaled by 10^8. EUR itself is not listed.
    rates: BTreeMap<CurrencyCode, i128>,
}

impl EcbRates {
    /// Units of `currency` for 1 EUR, scaled by 10^8 (e.g. `107_040_000` for
    /// 1.0704 USD). `None` if the ECB does not publish that currency.
    /// This exact integer is what the database stores.
    pub fn per_eur_e8(&self, currency: CurrencyCode) -> Option<i128> {
        self.rates.get(&currency).copied()
    }

    /// Rate as a decimal string, e.g. `"1.0412"` for USD. `"1"` for EUR.
    /// Meant for display and logs; computations use [`EcbRates::convert`].
    pub fn rate_text(&self, currency: CurrencyCode) -> Option<String> {
        let scaled = self.scaled_rate(currency)?;
        let factor = 10i128.pow(RATE_DECIMALS);
        let frac = format!("{:08}", scaled % factor);
        let frac = frac.trim_end_matches('0');
        Some(if frac.is_empty() {
            format!("{}", scaled / factor)
        } else {
            format!("{}.{frac}", scaled / factor)
        })
    }

    /// Currencies available that day (EUR included).
    pub fn currencies(&self) -> Vec<CurrencyCode> {
        let mut all: Vec<_> = self.rates.keys().copied().collect();
        all.push(CurrencyCode::EUR);
        all.sort();
        all
    }

    fn scaled_rate(&self, currency: CurrencyCode) -> Option<i128> {
        if currency == CurrencyCode::EUR {
            Some(10i128.pow(RATE_DECIMALS))
        } else {
            self.rates.get(&currency).copied()
        }
    }

    /// Converts `amount` into `to`, going through EUR:
    /// `amount_in_to = amount / rate(from) * rate(to)`.
    ///
    /// All the math is done on integers (i128) and rounded half away from
    /// zero to the minor unit of the target currency.
    pub fn convert(&self, amount: Money, to: CurrencyCode) -> Result<Money, SourceError> {
        if amount.currency == to {
            return Ok(amount);
        }
        let missing = |c: CurrencyCode| {
            SourceError::InvalidInput(format!("no ECB rate for {c} on {}", self.date))
        };
        let rate_from = self
            .scaled_rate(amount.currency)
            .ok_or_else(|| missing(amount.currency))?;
        let rate_to = self.scaled_rate(to).ok_or_else(|| missing(to))?;

        // amount.minor_units is in 10^-d_from units; the result must be in
        // 10^-d_to units. Put every multiplication in the numerator first so
        // we only divide (and round) once.
        let d_from = amount.currency.minor_unit_digits();
        let d_to = to.minor_unit_digits();
        let numerator = i128::from(amount.minor_units) * rate_to * 10i128.pow(d_to);
        let denominator = rate_from * 10i128.pow(d_from);
        let minor = div_round_half_away(numerator, denominator);
        let minor = i64::try_from(minor)
            .map_err(|_| SourceError::InvalidInput("converted amount too large".into()))?;
        Ok(Money::new(minor, to))
    }
}

/// Integer division rounded half away from zero (`denominator` > 0).
fn div_round_half_away(numerator: i128, denominator: i128) -> i128 {
    let quotient = numerator / denominator;
    let remainder = numerator % denominator;
    if remainder.abs() * 2 >= denominator {
        quotient + numerator.signum()
    } else {
        quotient
    }
}

/// Parses the content of `eurofxref-daily.xml`.
pub fn parse_daily_xml(xml: &str) -> Result<EcbRates, SourceError> {
    let mut reader = Reader::from_str(xml);
    let mut date: Option<Date> = None;
    let mut rates = BTreeMap::new();

    loop {
        let event = reader
            .read_event()
            .map_err(|e| SourceError::parse("ECB", e))?;
        match event {
            // `<Cube ...>` (with children) and `<Cube .../>` (self-closing)
            // are both interesting; we only look at their attributes.
            Event::Start(tag) | Event::Empty(tag) if tag.local_name().as_ref() == b"Cube" => {
                if let Some(time) = attribute(&tag, b"time")? {
                    let parsed = Date::strptime("%Y-%m-%d", &time).map_err(|e| {
                        SourceError::parse("ECB", format!("bad date {time:?}: {e}"))
                    })?;
                    date = Some(parsed);
                }
                if let (Some(currency), Some(rate)) =
                    (attribute(&tag, b"currency")?, attribute(&tag, b"rate")?)
                {
                    let code = CurrencyCode::parse(&currency)?;
                    let scaled = parse_decimal_scaled(&rate, RATE_DECIMALS)
                        .filter(|r| *r > 0)
                        .ok_or_else(|| SourceError::parse("ECB", format!("bad rate {rate:?}")))?;
                    rates.insert(code, scaled);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    let date = date.ok_or_else(|| SourceError::parse("ECB", "no <Cube time=...> element"))?;
    if rates.is_empty() {
        return Err(SourceError::parse("ECB", "no rates in file"));
    }
    Ok(EcbRates { date, rates })
}

/// Reads one attribute of an XML tag as a `String`, if present.
fn attribute(tag: &BytesStart<'_>, name: &[u8]) -> Result<Option<String>, SourceError> {
    for attr in tag.attributes() {
        let attr = attr.map_err(|e| SourceError::parse("ECB", e))?;
        if attr.key.as_ref() == name {
            let value = attr
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_err(|e| SourceError::parse("ECB", e))?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

/// Downloads the ECB daily rates.
pub struct EcbClient {
    http: HttpContext,
    url: String,
}

impl EcbClient {
    /// Client for the official ECB URL.
    pub fn new(http: HttpContext) -> Self {
        Self::with_url(http, ECB_DAILY_URL)
    }

    /// Client for another URL (a mock server in tests, or a mirror).
    pub fn with_url(http: HttpContext, url: impl Into<String>) -> Self {
        EcbClient {
            http,
            url: url.into(),
        }
    }

    /// Fetches and parses today's file. One small request, no key.
    pub async fn fetch_daily(&self) -> Result<EcbRates, SourceError> {
        let request = self.http.client().get(&self.url);
        let response = self.http.send(request, Purpose::ExchangeRates, &[]).await?;
        let body = success_body(response).await?;
        parse_daily_xml(&body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Same structure as the real file (values are illustrative).
    const FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<gesmes:Envelope xmlns:gesmes="http://www.gesmes.org/xml/2002-08-01" xmlns="http://www.ecb.int/vocabulary/2002-08-01/eurofxref">
	<gesmes:subject>Reference rates</gesmes:subject>
	<gesmes:Sender>
		<gesmes:name>European Central Bank</gesmes:name>
	</gesmes:Sender>
	<Cube>
		<Cube time='2026-12-18'>
			<Cube currency='USD' rate='1.0412'/>
			<Cube currency='JPY' rate='161.27'/>
			<Cube currency='GBP' rate='0.83518'/>
			<Cube currency='CAD' rate='1.4930'/>
		</Cube>
	</Cube>
</gesmes:Envelope>"#;

    #[test]
    fn parses_date_and_rates() {
        let rates = parse_daily_xml(FIXTURE).unwrap();
        assert_eq!(rates.date, jiff::civil::date(2026, 12, 18));
        assert_eq!(
            rates.rate_text(CurrencyCode::USD).as_deref(),
            Some("1.0412")
        );
        assert_eq!(
            rates.rate_text(CurrencyCode::GBP).as_deref(),
            Some("0.83518")
        );
        assert_eq!(rates.rate_text(CurrencyCode::EUR).as_deref(), Some("1"));
        assert_eq!(rates.currencies().len(), 5);
    }

    #[test]
    fn converts_between_any_two_currencies_via_eur() {
        let rates = parse_daily_xml(FIXTURE).unwrap();
        // 100.00 EUR -> 104.12 USD
        let usd = rates
            .convert(Money::new(10_000, CurrencyCode::EUR), CurrencyCode::USD)
            .unwrap();
        assert_eq!(usd, Money::new(10_412, CurrencyCode::USD));
        // 104.12 USD -> 100.00 EUR (round trip)
        let eur = rates.convert(usd, CurrencyCode::EUR).unwrap();
        assert_eq!(eur, Money::new(10_000, CurrencyCode::EUR));
        // 100.00 GBP -> USD: 100 / 0.83518 * 1.0412 = 124.6677... -> 124.67
        let from_gbp = rates
            .convert(Money::new(10_000, CurrencyCode::GBP), CurrencyCode::USD)
            .unwrap();
        assert_eq!(from_gbp.minor_units, 12_467);
        // 10.00 USD -> JPY (no minor unit): 10 / 1.0412 * 161.27 = 1548.88... -> 1549
        let jpy = CurrencyCode::parse("JPY").unwrap();
        let yen = rates
            .convert(Money::new(1_000, CurrencyCode::USD), jpy)
            .unwrap();
        assert_eq!(yen, Money::new(1_549, jpy));
    }

    #[test]
    fn unknown_currency_is_an_error() {
        let rates = parse_daily_xml(FIXTURE).unwrap();
        let chf = CurrencyCode::parse("CHF").unwrap();
        assert!(
            rates
                .convert(Money::new(100, CurrencyCode::EUR), chf)
                .is_err()
        );
    }

    #[test]
    fn rejects_files_without_rates() {
        assert!(parse_daily_xml("<Cube><Cube time='2026-12-18'></Cube></Cube>").is_err());
        assert!(parse_daily_xml("not xml at all <<<").is_err());
    }

    #[test]
    fn rounding_helper_is_symmetric() {
        assert_eq!(div_round_half_away(5, 2), 3);
        assert_eq!(div_round_half_away(-5, 2), -3);
        assert_eq!(div_round_half_away(4, 3), 1);
    }

    /// Fetches the real ECB file once. Ignored by default because it needs
    /// the internet; run it by hand with:
    /// `cargo test -p brickstreet-sources -- --ignored ecb_live --nocapture`
    #[tokio::test]
    #[ignore = "live network call to ecb.europa.eu"]
    async fn ecb_live() {
        use std::sync::Arc;
        let observer = Arc::new(crate::InMemoryObserver::new());
        let http = HttpContext::new(observer.clone()).unwrap();
        let rates = EcbClient::new(http).fetch_daily().await.unwrap();
        println!("ECB rates for {}", rates.date);
        for code in ["USD", "GBP", "CAD", "JPY"] {
            let code = CurrencyCode::parse(code).unwrap();
            println!(
                "  1 EUR = {} {code}",
                rates.rate_text(code).unwrap_or_default()
            );
        }
        assert!(rates.currencies().len() > 10);
        let events = observer.events();
        assert_eq!(events.len(), 1);
        println!("journal: {:?}", events[0]);
    }
}
