//! Error types for the store crate.
//!
//! We use `thiserror` so each error carries a human-readable message. The
//! messages never contain key material: errors end up in logs and in the UI.

use thiserror::Error;

/// Everything that can go wrong in `brickstreet-store`.
#[derive(Debug, Error)]
pub enum StoreError {
    /// The database file exists but cannot be read with this key.
    ///
    /// SQLCipher cannot tell "wrong key" apart from "corrupted file" or "not a
    /// database": all three look like random bytes. So we say both.
    #[error("cannot open the database: wrong key, or the file is not a BrickStreet database")]
    WrongKeyOrNotADatabase,

    /// The SQLite library we linked against has no encryption support.
    ///
    /// This should never happen with the `bundled-sqlcipher-*` feature, but we
    /// check it anyway: silently writing an unencrypted database would break
    /// the privacy promise of the app.
    #[error("SQLCipher is not available: refusing to open an unencrypted database")]
    SqlCipherMissing,

    /// The database was written by a newer BrickStreet than this one.
    #[error("database schema version {found} is newer than this app supports ({supported})")]
    SchemaTooNew { found: i64, supported: i64 },

    /// Any other SQLite error.
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// Reading or writing a secret failed.
    #[error(transparent)]
    Secret(#[from] SecretError),
}

/// Errors from secret storage and key handling.
#[derive(Debug, Error)]
pub enum SecretError {
    /// The OS keychain refused or failed (locked, missing, no Secret Service...).
    #[error("OS keychain error: {0}")]
    Keychain(#[from] keyring::Error),

    /// The operating system could not give us random bytes.
    #[error("cannot generate random bytes: {0}")]
    Random(getrandom::Error),

    /// A stored key is not 64 hex characters. We refuse to overwrite it,
    /// because replacing the key would make the existing database unreadable.
    #[error("the stored database key is malformed (expected 64 hex characters)")]
    MalformedKey,

    /// Argon2 rejected the passphrase derivation input (e.g. salt too short).
    #[error("passphrase key derivation failed: {0}")]
    KeyDerivation(argon2::Error),
}
