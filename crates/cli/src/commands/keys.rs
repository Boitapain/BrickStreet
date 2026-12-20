//! `brickstreet keys ...`: API keys in the OS keychain.
//!
//! To be written in sprint 1. Rules: the secret value is read from the
//! terminal without echo (`rpassword`) or from stdin, never from a command
//! line argument (it would end up in the shell history); it is never printed
//! back. `list` shows which [`SecretName`]s are set, not their values.

use anyhow::bail;
use brickstreet_store::SecretName;
use clap::Subcommand;

use crate::commands::NOT_IMPLEMENTED;
use crate::context::AppContext;

#[derive(Debug, Subcommand)]
pub enum KeysCommand {
    /// Store an API key or token (asked interactively, never echoed).
    Set {
        /// Entry name, e.g. `brickset_api_key` (see `brickstreet keys list`).
        name: SecretName,
    },
    /// Show which keys are set (never their values).
    List,
    /// Delete a key from the keychain.
    Remove {
        /// Entry name, e.g. `brickset_api_key`.
        name: SecretName,
    },
}

pub fn run(ctx: &AppContext, command: KeysCommand) -> anyhow::Result<()> {
    let _ = ctx;
    match command {
        KeysCommand::Set { name } | KeysCommand::Remove { name } => {
            let _ = name;
            bail!(NOT_IMPLEMENTED)
        }
        KeysCommand::List => bail!(NOT_IMPLEMENTED),
    }
}
