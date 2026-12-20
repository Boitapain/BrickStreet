//! Downloading the free Rebrickable catalog dumps (`sets.csv.gz`, `themes.csv.gz`).
//!
//! Rebrickable publishes its whole catalog as gzip-compressed CSV files,
//! regenerated daily and linked from <https://rebrickable.com/downloads/>.
//! The files themselves live on `cdn.rebrickable.com`. No key is needed.
//!
//! Rules we follow (PRD §4):
//!
//! - **At most once a day.** This module does not enforce it by itself: the
//!   caller (the `catalog sync` command) checks the date of the last sync.
//! - **Conditional requests.** When the caller knows when it last synced, we
//!   send `If-Modified-Since`. If the file did not change, the server answers
//!   `304 Not Modified` with an empty body and nothing is downloaded again.
//! - **Honest identity.** Requests go through [`HttpContext`], which sends our
//!   own User-Agent (`BrickStreet/<version> (+https://github.com/...)`) and
//!   reports every request to the network journal. We never pretend to be a
//!   browser.
//! - **Attribution.** Anything that shows catalog data must credit Rebrickable
//!   with [`ATTRIBUTION`].
//!
//! The compressed files are small (a few MB), so they are kept in memory as
//! bytes. Decompression and CSV parsing are then *streamed* row by row by
//! [`read_sets`] / [`read_themes`]: the decompressed CSV is never held in
//! memory as a whole.

use std::io::Cursor;

use jiff::Timestamp;
use reqwest::StatusCode;
use reqwest::header::IF_MODIFIED_SINCE;

use crate::SourceError;
use crate::http::HttpContext;
use crate::network::Purpose;
use crate::rebrickable::catalog::{SetRow, ThemeRow, read_sets, read_themes};

/// Where the dumps are published (the links of the Rebrickable downloads page).
pub const REBRICKABLE_CDN_URL: &str = "https://cdn.rebrickable.com/media/downloads";

/// File name of the sets dump on the CDN.
pub const SETS_FILE: &str = "sets.csv.gz";

/// File name of the themes dump on the CDN.
pub const THEMES_FILE: &str = "themes.csv.gz";

/// Credit line to show wherever catalog data appears (CLI output, app footer).
pub const ATTRIBUTION: &str = "Catalog data from Rebrickable.com";

/// What [`CatalogDownloader::download`] found.
#[derive(Debug)]
pub enum CatalogDownload {
    /// The server says the sets file did not change since the given date.
    /// Nothing was downloaded beyond the `304` answer.
    NotModified {
        /// Requests sent (for the daily call count).
        requests: u32,
    },
    /// Fresh copies of both files.
    Downloaded(CatalogDump),
}

/// The two compressed dumps, as downloaded.
#[derive(Debug, Clone)]
pub struct CatalogDump {
    /// Raw bytes of `sets.csv.gz` (gzip-compressed CSV).
    pub sets_gz: Vec<u8>,
    /// Raw bytes of `themes.csv.gz`.
    pub themes_gz: Vec<u8>,
    /// Requests sent (for the daily call count).
    pub requests: u32,
}

impl CatalogDump {
    /// Streams the rows of the sets file (decompressed on the fly).
    ///
    /// Takes a copy of the bytes because the CSV reader must own its input.
    /// A few MB, once a day: simpler than juggling lifetimes.
    pub fn sets(&self) -> Result<impl Iterator<Item = Result<SetRow, SourceError>>, SourceError> {
        read_sets(Cursor::new(self.sets_gz.clone()))
    }

    /// Streams the rows of the themes file (decompressed on the fly).
    pub fn themes(
        &self,
    ) -> Result<impl Iterator<Item = Result<ThemeRow, SourceError>>, SourceError> {
        read_themes(Cursor::new(self.themes_gz.clone()))
    }
}

/// Downloads the catalog dumps from the Rebrickable CDN (or a test server).
pub struct CatalogDownloader {
    http: HttpContext,
    base_url: String,
}

impl CatalogDownloader {
    /// A downloader for the real CDN.
    pub fn new(http: HttpContext) -> Self {
        Self::with_base_url(http, REBRICKABLE_CDN_URL)
    }

    /// A downloader for another address, e.g. a local mock server in tests.
    /// `base_url` is the folder that contains `sets.csv.gz` and `themes.csv.gz`.
    pub fn with_base_url(http: HttpContext, base_url: impl Into<String>) -> Self {
        let base_url = base_url.into().trim_end_matches('/').to_string();
        CatalogDownloader { http, base_url }
    }

    /// Downloads `sets.csv.gz` and `themes.csv.gz`.
    ///
    /// With `since = Some(time)`, the sets file is requested with
    /// `If-Modified-Since: time`. If the server answers `304`, we stop there
    /// and return [`CatalogDownload::NotModified`]: the themes file is not
    /// requested at all (a theme rename alone is not worth a download, and
    /// the next change of the sets file brings it anyway).
    ///
    /// The themes file is always fetched without condition when the sets file
    /// changed, because both are needed to resolve theme names.
    pub async fn download(&self, since: Option<Timestamp>) -> Result<CatalogDownload, SourceError> {
        let sets = match self.fetch(SETS_FILE, since).await? {
            Some(bytes) => bytes,
            None => return Ok(CatalogDownload::NotModified { requests: 1 }),
        };
        let themes = self
            .fetch(THEMES_FILE, None)
            .await?
            // We did not send a condition, so a 304 here would be a server bug.
            .ok_or_else(|| SourceError::parse("Rebrickable", "unexpected 304 for themes"))?;
        Ok(CatalogDownload::Downloaded(CatalogDump {
            sets_gz: sets,
            themes_gz: themes,
            requests: 2,
        }))
    }

    /// GETs one file. `Ok(None)` means `304 Not Modified`.
    async fn fetch(
        &self,
        file: &str,
        since: Option<Timestamp>,
    ) -> Result<Option<Vec<u8>>, SourceError> {
        let url = format!("{}/{file}", self.base_url);
        let mut request = self.http.client().get(&url);
        if let Some(since) = since {
            request = request.header(IF_MODIFIED_SINCE, http_date(since));
        }
        let response = self.http.send(request, Purpose::CatalogSync, &[]).await?;

        let status = response.status();
        if status == StatusCode::NOT_MODIFIED {
            return Ok(None);
        }
        if !status.is_success() {
            // A 403 or 503 here usually means the CDN is blocking automated
            // clients. We report it as is and never try to get around it.
            let host = response.url().host_str().unwrap_or("").to_string();
            return Err(SourceError::HttpStatus {
                host,
                status: status.as_u16(),
            });
        }
        Ok(Some(response.bytes().await?.to_vec()))
    }
}

/// Formats a time as an HTTP date (RFC 9110), e.g. `Sun, 20 Dec 2026 08:30:00 GMT`.
///
/// This is the only date format `If-Modified-Since` accepts. HTTP dates are
/// always in GMT (= UTC), with English day and month names.
pub fn http_date(time: Timestamp) -> String {
    time.strftime("%a, %d %b %Y %H:%M:%S GMT").to_string()
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::Arc;

    use flate2::Compression;
    use flate2::write::GzEncoder;
    use wiremock::matchers::{header, header_exists, header_regex, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::network::InMemoryObserver;

    const SETS_CSV: &str = "\
set_num,name,year,theme_id,num_parts,img_url
75192-1,Millennium Falcon,2017,171,7541,https://cdn.rebrickable.com/media/sets/75192-1.jpg
10294-1,Titanic,2021,721,9092,
";

    const THEMES_CSV: &str = "\
id,name,parent_id
158,Star Wars,
171,Ultimate Collector Series,158
721,Icons,
";

    fn gzip(text: &str) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(text.as_bytes()).unwrap();
        encoder.finish().unwrap()
    }

    fn downloader(server: &MockServer, observer: Arc<InMemoryObserver>) -> CatalogDownloader {
        let http = HttpContext::new(observer).unwrap();
        CatalogDownloader::with_base_url(http, format!("{}/media/downloads/", server.uri()))
    }

    #[test]
    fn http_date_has_the_rfc_shape() {
        let time: Timestamp = "2026-12-20T08:30:05Z".parse().unwrap();
        assert_eq!(http_date(time), "Sun, 20 Dec 2026 08:30:05 GMT");
    }

    #[tokio::test]
    async fn downloads_and_parses_both_files() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/media/downloads/sets.csv.gz"))
            .and(header("user-agent", crate::http::USER_AGENT))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(gzip(SETS_CSV)))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/media/downloads/themes.csv.gz"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(gzip(THEMES_CSV)))
            .expect(1)
            .mount(&server)
            .await;

        let observer = Arc::new(InMemoryObserver::new());
        let result = downloader(&server, observer.clone())
            .download(None)
            .await
            .unwrap();
        let CatalogDownload::Downloaded(dump) = result else {
            panic!("expected a download, got {result:?}");
        };
        assert_eq!(dump.requests, 2);
        let sets: Vec<SetRow> = dump.sets().unwrap().collect::<Result<_, _>>().unwrap();
        assert_eq!(sets.len(), 2);
        assert_eq!(sets[0].set_num, "75192-1");
        let themes: Vec<ThemeRow> = dump.themes().unwrap().collect::<Result<_, _>>().unwrap();
        assert_eq!(themes.len(), 3);

        // Both requests are in the network journal, with their purpose.
        let events = observer.events();
        assert_eq!(events.len(), 2);
        assert!(events.iter().all(|e| e.purpose == Purpose::CatalogSync));
        assert_eq!(events[0].redacted_path, "/media/downloads/sets.csv.gz");
        assert_eq!(events[0].status, Some(200));
    }

    #[tokio::test]
    async fn not_modified_stops_after_the_sets_file() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/media/downloads/sets.csv.gz"))
            // `header()` would split the value on commas: match the whole line instead.
            .and(header_regex(
                "if-modified-since",
                "^Sun, 20 Dec 2026 08:30:00 GMT$",
            ))
            .respond_with(ResponseTemplate::new(304))
            .expect(1)
            .mount(&server)
            .await;
        // The themes file must not be requested at all.
        Mock::given(path("/media/downloads/themes.csv.gz"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;

        let observer = Arc::new(InMemoryObserver::new());
        let since = "2026-12-20T08:30:00Z".parse().unwrap();
        let result = downloader(&server, observer.clone())
            .download(Some(since))
            .await
            .unwrap();
        assert!(matches!(
            result,
            CatalogDownload::NotModified { requests: 1 }
        ));
        assert_eq!(observer.events()[0].status, Some(304));
    }

    #[tokio::test]
    async fn no_condition_without_a_previous_sync() {
        let server = MockServer::start().await;
        Mock::given(header_exists("if-modified-since"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(gzip(THEMES_CSV)))
            .mount(&server)
            .await;
        let observer = Arc::new(InMemoryObserver::new());
        let result = downloader(&server, observer).download(None).await.unwrap();
        assert!(matches!(result, CatalogDownload::Downloaded(_)));
    }

    #[tokio::test]
    async fn a_blocked_download_is_an_http_error() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(403))
            .mount(&server)
            .await;
        let observer = Arc::new(InMemoryObserver::new());
        let err = downloader(&server, observer.clone())
            .download(None)
            .await
            .unwrap_err();
        assert!(
            matches!(err, SourceError::HttpStatus { status: 403, .. }),
            "{err:?}"
        );
        assert_eq!(observer.events()[0].status, Some(403));
    }

    /// One real download of both dumps, to check the real columns and sizes.
    /// Not run by default (`cargo test` must never touch the network):
    /// `cargo test -p brickstreet-sources live_catalog -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "downloads from the real Rebrickable CDN"]
    async fn live_catalog_download() {
        let observer = Arc::new(InMemoryObserver::new());
        let http = HttpContext::new(observer.clone()).unwrap();
        let result = CatalogDownloader::new(http).download(None).await;
        for event in observer.events() {
            println!(
                "{} {}{} -> {:?}",
                event.method, event.host, event.redacted_path, event.status
            );
        }
        let CatalogDownload::Downloaded(dump) = result.unwrap() else {
            panic!("expected a download");
        };
        for (name, bytes) in [("sets", &dump.sets_gz), ("themes", &dump.themes_gz)] {
            let mut text = String::new();
            std::io::Read::read_to_string(
                &mut crate::rebrickable::catalog::maybe_gunzip(Cursor::new(bytes.clone())).unwrap(),
                &mut text,
            )
            .unwrap();
            println!(
                "{name}: {} bytes compressed, header = {:?}",
                bytes.len(),
                text.lines().next()
            );
        }
        let sets: Vec<_> = dump.sets().unwrap().collect();
        let bad = sets.iter().filter(|r| r.is_err()).count();
        let themes: Vec<_> = dump.themes().unwrap().collect();
        let bad_themes = themes.iter().filter(|r| r.is_err()).count();
        println!("sets rows: {} ({bad} unreadable)", sets.len());
        println!("themes rows: {} ({bad_themes} unreadable)", themes.len());
        if let Some(Err(first)) = sets.iter().find(|r| r.is_err()) {
            println!("first bad set row: {first}");
        }
        assert_eq!(bad, 0);
        assert_eq!(bad_themes, 0);
    }
}
