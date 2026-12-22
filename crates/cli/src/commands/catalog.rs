//! `brickstreet catalog sync`: download the Rebrickable catalog into the database.
//!
//! ```text
//! brickstreet catalog sync           # at most once a day
//! brickstreet catalog sync --force   # download now, whatever the date
//! ```
//!
//! Steps of a sync:
//!
//! 1. If the last successful sync is less than a day old, stop (unless
//!    `--force`): Rebrickable asks for at most one download a day.
//! 2. Record a `running` row in `collection_runs`.
//! 3. Download `sets.csv.gz` (with `If-Modified-Since` = last sync, so an
//!    unchanged file costs a tiny `304` answer) and `themes.csv.gz`.
//! 4. Turn theme ids into readable paths (`Star Wars > Ultimate Collector
//!    Series`) and upsert every set in one transaction.
//! 5. Write the requests to the network journal, close the run as `ok` or
//!    `failed`, print the numbers and the Rebrickable attribution.
//!
//! # Environment variable
//!
//! `BRICKSTREET_REBRICKABLE_CDN` replaces the download folder
//! (default [`REBRICKABLE_CDN_URL`]). **Tests only**: they point it at a local
//! fake server so they never touch the network.

use std::collections::HashMap;
use std::env;
use std::sync::Arc;

use anyhow::{Context, bail};
use brickstreet_core::SetNum;
use brickstreet_sources::rebrickable::{
    ATTRIBUTION, CatalogDownload, CatalogDownloader, CatalogDump, REBRICKABLE_CDN_URL, ThemeRow,
};
use brickstreet_sources::{HttpContext, InMemoryObserver, NetworkEvent};
use brickstreet_store::repo::catalog::{self, CatalogSet, SyncOutcome, UpsertStats};
use brickstreet_store::rusqlite::{Connection, params};
use clap::Subcommand;
use jiff::{SignedDuration, Timestamp};

use crate::context::{AppContext, block_on};

/// Overrides the folder the dumps are downloaded from (tests only).
pub const CDN_ENV: &str = "BRICKSTREET_REBRICKABLE_CDN";

/// Minimum time between two downloads (Rebrickable: at most once a day).
const SYNC_INTERVAL: SignedDuration = SignedDuration::from_hours(24);

/// Theme trees are a few levels deep. The limit only protects us from a
/// loop in a broken file (a theme that is its own grand-parent).
const MAX_THEME_DEPTH: usize = 10;

#[derive(Debug, Subcommand)]
pub enum CatalogCommand {
    /// Download the Rebrickable catalog (at most once a day) and update the local sets.
    Sync {
        /// Download even if the catalog was synced less than a day ago.
        #[arg(long)]
        force: bool,
    },
    /// List the top-level themes, with how many sets each has and how many you watch.
    Themes {
        /// List the sub-themes instead ("Icons > Botanical Collection"...).
        #[arg(long)]
        sub: bool,
    },
}

pub fn run(ctx: &AppContext, command: CatalogCommand) -> anyhow::Result<()> {
    match command {
        CatalogCommand::Sync { force } => sync(ctx, force),
        CatalogCommand::Themes { sub } => themes(ctx, sub),
    }
}

fn themes(ctx: &AppContext, sub: bool) -> anyhow::Result<()> {
    let db = ctx.db()?;
    let themes = if sub {
        brickstreet_store::repo::browse::sub_themes(db.connection())?
    } else {
        brickstreet_store::repo::browse::themes(db.connection())?
    };
    if themes.is_empty() {
        println!("The catalog is empty. Run `brickstreet catalog sync` first.");
        return Ok(());
    }
    let width = themes
        .iter()
        .map(|t| t.theme.chars().count())
        .max()
        .unwrap_or(5)
        .max(5);
    println!(
        "{:<width$}  {:>6}  {:>7}  YEARS",
        "THEME", "SETS", "WATCHED"
    );
    for t in &themes {
        let years = match (t.first_year, t.last_year) {
            (Some(a), Some(b)) => format!("{a}-{b}"),
            _ => "-".to_string(),
        };
        println!(
            "{:<width$}  {:>6}  {:>7}  {years}",
            t.theme, t.sets, t.watched
        );
    }
    println!(
        "\nFollow a whole theme with: brickstreet watch many --theme \"<THEME>\" --from <YEAR>"
    );
    Ok(())
}

/// What a sync did, for the summary printed at the end.
enum SyncReport {
    /// The server said the sets file has not changed.
    NotModified,
    /// The files were downloaded and saved.
    Saved {
        stats: UpsertStats,
        /// Rows that could not be read or have an invalid set number.
        skipped: u64,
    },
}

fn sync(ctx: &AppContext, force: bool) -> anyhow::Result<()> {
    let db = ctx.db()?;
    let conn = db.connection();
    let sets_before = catalog::count(conn)?;
    let last = catalog::last_sync(conn)?;
    let now = Timestamp::now();

    if let Some(last) = last
        && !force
        && now.duration_since(last) < SYNC_INTERVAL
    {
        println!(
            "The catalog was synced at {} ({sets_before} sets). Rebrickable asks for at most \
             one download a day; use --force to download anyway.",
            format_time(last)
        );
        return Ok(());
    }

    // Ask "has it changed since?" only when there is something local to keep.
    let since = if force || sets_before == 0 {
        None
    } else {
        last
    };

    let run_id = catalog::start_sync(conn)?;
    let observer = Arc::new(InMemoryObserver::new());
    let result = download_and_save(conn, observer.clone(), since);

    // The journal and the run are written whatever happened, failures included.
    let events = observer.events();
    save_network_events(conn, &events)?;
    let requests = u32::try_from(events.len()).unwrap_or(u32::MAX);
    let outcome = if result.is_ok() {
        SyncOutcome::Ok
    } else {
        SyncOutcome::Failed
    };
    catalog::finish_sync(conn, run_id, outcome, requests)?;

    match result? {
        SyncReport::NotModified => {
            println!("The catalog is already up to date ({sets_before} sets).");
        }
        SyncReport::Saved { stats, skipped } => {
            println!(
                "Catalog synced: {} sets ({} new, {} updated, {} unchanged).",
                catalog::count(conn)?,
                stats.inserted,
                stats.updated,
                stats.unchanged
            );
            if skipped > 0 {
                println!("{skipped} rows could not be read and were skipped.");
            }
        }
    }
    println!("{ATTRIBUTION}");
    Ok(())
}

/// Downloads the dumps and writes the sets. Network and parsing errors come
/// back as `Err`; the caller records them.
fn download_and_save(
    conn: &Connection,
    observer: Arc<InMemoryObserver>,
    since: Option<Timestamp>,
) -> anyhow::Result<SyncReport> {
    let http = HttpContext::new(observer)?;
    let base_url = env::var(CDN_ENV)
        .ok()
        .filter(|url| !url.trim().is_empty())
        .unwrap_or_else(|| REBRICKABLE_CDN_URL.to_string());
    let downloader = CatalogDownloader::with_base_url(http, base_url);

    let download =
        block_on(downloader.download(since))?.context("cannot download the Rebrickable catalog")?;
    match download {
        CatalogDownload::NotModified { .. } => Ok(SyncReport::NotModified),
        CatalogDownload::Downloaded(dump) => save_dump(conn, &dump),
    }
}

/// Reads both files and upserts the sets in one transaction.
fn save_dump(conn: &Connection, dump: &CatalogDump) -> anyhow::Result<SyncReport> {
    // Themes first: a small file (a few hundred rows), kept in a map.
    let themes: Vec<ThemeRow> = dump
        .themes()?
        .filter_map(Result::ok) // a broken theme row only loses a theme name
        .collect();
    let theme_paths = theme_paths(&themes);

    let mut skipped: u64 = 0;
    let sets = dump.sets()?.filter_map(|row| {
        // Skip unreadable rows and odd set numbers, but count them.
        let set = row.ok().and_then(|row| {
            let set_num = SetNum::parse(&row.set_num).ok()?;
            Some(CatalogSet {
                set_num,
                name: row.name,
                year: Some(row.year).filter(|year| *year > 0),
                theme: theme_paths.get(&row.theme_id).cloned(),
                pieces: Some(row.num_parts),
                image_url: row.img_url,
            })
        });
        if set.is_none() {
            skipped += 1;
        }
        set
    });
    let stats = catalog::upsert_sets(conn, sets).context("cannot save the catalog")?;

    if stats.total() == 0 {
        // Probably not a CSV at all (an error page served with status 200).
        bail!("the downloaded sets file contains no readable set ({skipped} bad rows)");
    }
    Ok(SyncReport::Saved { stats, skipped })
}

/// Maps each theme id to its full path, parent first:
/// `171` -> `"Star Wars > Ultimate Collector Series"`.
fn theme_paths(themes: &[ThemeRow]) -> HashMap<u32, String> {
    let by_id: HashMap<u32, &ThemeRow> = themes.iter().map(|theme| (theme.id, theme)).collect();
    let mut paths = HashMap::with_capacity(themes.len());
    for theme in themes {
        // Walk up to the top-level theme, collecting names.
        let mut names = vec![theme.name.as_str()];
        let mut parent = theme.parent_id;
        while let Some(id) = parent {
            match by_id.get(&id) {
                Some(up) if names.len() < MAX_THEME_DEPTH => {
                    names.push(up.name.as_str());
                    parent = up.parent_id;
                }
                _ => break,
            }
        }
        names.reverse();
        paths.insert(theme.id, names.join(" > "));
    }
    paths
}

/// Writes the requests of this sync to the network journal (PRD principle 1).
///
/// Paths are already redacted by `brickstreet-sources`. This is a stop-gap
/// until `repo::network_log` (collector work) offers a function for it.
fn save_network_events(conn: &Connection, events: &[NetworkEvent]) -> anyhow::Result<()> {
    let mut statement = conn.prepare(
        "INSERT INTO network_log (at, host, method, path_redacted, status, purpose)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for event in events {
        // Same text shape as every other timestamp in the database.
        let at = Timestamp::from_second(event.at.as_second()).unwrap_or(event.at);
        statement.execute(params![
            at,
            event.host,
            event.method,
            event.redacted_path,
            event.status,
            event.purpose.to_string(),
        ])?;
    }
    Ok(())
}

/// `2026-12-20 08:30 UTC`
fn format_time(time: Timestamp) -> String {
    time.strftime("%Y-%m-%d %H:%M UTC").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(id: u32, name: &str, parent_id: Option<u32>) -> ThemeRow {
        ThemeRow {
            id,
            name: name.into(),
            parent_id,
        }
    }

    #[test]
    fn theme_paths_include_the_parents() {
        let themes = [
            theme(158, "Star Wars", None),
            theme(171, "Ultimate Collector Series", Some(158)),
            theme(500, "Deep", Some(171)),
            theme(9, "Orphan", Some(12345)),
        ];
        let paths = theme_paths(&themes);
        assert_eq!(paths[&158], "Star Wars");
        assert_eq!(paths[&171], "Star Wars > Ultimate Collector Series");
        assert_eq!(paths[&500], "Star Wars > Ultimate Collector Series > Deep");
        assert_eq!(paths[&9], "Orphan");
    }

    #[test]
    fn a_theme_loop_does_not_hang() {
        let themes = [theme(1, "A", Some(2)), theme(2, "B", Some(1))];
        let paths = theme_paths(&themes);
        assert!(paths[&1].ends_with('A'));
    }
}
