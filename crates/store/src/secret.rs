//! Secrets: the database key and API keys.
//!
//! - [`SecretKey`] holds the 32-byte database key. It wipes itself from
//!   memory when dropped and never prints its bytes.
//! - [`SecretStore`] is a tiny interface over "somewhere to keep secrets".
//!   The real app uses a [`VaultStore`] over [`KeyringStore`] (all secrets in
//!   one OS keychain item); tests use [`MemoryStore`] so they never touch the
//!   real keychain.
//! - [`load_or_create_db_key`] creates the database key on first run.
//! - [`SecretKey::from_passphrase`] is the fallback for machines without a
//!   keychain (for example Linux without a Secret Service daemon).

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use argon2::{Algorithm, Argon2, Params, Version};
use zeroize::{Zeroize, Zeroizing};

use crate::error::SecretError;

/// Length of the database key in bytes (256 bits, what SQLCipher expects).
pub const KEY_LEN: usize = 32;

/// Name under which the database key is stored in the [`SecretStore`].
pub const DB_KEY_NAME: &str = "database-key";

/// Service name used for every entry in the OS keychain.
pub const KEYRING_SERVICE: &str = "brickstreet";

/// Name of the one keychain item that holds every secret (see [`VaultStore`]).
pub const VAULT_NAME: &str = "vault";

/// Recommended salt length for [`SecretKey::from_passphrase`].
pub const SALT_LEN: usize = 16;

// Argon2id parameters, pinned on purpose. If a future version of the `argon2`
// crate changed its defaults, the same passphrase would give a different key
// and the user's database would become unreadable. These values follow the
// OWASP recommendation: 19 MiB of memory, 2 passes, 1 lane.
const ARGON2_MEMORY_KIB: u32 = 19 * 1024;
const ARGON2_PASSES: u32 = 2;
const ARGON2_LANES: u32 = 1;

/// A 32-byte secret key for the encrypted database.
///
/// The bytes are erased from memory when the value is dropped. There is no
/// `Debug`, `Display` or `Clone` that could leak or multiply them by accident.
pub struct SecretKey {
    bytes: [u8; KEY_LEN],
}

impl SecretKey {
    /// Wraps raw bytes in a `SecretKey`.
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self { bytes }
    }

    /// Generates a new random key from the operating system's secure RNG.
    pub fn generate() -> Result<Self, SecretError> {
        let mut bytes = [0u8; KEY_LEN];
        getrandom::fill(&mut bytes).map_err(SecretError::Random)?;
        Ok(Self { bytes })
    }

    /// Derives a key from a passphrase with Argon2id.
    ///
    /// The same passphrase and salt always give the same key, so the salt must
    /// be stored next to the database (it is not secret). Use
    /// [`generate_salt`] to create one. The salt must be at least 8 bytes.
    pub fn from_passphrase(passphrase: &str, salt: &[u8]) -> Result<Self, SecretError> {
        let params = Params::new(
            ARGON2_MEMORY_KIB,
            ARGON2_PASSES,
            ARGON2_LANES,
            Some(KEY_LEN),
        )
        .map_err(SecretError::KeyDerivation)?;
        let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);

        let mut bytes = [0u8; KEY_LEN];
        argon2
            .hash_password_into(passphrase.as_bytes(), salt, &mut bytes)
            .map_err(SecretError::KeyDerivation)?;
        Ok(Self { bytes })
    }

    /// Parses a key from 64 hexadecimal characters (the keychain format).
    pub fn from_hex(hex: &str) -> Result<Self, SecretError> {
        let hex = hex.trim().as_bytes();
        if hex.len() != KEY_LEN * 2 {
            return Err(SecretError::MalformedKey);
        }
        let mut bytes = [0u8; KEY_LEN];
        // `as_chunks::<2>()` splits the bytes into fixed pairs `[high, low]`.
        for (i, [high, low]) in hex.as_chunks::<2>().0.iter().enumerate() {
            let high = hex_value(*high).ok_or(SecretError::MalformedKey)?;
            let low = hex_value(*low).ok_or(SecretError::MalformedKey)?;
            bytes[i] = (high << 4) | low;
        }
        Ok(Self { bytes })
    }

    /// Returns the key as 64 lowercase hex characters.
    ///
    /// The result is wrapped in `Zeroizing` so the copy is wiped too.
    pub fn to_hex(&self) -> Zeroizing<String> {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let mut out = Zeroizing::new(String::with_capacity(KEY_LEN * 2));
        for byte in &self.bytes {
            out.push(DIGITS[(byte >> 4) as usize] as char);
            out.push(DIGITS[(byte & 0x0f) as usize] as char);
        }
        out
    }

    /// Gives read access to the raw bytes, for unit tests only.
    #[cfg(test)]
    fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.bytes
    }
}

impl Drop for SecretKey {
    fn drop(&mut self) {
        // Overwrite the key with zeros before the memory is freed.
        self.bytes.zeroize();
    }
}

impl fmt::Debug for SecretKey {
    // A redacted Debug lets structs that contain a key still derive Debug,
    // without ever printing the key.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey(<redacted>)")
    }
}

/// Generates a random salt for [`SecretKey::from_passphrase`].
pub fn generate_salt() -> Result<[u8; SALT_LEN], SecretError> {
    let mut salt = [0u8; SALT_LEN];
    getrandom::fill(&mut salt).map_err(SecretError::Random)?;
    Ok(salt)
}

/// Converts one ASCII hex digit to its value (0..=15).
fn hex_value(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Somewhere to keep small secrets (the database key, API keys), by name.
///
/// This is a trait so the app can use the OS keychain while tests use an
/// in-memory map. Values are returned as `Zeroizing<String>` so they are
/// wiped from memory once the caller is done with them.
pub trait SecretStore {
    /// Returns the secret, or `None` if nothing is stored under this name.
    fn get(&self, name: &str) -> Result<Option<Zeroizing<String>>, SecretError>;

    /// Stores (or replaces) a secret.
    fn set(&self, name: &str, value: &str) -> Result<(), SecretError>;

    /// Deletes a secret. Deleting a missing secret is not an error.
    fn delete(&self, name: &str) -> Result<(), SecretError>;
}

/// The real secret store: the operating system keychain.
///
/// - macOS: Keychain
/// - Windows: Credential Manager
/// - Linux: Secret Service (GNOME Keyring, KWallet...). If no Secret Service
///   is running, calls fail with [`SecretError::Keychain`] and the app should
///   offer the passphrase fallback.
///
/// Every entry uses the service name [`KEYRING_SERVICE`] and the secret name
/// as the "user" field.
#[derive(Debug, Default)]
pub struct KeyringStore;

impl KeyringStore {
    /// Creates a handle to the OS keychain. This does not touch the keychain yet.
    pub fn new() -> Self {
        Self
    }

    fn entry(name: &str) -> Result<keyring::Entry, SecretError> {
        Ok(keyring::Entry::new(KEYRING_SERVICE, name)?)
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, name: &str) -> Result<Option<Zeroizing<String>>, SecretError> {
        match Self::entry(name)?.get_password() {
            Ok(value) => Ok(Some(Zeroizing::new(value))),
            // "No entry" is a normal answer, not a failure.
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(other) => Err(other.into()),
        }
    }

    fn set(&self, name: &str, value: &str) -> Result<(), SecretError> {
        Self::entry(name)?.set_password(value)?;
        Ok(())
    }

    fn delete(&self, name: &str) -> Result<(), SecretError> {
        match Self::entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(other) => Err(other.into()),
        }
    }
}

/// A shared reference to a store is a store too (lets tests give the same
/// backend to two vaults, like the app and the CLI sharing one keychain).
impl<S: SecretStore + ?Sized> SecretStore for &S {
    fn get(&self, name: &str) -> Result<Option<Zeroizing<String>>, SecretError> {
        (**self).get(name)
    }
    fn set(&self, name: &str, value: &str) -> Result<(), SecretError> {
        (**self).set(name, value)
    }
    fn delete(&self, name: &str) -> Result<(), SecretError> {
        (**self).delete(name)
    }
}

/// An in-memory secret store, for tests. Nothing is persisted.
///
/// The map sits behind a `Mutex` because the trait methods take `&self`
/// (like the keychain, which is shared global state).
#[derive(Debug, Default)]
pub struct MemoryStore {
    secrets: Mutex<HashMap<String, Zeroizing<String>>>,
}

impl MemoryStore {
    /// Creates an empty store.
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, name: &str) -> Result<Option<Zeroizing<String>>, SecretError> {
        let secrets = self.secrets.lock().expect("MemoryStore mutex poisoned");
        Ok(secrets.get(name).cloned())
    }

    fn set(&self, name: &str, value: &str) -> Result<(), SecretError> {
        let mut secrets = self.secrets.lock().expect("MemoryStore mutex poisoned");
        secrets.insert(name.to_owned(), Zeroizing::new(value.to_owned()));
        Ok(())
    }

    fn delete(&self, name: &str) -> Result<(), SecretError> {
        let mut secrets = self.secrets.lock().expect("MemoryStore mutex poisoned");
        secrets.remove(name);
        Ok(())
    }
}

/// Every secret in **one** item of another store, as a small JSON object.
///
/// Why: macOS asks for the session password once per keychain item and per
/// program. With one item per secret (database key, Brickset key, Brick Owl
/// key...) a single `brickstreet collect` asked three or four times. With one
/// item it asks once, and never again after "Always Allow".
///
/// - Reads hit the keychain at most once per process (the vault is cached).
/// - Writes read the vault again first, so a change made meanwhile by the
///   other program (app or CLI) is kept, then write it back whole.
/// - On first use, secrets stored the old way (one item each, under the
///   `legacy` names) are moved into the vault and the old items deleted.
///   macOS may ask one last time for each of them during that move.
///
/// The JSON stays small (about 1 KB with every key set), well under the
/// Windows Credential Manager limit of 2,560 bytes.
pub struct VaultStore<B: SecretStore> {
    backend: B,
    legacy: Vec<String>,
    cache: Mutex<Option<HashMap<String, Zeroizing<String>>>>,
}

type Secrets = HashMap<String, Zeroizing<String>>;

impl<B: SecretStore> VaultStore<B> {
    /// A vault kept in `backend`, taking over the items named in `legacy`.
    pub fn new(backend: B, legacy: Vec<String>) -> Self {
        Self {
            backend,
            legacy,
            cache: Mutex::new(None),
        }
    }

    /// Reads the vault from the backend, moving legacy items in if it does
    /// not exist yet.
    fn read(&self) -> Result<Secrets, SecretError> {
        match self.backend.get(VAULT_NAME)? {
            Some(json) => parse_vault(&json),
            None => self.migrate(),
        }
    }

    /// Builds the vault from the old one-item-per-secret layout.
    fn migrate(&self) -> Result<Secrets, SecretError> {
        let mut secrets = Secrets::new();
        for name in &self.legacy {
            if let Some(value) = self.backend.get(name)? {
                secrets.insert(name.clone(), value);
            }
        }
        if !secrets.is_empty() {
            // Write the vault first: if deleting fails, nothing is lost.
            self.write(&secrets)?;
            for name in secrets.keys() {
                self.backend.delete(name)?;
            }
        }
        Ok(secrets)
    }

    fn write(&self, secrets: &Secrets) -> Result<(), SecretError> {
        let plain: std::collections::BTreeMap<&str, &str> = secrets
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let json = Zeroizing::new(
            serde_json::to_string(&plain).map_err(|e| SecretError::Vault(e.to_string()))?,
        );
        self.backend.set(VAULT_NAME, &json)
    }

    /// Runs `change` on a fresh copy of the vault, saves it, and caches it.
    fn update(&self, change: impl FnOnce(&mut Secrets)) -> Result<(), SecretError> {
        let mut cache = self.cache.lock().expect("VaultStore mutex poisoned");
        let mut secrets = self.read()?;
        change(&mut secrets);
        self.write(&secrets)?;
        *cache = Some(secrets);
        Ok(())
    }
}

fn parse_vault(json: &str) -> Result<Secrets, SecretError> {
    let plain: HashMap<String, String> =
        serde_json::from_str(json).map_err(|e| SecretError::Vault(e.to_string()))?;
    // Moving each String into Zeroizing keeps the same buffer: no copy is left behind.
    Ok(plain
        .into_iter()
        .map(|(name, value)| (name, Zeroizing::new(value)))
        .collect())
}

impl<B: SecretStore> SecretStore for VaultStore<B> {
    fn get(&self, name: &str) -> Result<Option<Zeroizing<String>>, SecretError> {
        let mut cache = self.cache.lock().expect("VaultStore mutex poisoned");
        if cache.is_none() {
            *cache = Some(self.read()?);
        }
        Ok(cache
            .as_ref()
            .and_then(|secrets| secrets.get(name).cloned()))
    }

    fn set(&self, name: &str, value: &str) -> Result<(), SecretError> {
        self.update(|secrets| {
            secrets.insert(name.to_owned(), Zeroizing::new(value.to_owned()));
        })
    }

    fn delete(&self, name: &str) -> Result<(), SecretError> {
        self.update(|secrets| {
            secrets.remove(name);
        })
    }
}

impl<B: SecretStore> fmt::Debug for VaultStore<B> {
    // Never print the secrets, even in debug output.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VaultStore").finish_non_exhaustive()
    }
}

/// Returns the database key, creating and saving a random one on first run.
///
/// If a key is already stored but malformed, this returns an error instead of
/// replacing it: a new key would make the existing database unreadable.
pub fn load_or_create_db_key(store: &dyn SecretStore) -> Result<SecretKey, SecretError> {
    if let Some(hex) = store.get(DB_KEY_NAME)? {
        return SecretKey::from_hex(&hex);
    }
    let key = SecretKey::generate()?;
    store.set(DB_KEY_NAME, &key.to_hex())?;
    Ok(key)
}

#[cfg(test)]
mod tests {

    /// A backend that counts reads, to prove the vault reads the keychain once.
    #[derive(Default)]
    struct CountingStore {
        inner: MemoryStore,
        reads: Mutex<u32>,
    }

    impl SecretStore for CountingStore {
        fn get(&self, name: &str) -> Result<Option<Zeroizing<String>>, SecretError> {
            *self.reads.lock().unwrap() += 1;
            self.inner.get(name)
        }
        fn set(&self, name: &str, value: &str) -> Result<(), SecretError> {
            self.inner.set(name, value)
        }
        fn delete(&self, name: &str) -> Result<(), SecretError> {
            self.inner.delete(name)
        }
    }

    fn legacy() -> Vec<String> {
        vec![
            DB_KEY_NAME.to_string(),
            "brickset_api_key".to_string(),
            "brickowl_api_key".to_string(),
        ]
    }

    #[test]
    fn vault_keeps_every_secret_in_one_item_and_reads_it_once() {
        let vault = VaultStore::new(CountingStore::default(), legacy());
        vault.set("brickset_api_key", "abc").unwrap();
        vault.set("brickowl_api_key", "def").unwrap();
        *vault.backend.reads.lock().unwrap() = 0;

        // A new process: one keychain read serves every get.
        let fresh = VaultStore::new(vault.backend, legacy());
        assert_eq!(
            fresh.get("brickset_api_key").unwrap().unwrap().as_str(),
            "abc"
        );
        assert_eq!(
            fresh.get("brickowl_api_key").unwrap().unwrap().as_str(),
            "def"
        );
        assert!(fresh.get("bricklink_token").unwrap().is_none());
        assert_eq!(*fresh.backend.reads.lock().unwrap(), 1);
        // Only the vault item exists in the backend.
        assert!(
            fresh
                .backend
                .inner
                .get("brickset_api_key")
                .unwrap()
                .is_none()
        );
        assert!(fresh.backend.inner.get(VAULT_NAME).unwrap().is_some());
    }

    #[test]
    fn vault_takes_over_legacy_items_and_deletes_them() {
        let backend = MemoryStore::new();
        backend.set(DB_KEY_NAME, "00ff").unwrap();
        backend.set("brickset_api_key", "abc").unwrap();
        let vault = VaultStore::new(backend, legacy());

        assert_eq!(vault.get(DB_KEY_NAME).unwrap().unwrap().as_str(), "00ff");
        assert_eq!(
            vault.get("brickset_api_key").unwrap().unwrap().as_str(),
            "abc"
        );
        assert!(vault.backend.get(DB_KEY_NAME).unwrap().is_none());
        assert!(vault.backend.get("brickset_api_key").unwrap().is_none());
        assert!(vault.backend.get(VAULT_NAME).unwrap().is_some());
    }

    #[test]
    fn vault_writes_keep_changes_made_by_the_other_program() {
        let backend = MemoryStore::new();
        let app = VaultStore::new(&backend, legacy());
        let cli = VaultStore::new(&backend, legacy());
        assert!(app.get("brickset_api_key").unwrap().is_none()); // app caches an empty vault
        cli.set("brickset_api_key", "abc").unwrap();
        app.set("brickowl_api_key", "def").unwrap(); // must not erase the CLI's key
        let check = VaultStore::new(&backend, legacy());
        assert_eq!(
            check.get("brickset_api_key").unwrap().unwrap().as_str(),
            "abc"
        );
        assert_eq!(
            check.get("brickowl_api_key").unwrap().unwrap().as_str(),
            "def"
        );
    }

    #[test]
    fn vault_refuses_to_overwrite_an_unreadable_item() {
        let backend = MemoryStore::new();
        backend.set(VAULT_NAME, "not json").unwrap();
        let vault = VaultStore::new(&backend, legacy());
        assert!(matches!(
            vault.set("brickset_api_key", "abc"),
            Err(SecretError::Vault(_))
        ));
        assert_eq!(
            backend.get(VAULT_NAME).unwrap().unwrap().as_str(),
            "not json"
        );
    }

    #[test]
    fn vault_debug_output_hides_secrets() {
        let vault = VaultStore::new(MemoryStore::new(), legacy());
        vault.set("brickset_api_key", "super-secret").unwrap();
        assert!(!format!("{vault:?}").contains("super-secret"));
    }

    use super::*;

    #[test]
    fn hex_round_trip() {
        let key = SecretKey::from_bytes([0xab; KEY_LEN]);
        let hex = key.to_hex();
        assert_eq!(hex.len(), 64);
        let again = SecretKey::from_hex(&hex).unwrap();
        assert_eq!(key.as_bytes(), again.as_bytes());
    }

    #[test]
    fn malformed_hex_is_rejected() {
        assert!(SecretKey::from_hex("abc").is_err());
        assert!(SecretKey::from_hex(&"zz".repeat(32)).is_err());
    }

    #[test]
    fn debug_does_not_leak_bytes() {
        let key = SecretKey::from_bytes([0x42; KEY_LEN]);
        let printed = format!("{key:?}");
        assert_eq!(printed, "SecretKey(<redacted>)");
        assert!(!printed.contains("42"));
    }

    #[test]
    fn memory_store_key_is_stable_across_calls() {
        let store = MemoryStore::new();
        let first = load_or_create_db_key(&store).unwrap();
        let second = load_or_create_db_key(&store).unwrap();
        assert_eq!(first.as_bytes(), second.as_bytes());
        // And it is not all zeros (the RNG actually ran).
        assert_ne!(first.as_bytes(), &[0u8; KEY_LEN]);
    }

    #[test]
    fn two_stores_get_different_keys() {
        let a = load_or_create_db_key(&MemoryStore::new()).unwrap();
        let b = load_or_create_db_key(&MemoryStore::new()).unwrap();
        assert_ne!(a.as_bytes(), b.as_bytes());
    }

    #[test]
    fn malformed_stored_key_is_not_overwritten() {
        let store = MemoryStore::new();
        store.set(DB_KEY_NAME, "not-a-key").unwrap();
        assert!(matches!(
            load_or_create_db_key(&store),
            Err(SecretError::MalformedKey)
        ));
        assert_eq!(
            store.get(DB_KEY_NAME).unwrap().unwrap().as_str(),
            "not-a-key"
        );
    }

    #[test]
    fn memory_store_delete_is_idempotent() {
        let store = MemoryStore::new();
        store.set("api-key", "secret").unwrap();
        store.delete("api-key").unwrap();
        store.delete("api-key").unwrap();
        assert!(store.get("api-key").unwrap().is_none());
    }

    #[test]
    fn passphrase_derivation_is_deterministic() {
        let salt = [7u8; SALT_LEN];
        let a = SecretKey::from_passphrase("correct horse battery staple", &salt).unwrap();
        let b = SecretKey::from_passphrase("correct horse battery staple", &salt).unwrap();
        assert_eq!(a.as_bytes(), b.as_bytes());

        // A different salt or passphrase gives a different key.
        let other_salt =
            SecretKey::from_passphrase("correct horse battery staple", &[8u8; SALT_LEN]).unwrap();
        let other_pass = SecretKey::from_passphrase("wrong horse", &salt).unwrap();
        assert_ne!(a.as_bytes(), other_salt.as_bytes());
        assert_ne!(a.as_bytes(), other_pass.as_bytes());
    }

    #[test]
    fn passphrase_rejects_short_salt() {
        assert!(SecretKey::from_passphrase("pass", b"short").is_err());
    }

    /// Talks to the real OS keychain. Ignored by default so `cargo test` never
    /// writes to the user's keychain. Run manually with:
    /// `cargo test -p brickstreet-store -- --ignored keyring_store_round_trip`
    #[test]
    #[ignore = "writes to the real OS keychain"]
    fn keyring_store_round_trip() {
        let store = KeyringStore::new();
        let name = "test-entry-safe-to-delete";
        store.set(name, "hello").unwrap();
        assert_eq!(store.get(name).unwrap().unwrap().as_str(), "hello");
        store.delete(name).unwrap();
        assert!(store.get(name).unwrap().is_none());
    }
}
