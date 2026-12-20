//! Everything a command needs: where the data lives, the secret store, the database.
//!
//! [`AppContext`] is built once in `main` and passed to every command as
//! `&AppContext`. Building it touches neither the disk nor the keychain:
//! the database is opened the first time a command asks for it with
//! [`AppContext::db`]. So `brickstreet --help` or `brickstreet keys list`
//! never create a database.
//!
//! # Environment variables
//!
//! | Variable | Effect |
//! |---|---|
//! | `BRICKSTREET_DATA_DIR` | Folder of `brickstreet.db` (default: the OS data folder, see [`default_data_dir`]). |
//! | `BRICKSTREET_SECRET_STORE` | `keyring` (default) = OS keychain. `memory` = **tests and development only**, see below. |
//! | `BRICKSTREET_TEST_DB_KEY` | **Tests only**, read only when `BRICKSTREET_SECRET_STORE=memory`. |
//!
//! ## `BRICKSTREET_SECRET_STORE=memory` (tests and development only)
//!
//! Secrets are kept in memory and forgotten when the process exits. Tests use
//! it so they never read or write the real OS keychain. Since every
//! `brickstreet` process starts with an empty store, the database key would be
//! a new random key each time and the database written by one process could
//! not be read by the next. `BRICKSTREET_TEST_DB_KEY` (64 hex characters) fixes
//! that: it seeds the in-memory store with a known database key. Never use
//! these variables with real data: a key passed in the environment is not secret.

use std::cell::{RefCell, RefMut};
use std::env;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};

use anyhow::{Context, anyhow, bail};
use brickstreet_store::{
    DB_KEY_NAME, Database, KeyringStore, MemoryStore, SecretKey, SecretStore, load_or_create_db_key,
};
use directories::ProjectDirs;

/// Overrides the data folder.
pub const DATA_DIR_ENV: &str = "BRICKSTREET_DATA_DIR";
/// `keyring` (default) or `memory` (tests only).
pub const SECRET_STORE_ENV: &str = "BRICKSTREET_SECRET_STORE";
/// Test-only database key, honoured only with the memory secret store.
pub const TEST_DB_KEY_ENV: &str = "BRICKSTREET_TEST_DB_KEY";
/// File name of the encrypted database inside the data folder.
pub const DB_FILE_NAME: &str = "brickstreet.db";

/// Shared state for one run of the `brickstreet` command.
pub struct AppContext {
    data_dir: PathBuf,
    secrets: Box<dyn SecretStore>,
    /// Opened on first use. `RefCell` lets [`AppContext::db`] open it through
    /// a shared `&self` and hand out mutable access (needed for transactions).
    db: RefCell<Option<Database>>,
}

impl AppContext {
    /// Builds the context from the environment variables documented above.
    pub fn from_env() -> anyhow::Result<Self> {
        let data_dir = match env::var_os(DATA_DIR_ENV).filter(|dir| !dir.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => default_data_dir()?,
        };
        Ok(Self::new(data_dir, secret_store_from_env()?))
    }

    /// Builds a context from explicit parts (handy in tests).
    pub fn new(data_dir: PathBuf, secrets: Box<dyn SecretStore>) -> Self {
        Self {
            data_dir,
            secrets,
            db: RefCell::new(None),
        }
    }

    /// The folder that holds the database.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Full path of the encrypted database file.
    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join(DB_FILE_NAME)
    }

    /// Where API keys and the database key are kept (OS keychain by default).
    pub fn secrets(&self) -> &dyn SecretStore {
        self.secrets.as_ref()
    }

    /// The database, opened (and created, and migrated) on first call.
    ///
    /// The returned guard gives `&mut Database`; drop it before calling
    /// `db()` again (holding two at once is an error, not a deadlock).
    ///
    /// ```text
    /// let db = ctx.db()?;
    /// let entries = repo::watchlist::list(db.connection())?;
    /// ```
    pub fn db(&self) -> anyhow::Result<RefMut<'_, Database>> {
        let mut slot = self
            .db
            .try_borrow_mut()
            .map_err(|_| anyhow!("internal error: the database is already borrowed"))?;
        if slot.is_none() {
            *slot = Some(self.open_db()?);
        }
        RefMut::filter_map(slot, Option::as_mut)
            .map_err(|_| anyhow!("internal error: the database is not open"))
    }

    fn open_db(&self) -> anyhow::Result<Database> {
        fs::create_dir_all(&self.data_dir)
            .with_context(|| format!("cannot create {}", self.data_dir.display()))?;
        let path = self.db_path();

        // A database without its key is unreadable. Creating a fresh key here
        // would not help, and would hide the real problem: say it clearly.
        let key_is_stored = self
            .secrets
            .get(DB_KEY_NAME)
            .context("cannot read the database key from the secret store")?
            .is_some();
        if path.exists() && !key_is_stored {
            bail!(
                "{} exists but its key is missing from the secret store; \
                 the database cannot be decrypted without it",
                path.display()
            );
        }

        let key = load_or_create_db_key(self.secrets.as_ref())
            .context("cannot load or create the database key")?;
        Database::open(&path, &key)
            .with_context(|| format!("cannot open the database {}", path.display()))
    }
}

/// The OS data folder for BrickStreet, e.g. on macOS
/// `~/Library/Application Support/io.github.brickstreet.BrickStreet`.
pub fn default_data_dir() -> anyhow::Result<PathBuf> {
    let dirs = ProjectDirs::from("io.github", "brickstreet", "BrickStreet")
        .context("cannot find the home folder to store BrickStreet data")?;
    Ok(dirs.data_dir().to_path_buf())
}

/// Picks the secret store from `BRICKSTREET_SECRET_STORE` (see module docs).
fn secret_store_from_env() -> anyhow::Result<Box<dyn SecretStore>> {
    let choice = env::var(SECRET_STORE_ENV).unwrap_or_default();
    match choice.trim() {
        "" | "keyring" => Ok(Box::new(KeyringStore::new())),
        "memory" => {
            let store = MemoryStore::new();
            if let Ok(hex) = env::var(TEST_DB_KEY_ENV) {
                // Validate now, so a typo fails here and not as "wrong key" later.
                SecretKey::from_hex(&hex)
                    .with_context(|| format!("{TEST_DB_KEY_ENV} must be 64 hex characters"))?;
                store.set(DB_KEY_NAME, hex.trim())?;
            }
            Ok(Box::new(store))
        }
        other => bail!("{SECRET_STORE_ENV} must be `keyring` or `memory`, not {other:?}"),
    }
}

/// Runs async code (network calls) from a synchronous command and waits for it.
///
/// The CLI does one thing at a time, so a single-threaded Tokio runtime is
/// enough. It is created only by the commands that need it.
///
/// ```text
/// let sets = context::block_on(async { client.fetch_sets().await })??;
/// ```
pub fn block_on<F: Future>(future: F) -> anyhow::Result<F::Output> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;
    Ok(runtime.block_on(future))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory_context(dir: &Path) -> AppContext {
        AppContext::new(dir.to_path_buf(), Box::new(MemoryStore::new()))
    }

    #[test]
    fn database_is_opened_lazily_and_reused() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().join("data");
        let ctx = memory_context(&data_dir);
        assert!(
            !data_dir.exists(),
            "building the context must not touch the disk"
        );

        let version = ctx.db().unwrap().schema_version().unwrap();
        assert_eq!(version, brickstreet_store::SCHEMA_VERSION);
        assert!(ctx.db_path().exists());
        // A second call reuses the same connection (and the same key).
        ctx.db().unwrap();
    }

    #[test]
    fn existing_database_without_key_is_reported() {
        let tmp = tempfile::tempdir().unwrap();
        memory_context(tmp.path()).db().unwrap();
        // New store, same folder: the key of the first store is gone.
        let err = memory_context(tmp.path()).db().unwrap_err();
        assert!(err.to_string().contains("key is missing"), "{err:#}");
    }

    #[test]
    fn block_on_runs_a_future() {
        assert_eq!(block_on(async { 40 + 2 }).unwrap(), 42);
    }
}
