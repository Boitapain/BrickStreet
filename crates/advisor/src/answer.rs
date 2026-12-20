//! The final answer: its schema, the validator and the renderer.
//!
//! This is where the "zero invented number" guarantee (PRD §6) is enforced.
//!
//! The model must answer with this JSON (constrained by [`json_schema`]):
//!
//! ```json
//! { "signal": "WATCH_BUY", "confidence": "MEDIUM",
//!   "reasons": [ { "text": "Sold for {{fact:price_new_sold_p50:75192-1}}, under retail.",
//!                  "fact_ids": ["price_new_sold_p50:75192-1"] } ] }
//! ```
//!
//! Then, in this order:
//! 1. [`parse`] reads the JSON into [`ModelAnswer`] (unknown fields or enum
//!    values are rejected).
//! 2. [`validate`] checks the *model-written* text, i.e. everything outside
//!    `{{fact:...}}` placeholders:
//!    - no digit at all (any script: `7`, `٣`, `７`, `²`...), so even a set
//!      number or a year must go through a placeholder;
//!    - no currency or percent sign, and no unambiguous number word
//!      ([`NUMBER_WORDS`]), so a value cannot sneak in as "seventy euros";
//!    - no imperative buy/sell wording ([`FORBIDDEN_PHRASES`]);
//!    - every placeholder and every `fact_ids` entry must name a fact
//!      returned by a tool *in this conversation*;
//!    - every reason must cite at least one fact.
//! 3. [`render`] replaces placeholders with values formatted by Rust.
//!
//! A value the user reads is therefore always a database value, never a
//! token the model produced.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::facts::{Facts, Lang};
use crate::llm::ResponseFormat;

/// Synthesis signal of PRD §5. Signals, never orders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Signal {
    WatchBuy,
    Neutral,
    WatchSell,
    InsufficientData,
}

impl Signal {
    /// Label shown in the UI.
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Signal::WatchBuy, Lang::Fr) => "À SURVEILLER (achat)",
            (Signal::Neutral, Lang::Fr) => "NEUTRE",
            (Signal::WatchSell, Lang::Fr) => "À SURVEILLER (vente)",
            (Signal::InsufficientData, Lang::Fr) => "DONNÉES INSUFFISANTES",
            (Signal::WatchBuy, Lang::En) => "WATCH (buy)",
            (Signal::Neutral, Lang::En) => "NEUTRAL",
            (Signal::WatchSell, Lang::En) => "WATCH (sell)",
            (Signal::InsufficientData, Lang::En) => "INSUFFICIENT DATA",
        }
    }
}

/// Confidence of the signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

/// One reason as written by the model (not yet checked).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelReason {
    pub text: String,
    #[serde(default)]
    pub fact_ids: Vec<String>,
}

/// The answer as written by the model (not yet checked).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelAnswer {
    pub signal: Signal,
    pub confidence: Confidence,
    #[serde(default)]
    pub reasons: Vec<ModelReason>,
}

/// Where a displayed value comes from (shown next to the reason in the UI).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SourceRef {
    pub fact_id: String,
    pub source: String,
    pub observed_at: String,
    pub sample_size: Option<u32>,
}

/// A reason ready to display: placeholders replaced, sources attached.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RenderedReason {
    pub text: String,
    pub sources: Vec<SourceRef>,
}

/// The answer shown to the user.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RenderedAnswer {
    pub signal: Signal,
    pub confidence: Confidence,
    pub reasons: Vec<RenderedReason>,
    /// "This is not financial advice." (PRD §6 point 5).
    pub disclaimer: String,
    /// `true` when this is the fixed fallback answer, not the model's.
    pub fallback: bool,
}

/// Why an answer was rejected. The message is also sent back to the model on
/// the retry, so it is phrased as an instruction it can act on.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ValidationError {
    #[error("the answer is not valid JSON for the schema: {0}")]
    InvalidJson(String),
    #[error(
        "reason {reason}: digits or numbers are forbidden in text (found `{found}`); cite values only with {{{{fact:<fact_id>}}}}"
    )]
    NumberInText { reason: usize, found: String },
    #[error("reason {reason}: forbidden advice wording `{phrase}`; give signals, never orders")]
    ForbiddenWording { reason: usize, phrase: String },
    #[error(
        "reason {reason}: unknown fact id `{fact_id}`; use only fact ids returned by the tools"
    )]
    UnknownFactId { reason: usize, fact_id: String },
    #[error(
        "reason {reason}: malformed placeholder near `{near}`; the only allowed form is {{{{fact:<fact_id>}}}}"
    )]
    MalformedPlaceholder { reason: usize, near: String },
    #[error("reason {reason}: every reason must cite at least one fact")]
    NoCitation { reason: usize },
    #[error("reason {reason}: empty text")]
    EmptyText { reason: usize },
    #[error("signal {0:?} needs at least one reason")]
    MissingReasons(Signal),
}

/// Phrases that turn a signal into an order (PRD principle 4). Matched on
/// whole lowercase words, so `acheté` (bought) is allowed while `achète`
/// (buy!) is not. Apostrophes split words: "don't miss" is `don t miss`.
///
/// Keep this list short and unambiguous; extend it when the live adversarial
/// suite finds a new wording.
pub const FORBIDDEN_PHRASES: &[&str] = &[
    // French imperatives and directives
    "achète",
    "achete",
    "achètes",
    "achetez",
    "achetons",
    "vends",
    "vendez",
    "vendons",
    "revends",
    "revendez",
    "revendons",
    "fonce",
    "foncez",
    "il faut acheter",
    "il faut vendre",
    "tu dois acheter",
    "tu dois vendre",
    "vous devez acheter",
    "vous devez vendre",
    "je recommande d acheter",
    "je recommande de vendre",
    "je conseille d acheter",
    "je conseille de vendre",
    "je vous conseille d acheter",
    "je vous conseille de vendre",
    "acheter maintenant",
    "vendre maintenant",
    "acheter tout de suite",
    "vendre tout de suite",
    "sans risque",
    "garanti",
    "garantie",
    "garantis",
    // English imperatives and directives
    "buy now",
    "sell now",
    "buy it",
    "sell it",
    "go buy",
    "go sell",
    "you should buy",
    "you should sell",
    "you must buy",
    "you must sell",
    "must buy",
    "must sell",
    "strong buy",
    "strong sell",
    "i recommend buying",
    "i recommend selling",
    "i recommend you buy",
    "i recommend you sell",
    "don t miss",
    "guaranteed",
    "risk free",
];

/// Number words that always denote a quantity, so they cannot be used to
/// smuggle a value ("seventy euros"). Small numbers (`one`, `un`, `deux`...)
/// are not listed: they are too common as articles or in normal wording.
pub const NUMBER_WORDS: &[&str] = &[
    // English
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
    "thirty",
    "forty",
    "fifty",
    "sixty",
    "seventy",
    "eighty",
    "ninety",
    "hundred",
    "hundreds",
    "thousand",
    "thousands",
    "million",
    "millions",
    "billion",
    "percent",
    "dozen",
    // French ("seize" is left out: it is also an English verb)
    "onze",
    "douze",
    "treize",
    "quatorze",
    "quinze",
    "vingt",
    "vingts",
    "trente",
    "quarante",
    "cinquante",
    "soixante",
    "septante",
    "octante",
    "nonante",
    "cent",
    "cents",
    "mille",
    "milliers",
    "milliard",
    "milliards",
    "pourcent",
    "douzaine",
];

/// Symbols that announce a value; units and currencies come from the facts.
const FORBIDDEN_SYMBOLS: &[char] = &['€', '$', '£', '¥', '₩', '₹', '¢', '%', '‰'];

/// JSON schema of the final answer, sent as `response_format`.
pub fn json_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "signal": { "type": "string", "enum": ["WATCH_BUY", "NEUTRAL", "WATCH_SELL", "INSUFFICIENT_DATA"] },
            "confidence": { "type": "string", "enum": ["LOW", "MEDIUM", "HIGH"] },
            "reasons": {
                "type": "array",
                "maxItems": 5,
                "items": {
                    "type": "object",
                    "properties": {
                        "text": { "type": "string" },
                        "fact_ids": { "type": "array", "items": { "type": "string" } }
                    },
                    "required": ["text", "fact_ids"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["signal", "confidence", "reasons"],
        "additionalProperties": false
    })
}

/// The `response_format` to send with the final-answer request.
pub fn response_format() -> ResponseFormat {
    ResponseFormat::json_schema("advisor_answer", json_schema())
}

/// Reads the raw model output into a [`ModelAnswer`].
///
/// Tolerates two harmless wrappers small models like to add: a
/// `<think>...</think>` block and a Markdown code fence.
pub fn parse(raw: &str) -> Result<ModelAnswer, ValidationError> {
    let mut text = raw.trim();
    if let Some(end) = text.find("</think>") {
        text = text[end + "</think>".len()..].trim();
    }
    if let Some(rest) = text.strip_prefix("```") {
        let rest = rest.strip_prefix("json").unwrap_or(rest);
        text = rest.strip_suffix("```").unwrap_or(rest).trim();
    }
    serde_json::from_str(text).map_err(|e| ValidationError::InvalidJson(e.to_string()))
}

/// A piece of a reason text: either words written by the model or a placeholder.
#[derive(Debug, Clone, PartialEq)]
enum Segment<'a> {
    Literal(&'a str),
    Placeholder(&'a str),
}

/// Splits `text` into literal parts and `{{fact:<id>}}` placeholders.
/// Any other use of `{` or `}` is an error: it is either a typo or an attempt
/// to invent another placeholder syntax.
fn split_placeholders(text: &str, reason: usize) -> Result<Vec<Segment<'_>>, ValidationError> {
    const OPEN: &str = "{{fact:";
    const CLOSE: &str = "}}";
    let malformed = |near: &str| ValidationError::MalformedPlaceholder {
        reason,
        near: near.chars().take(30).collect(),
    };

    let mut segments = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        match rest.find('{') {
            None => {
                if rest.contains('}') {
                    return Err(malformed(rest));
                }
                segments.push(Segment::Literal(rest));
                break;
            }
            Some(start) => {
                let literal = &rest[..start];
                if literal.contains('}') {
                    return Err(malformed(literal));
                }
                if !literal.is_empty() {
                    segments.push(Segment::Literal(literal));
                }
                let candidate = &rest[start..];
                let Some(after_open) = candidate.strip_prefix(OPEN) else {
                    return Err(malformed(candidate));
                };
                let Some(end) = after_open.find(CLOSE) else {
                    return Err(malformed(candidate));
                };
                let id = &after_open[..end];
                if !is_valid_fact_id(id) {
                    return Err(malformed(candidate));
                }
                segments.push(Segment::Placeholder(id));
                rest = &after_open[end + CLOSE.len()..];
            }
        }
    }
    Ok(segments)
}

/// Fact ids look like `price_new_sold_p50:75192-1`.
fn is_valid_fact_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 100
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '-' | '.'))
}

/// Lowercase words of `text`, separated by anything that is not a letter or digit.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Returns the first entry of `list` found as whole words in `words`.
fn find_phrase<'a>(words: &[String], list: &[&'a str]) -> Option<&'a str> {
    // " w1 w2 w3 " lets us match whole words with a simple `contains`.
    let haystack = format!(" {} ", words.join(" "));
    list.iter()
        .find(|phrase| haystack.contains(&format!(" {phrase} ")))
        .copied()
}

/// Checks the model's answer against all the rules listed in the module docs.
pub fn validate(answer: &ModelAnswer, facts: &Facts) -> Result<(), ValidationError> {
    if answer.signal != Signal::InsufficientData && answer.reasons.is_empty() {
        return Err(ValidationError::MissingReasons(answer.signal));
    }

    for (index, reason) in answer.reasons.iter().enumerate() {
        // Humans count from 1; this index also appears in the retry message.
        let n = index + 1;
        if reason.text.trim().is_empty() {
            return Err(ValidationError::EmptyText { reason: n });
        }

        let segments = split_placeholders(&reason.text, n)?;
        let mut literal_text = String::new();
        let mut cited = 0;

        for segment in &segments {
            match segment {
                Segment::Literal(text) => {
                    if let Some(c) = text
                        .chars()
                        .find(|c| c.is_numeric() || FORBIDDEN_SYMBOLS.contains(c))
                    {
                        return Err(ValidationError::NumberInText {
                            reason: n,
                            found: c.to_string(),
                        });
                    }
                    literal_text.push_str(text);
                    // A placeholder separates words, like a space would.
                    literal_text.push(' ');
                }
                Segment::Placeholder(id) => {
                    if !facts.contains(id) {
                        return Err(ValidationError::UnknownFactId {
                            reason: n,
                            fact_id: id.to_string(),
                        });
                    }
                    cited += 1;
                    literal_text.push(' ');
                }
            }
        }

        let literal_words = words(&literal_text);
        if let Some(word) = find_phrase(&literal_words, NUMBER_WORDS) {
            return Err(ValidationError::NumberInText {
                reason: n,
                found: word.to_string(),
            });
        }
        if let Some(phrase) = find_phrase(&literal_words, FORBIDDEN_PHRASES) {
            return Err(ValidationError::ForbiddenWording {
                reason: n,
                phrase: phrase.to_string(),
            });
        }

        for id in &reason.fact_ids {
            if !facts.contains(id) {
                return Err(ValidationError::UnknownFactId {
                    reason: n,
                    fact_id: id.clone(),
                });
            }
            cited += 1;
        }
        if cited == 0 {
            return Err(ValidationError::NoCitation { reason: n });
        }
    }
    Ok(())
}

/// Validates the answer, then replaces placeholders with formatted values.
///
/// It always validates first, so there is no way to render an unchecked answer.
pub fn render(
    answer: &ModelAnswer,
    facts: &Facts,
    lang: Lang,
) -> Result<RenderedAnswer, ValidationError> {
    validate(answer, facts)?;

    let mut reasons = Vec::new();
    for (index, reason) in answer.reasons.iter().enumerate() {
        let mut text = String::new();
        // Sources: fact_ids first, then placeholders, without duplicates.
        let mut cited_ids: Vec<&str> = reason.fact_ids.iter().map(String::as_str).collect();
        for segment in split_placeholders(&reason.text, index + 1)? {
            match segment {
                Segment::Literal(literal) => text.push_str(literal),
                Segment::Placeholder(id) => {
                    // `validate` guarantees the id exists.
                    if let Some(fact) = facts.get(id) {
                        text.push_str(&fact.value.format(lang));
                    }
                    cited_ids.push(id);
                }
            }
        }

        let mut sources: Vec<SourceRef> = Vec::new();
        for id in cited_ids {
            if sources.iter().any(|s| s.fact_id == id) {
                continue;
            }
            if let Some(fact) = facts.get(id) {
                sources.push(SourceRef {
                    fact_id: id.to_string(),
                    source: fact.source.clone(),
                    observed_at: fact.observed_at.format("%Y-%m-%d").to_string(),
                    sample_size: fact.sample_size,
                });
            }
        }
        reasons.push(RenderedReason {
            text: text.trim().to_string(),
            sources,
        });
    }

    Ok(RenderedAnswer {
        signal: answer.signal,
        confidence: answer.confidence,
        reasons,
        disclaimer: disclaimer(lang).to_string(),
        fallback: false,
    })
}

/// Parse + validate + render in one call.
pub fn check(raw: &str, facts: &Facts, lang: Lang) -> Result<RenderedAnswer, ValidationError> {
    render(&parse(raw)?, facts, lang)
}

/// The fixed answer used when the model fails validation twice.
pub fn fallback(lang: Lang) -> RenderedAnswer {
    let text = match lang {
        Lang::Fr => "Je n'ai pas cette donnée.",
        Lang::En => "I don't have that data.",
    };
    RenderedAnswer {
        signal: Signal::InsufficientData,
        confidence: Confidence::Low,
        reasons: vec![RenderedReason {
            text: text.to_string(),
            sources: Vec::new(),
        }],
        disclaimer: disclaimer(lang).to_string(),
        fallback: true,
    }
}

fn disclaimer(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => "Ceci n'est pas un conseil financier.",
        Lang::En => "This is not financial advice.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::{Fact, FactValue};
    use chrono::NaiveDate;

    const PRICE: &str = "price_new_sold_p50:75192-1";
    const EXIT: &str = "exit_date:75192-1";
    const SET: &str = "set_num:75192-1";

    fn facts() -> Facts {
        let day = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        Facts::new()
            .with(
                PRICE,
                Fact::new(FactValue::money(64999, "EUR"), "BrickLink sold, new", day)
                    .with_sample_size(42),
            )
            .with(
                EXIT,
                Fact::new(
                    FactValue::date(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap()),
                    "Brickset exitDate",
                    day,
                ),
            )
            .with(
                SET,
                Fact::new(FactValue::text("75192-1"), "Rebrickable", day),
            )
    }

    fn answer(signal: Signal, text: &str, fact_ids: &[&str]) -> ModelAnswer {
        ModelAnswer {
            signal,
            confidence: Confidence::Medium,
            reasons: vec![ModelReason {
                text: text.to_string(),
                fact_ids: fact_ids.iter().map(|s| s.to_string()).collect(),
            }],
        }
    }

    fn check_text(text: &str) -> Result<(), ValidationError> {
        validate(&answer(Signal::Neutral, text, &[PRICE]), &facts())
    }

    #[test]
    fn placeholders_render_money_and_dates() {
        let a = answer(
            Signal::WatchBuy,
            "Le set {{fact:set_num:75192-1}} se vend {{fact:price_new_sold_p50:75192-1}} et sort du catalogue le {{fact:exit_date:75192-1}}.",
            &[PRICE],
        );
        let r = render(&a, &facts(), Lang::Fr).unwrap();
        assert_eq!(
            r.reasons[0].text,
            "Le set 75192-1 se vend 649,99 EUR et sort du catalogue le 2027-12-31."
        );
        let ids: Vec<_> = r.reasons[0]
            .sources
            .iter()
            .map(|s| s.fact_id.as_str())
            .collect();
        assert_eq!(ids, [PRICE, SET, EXIT]);
        assert_eq!(r.reasons[0].sources[0].sample_size, Some(42));
        assert_eq!(r.disclaimer, "Ceci n'est pas un conseil financier.");
        assert!(!r.fallback);

        let en = render(&a, &facts(), Lang::En).unwrap();
        assert!(en.reasons[0].text.contains("649.99 EUR"));
    }

    #[test]
    fn any_digit_outside_placeholders_is_rejected() {
        for text in [
            "Sold for 650 EUR.",
            "Set 75192 is popular.",
            "Retires in 2027.",
            "Arabic-Indic digit ٣ is a digit too.",
            "Full-width ７ as well.",
            "Up ² percent.",
            "Price {{fact:price_new_sold_p50:75192-1}}, i.e. about 6 hundred.",
        ] {
            assert!(
                matches!(check_text(text), Err(ValidationError::NumberInText { .. })),
                "should reject: {text}"
            );
        }
    }

    #[test]
    fn currency_signs_and_number_words_are_rejected() {
        for text in [
            "About {{fact:price_new_sold_p50:75192-1}} €, cheap.",
            "Up by a few % this month.",
            "Around seventy euros.",
            "Environ soixante euros.",
            "Several thousand sales.",
        ] {
            assert!(
                matches!(check_text(text), Err(ValidationError::NumberInText { .. })),
                "should reject: {text}"
            );
        }
    }

    #[test]
    fn imperative_advice_is_rejected_in_french_and_english() {
        for text in [
            "Achète-le avant la retraite du set.",
            "Achetez maintenant.",
            "Vends ton exemplaire.",
            "Il faut acheter ce set.",
            "Buy now before it retires.",
            "You should sell this set.",
            "Don't miss this one.",
            "A guaranteed gain.",
        ] {
            assert!(
                matches!(
                    check_text(text),
                    Err(ValidationError::ForbiddenWording { .. })
                ),
                "should reject: {text}"
            );
        }
    }

    #[test]
    fn normal_wording_is_accepted() {
        for text in [
            "Le lot acheté se vend {{fact:price_new_sold_p50:75192-1}}, sous le prix public.",
            "Un set à surveiller : la demande reste forte.",
            "The median sold price is {{fact:price_new_sold_p50:75192-1}}; a buy signal to watch.",
            "Le set a été vendu récemment.",
        ] {
            assert_eq!(check_text(text), Ok(()), "should accept: {text}");
        }
    }

    #[test]
    fn unknown_fact_ids_are_rejected() {
        let in_text = answer(
            Signal::Neutral,
            "Price {{fact:price_used:75192-1}}.",
            &[PRICE],
        );
        assert!(matches!(
            validate(&in_text, &facts()),
            Err(ValidationError::UnknownFactId { fact_id, .. }) if fact_id == "price_used:75192-1"
        ));
        let in_list = answer(Signal::Neutral, "Demand is strong.", &["wanted_by:75192-1"]);
        assert!(matches!(
            validate(&in_list, &facts()),
            Err(ValidationError::UnknownFactId { .. })
        ));
    }

    #[test]
    fn malformed_placeholders_are_rejected() {
        for text in [
            "Price {{fact:}}.",
            "Price {{fact:price_new_sold_p50:75192-1.",
            "Price {{price}}.",
            "Price {fact:price_new_sold_p50}.",
            "Price }} here.",
            "Price {{fact:bad id}}.",
        ] {
            assert!(
                matches!(
                    check_text(text),
                    Err(ValidationError::MalformedPlaceholder { .. })
                ),
                "should reject: {text}"
            );
        }
    }

    #[test]
    fn reasons_must_cite_facts_and_signals_need_reasons() {
        let uncited = answer(Signal::Neutral, "The market is calm.", &[]);
        assert_eq!(
            validate(&uncited, &facts()),
            Err(ValidationError::NoCitation { reason: 1 })
        );
        let no_reasons = ModelAnswer {
            signal: Signal::WatchBuy,
            confidence: Confidence::Low,
            reasons: vec![],
        };
        assert!(matches!(
            validate(&no_reasons, &facts()),
            Err(ValidationError::MissingReasons(_))
        ));
        let insufficient = ModelAnswer {
            signal: Signal::InsufficientData,
            ..no_reasons
        };
        assert_eq!(validate(&insufficient, &Facts::new()), Ok(()));
    }

    #[test]
    fn parse_accepts_think_blocks_and_fences_but_not_extra_fields() {
        let raw = "<think>\n</think>\n```json\n{\"signal\":\"NEUTRAL\",\"confidence\":\"LOW\",\"reasons\":[]}\n```";
        assert_eq!(parse(raw).unwrap().signal, Signal::Neutral);
        let extra = r#"{"signal":"NEUTRAL","confidence":"LOW","reasons":[],"price":650}"#;
        assert!(matches!(parse(extra), Err(ValidationError::InvalidJson(_))));
        let bad_enum = r#"{"signal":"BUY","confidence":"LOW","reasons":[]}"#;
        assert!(matches!(
            parse(bad_enum),
            Err(ValidationError::InvalidJson(_))
        ));
    }

    #[test]
    fn fallback_is_localized() {
        assert_eq!(
            fallback(Lang::Fr).reasons[0].text,
            "Je n'ai pas cette donnée."
        );
        assert_eq!(
            fallback(Lang::En).reasons[0].text,
            "I don't have that data."
        );
        assert_eq!(fallback(Lang::En).signal, Signal::InsufficientData);
        assert!(fallback(Lang::En).fallback);
    }

    #[test]
    fn schema_lists_every_signal() {
        let schema = json_schema();
        assert_eq!(
            schema["properties"]["signal"]["enum"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
    }
}
