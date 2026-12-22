//! Rust side of the BrickStreet desktop app.
//!
//! The web front-end (in `app/ui`) calls the functions marked `#[tauri::command]`
//! through `invoke("command_name", { args })`. The work itself lives in the
//! workspace crates (`crates/*`): these functions only open the database,
//! call them, and turn errors into text the screen can show.

mod pictures;

use std::path::PathBuf;
use std::sync::Mutex;

use brickstreet_core::{CurrencyCode, SetNum};
use brickstreet_store::repo::browse::{self, BrowsePage, BulkOutcome, CatalogFilter, ThemeCount};
use brickstreet_store::repo::catalog::{self, CatalogSet};
use brickstreet_store::repo::network_log::{self, NetworkEntry};
use brickstreet_store::repo::set_page::{self, SetPage};
use brickstreet_store::repo::status::{self, DataStatus};
use brickstreet_store::repo::watchlist;
use brickstreet_store::rusqlite::Connection;
use brickstreet_store::{Database, SecretStore, StoreError, location};
use jiff::Timestamp;
use serde::Serialize;

/// Facts shown in the "about" part of the data health screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub tauri_version: &'static str,
    pub os: &'static str,
    pub arch: &'static str,
    /// BrickStreet never sends telemetry (docs/PRD.md §1). Fixed to `false`.
    pub telemetry: bool,
}

impl AppInfo {
    pub fn current() -> Self {
        Self {
            name: "BrickStreet",
            version: env!("CARGO_PKG_VERSION"),
            tauri_version: tauri::VERSION,
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            telemetry: false,
        }
    }
}

/// Size and freshness of the local catalog, for the search screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogStatus {
    pub sets: u64,
    pub last_sync: Option<Timestamp>,
}

/// What every command shares: where the data is, and the open database.
///
/// The database is opened on the first command, not at start-up, so the
/// window appears at once even if the OS asks for keychain access.
pub struct AppState {
    data_dir: PathBuf,
    secrets: Box<dyn SecretStore + Send + Sync>,
    db: Mutex<Option<Database>>,
}

impl AppState {
    pub fn new(data_dir: PathBuf, secrets: Box<dyn SecretStore + Send + Sync>) -> Self {
        Self {
            data_dir,
            secrets,
            db: Mutex::new(None),
        }
    }

    /// Same data folder and keys as the `brickstreet` command line.
    pub fn from_env() -> Result<Self, StoreError> {
        Ok(Self::new(
            location::data_dir_from_env()?,
            location::secret_store_from_env()?,
        ))
    }

    /// The folder holding the database (and the picture cache).
    pub fn data_dir(&self) -> &std::path::Path {
        &self.data_dir
    }

    /// Runs `query` with the database, opening it the first time.
    /// Errors become plain text: that is what the screen displays.
    pub fn with_db<T>(
        &self,
        query: impl FnOnce(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, String> {
        let mut slot = self
            .db
            .lock()
            .map_err(|_| "internal error: the database lock is poisoned".to_string())?;
        if slot.is_none() {
            let db = location::open_database(&self.data_dir, self.secrets.as_ref())
                .map_err(|e| e.to_string())?;
            *slot = Some(db);
        }
        let db = slot.as_ref().ok_or("internal error: database not open")?;
        query(db.connection()).map_err(|e| e.to_string())
    }
}

fn parse_set_num(text: &str) -> Result<SetNum, String> {
    SetNum::parse(text).map_err(|e| e.to_string())
}

/// Returns version, OS and architecture.
#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo::current()
}

#[tauri::command]
fn catalog_status(state: tauri::State<'_, AppState>) -> Result<CatalogStatus, String> {
    state.with_db(|conn| {
        Ok(CatalogStatus {
            sets: catalog::count(conn)?,
            last_sync: catalog::last_sync(conn)?,
        })
    })
}

/// Searches the local catalog by number or name (50 results at most).
#[tauri::command]
fn catalog_search(
    state: tauri::State<'_, AppState>,
    query: String,
) -> Result<Vec<CatalogSet>, String> {
    state.with_db(|conn| catalog::search(conn, &query, 50))
}

/// Everything the set page shows. `None` if the set is not in the catalog.
#[tauri::command]
fn set_page(state: tauri::State<'_, AppState>, set_num: String) -> Result<Option<SetPage>, String> {
    let set_num = parse_set_num(&set_num)?;
    state.with_db(|conn| set_page::load(conn, &set_num))
}

/// Follows a set: the daily collection will gather its prices.
#[tauri::command]
fn watch_add(
    state: tauri::State<'_, AppState>,
    set_num: String,
    currency: String,
) -> Result<(), String> {
    let set_num = parse_set_num(&set_num)?;
    let currency = CurrencyCode::parse(&currency).map_err(|e| e.to_string())?;
    state.with_db(|conn| watchlist::add(conn, &set_num, currency, None, None).map(|_| ()))
}

/// Stops following a set. Its collected history is kept.
#[tauri::command]
fn watch_remove(state: tauri::State<'_, AppState>, set_num: String) -> Result<bool, String> {
    let set_num = parse_set_num(&set_num)?;
    state.with_db(|conn| watchlist::remove(conn, &set_num))
}

/// Every sub-theme ("Icons > Botanical Collection"...) with its counts.
#[tauri::command]
fn catalog_sub_themes(state: tauri::State<'_, AppState>) -> Result<Vec<ThemeCount>, String> {
    state.with_db(browse::sub_themes)
}

/// Every top-level theme with its number of sets and of followed sets.
#[tauri::command]
fn catalog_themes(state: tauri::State<'_, AppState>) -> Result<Vec<ThemeCount>, String> {
    state.with_db(browse::themes)
}

/// One page of the catalog matching `filter` (at most 200 sets a page).
#[tauri::command]
fn catalog_browse(
    state: tauri::State<'_, AppState>,
    filter: CatalogFilter,
    limit: u32,
    offset: u32,
) -> Result<BrowsePage, String> {
    let limit = limit.min(200) as usize;
    state.with_db(|conn| browse::browse(conn, &filter, limit, offset as usize))
}

/// Follows every set matching `filter`. Refuses past the watchlist limit.
#[tauri::command]
fn watch_matching(
    state: tauri::State<'_, AppState>,
    filter: CatalogFilter,
    currency: String,
) -> Result<BulkOutcome, String> {
    let currency = CurrencyCode::parse(&currency).map_err(|e| e.to_string())?;
    state.with_db(|conn| browse::watch_matching(conn, &filter, currency))
}

/// Stops following every followed set matching `filter`.
#[tauri::command]
fn unwatch_matching(
    state: tauri::State<'_, AppState>,
    filter: CatalogFilter,
) -> Result<BulkOutcome, String> {
    state.with_db(|conn| browse::unwatch_matching(conn, &filter))
}

#[tauri::command]
fn data_health(state: tauri::State<'_, AppState>) -> Result<DataStatus, String> {
    state.with_db(|conn| status::summary(conn, Timestamp::now()))
}

/// The most recent outgoing requests, newest first.
#[tauri::command]
fn network_log(state: tauri::State<'_, AppState>, limit: u32) -> Result<Vec<NetworkEntry>, String> {
    state.with_db(|conn| network_log::latest(conn, limit.min(1000)))
}

pub fn run() {
    let state = match AppState::from_env() {
        Ok(state) => state,
        Err(error) => {
            eprintln!("BrickStreet cannot start: {error}");
            std::process::exit(1);
        }
    };
    let pictures = match pictures::Pictures::new(state.data_dir().join("images")) {
        Ok(pictures) => pictures,
        Err(error) => {
            eprintln!("BrickStreet cannot start: {error}");
            std::process::exit(1);
        }
    };
    tauri::Builder::default()
        // Plugins are registered now so the permissions and build are proven on every OS,
        // but nothing uses them yet. The webview gets no permission for them
        // (see capabilities/default.json): they will be driven from Rust.
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_shell::init())
        .manage(state)
        .manage(pictures)
        // `setimg://localhost/75192-1` (`http://setimg.localhost/...` on
        // Windows) answers with the picture of set 75192-1: see pictures.rs.
        .register_asynchronous_uri_scheme_protocol("setimg", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let path = request.uri().path().to_string();
            tauri::async_runtime::spawn(async move {
                responder.respond(pictures::respond(&app, &path).await);
            });
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            catalog_status,
            catalog_search,
            set_page,
            watch_add,
            watch_remove,
            catalog_themes,
            catalog_sub_themes,
            catalog_browse,
            watch_matching,
            unwatch_matching,
            data_health,
            network_log
        ])
        .run(tauri::generate_context!())
        .expect("error while running the BrickStreet app");
}

#[cfg(test)]
mod tests {
    use super::*;
    use brickstreet_store::MemoryStore;

    #[test]
    fn app_info_reports_no_telemetry() {
        let info = AppInfo::current();
        assert!(!info.telemetry);
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert!(!info.os.is_empty());
        assert!(!info.arch.is_empty());
    }

    #[test]
    fn app_info_serialises_in_camel_case() {
        let json = serde_json::to_value(AppInfo::current()).unwrap();
        assert_eq!(json["telemetry"], serde_json::Value::Bool(false));
        assert!(json.get("tauriVersion").is_some());
    }

    #[test]
    fn state_opens_the_database_once_and_answers_queries() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new(dir.path().to_path_buf(), Box::new(MemoryStore::new()));
        assert_eq!(state.with_db(catalog::count).unwrap(), 0);
        assert!(location::db_path(dir.path()).exists());
        // Unknown set: no page, and a readable error for a malformed number.
        let falcon = SetNum::parse("75192").unwrap();
        assert_eq!(state.with_db(|c| set_page::load(c, &falcon)).unwrap(), None);
        assert!(parse_set_num("not a set").is_err());
    }
}
