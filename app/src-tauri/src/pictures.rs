//! Set pictures for the cards, served to the web page through the
//! `setimg` protocol.
//!
//! The page asks for `setimg://localhost/75192-1`. We answer from the disk
//! cache (`<data dir>/images/75192-1.img`) when we can. Otherwise we look up
//! the picture address the catalog stores for that set, download it once
//! through the journaled HTTP client (so it appears in the "Journal réseau"
//! screen like every other request), keep it, and answer.
//!
//! Why not let the page load `https://cdn.rebrickable.com/...` itself? The
//! request would then bypass the network journal, and the content security
//! policy would have to allow outside hosts.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use brickstreet_core::SetNum;
use brickstreet_sources::images::{IMAGE_HOSTS, download_set_image};
use brickstreet_sources::{HttpContext, NetworkEvent, NetworkObserver};
use brickstreet_store::repo::catalog;
use brickstreet_store::repo::network_log::{self, NetworkEntry};
use tauri::http::{Response, StatusCode, header};
use tauri::{AppHandle, Manager};
use tokio::sync::Semaphore;

use crate::AppState;

/// Downloads running at the same time. A page of 60 cards must not open 60
/// connections to the picture host at once.
const PARALLEL_DOWNLOADS: usize = 4;

/// Shared by every picture request (kept in Tauri's state).
pub struct Pictures {
    dir: PathBuf,
    http: HttpContext,
    journal: Arc<Queue>,
    permits: Semaphore,
}

impl Pictures {
    pub fn new(dir: PathBuf) -> Result<Self, String> {
        let journal = Arc::new(Queue::default());
        let http = HttpContext::new(journal.clone()).map_err(|e| e.to_string())?;
        Ok(Self {
            dir,
            http,
            journal,
            permits: Semaphore::new(PARALLEL_DOWNLOADS),
        })
    }

    fn cache_path(&self, set_num: &SetNum) -> PathBuf {
        // A set number is letters, digits and one dash: safe as a file name.
        self.dir.join(format!("{}.img", set_num.as_str()))
    }
}

/// Network events waiting to be written to the database's journal.
#[derive(Default)]
struct Queue {
    events: Mutex<Vec<NetworkEvent>>,
}

impl NetworkObserver for Queue {
    fn record(&self, event: NetworkEvent) {
        self.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(event);
    }
}

impl Queue {
    fn take(&self) -> Vec<NetworkEvent> {
        std::mem::take(
            &mut *self
                .events
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }
}

/// Answers one `setimg` request. `path` is `/75192-1`.
pub async fn respond(app: &AppHandle, path: &str) -> Response<Vec<u8>> {
    let Ok(set_num) = SetNum::parse(path.trim_start_matches('/')) else {
        return empty(StatusCode::BAD_REQUEST);
    };
    let pictures = app.state::<Pictures>();
    let state = app.state::<AppState>();

    let file = pictures.cache_path(&set_num);
    if let Ok(bytes) = std::fs::read(&file) {
        return picture(bytes);
    }

    // Not on disk yet: where does the catalog say the picture is?
    let url = match state.with_db(|conn| catalog::get(conn, &set_num)) {
        Ok(Some(set)) => set.image_url,
        _ => None,
    };
    let Some(url) = url else {
        return empty(StatusCode::NOT_FOUND);
    };

    let Ok(_permit) = pictures.permits.acquire().await else {
        return empty(StatusCode::SERVICE_UNAVAILABLE);
    };
    // Another request may have fetched it while we waited for our turn.
    if let Ok(bytes) = std::fs::read(&file) {
        return picture(bytes);
    }
    let downloaded = download_set_image(&pictures.http, &url, IMAGE_HOSTS).await;
    save_journal(&state, &pictures.journal);
    match downloaded {
        Ok(image) => {
            // A failed write only means downloading again next time.
            let _ = write_atomically(&file, &image.bytes);
            picture(image.bytes)
        }
        Err(_) => empty(StatusCode::NOT_FOUND),
    }
}

/// Copies the queued network events into the `network_log` table.
fn save_journal(state: &AppState, queue: &Queue) {
    let events = queue.take();
    if events.is_empty() {
        return;
    }
    let _ = state.with_db(|conn| {
        for event in &events {
            network_log::record(
                conn,
                &NetworkEntry {
                    at: event.at,
                    host: event.host.clone(),
                    method: event.method.clone(),
                    path_redacted: event.redacted_path.clone(),
                    status: event.status,
                    purpose: event.purpose.to_string(),
                },
            )?;
        }
        Ok(())
    });
}

/// Writes to a temporary file then renames it, so a half-written picture
/// is never served after a crash.
fn write_atomically(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("part");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, file)
}

/// The picture's type, from its first bytes (we do not keep the server's).
fn content_type(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/jpeg"
    }
}

fn picture(bytes: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type(&bytes))
        // Set pictures do not change: let the web view keep them in memory.
        .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
        .body(bytes)
        .unwrap_or_else(|_| empty(StatusCode::INTERNAL_SERVER_ERROR))
}

fn empty(status: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = status;
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_common_picture_types() {
        assert_eq!(content_type(&[0xFF, 0xD8, 0xFF, 0xE0]), "image/jpeg");
        assert_eq!(content_type(b"\x89PNG\r\n\x1a\n"), "image/png");
        assert_eq!(content_type(b"RIFF\0\0\0\0WEBPVP8 "), "image/webp");
    }

    #[test]
    fn cache_files_are_named_after_the_set() {
        let pictures = Pictures::new(PathBuf::from("/tmp/x")).unwrap();
        let set = SetNum::parse("75192").unwrap();
        assert_eq!(
            pictures.cache_path(&set),
            PathBuf::from("/tmp/x/75192-1.img")
        );
    }

    #[test]
    fn atomic_write_leaves_no_part_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("images/1-1.img");
        write_atomically(&file, b"abc").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"abc");
        assert!(!file.with_extension("part").exists());
    }
}
