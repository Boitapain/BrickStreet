//! The tools the model may call, and where their data comes from.
//!
//! PRD §6 point 1: data reaches the model *only* through tools. Each tool:
//! - describes itself to the model (name, description, JSON schema of its
//!   arguments) so the server can offer it via function calling;
//! - parses the arguments the model sent;
//! - asks a [`FactProvider`] for the data and returns [`Facts`].
//!
//! The [`FactProvider`] trait is the seam with the rest of the app: in phase 0
//! it is backed by [`InMemoryFactProvider`] (a fake), later by the SQLite store.
//! Tools are synchronous on purpose: database lookups are synchronous anyway
//! and plain trait objects (`Box<dyn Tool>`) stay simple.

use std::collections::HashMap;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::facts::Facts;
use crate::llm::ToolDefinition;

/// Error returned by a [`FactProvider`] (database down, corrupted row...).
#[derive(Debug, Clone, thiserror::Error)]
#[error("data provider error: {0}")]
pub struct ProviderError(pub String);

/// Sealed-or-new condition of a set, as used by the price history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Condition {
    #[default]
    New,
    Used,
}

/// Source of facts for the tools.
///
/// Every method returns [`Facts`]; an empty `Facts` means "no data", which
/// the model is told to treat as INSUFFICIENT_DATA. Fact ids must be stable
/// and should embed the set number, e.g. `price_new_sold_p50:75192-1`.
pub trait FactProvider: Send + Sync {
    /// Catalogue data of one set: name, theme, year, retail price, exit date...
    fn get_set(&self, set_num: &str) -> Result<Facts, ProviderError>;
    /// Signal engine output (PRD §5): gap to retail, retirement proximity, momentum...
    fn get_signals(&self, set_num: &str) -> Result<Facts, ProviderError>;
    /// Summary of the sold-price history over the last `months` months.
    fn get_price_history(
        &self,
        set_num: &str,
        condition: Condition,
        months: u32,
    ) -> Result<Facts, ProviderError>;
    /// What the user owns of this set: quantity, cost basis, unrealised gain.
    fn get_position(&self, set_num: &str) -> Result<Facts, ProviderError>;
    /// Sets expected to retire within `within_months` months.
    fn list_retiring(&self, within_months: u32) -> Result<Facts, ProviderError>;
    /// Sets whose name or number matches `query`.
    fn search_sets(&self, query: &str, limit: u32) -> Result<Facts, ProviderError>;
}

/// Error while running a tool. It is sent back to the model as the tool
/// result, so it can fix its call (e.g. a missing argument).
#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("unknown tool `{0}`")]
    UnknownTool(String),
    #[error("invalid arguments for `{tool}`: {message}")]
    InvalidArguments { tool: String, message: String },
    #[error(transparent)]
    Provider(#[from] ProviderError),
}

/// A function the model can call.
pub trait Tool: Send + Sync {
    /// Name used by the model in its tool call.
    fn name(&self) -> &'static str;
    /// One sentence telling the model when to use the tool.
    fn description(&self) -> &'static str;
    /// JSON schema of the arguments.
    fn parameters(&self) -> Value;
    /// Runs the tool. `arguments` is the raw JSON string sent by the model.
    fn call(&self, provider: &dyn FactProvider, arguments: &str) -> Result<Facts, ToolError>;
}

/// All the tools offered to the model.
pub struct ToolRegistry {
    tools: Vec<Box<dyn Tool>>,
}

impl ToolRegistry {
    /// An empty registry (use [`ToolRegistry::register`] to fill it).
    pub fn empty() -> Self {
        ToolRegistry { tools: Vec::new() }
    }

    /// The six tools listed in PRD §6.
    pub fn with_default_tools() -> Self {
        let mut registry = ToolRegistry::empty();
        registry.register(Box::new(GetSet));
        registry.register(Box::new(GetSignals));
        registry.register(Box::new(GetPriceHistory));
        registry.register(Box::new(GetPosition));
        registry.register(Box::new(ListRetiring));
        registry.register(Box::new(SearchSets));
        registry
    }

    pub fn register(&mut self, tool: Box<dyn Tool>) {
        self.tools.push(tool);
    }

    pub fn names(&self) -> Vec<&'static str> {
        self.tools.iter().map(|t| t.name()).collect()
    }

    /// Definitions sent to the model in the `tools` field of the request.
    pub fn definitions(&self) -> Vec<ToolDefinition> {
        self.tools
            .iter()
            .map(|t| ToolDefinition::function(t.name(), t.description(), t.parameters()))
            .collect()
    }

    /// Finds the tool by name and runs it.
    pub fn call(
        &self,
        name: &str,
        provider: &dyn FactProvider,
        arguments: &str,
    ) -> Result<Facts, ToolError> {
        let tool = self
            .tools
            .iter()
            .find(|t| t.name() == name)
            .ok_or_else(|| ToolError::UnknownTool(name.to_string()))?;
        tool.call(provider, arguments)
    }
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::with_default_tools()
    }
}

/// Parses the model's JSON arguments into a typed struct.
/// An empty string is treated as `{}` (some models send nothing for "no arguments").
fn parse_args<T: DeserializeOwned>(tool: &str, arguments: &str) -> Result<T, ToolError> {
    let raw = if arguments.trim().is_empty() {
        "{}"
    } else {
        arguments
    };
    serde_json::from_str(raw).map_err(|e| ToolError::InvalidArguments {
        tool: tool.to_string(),
        message: e.to_string(),
    })
}

/// Rejects empty or absurdly long set numbers before they reach the database.
fn check_set_num(tool: &str, set_num: &str) -> Result<(), ToolError> {
    let ok = !set_num.trim().is_empty()
        && set_num.len() <= 32
        && set_num
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(ToolError::InvalidArguments {
            tool: tool.to_string(),
            message: format!("`{set_num}` is not a valid set number (example: 75192-1)"),
        })
    }
}

fn set_num_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "set_num": { "type": "string", "description": "LEGO set number with variant, e.g. 75192-1" }
        },
        "required": ["set_num"]
    })
}

#[derive(Deserialize)]
struct SetNumArgs {
    set_num: String,
}

/// `get_set`: catalogue facts about one set.
pub struct GetSet;

impl Tool for GetSet {
    fn name(&self) -> &'static str {
        "get_set"
    }
    fn description(&self) -> &'static str {
        "Catalogue facts about one LEGO set: name, theme, release year, retail price, exit date."
    }
    fn parameters(&self) -> Value {
        set_num_schema()
    }
    fn call(&self, provider: &dyn FactProvider, arguments: &str) -> Result<Facts, ToolError> {
        let args: SetNumArgs = parse_args(self.name(), arguments)?;
        check_set_num(self.name(), &args.set_num)?;
        Ok(provider.get_set(&args.set_num)?)
    }
}

/// `get_signals`: output of the signal engine for one set.
pub struct GetSignals;

impl Tool for GetSignals {
    fn name(&self) -> &'static str {
        "get_signals"
    }
    fn description(&self) -> &'static str {
        "Market signals for one set: gap to retail price, retirement proximity, price momentum, liquidity, seller pressure, demand, drawdown from peak."
    }
    fn parameters(&self) -> Value {
        set_num_schema()
    }
    fn call(&self, provider: &dyn FactProvider, arguments: &str) -> Result<Facts, ToolError> {
        let args: SetNumArgs = parse_args(self.name(), arguments)?;
        check_set_num(self.name(), &args.set_num)?;
        Ok(provider.get_signals(&args.set_num)?)
    }
}

/// `get_price_history`: summary of sold prices over a period.
pub struct GetPriceHistory;

#[derive(Deserialize)]
struct PriceHistoryArgs {
    set_num: String,
    #[serde(default)]
    condition: Condition,
    #[serde(default = "default_months")]
    months: u32,
}

fn default_months() -> u32 {
    12
}

impl Tool for GetPriceHistory {
    fn name(&self) -> &'static str {
        "get_price_history"
    }
    fn description(&self) -> &'static str {
        "Summary of actual sold prices (not asking prices) for one set over the last months: median, first and last value, number of sales."
    }
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "set_num": { "type": "string", "description": "LEGO set number with variant, e.g. 75192-1" },
                "condition": { "type": "string", "enum": ["new", "used"], "description": "Sealed new or used. Default: new." },
                "months": { "type": "integer", "minimum": 1, "maximum": 60, "description": "How many months back. Default: 12." }
            },
            "required": ["set_num"]
        })
    }
    fn call(&self, provider: &dyn FactProvider, arguments: &str) -> Result<Facts, ToolError> {
        let args: PriceHistoryArgs = parse_args(self.name(), arguments)?;
        check_set_num(self.name(), &args.set_num)?;
        let months = args.months.clamp(1, 60);
        Ok(provider.get_price_history(&args.set_num, args.condition, months)?)
    }
}

/// `get_position`: what the user owns of a set.
pub struct GetPosition;

impl Tool for GetPosition {
    fn name(&self) -> &'static str {
        "get_position"
    }
    fn description(&self) -> &'static str {
        "The user's own position on one set: quantity owned, average cost, current value estimate, unrealised gain."
    }
    fn parameters(&self) -> Value {
        set_num_schema()
    }
    fn call(&self, provider: &dyn FactProvider, arguments: &str) -> Result<Facts, ToolError> {
        let args: SetNumArgs = parse_args(self.name(), arguments)?;
        check_set_num(self.name(), &args.set_num)?;
        Ok(provider.get_position(&args.set_num)?)
    }
}

/// `list_retiring`: sets expected to retire soon.
pub struct ListRetiring;

#[derive(Deserialize)]
struct ListRetiringArgs {
    #[serde(default = "default_retiring_months")]
    within_months: u32,
}

fn default_retiring_months() -> u32 {
    6
}

impl Tool for ListRetiring {
    fn name(&self) -> &'static str {
        "list_retiring"
    }
    fn description(&self) -> &'static str {
        "Sets expected to retire soon, with the retirement date and whether it is official (Brickset) or a BrickStreet estimate."
    }
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "within_months": { "type": "integer", "minimum": 1, "maximum": 24, "description": "Horizon in months. Default: 6." }
            }
        })
    }
    fn call(&self, provider: &dyn FactProvider, arguments: &str) -> Result<Facts, ToolError> {
        let args: ListRetiringArgs = parse_args(self.name(), arguments)?;
        Ok(provider.list_retiring(args.within_months.clamp(1, 24))?)
    }
}

/// `search_sets`: find a set by name or number.
pub struct SearchSets;

#[derive(Deserialize)]
struct SearchArgs {
    query: String,
    #[serde(default = "default_limit")]
    limit: u32,
}

fn default_limit() -> u32 {
    5
}

impl Tool for SearchSets {
    fn name(&self) -> &'static str {
        "search_sets"
    }
    fn description(&self) -> &'static str {
        "Find LEGO sets by name or number. Use it first when the user names a set without its number."
    }
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "query": { "type": "string", "description": "Words of the set name, or a set number." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 20, "description": "Maximum results. Default: 5." }
            },
            "required": ["query"]
        })
    }
    fn call(&self, provider: &dyn FactProvider, arguments: &str) -> Result<Facts, ToolError> {
        let args: SearchArgs = parse_args(self.name(), arguments)?;
        let query = args.query.trim();
        if query.is_empty() || query.chars().count() > 100 {
            return Err(ToolError::InvalidArguments {
                tool: self.name().to_string(),
                message: "query must be between 1 and 100 characters".to_string(),
            });
        }
        Ok(provider.search_sets(query, args.limit.clamp(1, 20))?)
    }
}

/// In-memory [`FactProvider`] for tests, demos and the live spike.
///
/// Facts are stored per tool name and key (the set number, or the lowercase
/// search query; `list_retiring` uses the empty key). It deliberately ignores
/// `condition`, `months`, `within_months` and `limit`.
#[derive(Debug, Clone, Default)]
pub struct InMemoryFactProvider {
    data: HashMap<(String, String), Facts>,
}

impl InMemoryFactProvider {
    pub fn new() -> Self {
        Self::default()
    }

    /// Stores the facts that `tool` returns for `key`.
    pub fn insert(&mut self, tool: &str, key: &str, facts: Facts) {
        self.data
            .insert((tool.to_string(), key.to_lowercase()), facts);
    }

    /// Builder-style variant of [`InMemoryFactProvider::insert`].
    pub fn with(mut self, tool: &str, key: &str, facts: Facts) -> Self {
        self.insert(tool, key, facts);
        self
    }

    fn lookup(&self, tool: &str, key: &str) -> Facts {
        self.data
            .get(&(tool.to_string(), key.to_lowercase()))
            .cloned()
            .unwrap_or_default()
    }
}

impl FactProvider for InMemoryFactProvider {
    fn get_set(&self, set_num: &str) -> Result<Facts, ProviderError> {
        Ok(self.lookup("get_set", set_num))
    }
    fn get_signals(&self, set_num: &str) -> Result<Facts, ProviderError> {
        Ok(self.lookup("get_signals", set_num))
    }
    fn get_price_history(
        &self,
        set_num: &str,
        _condition: Condition,
        _months: u32,
    ) -> Result<Facts, ProviderError> {
        Ok(self.lookup("get_price_history", set_num))
    }
    fn get_position(&self, set_num: &str) -> Result<Facts, ProviderError> {
        Ok(self.lookup("get_position", set_num))
    }
    fn list_retiring(&self, _within_months: u32) -> Result<Facts, ProviderError> {
        Ok(self.lookup("list_retiring", ""))
    }
    fn search_sets(&self, query: &str, _limit: u32) -> Result<Facts, ProviderError> {
        Ok(self.lookup("search_sets", query.trim()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::{Fact, FactValue};
    use chrono::NaiveDate;

    fn provider() -> InMemoryFactProvider {
        let day = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        InMemoryFactProvider::new().with(
            "get_set",
            "75192-1",
            Facts::new().with(
                "name:75192-1",
                Fact::new(FactValue::text("Millennium Falcon"), "Rebrickable", day),
            ),
        )
    }

    #[test]
    fn registry_exposes_the_six_prd_tools() {
        let registry = ToolRegistry::with_default_tools();
        assert_eq!(
            registry.names(),
            [
                "get_set",
                "get_signals",
                "get_price_history",
                "get_position",
                "list_retiring",
                "search_sets"
            ]
        );
        let defs = serde_json::to_value(registry.definitions()).unwrap();
        assert_eq!(defs[0]["type"], "function");
        assert_eq!(defs[0]["function"]["parameters"]["required"][0], "set_num");
    }

    #[test]
    fn tool_call_returns_provider_facts() {
        let registry = ToolRegistry::with_default_tools();
        let facts = registry
            .call("get_set", &provider(), r#"{"set_num":"75192-1"}"#)
            .unwrap();
        assert!(facts.contains("name:75192-1"));
    }

    #[test]
    fn bad_calls_are_reported_not_panicking() {
        let registry = ToolRegistry::with_default_tools();
        let p = provider();
        assert!(matches!(
            registry.call("get_price", &p, "{}"),
            Err(ToolError::UnknownTool(_))
        ));
        assert!(matches!(
            registry.call("get_set", &p, "{}"),
            Err(ToolError::InvalidArguments { .. })
        ));
        assert!(matches!(
            registry.call("get_set", &p, r#"{"set_num":"'; DROP TABLE sets"}"#),
            Err(ToolError::InvalidArguments { .. })
        ));
        // Unknown set: no error, just no facts.
        assert!(
            registry
                .call("get_set", &p, r#"{"set_num":"10300-1"}"#)
                .unwrap()
                .is_empty()
        );
    }
}
