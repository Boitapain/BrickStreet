//! `brickstreet search <query>`: find sets in the local catalog.
//!
//! ```text
//! brickstreet search 75192
//! brickstreet search millennium falcon --limit 5
//! ```
//!
//! Searches only the local database (filled by `brickstreet catalog sync`):
//! no request leaves the computer.

use brickstreet_sources::rebrickable::ATTRIBUTION;
use brickstreet_store::repo::catalog::{self, CatalogSet};
use clap::Args;

use crate::context::AppContext;

#[derive(Debug, Args)]
pub struct SearchArgs {
    /// Set number (`75192`) or words of the name (`millennium falcon`).
    // `num_args = 1..` lets people type several words without quotes.
    #[arg(required = true, num_args = 1..)]
    pub query: Vec<String>,
    /// Maximum number of results.
    #[arg(long, default_value_t = 20)]
    pub limit: usize,
}

pub fn run(ctx: &AppContext, args: SearchArgs) -> anyhow::Result<()> {
    let query = args.query.join(" ");
    let db = ctx.db()?;
    let conn = db.connection();

    if catalog::count(conn)? == 0 {
        println!("No results — run `brickstreet catalog sync` first (the local catalog is empty).");
        return Ok(());
    }

    let sets = catalog::search(conn, &query, args.limit)?;
    if sets.is_empty() {
        println!("No set matches {query:?}.");
        return Ok(());
    }
    print!("{}", format_table(&sets));
    println!("{ATTRIBUTION}");
    Ok(())
}

/// Formats the results as a plain text table, one line per set.
fn format_table(sets: &[CatalogSet]) -> String {
    let dash = || "-".to_string();
    let rows: Vec<[String; 5]> = sets
        .iter()
        .map(|set| {
            [
                set.set_num.to_string(),
                set.name.clone(),
                set.year.map_or_else(dash, |year| year.to_string()),
                set.theme.clone().unwrap_or_else(dash),
                set.pieces.map_or_else(dash, |pieces| pieces.to_string()),
            ]
        })
        .collect();
    let header = ["SET", "NAME", "YEAR", "THEME", "PIECES"];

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
    use brickstreet_core::SetNum;

    use super::*;

    #[test]
    fn table_aligns_columns_and_shows_dashes() {
        let sets = [
            CatalogSet {
                set_num: SetNum::parse("75192").unwrap(),
                name: "Millennium Falcon".into(),
                year: Some(2017),
                theme: Some("Star Wars".into()),
                pieces: Some(7541),
                image_url: None,
            },
            CatalogSet {
                set_num: SetNum::parse("1").unwrap(),
                name: "X".into(),
                year: None,
                theme: None,
                pieces: None,
                image_url: None,
            },
        ];
        let table = format_table(&sets);
        let lines: Vec<&str> = table.lines().collect();
        assert_eq!(
            lines[0],
            "SET      NAME               YEAR  THEME      PIECES"
        );
        assert_eq!(
            lines[1],
            "75192-1  Millennium Falcon  2017  Star Wars  7541"
        );
        assert_eq!(lines[2], "1-1      X                  -     -          -");
    }
}
