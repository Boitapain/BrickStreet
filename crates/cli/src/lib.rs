//! The `brickstreet` command, as a library.
//!
//! `main.rs` only parses the command line and dispatches. Everything else
//! lives here, so integration tests and other crates can reuse it, and so
//! helpers that are not used yet (by commands still to be written) are not
//! reported as dead code.
//!
//! - [`context`]: [`AppContext`] (data folder, secret store, database).
//! - [`commands`]: one module per subcommand, each with a `run` function.
//! - [`prompt`]: yes/no questions in the terminal.

pub mod commands;
pub mod context;
pub mod prompt;

pub use context::AppContext;
