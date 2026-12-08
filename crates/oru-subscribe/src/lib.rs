//! Serverless `oru-feed.json` subscription syncing with proxy support, `ETag` caching,
//! mandatory `SHA-256` & `manifest.id` verification, and atomic `.oru` replacement.

use chrono::Utc;
use oru_format::{OruArchive, OruFeed};
use oru_state::{StateStore, SubscriptionRecord};
use reqwest::header::{ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED};
use reqwest::{Client, Proxy, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SubscribeError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("format error: {0}")]
    Format(#[from] oru_format::FormatError),

    #[error("state error: {0}")]
    State(#[from] oru_state::StateError),

    #[error("SHA-256 mismatch for {id}: expected {expected}, actual {actual}")]
    ChecksumMismatch {
        id: String,
        expected: String,
        actual: String,
    },

    #[error("downloaded archive manifest.id '{actual}' does not match feed item '{expected}'")]
    ManifestIdMismatch { expected: String, actual: String },

    #[error("unexpected HTTP status {0}")]
    UnexpectedStatus(StatusCode),
}

pub type Result<T> = std::result::Result<T, SubscribeError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedCheckOutcome {
    pub feed_url: String,
    pub not_modified: bool,
    pub feed_title: Option<String>,
    pub updated_books: Vec<String>,
    pub skipped_books: Vec<String>,
}

/// Builds a `reqwest::Client` honoring optional HTTP/HTTPS/SOCKS5 proxy URLs.
pub fn build_http_client(proxy_url: Option<&str>) -> Result<Client> {
    let mut builder = Client::builder().user_agent(concat!("Oru-Viewer/", env!("CARGO_PKG_VERSION")));
    if let Some(url) = proxy_url.filter(|u| !u.trim().is_empty()) {
        builder = builder.proxy(Proxy::all(url.trim())?);
    }
    Ok(builder.build()?)
}

/// Polls `feed_url`, validates `oru-feed.json`, downloads any new or updated `.oru` items into
/// `books_dir` with mandatory `SHA-256` & `manifest.id` verification, and registers them in `store`
/// while preserving existing reader annotations and progress.
pub async fn sync_subscription(
    feed_url: &str,
    books_dir: &Path,
    store: &mut StateStore,
) -> Result<FeedCheckOutcome> {
    let proxy_url = store.settings().proxy_url.clone();
    let client = build_http_client(proxy_url.as_deref())?;

    let prev = store.snapshot().subscriptions.get(feed_url).cloned();
    let mut req = client.get(feed_url);
    if let Some(ref p) = prev {
        if let Some(etag) = &p.etag {
            req = req.header(IF_NONE_MATCH, etag);
        }
        if let Some(lm) = &p.last_modified {
            req = req.header(IF_MODIFIED_SINCE, lm);
        }
    }

    let resp = req.send().await?;
    let now = Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();

    if resp.status() == StatusCode::NOT_MODIFIED {
        let mut rec = prev.unwrap_or(SubscriptionRecord {
            url: feed_url.to_string(),
            feed_id: None,
            title: None,
            etag: None,
            last_modified: None,
            last_checked_at: None,
        });
        rec.last_checked_at = Some(now);
        let title = rec.title.clone();
        store.upsert_subscription(rec)?;
        return Ok(FeedCheckOutcome {
            feed_url: feed_url.to_string(),
            not_modified: true,
            feed_title: title,
            updated_books: vec![],
            skipped_books: vec![],
        });
    }

    if !resp.status().is_success() {
        return Err(SubscribeError::UnexpectedStatus(resp.status()));
    }

    let etag = resp
        .headers()
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let last_modified = resp
        .headers()
        .get(LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .map(String::from);

    let feed: OruFeed = resp.json().await?;
    feed.validate()?;

    std::fs::create_dir_all(books_dir)?;
    let mut updated_books = Vec::new();
    let mut skipped_books = Vec::new();

    for item in &feed.items {
        let already_up_to_date = store
            .snapshot()
            .library
            .get(&item.id)
            .map(|lib| lib.edition == item.edition && lib.sha256 == item.sha256)
            .unwrap_or(false);

        if already_up_to_date {
            skipped_books.push(item.id.clone());
            continue;
        }

        let target_path = safe_book_filename(books_dir, &item.id);
        download_and_verify_oru(&client, &item.download_url, &item.id, &item.sha256, &target_path)
            .await?;
        store.register_book(&target_path, Some(feed_url.to_string()))?;
        updated_books.push(item.id.clone());
    }

    store.upsert_subscription(SubscriptionRecord {
        url: feed_url.to_string(),
        feed_id: Some(feed.feed_id.clone()),
        title: Some(feed.title.clone()),
        etag,
        last_modified,
        last_checked_at: Some(now),
    })?;

    Ok(FeedCheckOutcome {
        feed_url: feed_url.to_string(),
        not_modified: false,
        feed_title: Some(feed.title),
        updated_books,
        skipped_books,
    })
}

/// Streams download to a `.part` staging file, verifies `SHA-256` + `OruArchive::open` + `manifest.id`,
/// deletes the `.part` immediately on any failure, and atomically swaps into `dest_path`.
pub async fn download_and_verify_oru(
    client: &Client,
    download_url: &str,
    expected_id: &str,
    expected_sha256: &str,
    dest_path: &Path,
) -> Result<()> {
    let resp = client.get(download_url).send().await?;
    if !resp.status().is_success() {
        return Err(SubscribeError::UnexpectedStatus(resp.status()));
    }

    let bytes = resp.bytes().await?;
    let part_path = dest_path.with_extension("oru.part");

    let verify_result = (|| -> Result<()> {
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        let actual_sha = hex::encode(hasher.finalize());

        if actual_sha != expected_sha256.to_ascii_lowercase() {
            return Err(SubscribeError::ChecksumMismatch {
                id: expected_id.to_string(),
                expected: expected_sha256.to_string(),
                actual: actual_sha,
            });
        }

        let mut file = std::fs::File::create(&part_path)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);

        let archive = OruArchive::open(&part_path)?;
        if archive.manifest().id != expected_id {
            return Err(SubscribeError::ManifestIdMismatch {
                expected: expected_id.to_string(),
                actual: archive.manifest().id.clone(),
            });
        }

        std::fs::rename(&part_path, dest_path)?;
        Ok(())
    })();

    if verify_result.is_err() {
        let _ = std::fs::remove_file(&part_path);
    }
    verify_result
}

fn safe_book_filename(books_dir: &Path, book_id: &str) -> PathBuf {
    let sanitized: String = book_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    books_dir.join(format!("{sanitized}.oru"))
}
