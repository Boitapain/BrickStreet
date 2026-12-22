//! Where BrickStreet keeps its data, and how the app and the CLI open it.
//!
//! The desktop app and the `brickstreet` command line (run by hand or by the
//! daily scheduled task) must read the **same** database with the **same**
//! key. Keeping these rules in one place guarantees it.
//!
//! Two environment variables exist for tests and development only:
//! - `BRICKSTREET_DATA_DIR`: use this folder instead of the OS data folder;
//! - `BRICKSTREET_SECRET_STORE=memory`: keep keys in memory instead of the OS
//!   keychain (with `BRICKSTREET_TEST_DB_KEY`, 64 hex characters, to reopen
//!   the same test database). Nothing is written to the real keychain.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

use crate::{
    DB_KEY_NAME, Database, KeyringStore, MemoryStore, SecretKey, SecretName, SecretStore,
    StoreError, VaultStore, load_or_create_db_key,
};

pub const DATA_DIR_ENV: &str = "BRICKSTREET_DATA_DIR";
pub const SECRET_STORE_ENV: &str = "BRICKSTREET_SECRET_STORE";
pub const TEST_DB_KEY_ENV: &str = "BRICKSTREET_TEST_DB_KEY";
pub const DB_FILE_NAME: &str = "brickstreet.db";

/// The OS data folder for BrickStreet, e.g. on macOS
/// `~/Library/Application Support/io.github.brickstreet.BrickStreet`.
pub fn default_data_dir() -> Result<PathBuf, StoreError> {
    let dirs = ProjectDirs::from("io.github", "brickstreet", "BrickStreet").ok_or_else(|| {
        StoreError::Location("cannot find the home folder to store BrickStreet data".into())
    })?;
    Ok(dirs.data_dir().to_path_buf())
}

/// `BRICKSTREET_DATA_DIR` if set, otherwise [`default_data_dir`].
pub fn data_dir_from_env() -> Result<PathBuf, StoreError> {
    match env::var_os(DATA_DIR_ENV).filter(|dir| !dir.is_empty()) {
        Some(dir) => Ok(PathBuf::from(dir)),
        None => default_data_dir(),
    }
}

/// The OS keychain, or an in-memory store when `BRICKSTREET_SECRET_STORE=memory`.
pub fn secret_store_from_env() -> Result<Box<dyn SecretStore + Send + Sync>, StoreError> {
    let choice = env::var(SECRET_STORE_ENV).unwrap_or_default();
    match choice.trim() {
        "" | "keyring" => Ok(Box::new(keychain_vault())),
        "memory" => {
            let store = MemoryStore::new();
            if let Ok(hex) = env::var(TEST_DB_KEY_ENV) {
                // Validate now, so a typo fails here and not as "wrong key" later.
                SecretKey::from_hex(&hex).map_err(|_| {
                    StoreError::Location(format!("{TEST_DB_KEY_ENV} must be 64 hex characters"))
                })?;
                store.set(DB_KEY_NAME, hex.trim())?;
            }
            Ok(Box::new(store))
        }
        other => Err(StoreError::Location(format!(
            "{SECRET_STORE_ENV} must be `keyring` or `memory`, not {other:?}"
        ))),
    }
}

/// The database file inside `data_dir`.
pub fn db_path(data_dir: &Path) -> PathBuf {
    data_dir.join(DB_FILE_NAME)
}

/// Opens (or creates) the encrypted database in `data_dir`.
///
/// The first time, a random key is created and saved in `secrets`. If the
/// file exists but its key is missing, this fails loudly: creating a new key
/// would not decrypt the old file, and would hide the real problem.
pub fn open_database(data_dir: &Path, secrets: &dyn SecretStore) -> Result<Database, StoreError> {
    fs::create_dir_all(data_dir)
        .map_err(|e| StoreError::Location(format!("cannot create {}: {e}", data_dir.display())))?;
    let path = db_path(data_dir);
    let key_is_stored = secrets.get(DB_KEY_NAME)?.is_some();
    if path.exists() && !key_is_stored {
        return Err(StoreError::Location(format!(
            "{} exists but its key is missing from the secret store; \
             the database cannot be decrypted without it",
            path.display()
        )));
    }
    let key = load_or_create_db_key(secrets)?;
    Database::open(&path, &key)
}

/// The OS keychain, with every secret in one item (one password prompt on
/// macOS instead of one per key). It takes over the items written by
/// earlier versions, one per secret.
pub fn keychain_vault() -> VaultStore<KeyringStore> {
    let mut legacy = vec![DB_KEY_NAME.to_string()];
    legacy.extend(
        SecretName::all()
            .iter()
            .map(|name| name.as_str().to_string()),
    );
    VaultStore::new(KeyringStore::new(), legacy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_then_reopens_with_the_same_key() {
        let dir = tempfile::tempdir().unwrap();
        let secrets = MemoryStore::new();
        drop(open_database(dir.path(), &secrets).unwrap());
        assert!(db_path(dir.path()).exists());
        open_database(dir.path(), &secrets).unwrap();
    }

    #[test]
    fn refuses_an_existing_file_without_its_key() {
        let dir = tempfile::tempdir().unwrap();
        drop(open_database(dir.path(), &MemoryStore::new()).unwrap());
        let error = open_database(dir.path(), &MemoryStore::new()).unwrap_err();
        assert!(error.to_string().contains("key is missing"), "{error}");
    }
}
