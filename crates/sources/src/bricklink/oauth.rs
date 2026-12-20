//! OAuth 1.0a request signing (HMAC-SHA1), written by hand.
//!
//! BrickLink's API uses "OAuth 1.0 like" authentication: there is no
//! three-legged dance, the user copies four values from their BrickLink
//! account page (consumer key/secret, token value/secret) and every request
//! is signed with them. Writing the signer ourselves (≈100 lines) avoids a
//! dependency and lets us test it against published test vectors:
//!
//! - OAuth Core 1.0, Appendix A.5 (the `photos.example.net` example),
//!   reused by RFC 5849 §1.2 — full signature check.
//! - RFC 5849 §3.4.1.1 — the signature base string example with tricky
//!   encodings (spaces, `=`, `@`, duplicated names).
//! - Twitter's "Creating a signature" developer doc example — full signature
//!   check with a body parameter.
//!
//! How a signature is made (RFC 5849 §3.4):
//! 1. Collect every parameter: query string, form body, and `oauth_*`
//!    (except `oauth_signature` itself).
//! 2. Percent-encode names and values (RFC 3986 unreserved set), sort them,
//!    join as `name=value` with `&`.
//! 3. Base string = `METHOD&encode(base_url)&encode(joined_params)`.
//! 4. Key = `encode(consumer_secret)&encode(token_secret)`.
//! 5. Signature = base64(HMAC-SHA1(key, base string)).

use std::fmt;

use base64::Engine;
use hmac::{Hmac, KeyInit, Mac};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use rand::Rng;
use sha1::Sha1;

/// RFC 3986 "unreserved" characters stay as-is; everything else is encoded.
const OAUTH_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// Percent-encodes a string the way OAuth 1.0 wants (`' '` -> `%20`, not `+`).
pub fn oauth_encode(text: &str) -> String {
    utf8_percent_encode(text, OAUTH_ENCODE_SET).to_string()
}

/// The four secrets from the user's BrickLink "API registration" page.
///
/// `Debug` is written by hand so the secrets never end up in logs.
#[derive(Clone, PartialEq, Eq)]
pub struct OAuthCredentials {
    pub consumer_key: String,
    pub consumer_secret: String,
    pub token: String,
    pub token_secret: String,
}

impl fmt::Debug for OAuthCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthCredentials")
            .field("consumer_key", &"REDACTED")
            .field("consumer_secret", &"REDACTED")
            .field("token", &"REDACTED")
            .field("token_secret", &"REDACTED")
            .finish()
    }
}

/// Builds the "signature base string" (RFC 5849 §3.4.1).
///
/// - `method`: `GET`, `POST`... (uppercased for you)
/// - `base_url`: scheme, host and path only, e.g. `https://api.example.com/x`
///   (no query string; default ports omitted; see [`normalized_base_url`]).
/// - `params`: **decoded** name/value pairs from the query, the form body and
///   the `oauth_*` protocol parameters (without `oauth_signature`).
pub fn signature_base_string(method: &str, base_url: &str, params: &[(String, String)]) -> String {
    let mut encoded: Vec<(String, String)> = params
        .iter()
        .map(|(name, value)| (oauth_encode(name), oauth_encode(value)))
        .collect();
    // Sort by encoded name, then by encoded value (RFC 5849 §3.4.1.3.2).
    encoded.sort();
    let joined = encoded
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join("&");
    format!(
        "{}&{}&{}",
        method.to_ascii_uppercase(),
        oauth_encode(base_url),
        oauth_encode(&joined)
    )
}

/// Signs a base string with HMAC-SHA1 and returns the base64 signature.
pub fn hmac_sha1_signature(base_string: &str, consumer_secret: &str, token_secret: &str) -> String {
    let key = format!(
        "{}&{}",
        oauth_encode(consumer_secret),
        oauth_encode(token_secret)
    );
    // HMAC accepts keys of any length, so this cannot fail.
    let mut mac = Hmac::<Sha1>::new_from_slice(key.as_bytes()).expect("HMAC takes any key size");
    mac.update(base_string.as_bytes());
    let digest = mac.finalize().into_bytes();
    base64::engine::general_purpose::STANDARD.encode(digest)
}

/// `scheme://host[:port]/path`, lowercase scheme and host, default port
/// omitted (RFC 5849 §3.4.1.2). `reqwest::Url` already normalises most of it.
pub fn normalized_base_url(url: &reqwest::Url) -> String {
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    // `port()` is `None` when it is the default port for the scheme.
    let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
    format!("{}://{host}{port}{}", url.scheme(), url.path())
}

/// A random 32-character alphanumeric nonce (must be unique per request).
pub fn generate_nonce() -> String {
    rand::rng()
        .sample_iter(&rand::distr::Alphanumeric)
        .take(32)
        .map(char::from)
        .collect()
}

/// Builds the full `Authorization: OAuth ...` header value for a request.
///
/// `url` may contain a query string: its parameters are signed too.
/// `form_params` are the body parameters of a form POST (empty for GET).
/// `nonce` and `timestamp` are parameters so tests can be deterministic.
pub fn authorization_header(
    credentials: &OAuthCredentials,
    method: &str,
    url: &reqwest::Url,
    form_params: &[(String, String)],
    nonce: &str,
    timestamp: i64,
) -> String {
    let oauth_params: Vec<(String, String)> = vec![
        (
            "oauth_consumer_key".into(),
            credentials.consumer_key.clone(),
        ),
        ("oauth_nonce".into(), nonce.to_string()),
        ("oauth_signature_method".into(), "HMAC-SHA1".into()),
        ("oauth_timestamp".into(), timestamp.to_string()),
        ("oauth_token".into(), credentials.token.clone()),
        ("oauth_version".into(), "1.0".into()),
    ];

    let mut all_params = oauth_params.clone();
    all_params.extend(
        url.query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned())),
    );
    all_params.extend(form_params.iter().cloned());

    let base = signature_base_string(method, &normalized_base_url(url), &all_params);
    let signature = hmac_sha1_signature(
        &base,
        &credentials.consumer_secret,
        &credentials.token_secret,
    );

    let mut parts: Vec<String> = vec![r#"realm="""#.to_string()];
    for (name, value) in oauth_params
        .iter()
        .chain(std::iter::once(&("oauth_signature".to_string(), signature)))
    {
        parts.push(format!(r#"{name}="{}""#, oauth_encode(value)));
    }
    format!("OAuth {}", parts.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
        items
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    /// OAuth Core 1.0, Appendix A.5.1 / A.5.2 (also RFC 5849 §1.2's request).
    #[test]
    fn oauth_core_1_0_appendix_a5_vector() {
        let params = pairs(&[
            ("file", "vacation.jpg"),
            ("size", "original"),
            ("oauth_consumer_key", "dpf43f3p2l4k3l03"),
            ("oauth_token", "nnch734d00sl2jdk"),
            ("oauth_signature_method", "HMAC-SHA1"),
            ("oauth_timestamp", "1191242096"),
            ("oauth_nonce", "kllo9940pd9333jh"),
            ("oauth_version", "1.0"),
        ]);
        let base = signature_base_string("GET", "http://photos.example.net/photos", &params);
        assert_eq!(
            base,
            "GET&http%3A%2F%2Fphotos.example.net%2Fphotos&file%3Dvacation.jpg%26oauth_consumer_key%3Ddpf43f3p2l4k3l03%26oauth_nonce%3Dkllo9940pd9333jh%26oauth_signature_method%3DHMAC-SHA1%26oauth_timestamp%3D1191242096%26oauth_token%3Dnnch734d00sl2jdk%26oauth_version%3D1.0%26size%3Doriginal"
        );
        let signature = hmac_sha1_signature(&base, "kd94hf93k423kf44", "pfkkdhi9sl3r4s00");
        assert_eq!(signature, "tR3+Ty81lMeYAr/Fid0kMTYa/WM=");
    }

    /// The same vector, but through `authorization_header`, to check that
    /// query parameters from the URL are signed.
    #[test]
    fn authorization_header_signs_query_parameters() {
        let credentials = OAuthCredentials {
            consumer_key: "dpf43f3p2l4k3l03".into(),
            consumer_secret: "kd94hf93k423kf44".into(),
            token: "nnch734d00sl2jdk".into(),
            token_secret: "pfkkdhi9sl3r4s00".into(),
        };
        let url =
            reqwest::Url::parse("http://photos.example.net/photos?file=vacation.jpg&size=original")
                .unwrap();
        let header = authorization_header(
            &credentials,
            "GET",
            &url,
            &[],
            "kllo9940pd9333jh",
            1191242096,
        );
        assert!(header.starts_with(r#"OAuth realm="", oauth_consumer_key="dpf43f3p2l4k3l03""#));
        assert!(header.contains(r#"oauth_signature="tR3%2BTy81lMeYAr%2FFid0kMTYa%2FWM%3D""#));
    }

    /// RFC 5849 §3.4.1.1: base string example (parameters given decoded).
    #[test]
    fn rfc5849_section_3_4_1_1_base_string() {
        let params = pairs(&[
            // from the query string `b5=%3D%253D&a3=a&c%40=&a2=r%20b`
            ("b5", "=%3D"),
            ("a3", "a"),
            ("c@", ""),
            ("a2", "r b"),
            // from the Authorization header
            ("oauth_consumer_key", "9djdj82h48djs9d2"),
            ("oauth_token", "kkk9d7dh3k39sjv7"),
            ("oauth_signature_method", "HMAC-SHA1"),
            ("oauth_timestamp", "137131201"),
            ("oauth_nonce", "7d8f3e4a"),
            // from the form body `c2&a3=2+q`
            ("c2", ""),
            ("a3", "2 q"),
        ]);
        let base = signature_base_string("POST", "http://example.com/request", &params);
        assert_eq!(
            base,
            "POST&http%3A%2F%2Fexample.com%2Frequest&a2%3Dr%2520b%26a3%3D2%2520q%26a3%3Da%26b5%3D%253D%25253D%26c%2540%3D%26c2%3D%26oauth_consumer_key%3D9djdj82h48djs9d2%26oauth_nonce%3D7d8f3e4a%26oauth_signature_method%3DHMAC-SHA1%26oauth_timestamp%3D137131201%26oauth_token%3Dkkk9d7dh3k39sjv7"
        );
    }

    /// Twitter developer docs, "Creating a signature" example.
    #[test]
    fn twitter_docs_signature_vector() {
        let params = pairs(&[
            (
                "status",
                "Hello Ladies + Gentlemen, a signed OAuth request!",
            ),
            ("include_entities", "true"),
            ("oauth_consumer_key", "xvz1evFS4wEEPTGEFPHBog"),
            ("oauth_nonce", "kYjzVBB8Y0ZFabxSWbWovY3uYSQ2pTgmZeNu2VS4cg"),
            ("oauth_signature_method", "HMAC-SHA1"),
            ("oauth_timestamp", "1318622958"),
            (
                "oauth_token",
                "370773112-GmHxMAgYyLbNEtIKZeRNFsMKPR9EyMZeS9weJAEb",
            ),
            ("oauth_version", "1.0"),
        ]);
        let base = signature_base_string(
            "post",
            "https://api.twitter.com/1.1/statuses/update.json",
            &params,
        );
        let signature = hmac_sha1_signature(
            &base,
            "kAcSOqF21Fu85e7zjz7ZN2U4ZRhfV3WpwPAoE3Z7kBw",
            "LswwdoUaIvS8ltyTt5jkRh4J50vUPVVHtR2YPi5kE",
        );
        assert_eq!(signature, "hCtSmYh+iHYCEqBWrE7C7hYmtUk=");
    }

    #[test]
    fn base_url_drops_default_port_and_query() {
        let url = reqwest::Url::parse("HTTPS://API.Example.com:443/a/b?x=1").unwrap();
        assert_eq!(normalized_base_url(&url), "https://api.example.com/a/b");
        let url = reqwest::Url::parse("http://localhost:8080/a").unwrap();
        assert_eq!(normalized_base_url(&url), "http://localhost:8080/a");
    }

    #[test]
    fn nonces_are_random() {
        let a = generate_nonce();
        assert_eq!(a.len(), 32);
        assert_ne!(a, generate_nonce());
    }

    #[test]
    fn debug_output_hides_secrets() {
        let credentials = OAuthCredentials {
            consumer_key: "ck-secret".into(),
            consumer_secret: "cs-secret".into(),
            token: "t-secret".into(),
            token_secret: "ts-secret".into(),
        };
        let shown = format!("{credentials:?}");
        for secret in ["ck-secret", "cs-secret", "t-secret", "ts-secret"] {
            assert!(!shown.contains(secret), "{secret} leaked in {shown}");
        }
    }
}
