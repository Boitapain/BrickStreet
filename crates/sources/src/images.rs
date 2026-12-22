//! Downloading set pictures, for the cards of the app.
//!
//! The catalog already stores, for each set, the address of its picture on
//! the Rebrickable CDN (`sets.csv`, column `img_url`) or on Brickset. The app
//! downloads a picture the first time a card shows it, keeps it on disk, and
//! never asks again.
//!
//! Like every request of BrickStreet, the download goes through
//! [`HttpContext`] so it shows in the network journal. Two guards keep this
//! from being misused as a general downloader:
//!
//! - only `https` addresses on a short list of hosts are fetched;
//! - the answer must be an image of at most [`MAX_IMAGE_BYTES`].

use crate::network::Purpose;
use crate::{HttpContext, SourceError};

/// Hosts set pictures may come from: the two catalogs we read.
pub const IMAGE_HOSTS: &[&str] = &["cdn.rebrickable.com", "images.brickset.com"];

/// Largest picture accepted. Set pictures weigh 50 to 500 KB; anything much
/// bigger is not what we asked for.
pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

/// A downloaded picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetImage {
    pub bytes: Vec<u8>,
    /// e.g. `image/jpeg`, as the server announced it.
    pub content_type: String,
}

/// Downloads the picture at `url`.
///
/// `allowed_hosts` is [`IMAGE_HOSTS`] in the app; tests pass the address of
/// their local mock server. Plain `http` is only accepted for `127.0.0.1`
/// (the tests), never for a real host.
pub async fn download_set_image(
    http: &HttpContext,
    url: &str,
    allowed_hosts: &[&str],
) -> Result<SetImage, SourceError> {
    let parsed = reqwest::Url::parse(url)
        .map_err(|_| SourceError::InvalidInput("not a picture address".into()))?;
    let host = parsed.host_str().unwrap_or("");
    let secure = parsed.scheme() == "https" || (parsed.scheme() == "http" && host == "127.0.0.1");
    if !secure || !allowed_hosts.contains(&host) {
        return Err(SourceError::InvalidInput(format!(
            "pictures are only downloaded from {}",
            IMAGE_HOSTS.join(", ")
        )));
    }

    let request = http.client().get(parsed.clone());
    let mut response = http.send(request, Purpose::SetImage, &[]).await?;
    let status = response.status();
    if !status.is_success() {
        return Err(SourceError::HttpStatus {
            host: host.to_string(),
            status: status.as_u16(),
        });
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if !content_type.starts_with("image/") {
        return Err(SourceError::parse(
            "set picture",
            "the answer is not an image",
        ));
    }

    // Read piece by piece so an endless answer stops at the limit instead
    // of filling the memory.
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len() + chunk.len() > MAX_IMAGE_BYTES {
            return Err(SourceError::parse("set picture", "the picture is too big"));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(SetImage {
        bytes,
        content_type,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::InMemoryObserver;

    const LOCAL: &[&str] = &["127.0.0.1"];

    #[tokio::test]
    async fn downloads_a_picture_and_journals_it() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/media/sets/75192-1.jpg"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "image/jpeg")
                    .set_body_bytes(vec![0xFF, 0xD8, 0xFF]),
            )
            .mount(&server)
            .await;
        let journal = Arc::new(InMemoryObserver::default());
        let http = HttpContext::new(journal.clone()).unwrap();

        let url = format!("{}/media/sets/75192-1.jpg", server.uri());
        let image = download_set_image(&http, &url, LOCAL).await.unwrap();

        assert_eq!(image.bytes, vec![0xFF, 0xD8, 0xFF]);
        assert_eq!(image.content_type, "image/jpeg");
        let events = journal.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].purpose, Purpose::SetImage);
    }

    #[tokio::test]
    async fn refuses_other_hosts_and_plain_http_without_any_request() {
        let journal = Arc::new(InMemoryObserver::default());
        let http = HttpContext::new(journal.clone()).unwrap();
        for url in [
            "https://example.com/a.jpg",
            "http://cdn.rebrickable.com/media/sets/75192-1.jpg",
            "file:///etc/passwd",
            "not a url",
        ] {
            assert!(matches!(
                download_set_image(&http, url, IMAGE_HOSTS).await,
                Err(SourceError::InvalidInput(_))
            ));
        }
        assert!(journal.events().is_empty());
    }

    #[tokio::test]
    async fn refuses_an_answer_that_is_not_an_image() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/html")
                    .set_body_string("<html>"),
            )
            .mount(&server)
            .await;
        let http = HttpContext::new(Arc::new(InMemoryObserver::default())).unwrap();
        let url = format!("{}/x.jpg", server.uri());
        assert!(download_set_image(&http, &url, LOCAL).await.is_err());
    }

    #[tokio::test]
    async fn a_missing_picture_is_an_http_error() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        let http = HttpContext::new(Arc::new(InMemoryObserver::default())).unwrap();
        let url = format!("{}/x.jpg", server.uri());
        assert!(matches!(
            download_set_image(&http, &url, LOCAL).await,
            Err(SourceError::HttpStatus { status: 404, .. })
        ));
    }
}
