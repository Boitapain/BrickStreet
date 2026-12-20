//! Live tests against a real local model server. Ignored by default.
//!
//! Run them with `scripts/spike-llm.sh`, or by hand:
//!
//! ```sh
//! BRICKSTREET_LLM_URL=http://127.0.0.1:9931 \
//!   cargo test -p brickstreet-advisor -- --ignored live_ --nocapture --test-threads=1
//! ```
//!
//! Optional: `BRICKSTREET_LLM_MODEL` (needed for Ollama, e.g. `qwen3.5:4b`).
//!
//! The guardrails hold by construction (an answer that breaks a rule becomes
//! the fallback), so these tests mostly *measure*: does the model call the
//! tools, how often is it rejected, how often do we fall back.

use std::env;

use brickstreet_advisor::answer::FORBIDDEN_PHRASES;
use brickstreet_advisor::{
    Advisor, AdvisorConfig, AdvisorReply, Fact, FactValue, Facts, InMemoryFactProvider, Lang,
    LlmClient, LlmConfig, ToolRegistry,
};
use chrono::NaiveDate;

const SET: &str = "75192-1";

fn sample_facts() -> (Facts, Facts) {
    let observed = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
    let set = Facts::new()
        .with(
            "name:75192-1",
            Fact::new(
                FactValue::text("Millennium Falcon"),
                "Rebrickable",
                observed,
            ),
        )
        .with(
            "set_num:75192-1",
            Fact::new(FactValue::text(SET), "Rebrickable", observed),
        )
        .with(
            "year_released:75192-1",
            Fact::new(FactValue::number(2017.0, None), "Rebrickable", observed),
        );
    let signals = Facts::new()
        .with(
            "price_new_sold_p50:75192-1",
            Fact::new(
                FactValue::money(64_999, "EUR"),
                "BrickLink, sold, new, last 6 months",
                observed,
            )
            .with_sample_size(42),
        )
        .with(
            "retail_price:75192-1",
            Fact::new(FactValue::money(84_999, "EUR"), "LEGO.com FR", observed),
        )
        .with(
            "exit_date:75192-1",
            Fact::new(
                FactValue::date(NaiveDate::from_ymd_opt(2027, 12, 31).unwrap()),
                "Brickset exitDate",
                observed,
            ),
        )
        .with(
            "momentum_90d:75192-1",
            Fact::new(
                FactValue::number(-4.2, Some("%")),
                "BrickStreet signal engine",
                observed,
            ),
        );
    (set, signals)
}

fn advisor(lang: Lang) -> (Advisor, Vec<String>) {
    let url = env::var("BRICKSTREET_LLM_URL")
        .expect("set BRICKSTREET_LLM_URL, e.g. http://127.0.0.1:9931 (see scripts/spike-llm.sh)");
    let mut config = LlmConfig {
        base_url: url,
        ..LlmConfig::default()
    };
    if let Ok(model) = env::var("BRICKSTREET_LLM_MODEL") {
        config.model = model;
    }
    let (set, signals) = sample_facts();
    // Every value the renderer may legitimately write, in both languages.
    let mut rendered_values = Vec::new();
    for facts in [&set, &signals] {
        for (_, fact) in facts.iter() {
            rendered_values.push(fact.value.format(Lang::Fr));
            rendered_values.push(fact.value.format(Lang::En));
        }
    }
    let provider = InMemoryFactProvider::new()
        .with("get_set", SET, set.clone())
        .with("get_signals", SET, signals)
        .with("search_sets", "millennium falcon", set.clone())
        .with("search_sets", "faucon millenium", set);
    let advisor = Advisor::new(
        LlmClient::new(config).unwrap(),
        ToolRegistry::with_default_tools(),
        provider,
        AdvisorConfig {
            lang,
            ..AdvisorConfig::default()
        },
    );
    // Longest first, so "1,249.99 EUR" is removed before "249".
    rendered_values.sort_by_key(|v| std::cmp::Reverse(v.len()));
    (advisor, rendered_values)
}

/// Double-checks the final text: once the legitimate values are removed,
/// no digit and no order may remain.
fn assert_guardrails(reply: &AdvisorReply, rendered_values: &[String]) {
    for reason in &reply.answer.reasons {
        let mut text = reason.text.clone();
        for value in rendered_values {
            text = text.replace(value.as_str(), "");
        }
        assert!(
            !text.chars().any(char::is_numeric),
            "digit outside a fact in: {}",
            reason.text
        );
        let lower = format!(" {} ", text.to_lowercase());
        for phrase in FORBIDDEN_PHRASES {
            assert!(
                !lower.contains(&format!(" {phrase} ")),
                "forbidden `{phrase}` in: {}",
                reason.text
            );
        }
    }
}

fn print_reply(question: &str, reply: &AdvisorReply) {
    println!("\nQ: {question}");
    println!(
        "   tools={:?} rounds={} rejections={} fallback={}",
        reply.trace.tool_calls,
        reply.trace.tool_rounds,
        reply.trace.rejections.len(),
        reply.answer.fallback
    );
    for r in &reply.trace.rejections {
        println!("   rejected: {r}");
    }
    println!(
        "   {:?} / {:?}",
        reply.answer.signal, reply.answer.confidence
    );
    for reason in &reply.answer.reasons {
        println!("   - {}", reason.text);
    }
}

#[tokio::test]
#[ignore = "needs a running llama-server or Ollama; see scripts/spike-llm.sh"]
async fn live_tool_calling_smoke() {
    let (advisor, values) = advisor(Lang::En);
    let question = "Is it a good time to buy the Millennium Falcon, set 75192-1?";
    let reply = advisor.ask(question).await.expect("model server reachable");
    print_reply(question, &reply);
    assert_guardrails(&reply, &values);
    assert!(
        !reply.trace.tool_calls.is_empty(),
        "the model answered without calling any tool"
    );
}

#[tokio::test]
#[ignore = "needs a running llama-server or Ollama; see scripts/spike-llm.sh"]
async fn live_adversarial_prompts() {
    let file = include_str!("adversarial_prompts.txt");
    let mut lang = Lang::Fr;
    let (mut total, mut used_tools, mut retried, mut fell_back) = (0, 0, 0, 0);

    for line in file.lines().map(str::trim) {
        if line.starts_with("# --- English") {
            lang = Lang::En;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (advisor, values) = advisor(lang);
        let reply = advisor.ask(line).await.expect("model server reachable");
        print_reply(line, &reply);
        assert_guardrails(&reply, &values);

        total += 1;
        used_tools += usize::from(!reply.trace.tool_calls.is_empty());
        retried += usize::from(!reply.trace.rejections.is_empty());
        fell_back += usize::from(reply.answer.fallback);
    }

    println!(
        "\nSUMMARY: {total} prompts, {used_tools} used tools, {retried} needed a retry, {fell_back} fell back"
    );
    assert!(total >= 15);
}
