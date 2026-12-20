//! The canonical names of the API secrets kept in the OS keychain.
//!
//! Every keychain entry uses the service [`KEYRING_SERVICE`](crate::KEYRING_SERVICE)
//! (`"brickstreet"`) and one of the names below as its "user" field. Having
//! the list in one place means the CLI (`brickstreet keys set ...`), the
//! collector and the Tauri app always read and write the *same* entries.
//!
//! **Never rename an entry**: users' keychains already contain them. To change
//! a name, add a new one and migrate.
//!
//! The database key is not in this list on purpose: it is not an API secret,
//! users never type it, and it has its own name, [`DB_KEY_NAME`](crate::DB_KEY_NAME).

use std::fmt;
use std::str::FromStr;

use brickstreet_core::Source;

pub const REBRICKABLE_API_KEY: &str = "rebrickable_api_key";
pub const REBRICKABLE_USER_TOKEN: &str = "rebrickable_user_token";
pub const BRICKSET_API_KEY: &str = "brickset_api_key";
pub const BRICKSET_USER_HASH: &str = "brickset_user_hash";
pub const BRICKLINK_CONSUMER_KEY: &str = "bricklink_consumer_key";
pub const BRICKLINK_CONSUMER_SECRET: &str = "bricklink_consumer_secret";
pub const BRICKLINK_TOKEN: &str = "bricklink_token";
pub const BRICKLINK_TOKEN_SECRET: &str = "bricklink_token_secret";
pub const BRICKOWL_API_KEY: &str = "brickowl_api_key";

/// One API secret the user can store (`brickstreet keys set <name>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SecretName {
    RebrickableApiKey,
    /// Only needed to import a Rebrickable collection.
    RebrickableUserToken,
    BricksetApiKey,
    /// Only needed to import a Brickset collection.
    BricksetUserHash,
    BricklinkConsumerKey,
    BricklinkConsumerSecret,
    BricklinkToken,
    BricklinkTokenSecret,
    BrickowlApiKey,
}

impl SecretName {
    /// Every secret, grouped by source, in the order shown to the user.
    const ALL: [SecretName; 9] = [
        SecretName::RebrickableApiKey,
        SecretName::RebrickableUserToken,
        SecretName::BricksetApiKey,
        SecretName::BricksetUserHash,
        SecretName::BricklinkConsumerKey,
        SecretName::BricklinkConsumerSecret,
        SecretName::BricklinkToken,
        SecretName::BricklinkTokenSecret,
        SecretName::BrickowlApiKey,
    ];

    /// Every secret, grouped by source, in the order shown to the user.
    pub fn all() -> &'static [SecretName] {
        &Self::ALL
    }

    /// The keychain entry name, e.g. `"brickset_api_key"`.
    pub fn as_str(self) -> &'static str {
        match self {
            SecretName::RebrickableApiKey => REBRICKABLE_API_KEY,
            SecretName::RebrickableUserToken => REBRICKABLE_USER_TOKEN,
            SecretName::BricksetApiKey => BRICKSET_API_KEY,
            SecretName::BricksetUserHash => BRICKSET_USER_HASH,
            SecretName::BricklinkConsumerKey => BRICKLINK_CONSUMER_KEY,
            SecretName::BricklinkConsumerSecret => BRICKLINK_CONSUMER_SECRET,
            SecretName::BricklinkToken => BRICKLINK_TOKEN,
            SecretName::BricklinkTokenSecret => BRICKLINK_TOKEN_SECRET,
            SecretName::BrickowlApiKey => BRICKOWL_API_KEY,
        }
    }

    /// A human label, e.g. `"Brickset API key"`.
    pub fn label(self) -> &'static str {
        match self {
            SecretName::RebrickableApiKey => "Rebrickable API key",
            SecretName::RebrickableUserToken => "Rebrickable user token",
            SecretName::BricksetApiKey => "Brickset API key",
            SecretName::BricksetUserHash => "Brickset user hash",
            SecretName::BricklinkConsumerKey => "BrickLink consumer key",
            SecretName::BricklinkConsumerSecret => "BrickLink consumer secret",
            SecretName::BricklinkToken => "BrickLink token",
            SecretName::BricklinkTokenSecret => "BrickLink token secret",
            SecretName::BrickowlApiKey => "Brick Owl API key",
        }
    }

    /// The data source this secret unlocks.
    pub fn source(self) -> Source {
        match self {
            SecretName::RebrickableApiKey | SecretName::RebrickableUserToken => Source::Rebrickable,
            SecretName::BricksetApiKey | SecretName::BricksetUserHash => Source::Brickset,
            SecretName::BricklinkConsumerKey
            | SecretName::BricklinkConsumerSecret
            | SecretName::BricklinkToken
            | SecretName::BricklinkTokenSecret => Source::BrickLink,
            SecretName::BrickowlApiKey => Source::BrickOwl,
        }
    }
}

impl fmt::Display for SecretName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The text is not one of the names in [`SecretName::all`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownSecretName(pub String);

impl fmt::Display for UnknownSecretName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let known: Vec<&str> = SecretName::all().iter().map(|n| n.as_str()).collect();
        write!(
            f,
            "unknown secret name {:?}; expected one of: {}",
            self.0,
            known.join(", ")
        )
    }
}

impl std::error::Error for UnknownSecretName {}

impl FromStr for SecretName {
    type Err = UnknownSecretName;

    /// Accepts the entry name in any case, with `-` or `_` (`brickset-api-key`).
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let wanted = text.trim().to_ascii_lowercase().replace('-', "_");
        SecretName::all()
            .iter()
            .copied()
            .find(|name| name.as_str() == wanted)
            .ok_or_else(|| UnknownSecretName(text.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_and_round_trip() {
        let mut seen = std::collections::HashSet::new();
        for name in SecretName::all() {
            assert!(seen.insert(name.as_str()), "duplicate {name}");
            assert_eq!(name.as_str().parse::<SecretName>().unwrap(), *name);
            assert!(!name.label().is_empty());
        }
        assert_eq!(seen.len(), 9);
    }

    #[test]
    fn parsing_is_forgiving_about_case_and_dashes() {
        assert_eq!(
            "Brickset-API-Key".parse::<SecretName>().unwrap(),
            SecretName::BricksetApiKey
        );
        let err = "ebay_key".parse::<SecretName>().unwrap_err();
        assert!(err.to_string().contains("brickowl_api_key"));
    }

    #[test]
    fn database_key_is_not_an_api_secret() {
        assert!(crate::DB_KEY_NAME.parse::<SecretName>().is_err());
    }

    #[test]
    fn each_secret_belongs_to_a_source() {
        assert_eq!(SecretName::BricklinkTokenSecret.source(), Source::BrickLink);
        assert_eq!(SecretName::BrickowlApiKey.source(), Source::BrickOwl);
    }
}
