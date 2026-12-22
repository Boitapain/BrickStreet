//! Encrypted local storage (SQLite + SQLCipher) and secrets in the OS keychain.
//!
//! - [`Database`]: the encrypted file and its migrations.
//! - [`repo`]: the queries, one module per group of tables.
//! - [`SecretStore`] / [`SecretName`]: API keys and the database key in the
//!   OS keychain.
//!
//! Typical use at app start-up:
//!
//! ```no_run
//! use brickstreet_store::{Database, KeyringStore, load_or_create_db_key};
//!
//! # fn main() -> Result<(), brickstreet_store::StoreError> {
//! let key = load_or_create_db_key(&KeyringStore::new())?;
//! let db = Database::open("brickstreet.db", &key)?;
//! # let _ = db;
//! # Ok(())
//! # }
//! ```

mod db;
mod error;
pub mod location;
mod migrations;
pub mod repo;
mod secret;
pub mod secret_names;

pub use db::Database;
pub use error::{SecretError, StoreError};
pub use migrations::LATEST_VERSION as SCHEMA_VERSION;
pub use secret::{
    DB_KEY_NAME, KEY_LEN, KEYRING_SERVICE, KeyringStore, MemoryStore, SALT_LEN, SecretKey,
    SecretStore, VAULT_NAME, VaultStore, generate_salt, load_or_create_db_key,
};
pub use secret_names::{SecretName, UnknownSecretName};

// Re-exported so other crates can write queries without adding rusqlite
// themselves (and without risking two different rusqlite versions).
pub use rusqlite;
