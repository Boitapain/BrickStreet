//! `brickstreet watch ...`: the watchlist, with optional price targets.
//!
//! ```text
//! brickstreet watch add 75192 --below 650 --currency EUR
//! brickstreet watch list
//! brickstreet watch remove 75192
//! ```

use anyhow::{Context, bail};
use brickstreet_core::{CurrencyCode, Money, SetNum};
use brickstreet_store::repo::watchlist::{self, AddOutcome, WatchEntry};
use clap::{Args, Subcommand};
use jiff::tz::Offset;

use crate::context::AppContext;

#[derive(Debug, Subcommand)]
pub enum WatchCommand {
    /// Watch a set (or change its targets if it is already watched).
    Add(AddArgs),
    /// Show the watched sets and their targets.
    List,
    /// Stop watching a set.
    Remove {
        /// Set number, e.g. `75192` or `75192-1`.
        set: SetNum,
    },
}

#[derive(Debug, Args)]
pub struct AddArgs {
    /// Set number, e.g. `75192` or `75192-1`.
    pub set: SetNum,
    /// Alert when the price goes below this amount, e.g. `650` or `649.99`.
    #[arg(long, value_name = "AMOUNT")]
    pub below: Option<String>,
    /// Alert when the price goes above this amount.
    #[arg(long, value_name = "AMOUNT")]
    pub above: Option<String>,
    /// Currency of the targets (ISO 4217 code).
    #[arg(long, default_value = "EUR")]
    pub currency: CurrencyCode,
}

pub fn run(ctx: &AppContext, command: WatchCommand) -> anyhow::Result<()> {
    match command {
        WatchCommand::Add(args) => add(ctx, args),
        WatchCommand::List => list(ctx),
        WatchCommand::Remove { set } => remove(ctx, &set),
    }
}

fn add(ctx: &AppContext, args: AddArgs) -> anyhow::Result<()> {
    // Parse the amounts before opening the database: a typo fails fast.
    let below = parse_amount(args.below.as_deref(), args.currency, "--below")?;
    let above = parse_amount(args.above.as_deref(), args.currency, "--above")?;

    let db = ctx.db()?;
    let outcome = watchlist::add(db.connection(), &args.set, args.currency, below, above)?;
    let verb = match outcome {
        AddOutcome::Added => "Now watching",
        AddOutcome::Updated => "Updated",
    };
    println!("{verb} {}{}", args.set, describe_targets(below, above));
    Ok(())
}

fn list(ctx: &AppContext) -> anyhow::Result<()> {
    let db = ctx.db()?;
    let entries = watchlist::list(db.connection())?;
    if entries.is_empty() {
        println!("No watched sets. Add one with `brickstreet watch add <set>`.");
        return Ok(());
    }
    print!("{}", format_table(&entries));
    Ok(())
}

fn remove(ctx: &AppContext, set: &SetNum) -> anyhow::Result<()> {
    let db = ctx.db()?;
    if !watchlist::remove(db.connection(), set)? {
        bail!("{set} is not in the watchlist");
    }
    println!("Stopped watching {set}");
    Ok(())
}

/// Parses an optional amount typed by the user. A decimal comma is accepted
/// (`649,99`), since French users type it that way.
fn parse_amount(
    text: Option<&str>,
    currency: CurrencyCode,
    flag: &str,
) -> anyhow::Result<Option<Money>> {
    let Some(text) = text else {
        return Ok(None);
    };
    let money = Money::parse_decimal(&text.replace(',', "."), currency)
        .with_context(|| format!("{flag}: expected an amount like 650 or 649.99, got {text:?}"))?;
    Ok(Some(money))
}

/// `" (below 650.00 EUR, above 900.00 EUR)"`, or nothing without targets.
fn describe_targets(below: Option<Money>, above: Option<Money>) -> String {
    let mut parts = Vec::new();
    if let Some(below) = below {
        parts.push(format!("below {below}"));
    }
    if let Some(above) = above {
        parts.push(format!("above {above}"));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" (alert {})", parts.join(", "))
    }
}

/// Formats the watchlist as a plain text table, one line per set.
fn format_table(entries: &[WatchEntry]) -> String {
    let rows: Vec<[String; 5]> = entries
        .iter()
        .map(|entry| {
            let target = |money: Option<Money>| money.map_or("-".to_string(), |m| m.to_string());
            [
                entry.set_num.to_string(),
                entry.set_name.clone(),
                target(entry.target_low),
                target(entry.target_high),
                Offset::UTC.to_datetime(entry.created_at).date().to_string(),
            ]
        })
        .collect();
    let header = ["SET", "NAME", "BELOW", "ABOVE", "SINCE"];

    // Each column is as wide as its longest cell.
    let mut widths = header.map(|title| title.chars().count());
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }

    let mut out = String::new();
    let mut push_line = |cells: [&str; 5]| {
        let line: Vec<String> = cells
            .iter()
            .zip(widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect();
        out.push_str(line.join("  ").trim_end());
        out.push('\n');
    };
    push_line(header);
    for row in &rows {
        push_line(row.each_ref().map(String::as_str));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_accept_a_decimal_comma() {
        let eur = CurrencyCode::EUR;
        assert_eq!(
            parse_amount(Some("649,99"), eur, "--below").unwrap(),
            Some(Money::new(64_999, eur))
        );
        assert_eq!(parse_amount(None, eur, "--below").unwrap(), None);
        assert!(parse_amount(Some("cheap"), eur, "--below").is_err());
    }

    #[test]
    fn table_aligns_columns() {
        let entry = WatchEntry {
            set_num: SetNum::parse("75192").unwrap(),
            set_name: "Millennium Falcon".into(),
            currency: CurrencyCode::EUR,
            target_low: Some(Money::new(65_000, CurrencyCode::EUR)),
            target_high: None,
            created_at: "2026-12-20T08:30:00Z".parse().unwrap(),
        };
        let table = format_table(&[entry]);
        let lines: Vec<&str> = table.lines().collect();
        assert_eq!(
            lines[0],
            "SET      NAME               BELOW       ABOVE  SINCE"
        );
        assert_eq!(
            lines[1],
            "75192-1  Millennium Falcon  650.00 EUR  -      2026-12-20"
        );
    }
}
