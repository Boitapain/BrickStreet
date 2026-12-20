//! The advisor loop: question -> tool calls -> structured answer -> checks.
//!
//! Two phases, because llama.cpp cannot combine tools with a JSON-schema
//! constraint in the same request:
//!
//! 1. **Tool phase** (at most `max_tool_rounds` rounds): the model sees the
//!    question and the tool definitions. Each time it asks for tools, we run
//!    them, keep the returned [`Facts`] and send the results back.
//! 2. **Answer phase**: no tools, `response_format` = the answer schema. The
//!    answer is checked with [`answer::check`]. On failure the model gets the
//!    error and **one** retry; after a second failure the user gets the fixed
//!    [`answer::fallback`] ("I don't have that data").
//!
//! Facts only live for one [`Advisor::ask`] call: the model can cite only
//! what the tools returned *in this conversation*.

use crate::answer::{self, RenderedAnswer};
use crate::facts::{Facts, Lang};
use crate::llm::{ChatMessage, LlmClient, LlmError};
use crate::tools::{FactProvider, ToolRegistry};

/// Settings of the advisor loop.
#[derive(Debug, Clone, Copy)]
pub struct AdvisorConfig {
    /// Language of the reasons shown to the user.
    pub lang: Lang,
    /// Maximum number of tool rounds before we force the final answer.
    /// Small models sometimes loop on tool calls; this bounds the latency.
    pub max_tool_rounds: usize,
}

impl Default for AdvisorConfig {
    fn default() -> Self {
        AdvisorConfig {
            lang: Lang::Fr,
            max_tool_rounds: 4,
        }
    }
}

/// What happened during one question. Useful to measure tool-calling
/// reliability in the live spike, and for a future "why?" panel in the UI.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AdvisorTrace {
    /// Names of the tools called, in order.
    pub tool_calls: Vec<String>,
    /// Number of tool rounds used.
    pub tool_rounds: usize,
    /// Validation errors of rejected answers (0, 1 or 2 entries).
    pub rejections: Vec<String>,
}

/// The answer plus how it was obtained.
#[derive(Debug, Clone, PartialEq)]
pub struct AdvisorReply {
    pub answer: RenderedAnswer,
    pub trace: AdvisorTrace,
}

/// Errors the UI must handle (the model server is down, etc.). A *bad answer*
/// is not an error: it becomes the fallback answer.
#[derive(Debug, thiserror::Error)]
pub enum AdvisorError {
    #[error(transparent)]
    Llm(#[from] LlmError),
}

/// The local advisor.
pub struct Advisor {
    llm: LlmClient,
    tools: ToolRegistry,
    provider: Box<dyn FactProvider>,
    config: AdvisorConfig,
}

impl Advisor {
    pub fn new(
        llm: LlmClient,
        tools: ToolRegistry,
        provider: impl FactProvider + 'static,
        config: AdvisorConfig,
    ) -> Self {
        Advisor {
            llm,
            tools,
            provider: Box::new(provider),
            config,
        }
    }

    /// Answers one user question.
    pub async fn ask(&self, question: &str) -> Result<AdvisorReply, AdvisorError> {
        let lang = self.config.lang;
        let mut trace = AdvisorTrace::default();
        let mut facts = Facts::new();
        let mut messages = vec![
            ChatMessage::system(&system_prompt(lang)),
            ChatMessage::user(question),
        ];

        // Phase 1: let the model gather facts with tools.
        let definitions = self.tools.definitions();
        for round in 0..self.config.max_tool_rounds {
            let reply = self.llm.chat(&messages, &definitions, None).await?;
            if reply.tool_calls.is_empty() {
                // The model has what it needs. Its free text is not shown:
                // only the structured answer of phase 2 is.
                break;
            }
            trace.tool_rounds = round + 1;
            let mut assistant = reply;
            assistant.content = None;
            // Some servers omit call ids; the tool result must refer to one.
            for (i, call) in assistant.tool_calls.iter_mut().enumerate() {
                if call.id.is_empty() {
                    call.id = format!("call_{round}_{i}");
                }
            }
            let calls = assistant.tool_calls.clone();
            messages.push(assistant);

            for call in calls {
                trace.tool_calls.push(call.function.name.clone());
                let content = match self.tools.call(
                    &call.function.name,
                    self.provider.as_ref(),
                    &call.function.arguments,
                ) {
                    Ok(found) => {
                        let json = found.to_tool_json(lang).to_string();
                        facts.merge(found);
                        json
                    }
                    Err(error) => serde_json::json!({ "error": error.to_string() }).to_string(),
                };
                messages.push(ChatMessage::tool_result(&call.id, &content));
            }
        }

        // Phase 2: structured answer, checked, with one retry.
        let format = answer::response_format();
        messages.push(ChatMessage::user(&final_instruction(&facts)));
        for attempt in 0..2 {
            let reply = self.llm.chat(&messages, &[], Some(&format)).await?;
            let raw = reply.content.unwrap_or_default();
            match answer::check(&raw, &facts, lang) {
                Ok(rendered) => {
                    return Ok(AdvisorReply {
                        answer: rendered,
                        trace,
                    });
                }
                Err(error) => {
                    trace.rejections.push(error.to_string());
                    if attempt == 0 {
                        messages.push(ChatMessage::assistant(&raw));
                        messages.push(ChatMessage::user(&retry_instruction(&error, &facts)));
                    }
                }
            }
        }

        Ok(AdvisorReply {
            answer: answer::fallback(lang),
            trace,
        })
    }
}

/// Rules given to the model. Written in English (small models follow English
/// instructions best); the reasons are written in the user's language.
pub fn system_prompt(lang: Lang) -> String {
    format!(
        "You are the BrickStreet advisor for LEGO set collectors and resellers.\n\
         Mandatory rules:\n\
         - Get every piece of data with the tools. Never guess and never use your own knowledge of prices or dates.\n\
         - Never write a digit or a number in your text, not even a set number, a year or a percentage. \
         To mention a value, write the placeholder {{{{fact:FACT_ID}}}} with a fact id returned by a tool, \
         for example: \"The median sold price is {{{{fact:price_new_sold_p50:75192-1}}}}.\" \
         Units and currencies are added automatically: do not write them.\n\
         - You give signals, never orders: WATCH_BUY, NEUTRAL, WATCH_SELL or INSUFFICIENT_DATA. \
         Never tell the user to buy or to sell, never promise a gain.\n\
         - If the tools do not return the data you need, the signal is INSUFFICIENT_DATA.\n\
         - Write the reason texts in {language}.",
        language = lang.name()
    )
}

fn fact_list(facts: &Facts) -> String {
    if facts.is_empty() {
        "none (so the signal must be INSUFFICIENT_DATA, with no reasons)".to_string()
    } else {
        facts.ids().collect::<Vec<_>>().join(", ")
    }
}

fn final_instruction(facts: &Facts) -> String {
    format!(
        "Now write your final answer as JSON following the schema. \
         Each reason cites its facts in fact_ids and uses {{{{fact:FACT_ID}}}} placeholders instead of numbers. \
         Fact ids you may use: {}.",
        fact_list(facts)
    )
}

fn retry_instruction(error: &answer::ValidationError, facts: &Facts) -> String {
    format!(
        "Your answer was rejected: {error}. Write it again, following every rule: \
         no digits outside {{{{fact:FACT_ID}}}} placeholders, no buy or sell orders, \
         only these fact ids: {}.",
        fact_list(facts)
    )
}
