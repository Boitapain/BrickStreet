//! `brickstreet keys ...`: API keys in the OS keychain.
//!
//! Rules, because these values are the user's credentials:
//!
//! - The value is **never a command-line argument**: it would end up in the
//!   shell history and in the process list. It is typed at a hidden prompt
//!   (`rpassword`), or read from standard input when that is not a terminal
//!   (scripts and tests: `printf '%s' "$KEY" | brickstreet keys set ...`).
//! - The value is **never printed back**, not even partially masked: `list`
//!   only says whether each entry is configured.
//! - Only the names of [`SecretName`] are accepted. The internal database key
//!   is not one of them, so it cannot be overwritten by mistake (that would
//!   make the database unreadable).

use std::env;
use std::io::{self, BufRead, IsTerminal};

use anyhow::{Context, bail};
use brickstreet_store::SecretName;
use clap::Subcommand;
use zeroize::Zeroizing;

use crate::context::{AppContext, SECRET_STORE_ENV};

#[derive(Debug, Subcommand)]
pub enum KeysCommand {
    /// Store an API key or token (typed at a hidden prompt, never echoed).
    ///
    /// When standard input is not a terminal, the value is read from its
    /// first line instead (for scripts).
    Set {
        /// Entry name, e.g. `brickset_api_key` (see `brickstreet keys list`).
        name: SecretName,
    },
    /// Show which keys are configured (never their values).
    List,
    /// Delete a key from the keychain.
    Remove {
        /// Entry name, e.g. `brickset_api_key`.
        name: SecretName,
    },
}

pub fn run(ctx: &AppContext, command: KeysCommand) -> anyhow::Result<()> {
    match command {
        KeysCommand::Set { name } => set(ctx, name),
        KeysCommand::List => list(ctx),
        KeysCommand::Remove { name } => remove(ctx, name),
    }
}

fn set(ctx: &AppContext, name: SecretName) -> anyhow::Result<()> {
    let raw = read_raw_value(name)?;
    save(ctx, name, &raw)?;
    println!("Saved {} in {}.", name.label(), store_name());
    Ok(())
}

/// Stores `raw` (trimmed) as the value of `name`.
///
/// Surrounding spaces and newlines are removed (a copy-paste often brings
/// one along); an empty value is refused. Public so tests can call it
/// without a terminal.
pub fn save(ctx: &AppContext, name: SecretName, raw: &str) -> anyhow::Result<()> {
    let value = raw.trim();
    if value.is_empty() {
        bail!("the {} is empty; nothing was saved", name.label());
    }
    ctx.secrets()
        .set(name.as_str(), value)
        .with_context(|| format!("cannot save the {}", name.label()))
}

/// Reads the value of `name` from a hidden prompt, or from stdin when it is
/// not a terminal (one line).
///
/// The text is wrapped in [`Zeroizing`] so it is wiped from memory when it
/// is dropped.
fn read_raw_value(name: SecretName) -> anyhow::Result<Zeroizing<String>> {
    if io::stdin().is_terminal() {
        // rpassword turns echo off on the terminal while the user types.
        let prompt = format!("{} (input hidden): ", name.label());
        let typed = rpassword::prompt_password(prompt).context("cannot read from the terminal")?;
        Ok(Zeroizing::new(typed))
    } else {
        let mut line = Zeroizing::new(String::new());
        io::stdin()
            .lock()
            .read_line(&mut line)
            .context("cannot read the value from standard input")?;
        Ok(line)
    }
}

fn list(ctx: &AppContext) -> anyhow::Result<()> {
    print!("{}", list_text(ctx)?);
    Ok(())
}

/// The table printed by `keys list`: name, label, source and status of each
/// entry. It is built from [`key_statuses`], which never returns a value,
/// so no secret can end up in it.
pub fn list_text(ctx: &AppContext) -> anyhow::Result<String> {
    let statuses = key_statuses(ctx)?;
    let configured = statuses.iter().filter(|(_, is_set)| *is_set).count();

    let mut text = format!("{:<27} {:<27} {:<12} STATUS\n", "NAME", "LABEL", "SOURCE");
    for (name, is_set) in &statuses {
        text.push_str(&format!(
            "{:<27} {:<27} {:<12} {}\n",
            name.as_str(),
            name.label(),
            name.source().label(),
            if *is_set { "configured" } else { "missing" }
        ));
    }
    text.push_str(&format!(
        "\n{configured}/{} keys configured in {}.\n",
        statuses.len(),
        store_name()
    ));
    if configured < statuses.len() {
        text.push_str("Add one with: brickstreet keys set <NAME>\n");
    }
    Ok(text)
}

/// Whether each [`SecretName`] has a value in the secret store.
///
/// Shared with `brickstreet status`. The value itself is dropped (and wiped)
/// right away: only "is it there?" leaves this function.
pub fn key_statuses(ctx: &AppContext) -> anyhow::Result<Vec<(SecretName, bool)>> {
    SecretName::all()
        .iter()
        .map(|&name| {
            let is_set = ctx
                .secrets()
                .get(name.as_str())
                .with_context(|| format!("cannot read the {}", name.label()))?
                .is_some();
            Ok((name, is_set))
        })
        .collect()
}

fn remove(ctx: &AppContext, name: SecretName) -> anyhow::Result<()> {
    if delete(ctx, name)? {
        println!("Removed {} from {}.", name.label(), store_name());
    } else {
        // Not an error: the end result is what the user asked for.
        println!("The {} was not set; nothing to remove.", name.label());
    }
    Ok(())
}

/// Deletes `name`. Returns `false` if it was not set (nothing to do).
pub fn delete(ctx: &AppContext, name: SecretName) -> anyhow::Result<bool> {
    let was_set = ctx
        .secrets()
        .get(name.as_str())
        .with_context(|| format!("cannot read the {}", name.label()))?
        .is_some();
    if was_set {
        ctx.secrets()
            .delete(name.as_str())
            .with_context(|| format!("cannot remove the {}", name.label()))?;
    }
    Ok(was_set)
}

/// Where secrets go, in words: "the system keychain" or "memory (test mode)".
///
/// `AppContext` does not say which store it holds, so this reads the same
/// environment variable that chose it (see `context.rs`).
pub fn store_name() -> &'static str {
    match env::var(SECRET_STORE_ENV).as_deref().map(str::trim) {
        Ok("memory") => "memory (test mode)",
        _ => "the system keychain",
    }
}
