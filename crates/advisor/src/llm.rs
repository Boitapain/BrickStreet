//! Minimal async client for an OpenAI-compatible chat endpoint.
//!
//! Both llama.cpp (`llama-server --jinja`) and Ollama expose
//! `POST /v1/chat/completions` with the OpenAI request/response shape, so one
//! small client covers both (PRD §6 "Runtime").
//!
//! We only implement what the advisor needs: non-streaming chat, function
//! calling (`tools`) and structured output (`response_format` with a JSON
//! schema). Unknown response fields (for example `reasoning_content` sent by
//! llama.cpp for "thinking" models) are ignored by serde.

use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

/// Port used by `llama-server` when none is given (9931 since recent
/// llama.cpp builds; it was 8080 before). The Tauri sidecar will pass an
/// explicit port anyway.
pub const DEFAULT_PORT: u16 = 9931;

/// Settings of the LLM client.
#[derive(Debug, Clone)]
pub struct LlmConfig {
    /// Where the server listens, without the `/v1/...` path.
    /// Always loopback in BrickStreet: user data never leaves the machine.
    pub base_url: String,
    /// Model name. llama-server ignores it (one model per server); Ollama needs it.
    pub model: String,
    /// Low temperature = less creative, more repeatable answers.
    pub temperature: f32,
    /// Local models on small machines can be slow: be generous.
    pub timeout: Duration,
    /// Ask the chat template to turn off "thinking" (Qwen3.5 reasons at
    /// length before answering by default, which is slow and can break JSON).
    /// Sent as `chat_template_kwargs: {"enable_thinking": false}`, which is a
    /// llama.cpp extension. [UNVERIFIED for Ollama: it may ignore it.]
    pub disable_thinking: bool,
}

impl Default for LlmConfig {
    fn default() -> Self {
        LlmConfig {
            base_url: format!("http://127.0.0.1:{DEFAULT_PORT}"),
            model: "qwen3.5-4b".to_string(),
            temperature: 0.2,
            timeout: Duration::from_secs(180),
            disable_thinking: true,
        }
    }
}

/// Who wrote a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

/// One message of the conversation, in the OpenAI format.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    /// Text content. `None` when the assistant only calls tools.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// Tool calls requested by the assistant.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "null_as_empty"
    )]
    pub tool_calls: Vec<ToolCall>,
    /// For `role: tool` messages: which call this is the answer to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

impl ChatMessage {
    pub fn system(content: &str) -> Self {
        Self::text(Role::System, content)
    }

    pub fn user(content: &str) -> Self {
        Self::text(Role::User, content)
    }

    pub fn assistant(content: &str) -> Self {
        Self::text(Role::Assistant, content)
    }

    /// The result of a tool call, sent back to the model.
    pub fn tool_result(tool_call_id: &str, content: &str) -> Self {
        ChatMessage {
            role: Role::Tool,
            content: Some(content.to_string()),
            tool_calls: Vec::new(),
            tool_call_id: Some(tool_call_id.to_string()),
        }
    }

    fn text(role: Role, content: &str) -> Self {
        ChatMessage {
            role,
            content: Some(content.to_string()),
            tool_calls: Vec::new(),
            tool_call_id: None,
        }
    }
}

/// A function call requested by the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    /// Some servers omit the id; we then generate one in the agent.
    #[serde(default)]
    pub id: String,
    #[serde(rename = "type", default = "function_type")]
    pub kind: String,
    pub function: FunctionCall,
}

/// Name and arguments of a function call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FunctionCall {
    pub name: String,
    /// Arguments as a JSON *string* (OpenAI format). Some servers send a JSON
    /// object instead; [`string_or_object`] accepts both.
    #[serde(default, deserialize_with = "string_or_object")]
    pub arguments: String,
}

/// A tool as advertised to the model (OpenAI "function" tool).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolDefinition {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub function: FunctionDefinition,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FunctionDefinition {
    pub name: String,
    pub description: String,
    /// JSON schema of the arguments.
    pub parameters: Value,
}

impl ToolDefinition {
    pub fn function(name: &str, description: &str, parameters: Value) -> Self {
        ToolDefinition {
            kind: "function",
            function: FunctionDefinition {
                name: name.to_string(),
                description: description.to_string(),
                parameters,
            },
        }
    }
}

/// `response_format` asking the server to constrain the output to a JSON schema.
/// llama.cpp turns the schema into a grammar, so the model *cannot* produce
/// anything else (it can still put wrong things inside the strings: that is
/// what the validator is for).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResponseFormat(Value);

impl ResponseFormat {
    pub fn json_schema(name: &str, schema: Value) -> Self {
        ResponseFormat(json!({
            "type": "json_schema",
            "json_schema": { "name": name, "strict": true, "schema": schema }
        }))
    }
}

/// Body of `POST /v1/chat/completions`. Borrowed fields avoid cloning the
/// whole conversation for every request.
#[derive(Debug, Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: &'a [ChatMessage],
    temperature: f32,
    stream: bool,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    tools: &'a [ToolDefinition],
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_choice: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_format: Option<&'a ResponseFormat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    chat_template_kwargs: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct ChatResponse {
    choices: Vec<Choice>,
}

#[derive(Debug, Deserialize)]
struct Choice {
    message: ChatMessage,
}

/// Everything that can go wrong while talking to the server.
#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    #[error("could not reach the local model server: {0}")]
    Http(#[from] reqwest::Error),
    #[error("the model server answered HTTP {status}: {body}")]
    Status { status: u16, body: String },
    #[error("the model server sent an unexpected response: {0}")]
    BadResponse(String),
}

/// Async client for the chat endpoint.
#[derive(Debug, Clone)]
pub struct LlmClient {
    http: reqwest::Client,
    config: LlmConfig,
}

impl LlmClient {
    pub fn new(config: LlmConfig) -> Result<Self, LlmError> {
        let http = reqwest::Client::builder().timeout(config.timeout).build()?;
        Ok(LlmClient { http, config })
    }

    pub fn config(&self) -> &LlmConfig {
        &self.config
    }

    /// Sends the conversation and returns the assistant message.
    ///
    /// - `tools` empty = the model cannot call tools on this turn.
    /// - `response_format` = constrain the output to a JSON schema.
    ///
    /// Do not pass both at once: llama.cpp answers HTTP 400 "Cannot use
    /// response_format or json_schema with tools". The agent therefore uses two phases (tools first,
    /// then a structured final answer).
    pub async fn chat(
        &self,
        messages: &[ChatMessage],
        tools: &[ToolDefinition],
        response_format: Option<&ResponseFormat>,
    ) -> Result<ChatMessage, LlmError> {
        let body = ChatRequest {
            model: &self.config.model,
            messages,
            temperature: self.config.temperature,
            stream: false,
            tools,
            tool_choice: if tools.is_empty() { None } else { Some("auto") },
            response_format,
            chat_template_kwargs: self
                .config
                .disable_thinking
                .then(|| json!({ "enable_thinking": false })),
        };
        let url = format!(
            "{}/v1/chat/completions",
            self.config.base_url.trim_end_matches('/')
        );

        let response = self.http.post(&url).json(&body).send().await?;
        let status = response.status();
        if !status.is_success() {
            let mut body = response.text().await.unwrap_or_default();
            body.truncate(500);
            return Err(LlmError::Status {
                status: status.as_u16(),
                body,
            });
        }
        let parsed: ChatResponse = response
            .json()
            .await
            .map_err(|e| LlmError::BadResponse(e.to_string()))?;
        parsed
            .choices
            .into_iter()
            .next()
            .map(|choice| choice.message)
            .ok_or_else(|| LlmError::BadResponse("no choices in response".to_string()))
    }
}

fn function_type() -> String {
    "function".to_string()
}

/// Accepts `"tool_calls": null` as an empty list.
fn null_as_empty<'de, D>(deserializer: D) -> Result<Vec<ToolCall>, D::Error>
where
    D: Deserializer<'de>,
{
    let calls: Option<Vec<ToolCall>> = Option::deserialize(deserializer)?;
    Ok(calls.unwrap_or_default())
}

/// Accepts tool arguments either as a JSON string (OpenAI) or as an object.
fn string_or_object<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(match value {
        Value::String(s) => s,
        Value::Null => String::new(),
        other => other.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_tool_call_with_string_or_object_arguments() {
        let raw = r#"{"role":"assistant","content":null,"tool_calls":[
            {"id":"a","type":"function","function":{"name":"get_set","arguments":"{\"set_num\":\"10300-1\"}"}},
            {"function":{"name":"get_set","arguments":{"set_num":"10300-1"}}}]}"#;
        let msg: ChatMessage = serde_json::from_str(raw).unwrap();
        assert_eq!(msg.tool_calls.len(), 2);
        assert_eq!(
            msg.tool_calls[0].function.arguments,
            r#"{"set_num":"10300-1"}"#
        );
        assert_eq!(
            msg.tool_calls[1].function.arguments,
            r#"{"set_num":"10300-1"}"#
        );
        assert_eq!(msg.tool_calls[1].kind, "function");
    }

    #[test]
    fn null_tool_calls_and_extra_fields_are_accepted() {
        let raw =
            r#"{"role":"assistant","content":"hi","tool_calls":null,"reasoning_content":"..."}"#;
        let msg: ChatMessage = serde_json::from_str(raw).unwrap();
        assert!(msg.tool_calls.is_empty());
    }
}
