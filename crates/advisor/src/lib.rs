//! Local LLM advisor for BrickStreet.
//!
//! This crate is the "guardrail core" of the advisor described in PRD §6.
//! The big idea: **the language model never writes a number itself.**
//!
//! 1. The model can only learn about the world through *tools*
//!    ([`tools`]): `get_set`, `get_signals`, ... Every tool returns
//!    [`Facts`]: values that carry a source and a date.
//! 2. In its final answer the model writes placeholders such as
//!    `{{fact:price_new_sold_p50:75192-1}}` instead of numbers.
//! 3. Rust checks the answer ([`answer::validate`]) and swaps the
//!    placeholders for the real, formatted values ([`answer::render`]).
//! 4. If the answer breaks a rule, the model gets one retry. If it fails
//!    again, the user sees a fixed "I don't have that data" answer.
//!
//! Module map:
//! - [`llm`]: tiny async client for an OpenAI-compatible
//!   `/v1/chat/completions` endpoint (llama.cpp `llama-server --jinja`, Ollama).
//! - [`facts`]: the [`Fact`] / [`Facts`] types and how values are formatted.
//! - [`tools`]: the [`tools::Tool`] trait, the registry of the six PRD tools and
//!   the [`tools::FactProvider`] trait that will later be backed by the database.
//! - [`answer`]: the answer JSON schema, the validator and the renderer.
//! - [`agent`]: the loop that ties everything together ([`Advisor::ask`]).

pub mod agent;
pub mod answer;
pub mod facts;
pub mod llm;
pub mod tools;

pub use agent::{Advisor, AdvisorConfig, AdvisorError, AdvisorReply, AdvisorTrace};
pub use answer::{Confidence, RenderedAnswer, RenderedReason, Signal, ValidationError};
pub use facts::{Fact, FactValue, Facts, Lang};
pub use llm::{LlmClient, LlmConfig, LlmError};
pub use tools::{FactProvider, InMemoryFactProvider, ProviderError, ToolRegistry};
