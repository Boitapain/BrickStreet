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
use std::future::Future;
use std::path::{Path, PathBuf};

use anyhow::{Context, anyhow};
use brickstreet_store::location;
pub use brickstreet_store::location::{
    DATA_DIR_ENV, DB_FILE_NAME, SECRET_STORE_ENV, TEST_DB_KEY_ENV, default_data_dir,
};
use brickstreet_store::{Database, SecretStore};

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
        let data_dir = location::data_dir_from_env()?;
        Ok(Self::new(data_dir, location::secret_store_from_env()?))
    }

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
        location::db_path(&self.data_dir)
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
        // Shared with the desktop app, so both open the same file with the same key.
        Ok(location::open_database(
            &self.data_dir,
            self.secrets.as_ref(),
        )?)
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
    use brickstreet_store::MemoryStore;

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
