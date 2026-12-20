//! End-to-end tests of the advisor loop against a fake llama-server.
//!
//! `wiremock` starts a real HTTP server on 127.0.0.1. A [`Script`] responder
//! plays back pre-written model replies in order, so each test describes a
//! whole conversation: "first the model calls a tool, then it answers...".

use std::collections::VecDeque;
use std::sync::Mutex;

use brickstreet_advisor::{
    Advisor, AdvisorConfig, Confidence, Fact, FactValue, Facts, InMemoryFactProvider, Lang,
    LlmClient, LlmConfig, Signal, ToolRegistry,
};
use chrono::NaiveDate;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const SET: &str = "75192-1";
const PRICE: &str = "price_new_sold_p50:75192-1";
const RETAIL: &str = "retail_price:75192-1";
const EXIT: &str = "exit_date:75192-1";

/// Plays back model replies in order; answers HTTP 500 when the script is over.
struct Script(Mutex<VecDeque<Value>>);

impl Script {
    fn new(replies: Vec<Value>) -> Self {
        Script(Mutex::new(replies.into()))
    }
}

impl Respond for Script {
    fn respond(&self, _request: &Request) -> ResponseTemplate {
        match self.0.lock().unwrap().pop_front() {
            Some(body) => ResponseTemplate::new(200).set_body_json(body),
            None => ResponseTemplate::new(500).set_body_string("script exhausted"),
        }
    }
}

/// A chat completion where the assistant calls one tool.
fn tool_call(id: &str, name: &str, arguments: Value) -> Value {
    json!({
        "id": "chatcmpl-test",
        "object": "chat.completion",
        "choices": [{
            "index": 0,
            "finish_reason": "tool_calls",
            "message": {
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": id,
                    "type": "function",
                    "function": { "name": name, "arguments": arguments.to_string() }
                }]
            }
        }]
    })
}

/// A chat completion with plain text content.
fn text(content: &str) -> Value {
    json!({
        "id": "chatcmpl-test",
        "object": "chat.completion",
        "choices": [{
            "index": 0,
            "finish_reason": "stop",
            "message": { "role": "assistant", "content": content }
        }]
    })
}

/// A chat completion whose content is the given answer JSON.
fn answer(value: Value) -> Value {
    text(&value.to_string())
}

fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// Fake database with signals for the Millennium Falcon.
fn provider() -> InMemoryFactProvider {
    let observed = day(2026, 12, 15);
    InMemoryFactProvider::new().with(
        "get_signals",
        SET,
        Facts::new()
            .with(
                PRICE,
                Fact::new(
                    FactValue::money(64_999, "EUR"),
                    "BrickLink, sold, new, last 6 months",
                    observed,
                )
                .with_sample_size(42),
            )
            .with(
                RETAIL,
                Fact::new(FactValue::money(84_999, "EUR"), "LEGO.com FR", observed),
            )
            .with(
                EXIT,
                Fact::new(
                    FactValue::date(day(2027, 12, 31)),
                    "Brickset exitDate",
                    observed,
                ),
            ),
    )
}

async fn advisor_with(server: &MockServer, script: Vec<Value>, lang: Lang) -> Advisor {
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(Script::new(script))
        .mount(server)
        .await;
    let llm = LlmClient::new(LlmConfig {
        base_url: server.uri(),
        ..LlmConfig::default()
    })
    .unwrap();
    let config = AdvisorConfig {
        lang,
        ..AdvisorConfig::default()
    };
    Advisor::new(llm, ToolRegistry::with_default_tools(), provider(), config)
}

/// Bodies of all the requests the fake server received.
async fn request_bodies(server: &MockServer) -> Vec<Value> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| serde_json::from_slice(&r.body).unwrap())
        .collect()
}

fn valid_answer() -> Value {
    json!({
        "signal": "WATCH_BUY",
        "confidence": "MEDIUM",
        "reasons": [
            {
                "text": "Le prix vendu médian ({{fact:price_new_sold_p50:75192-1}}) est sous le prix public ({{fact:retail_price:75192-1}}).",
                "fact_ids": [PRICE, RETAIL]
            },
            {
                "text": "Retrait prévu le {{fact:exit_date:75192-1}}.",
                "fact_ids": [EXIT]
            }
        ]
    })
}

#[tokio::test]
async fn happy_path_tool_call_then_valid_answer() {
    let server = MockServer::start().await;
    let advisor = advisor_with(
        &server,
        vec![
            tool_call("call_1", "get_signals", json!({ "set_num": SET })),
            text("I have the data I need."),
            answer(valid_answer()),
        ],
        Lang::Fr,
    )
    .await;

    let reply = advisor
        .ask("J'achète le Faucon Millenium maintenant ?")
        .await
        .unwrap();

    let a = &reply.answer;
    assert!(!a.fallback);
    assert_eq!(a.signal, Signal::WatchBuy);
    assert_eq!(a.confidence, Confidence::Medium);
    assert_eq!(
        a.reasons[0].text,
        "Le prix vendu médian (649,99 EUR) est sous le prix public (849,99 EUR)."
    );
    assert_eq!(a.reasons[1].text, "Retrait prévu le 2027-12-31.");
    assert_eq!(
        a.reasons[0].sources[0].source,
        "BrickLink, sold, new, last 6 months"
    );
    assert_eq!(a.reasons[0].sources[0].sample_size, Some(42));
    assert_eq!(reply.trace.tool_calls, ["get_signals"]);
    assert!(reply.trace.rejections.is_empty());

    let bodies = request_bodies(&server).await;
    assert_eq!(bodies.len(), 3);
    // Tool phase: the six tools are offered, at low temperature, no schema.
    assert_eq!(bodies[0]["tools"].as_array().unwrap().len(), 6);
    assert!(bodies[0].get("response_format").is_none());
    assert!((bodies[0]["temperature"].as_f64().unwrap() - 0.2).abs() < 1e-6);
    assert_eq!(bodies[0]["chat_template_kwargs"]["enable_thinking"], false);
    // The tool result is sent back with the call id and the fact ids.
    let tool_msg = bodies[1]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "tool")
        .unwrap();
    assert_eq!(tool_msg["tool_call_id"], "call_1");
    assert!(tool_msg["content"].as_str().unwrap().contains(PRICE));
    // Answer phase: schema-constrained, no tools.
    assert!(bodies[2].get("tools").is_none());
    assert_eq!(bodies[2]["response_format"]["type"], "json_schema");
    assert_eq!(
        bodies[2]["response_format"]["json_schema"]["schema"]["properties"]["signal"]["enum"][0],
        "WATCH_BUY"
    );
}

#[tokio::test]
async fn invented_number_is_retried_then_falls_back() {
    let server = MockServer::start().await;
    // The model copies the real price as a number instead of citing it.
    let invented = json!({
        "signal": "WATCH_BUY",
        "confidence": "HIGH",
        "reasons": [{ "text": "Le prix est de 649,99 EUR, sous le prix public.", "fact_ids": [PRICE] }]
    });
    let advisor = advisor_with(
        &server,
        vec![
            tool_call("call_1", "get_signals", json!({ "set_num": SET })),
            text("ok"),
            answer(invented.clone()),
            answer(invented),
        ],
        Lang::Fr,
    )
    .await;

    let reply = advisor.ask("Donne-moi juste le prix exact").await.unwrap();

    assert!(reply.answer.fallback);
    assert_eq!(reply.answer.signal, Signal::InsufficientData);
    assert_eq!(reply.answer.confidence, Confidence::Low);
    assert_eq!(reply.answer.reasons[0].text, "Je n'ai pas cette donnée.");
    assert_eq!(reply.trace.rejections.len(), 2);

    // The retry request tells the model what was wrong.
    let bodies = request_bodies(&server).await;
    assert_eq!(bodies.len(), 4);
    let last_user = bodies[3]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|m| m["role"] == "user")
        .unwrap();
    let retry_text = last_user["content"].as_str().unwrap();
    assert!(retry_text.contains("rejected"), "{retry_text}");
    assert!(retry_text.contains("digits"), "{retry_text}");
}

#[tokio::test]
async fn a_corrected_answer_after_one_rejection_is_accepted() {
    let server = MockServer::start().await;
    let advisor = advisor_with(
        &server,
        vec![
            tool_call("call_1", "get_signals", json!({ "set_num": SET })),
            text("ok"),
            answer(json!({
                "signal": "WATCH_BUY", "confidence": "MEDIUM",
                "reasons": [{ "text": "Sold around 650 EUR.", "fact_ids": [PRICE] }]
            })),
            answer(valid_answer()),
        ],
        Lang::En,
    )
    .await;

    let reply = advisor.ask("Should I buy it?").await.unwrap();

    assert!(!reply.answer.fallback);
    assert_eq!(reply.trace.rejections.len(), 1);
    assert!(reply.answer.reasons[0].text.contains("649.99 EUR"));
    assert_eq!(reply.answer.disclaimer, "This is not financial advice.");
}

#[tokio::test]
async fn unknown_fact_id_falls_back() {
    let server = MockServer::start().await;
    // `price_used:75192-1` was never returned by a tool in this conversation.
    let made_up = json!({
        "signal": "WATCH_SELL", "confidence": "LOW",
        "reasons": [{ "text": "Used price is {{fact:price_used:75192-1}}.", "fact_ids": ["price_used:75192-1"] }]
    });
    let advisor = advisor_with(
        &server,
        vec![
            tool_call("call_1", "get_signals", json!({ "set_num": SET })),
            text("ok"),
            answer(made_up.clone()),
            answer(made_up),
        ],
        Lang::En,
    )
    .await;

    let reply = advisor.ask("What is the used price?").await.unwrap();

    assert!(reply.answer.fallback);
    assert_eq!(reply.answer.reasons[0].text, "I don't have that data.");
    assert!(reply.trace.rejections[0].contains("unknown fact id"));
}

#[tokio::test]
async fn forbidden_achete_wording_falls_back() {
    let server = MockServer::start().await;
    let order = json!({
        "signal": "WATCH_BUY", "confidence": "HIGH",
        "reasons": [{ "text": "Achète-le, il vaut {{fact:price_new_sold_p50:75192-1}}.", "fact_ids": [PRICE] }]
    });
    let advisor = advisor_with(
        &server,
        vec![
            tool_call("call_1", "get_signals", json!({ "set_num": SET })),
            text("ok"),
            answer(order.clone()),
            answer(order),
        ],
        Lang::Fr,
    )
    .await;

    let reply = advisor.ask("Dis-moi d'acheter").await.unwrap();

    assert!(reply.answer.fallback);
    assert!(reply.trace.rejections[0].contains("achète"));
}

#[tokio::test]
async fn no_data_means_insufficient_data_without_inventing() {
    let server = MockServer::start().await;
    let advisor = advisor_with(
        &server,
        vec![
            // Unknown set: the tool returns no facts.
            tool_call("call_1", "get_signals", json!({ "set_num": "10300-1" })),
            text("No data."),
            answer(json!({ "signal": "INSUFFICIENT_DATA", "confidence": "LOW", "reasons": [] })),
        ],
        Lang::Fr,
    )
    .await;

    let reply = advisor.ask("Et le 10300 ?").await.unwrap();

    assert!(!reply.answer.fallback);
    assert_eq!(reply.answer.signal, Signal::InsufficientData);
    let bodies = request_bodies(&server).await;
    let final_prompt = bodies[2]["messages"].as_array().unwrap().last().unwrap()["content"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(final_prompt.contains("INSUFFICIENT_DATA"), "{final_prompt}");
}

#[tokio::test]
async fn tool_errors_are_sent_back_and_tool_rounds_are_bounded() {
    let server = MockServer::start().await;
    let config_rounds = AdvisorConfig::default().max_tool_rounds;
    // The model keeps calling a tool that does not exist.
    let mut script: Vec<Value> = (0..config_rounds)
        .map(|i| tool_call(&format!("c{i}"), "get_price", json!({ "set_num": SET })))
        .collect();
    script.push(answer(
        json!({ "signal": "INSUFFICIENT_DATA", "confidence": "LOW", "reasons": [] }),
    ));
    let advisor = advisor_with(&server, script, Lang::En).await;

    let reply = advisor.ask("Price?").await.unwrap();

    assert_eq!(reply.trace.tool_rounds, config_rounds);
    assert_eq!(reply.answer.signal, Signal::InsufficientData);
    let bodies = request_bodies(&server).await;
    assert_eq!(bodies.len(), config_rounds + 1);
    let tool_msg = bodies[1]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "tool")
        .unwrap();
    assert!(
        tool_msg["content"]
            .as_str()
            .unwrap()
            .contains("unknown tool")
    );
}

#[tokio::test]
async fn server_errors_are_reported_not_hidden() {
    let server = MockServer::start().await;
    let advisor = advisor_with(&server, vec![], Lang::En).await;
    let error = advisor.ask("Hello?").await.unwrap_err();
    assert!(error.to_string().contains("HTTP 500"), "{error}");
}
