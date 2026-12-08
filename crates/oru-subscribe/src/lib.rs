//! Host-agnostic 3-tier delta & selective-filter subscription syncing for `.oru` books:
//!
//! 1. **Tier 1 — Content-Addressed Delta Sync (`cas_delta`):** Uses `oru-sync.json` + immutable
//!    `objects/<ab>/<sha256>` blobs (OSTree/OCI/Restic model). Reuses unchanged files locally,
//!    skips files blocked by the reader's `SyncPolicy`, verifies SHA-256 of every downloaded blob,
//!    and records skipped files for 1-click on-demand download.
//! 2. **Tier 2 — HTTP `Range` ZIP Delta Sync (`zip_range_delta`):** When a publisher uploads only
//!    a single `.oru` file to Dropbox, S3, Cloudflare R2, GitHub Releases, Nextcloud/WebDAV, or
//!    any HTTP server supporting `Accept-Ranges: bytes`, fetches ONLY the ZIP Central Directory
//!    tail, diffs entries by CRC-32 + size against the local `.oru`, filters by `SyncPolicy`, and
//!    downloads ONLY the byte ranges of new/changed allowed files.
//! 3. **Tier 3 — Full `.oru` Fallback (`full_download`):** Graceful fallback when a host rejects
//!    `Range` requests, still verifying SHA-256 + `manifest.id` and applying `SyncPolicy`.

use chrono::Utc;
use oru_format::{
    classify_sync_category, mime_for_path, normalize_public_download_url, sha256_hex,
    validate_archive_path, CompressionClass, OmittedAsset, OruArchive, OruFeed, SyncManifest,
    SyncPolicy,
};
use oru_state::{StateStore, SubscriptionRecord};
use reqwest::header::{
    ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_TYPE, ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH,
    LAST_MODIFIED, RANGE,
};
use reqwest::{Client, Proxy, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

#[derive(Debug, Error)]
pub enum SubscribeError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("ZIP error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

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

    #[error("delta sync error: {0}")]
    Delta(String),
}

pub type Result<T> = std::result::Result<T, SubscribeError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookSyncReport {
    pub book_id: String,
    pub edition: String,
    /// `"cas_delta"` | `"zip_range_delta"` | `"full_download"`
    pub strategy: String,
    pub downloaded_files: usize,
    pub downloaded_bytes: u64,
    pub reused_files: usize,
    pub reused_bytes: u64,
    pub skipped_files: usize,
    pub skipped_bytes: u64,
    pub total_files: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedCheckOutcome {
    pub feed_url: String,
    pub not_modified: bool,
    pub feed_title: Option<String>,
    pub updated_books: Vec<String>,
    pub skipped_books: Vec<String>,
    #[serde(default)]
    pub reports: Vec<BookSyncReport>,
}

/// Builds a `reqwest::Client` honoring optional HTTP/HTTPS/SOCKS5 proxy URLs.
pub fn build_http_client(proxy_url: Option<&str>) -> Result<Client> {
    let mut builder = Client::builder().user_agent(concat!("Oru-Viewer/", env!("CARGO_PKG_VERSION")));
    if let Some(url) = proxy_url.filter(|u| !u.trim().is_empty()) {
        builder = builder.proxy(Proxy::all(url.trim())?);
    }
    Ok(builder.build()?)
}

/// Polls a subscription URL — supporting BOTH static `oru-feed.json` feeds AND direct `.oru`
/// download links (including Dropbox, Google Drive, GitHub, R2, S3, Nextcloud/WebDAV) —
/// applies the reader's `SyncPolicy` bandwidth filters, and updates books incrementally.
pub async fn sync_subscription(
    raw_url: &str,
    books_dir: &Path,
    store: &mut StateStore,
) -> Result<FeedCheckOutcome> {
    let normalized_url = normalize_public_download_url(raw_url);
    let settings = store.settings().clone();
    let policy = settings.sync_policy.clone();
    let policy_fp = policy.fingerprint();
    let client = build_http_client(settings.proxy_url.as_deref())?;

    // Direct `.oru` URL support (e.g., Dropbox / Google Drive / GitHub Release single-file link)
    if looks_like_direct_oru_url(&normalized_url) {
        return sync_direct_oru_subscription(
            &client,
            raw_url,
            &normalized_url,
            books_dir,
            &policy,
            &policy_fp,
            store,
        )
        .await;
    }

    let prev = store.snapshot().subscriptions.get(raw_url).cloned();
    // Only send conditional ETag if every book from this subscription already matches the current SyncPolicy.
    let policy_changed = store
        .snapshot()
        .library
        .values()
        .filter(|lib| lib.subscription_url.as_deref() == Some(raw_url))
        .any(|lib| lib.sync_policy_fingerprint.as_deref() != Some(policy_fp.as_str()));

    let mut req = client.get(&normalized_url);
    if !policy_changed {
        if let Some(ref p) = prev {
            if let Some(etag) = &p.etag {
                req = req.header(IF_NONE_MATCH, etag);
            }
            if let Some(lm) = &p.last_modified {
                req = req.header(IF_MODIFIED_SINCE, lm);
            }
        }
    }

    let resp = req.send().await?;
    let now = Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();

    if resp.status() == StatusCode::NOT_MODIFIED {
        let mut rec = prev.unwrap_or(SubscriptionRecord {
            url: raw_url.to_string(),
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
            feed_url: raw_url.to_string(),
            not_modified: true,
            feed_title: title,
            updated_books: vec![],
            skipped_books: vec![],
            reports: vec![],
        });
    }

    if !resp.status().is_success() {
        return Err(SubscribeError::UnexpectedStatus(resp.status()));
    }

    let content_type = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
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

    let body_bytes = resp.bytes().await?;

    // If a shared link (like Google Drive `uc?export=download&id=...`) directly returned a ZIP/ORU!
    if body_bytes.starts_with(b"PK\x03\x04")
        || content_type.contains("application/zip")
        || content_type.contains("application/octet-stream")
    {
        return sync_direct_oru_bytes_or_range(
            &client,
            raw_url,
            &normalized_url,
            Some(&body_bytes),
            books_dir,
            &policy,
            &policy_fp,
            etag,
            last_modified,
            store,
        )
        .await;
    }

    let feed: OruFeed = serde_json::from_slice(&body_bytes)?;
    feed.validate()?;

    std::fs::create_dir_all(books_dir)?;
    let mut updated_books = Vec::new();
    let mut skipped_books = Vec::new();
    let mut reports = Vec::new();

    for item in &feed.items {
        let existing_lib = store.snapshot().library.get(&item.id).cloned();
        let already_up_to_date = existing_lib
            .as_ref()
            .map(|lib| {
                let same_policy = lib.sync_policy_fingerprint.as_deref() == Some(policy_fp.as_str());
                let same_edition = lib.edition == item.edition
                    && (lib.sha256 == item.sha256 || !store.book_state(&item.id).omitted_assets.is_empty());
                same_edition && same_policy && lib.file_path.is_file()
            })
            .unwrap_or(false);

        if already_up_to_date {
            skipped_books.push(item.id.clone());
            continue;
        }

        let target_path = existing_lib
            .as_ref()
            .map(|l| l.file_path.clone())
            .unwrap_or_else(|| safe_book_filename(books_dir, &item.id));
        let existing_path = target_path.is_file().then_some(target_path.as_path());

        let (report, omitted) = if let Some(ref sync_url) = item.sync_manifest_url {
            let norm_sync = normalize_public_download_url(sync_url);
            match sync_via_cas_manifest(
                &client,
                &norm_sync,
                item.sync_manifest_sha256.as_deref(),
                &item.id,
                existing_path,
                &target_path,
                &policy,
            )
            .await
            {
                Ok(res) => res,
                Err(_) => {
                    // Fallback to HTTP Range ZIP delta or full download if CAS host is unavailable
                    let norm_dl = normalize_public_download_url(&item.download_url);
                    sync_via_zip_range_or_full(
                        &client,
                        &norm_dl,
                        Some(&item.id),
                        Some(&item.sha256),
                        existing_path,
                        &target_path,
                        &policy,
                    )
                    .await?
                }
            }
        } else {
            let norm_dl = normalize_public_download_url(&item.download_url);
            sync_via_zip_range_or_full(
                &client,
                &norm_dl,
                Some(&item.id),
                Some(&item.sha256),
                existing_path,
                &target_path,
                &policy,
            )
            .await?
        };

        store.register_book(&target_path, Some(raw_url.to_string()))?;
        store.set_omitted_assets(&item.id, omitted)?;
        store.set_book_sync_policy_fingerprint(&item.id, Some(policy_fp.clone()))?;
        updated_books.push(item.id.clone());
        reports.push(report);
    }

    store.upsert_subscription(SubscriptionRecord {
        url: raw_url.to_string(),
        feed_id: Some(feed.feed_id.clone()),
        title: Some(feed.title.clone()),
        etag,
        last_modified,
        last_checked_at: Some(now),
    })?;

    Ok(FeedCheckOutcome {
        feed_url: raw_url.to_string(),
        not_modified: false,
        feed_title: Some(feed.title),
        updated_books,
        skipped_books,
        reports,
    })
}

/// Fetches a single previously-skipped asset (from `BookState.omitted_assets`) on demand — either
/// from its content-addressed `object_url` OR via a single HTTP `Range` request against `zip_url`
/// — merges it cleanly into the local `.oru` archive atomically, and removes it from `omitted_assets`.
pub async fn fetch_omitted_asset(
    book_id: &str,
    archive_path: &str,
    store: &mut StateStore,
) -> Result<OmittedAsset> {
    validate_archive_path(archive_path)?;
    let lib = store
        .snapshot()
        .library
        .get(book_id)
        .cloned()
        .ok_or_else(|| oru_state::StateError::BookNotFound(book_id.to_string()))?;
    let asset = store
        .omitted_asset(book_id, archive_path)
        .cloned()
        .ok_or_else(|| SubscribeError::Delta(format!("asset '{archive_path}' is not in omitted list")))?;

    let client = build_http_client(store.settings().proxy_url.as_deref())?;

    let bytes = if let Some(ref obj_url) = asset.object_url {
        let resp = client.get(obj_url).send().await?;
        if !resp.status().is_success() {
            return Err(SubscribeError::UnexpectedStatus(resp.status()));
        }
        let data = resp.bytes().await?.to_vec();
        if let Some(ref expected) = asset.sha256 {
            let actual = sha256_hex(&data);
            if actual != expected.to_ascii_lowercase() {
                return Err(SubscribeError::ChecksumMismatch {
                    id: archive_path.to_string(),
                    expected: expected.clone(),
                    actual,
                });
            }
        }
        data
    } else if let (Some(ref zip_url), Some(offset), Some(comp_size), Some(method)) = (
        &asset.zip_url,
        asset.zip_local_header_offset,
        asset.zip_compressed_size,
        asset.zip_compression_method,
    ) {
        fetch_single_zip_entry_by_range(
            &client,
            zip_url,
            &asset.path,
            offset,
            comp_size,
            asset.size,
            method,
            asset.zip_crc32.unwrap_or(0),
        )
        .await?
    } else {
        return Err(SubscribeError::Delta(
            "omitted asset does not carry a remote object or range source URL".into(),
        ));
    };

    // Merge the newly fetched entry cleanly into the local `.oru` archive atomically.
    merge_single_entry_into_oru(&lib.file_path, &asset.path, &bytes, asset.store)?;
    store.register_book(&lib.file_path, lib.subscription_url.clone())?;
    store.remove_omitted_asset(book_id, &asset.path)?;
    Ok(asset)
}

fn looks_like_direct_oru_url(url: &str) -> bool {
    let base = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    base.ends_with(".oru")
}

async fn sync_direct_oru_subscription(
    client: &Client,
    raw_url: &str,
    normalized_url: &str,
    books_dir: &Path,
    policy: &SyncPolicy,
    policy_fp: &str,
    store: &mut StateStore,
) -> Result<FeedCheckOutcome> {
    sync_direct_oru_bytes_or_range(
        client,
        raw_url,
        normalized_url,
        None,
        books_dir,
        policy,
        policy_fp,
        None,
        None,
        store,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn sync_direct_oru_bytes_or_range(
    client: &Client,
    raw_url: &str,
    normalized_url: &str,
    already_downloaded: Option<&[u8]>,
    books_dir: &Path,
    policy: &SyncPolicy,
    policy_fp: &str,
    etag: Option<String>,
    last_modified: Option<String>,
    store: &mut StateStore,
) -> Result<FeedCheckOutcome> {
    std::fs::create_dir_all(books_dir)?;
    let existing_lib = store
        .snapshot()
        .library
        .values()
        .find(|l| l.subscription_url.as_deref() == Some(raw_url))
        .cloned();
    let existing_path = existing_lib
        .as_ref()
        .map(|l| l.file_path.as_path())
        .filter(|p| p.is_file());

    let temp_target = books_dir.join(format!(
        "direct-{}.oru.part",
        Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));

    let (report, omitted) = if let Some(raw_bytes) = already_downloaded {
        repack_bytes_with_policy(raw_bytes, normalized_url, None, &temp_target, policy)?
    } else {
        sync_via_zip_range_or_full(
            client,
            normalized_url,
            existing_lib.as_ref().map(|l| l.id.as_str()),
            None,
            existing_path,
            &temp_target,
            policy,
        )
        .await?
    };

    let arc = OruArchive::open(&temp_target)?;
    let book_id = arc.manifest().id.clone();
    let title = arc.manifest().title.clone();
    drop(arc);

    let final_path = safe_book_filename(books_dir, &book_id);
    std::fs::rename(&temp_target, &final_path)?;

    store.register_book(&final_path, Some(raw_url.to_string()))?;
    store.set_omitted_assets(&book_id, omitted)?;
    store.set_book_sync_policy_fingerprint(&book_id, Some(policy_fp.to_string()))?;

    let now = Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    store.upsert_subscription(SubscriptionRecord {
        url: raw_url.to_string(),
        feed_id: Some(book_id.clone()),
        title: Some(title.clone()),
        etag,
        last_modified,
        last_checked_at: Some(now),
    })?;

    Ok(FeedCheckOutcome {
        feed_url: raw_url.to_string(),
        not_modified: false,
        feed_title: Some(title),
        updated_books: vec![book_id],
        skipped_books: vec![],
        reports: vec![report],
    })
}

/// **Tier 1:** Content-Addressed Static Delta Sync (`oru-sync.json` + `objects/<ab>/<sha256>`).
async fn sync_via_cas_manifest(
    client: &Client,
    sync_manifest_url: &str,
    expected_manifest_sha256: Option<&str>,
    expected_book_id: &str,
    existing_oru: Option<&Path>,
    dest_path: &Path,
    policy: &SyncPolicy,
) -> Result<(BookSyncReport, BTreeMap<String, OmittedAsset>)> {
    let resp = client.get(sync_manifest_url).send().await?;
    if !resp.status().is_success() {
        return Err(SubscribeError::UnexpectedStatus(resp.status()));
    }
    let manifest_bytes = resp.bytes().await?;
    if let Some(expected) = expected_manifest_sha256 {
        let actual = sha256_hex(&manifest_bytes);
        if actual != expected.to_ascii_lowercase() {
            return Err(SubscribeError::ChecksumMismatch {
                id: "oru-sync.json".into(),
                expected: expected.to_string(),
                actual,
            });
        }
    }

    let sync_manifest: SyncManifest = serde_json::from_slice(&manifest_bytes)?;
    sync_manifest.validate()?;
    if sync_manifest.book_id != expected_book_id {
        return Err(SubscribeError::ManifestIdMismatch {
            expected: expected_book_id.to_string(),
            actual: sync_manifest.book_id.clone(),
        });
    }

    // Index existing local `.oru` by SHA-256 so unchanged files reuse 100% locally (0 network bytes!)
    let local_by_sha = index_local_oru_by_sha256(existing_oru);

    let part_path = dest_path.with_extension("oru.part");
    let mut omitted: BTreeMap<String, OmittedAsset> = BTreeMap::new();
    let mut downloaded_files = 0usize;
    let mut downloaded_bytes = 0u64;
    let mut reused_files = 0usize;
    let mut reused_bytes = 0u64;
    let mut skipped_files = 0usize;
    let mut skipped_bytes = 0u64;

    let build_res: Result<()> = async {
        let out_file = std::fs::File::create(&part_path)?;
        let mut zw = ZipWriter::new(out_file);

        for entry in &sync_manifest.files {
            validate_archive_path(&entry.path)?;
            let obj_url = sync_manifest.resolve_object_url(sync_manifest_url, &entry.sha256);

            if !policy.allows(entry.category, entry.size) {
                skipped_files += 1;
                skipped_bytes += entry.size;
                omitted.insert(
                    entry.path.clone(),
                    OmittedAsset {
                        path: entry.path.clone(),
                        sha256: Some(entry.sha256.clone()),
                        size: entry.size,
                        mime: entry.mime.clone(),
                        category: entry.category,
                        store: entry.store,
                        object_url: Some(obj_url),
                        zip_url: None,
                        zip_local_header_offset: None,
                        zip_compressed_size: None,
                        zip_compression_method: None,
                        zip_crc32: None,
                    },
                );
                continue;
            }

            let bytes = if let Some(cached) = local_by_sha.get(&entry.sha256) {
                reused_files += 1;
                reused_bytes += cached.len() as u64;
                cached.clone()
            } else {
                let obj_resp = client.get(&obj_url).send().await?;
                if !obj_resp.status().is_success() {
                    return Err(SubscribeError::UnexpectedStatus(obj_resp.status()));
                }
                let data = obj_resp.bytes().await?.to_vec();
                let actual_sha = sha256_hex(&data);
                if actual_sha != entry.sha256.to_ascii_lowercase() {
                    return Err(SubscribeError::ChecksumMismatch {
                        id: entry.path.clone(),
                        expected: entry.sha256.clone(),
                        actual: actual_sha,
                    });
                }
                downloaded_files += 1;
                downloaded_bytes += data.len() as u64;
                data
            };

            let method = if entry.store {
                CompressionMethod::Stored
            } else {
                CompressionMethod::Deflated
            };
            let opts = SimpleFileOptions::default().compression_method(method);
            zw.start_file(&entry.path, opts)?;
            zw.write_all(&bytes)?;
        }

        zw.finish()?;

        // Verify valid `.oru` and exact `manifest.id` before atomic swap!
        let arc = OruArchive::open(&part_path)?;
        if arc.manifest().id != expected_book_id {
            return Err(SubscribeError::ManifestIdMismatch {
                expected: expected_book_id.to_string(),
                actual: arc.manifest().id.clone(),
            });
        }
        drop(arc);
        std::fs::rename(&part_path, dest_path)?;
        Ok(())
    }
    .await;

    if build_res.is_err() {
        let _ = std::fs::remove_file(&part_path);
    }
    build_res?;

    Ok((
        BookSyncReport {
            book_id: sync_manifest.book_id,
            edition: sync_manifest.edition,
            strategy: "cas_delta".to_string(),
            downloaded_files,
            downloaded_bytes,
            reused_files,
            reused_bytes,
            skipped_files,
            skipped_bytes,
            total_files: sync_manifest.files.len(),
        },
        omitted,
    ))
}

/// **Tier 2 & Tier 3:** Attempts HTTP `Range` ZIP Delta Sync first (reading only the Central
/// Directory tail and fetching only changed + allowed entry byte ranges), falling back cleanly
/// to full download if the server does not support HTTP `Range`.
async fn sync_via_zip_range_or_full(
    client: &Client,
    download_url: &str,
    expected_id: Option<&str>,
    expected_sha256: Option<&str>,
    existing_oru: Option<&Path>,
    dest_path: &Path,
    policy: &SyncPolicy,
) -> Result<(BookSyncReport, BTreeMap<String, OmittedAsset>)> {
    if let Ok(res) = sync_via_zip_range_delta(
        client,
        download_url,
        expected_id,
        existing_oru,
        dest_path,
        policy,
    )
    .await
    {
        return Ok(res);
    }

    // Tier 3 fallback: full download + strict SHA-256 verification + local SyncPolicy pruning
    let resp = client.get(download_url).send().await?;
    if !resp.status().is_success() {
        return Err(SubscribeError::UnexpectedStatus(resp.status()));
    }
    let bytes = resp.bytes().await?;
    if let Some(expected_sha) = expected_sha256 {
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        let actual = hex::encode(hasher.finalize());
        if actual != expected_sha.to_ascii_lowercase() {
            return Err(SubscribeError::ChecksumMismatch {
                id: expected_id.unwrap_or(download_url).to_string(),
                expected: expected_sha.to_string(),
                actual,
            });
        }
    }

    repack_bytes_with_policy(&bytes, download_url, expected_id, dest_path, policy)
}

#[derive(Debug, Clone)]
struct RemoteZipCdEntry {
    path: String,
    compression_method: u16,
    crc32: u32,
    compressed_size: u64,
    uncompressed_size: u64,
    local_header_offset: u64,
    raw_cd_record: Vec<u8>,
}

/// **Tier 2:** HTTP `Range` ZIP Central Directory diff + selective byte-range download.
async fn sync_via_zip_range_delta(
    client: &Client,
    zip_url: &str,
    expected_id: Option<&str>,
    existing_oru: Option<&Path>,
    dest_path: &Path,
    policy: &SyncPolicy,
) -> Result<(BookSyncReport, BTreeMap<String, OmittedAsset>)> {
    let head = client.head(zip_url).send().await?;
    if !head.status().is_success() {
        return Err(SubscribeError::Delta("HEAD request failed".into()));
    }
    let accepts_ranges = head
        .headers()
        .get(ACCEPT_RANGES)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_ascii_lowercase().contains("bytes"))
        .unwrap_or(false);
    let total_len: u64 = head
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| SubscribeError::Delta("missing Content-Length on remote ZIP".into()))?;
    if !accepts_ranges || total_len < 22 {
        return Err(SubscribeError::Delta("host does not advertise Accept-Ranges: bytes".into()));
    }

    // Step 1: Fetch tail window (up to 64 KiB) to locate EOCD.
    let tail_size = total_len.min(65536);
    let tail_start = total_len - tail_size;
    let tail_bytes = fetch_http_range(client, zip_url, tail_start, total_len - 1).await?;

    let (cd_offset, cd_size) = parse_zip_eocd(&tail_bytes)
        .ok_or_else(|| SubscribeError::Delta("EOCD signature not found in ZIP tail".into()))?;

    // Step 2: Obtain Central Directory bytes (already inside tail_bytes for most books!).
    let cd_bytes = if cd_offset >= tail_start && (cd_offset + cd_size) <= total_len {
        let rel_start = (cd_offset - tail_start) as usize;
        let rel_end = rel_start + cd_size as usize;
        tail_bytes[rel_start..rel_end].to_vec()
    } else {
        fetch_http_range(client, zip_url, cd_offset, cd_offset + cd_size - 1).await?
    };

    let cd_entries = parse_zip_central_directory(&cd_bytes)?;
    if cd_entries.is_empty() {
        return Err(SubscribeError::Delta("empty Central Directory".into()));
    }

    // Index local `.oru` by (path, crc32, uncompressed_size) so unchanged files reuse locally!
    let local_index = index_local_oru_by_crc(existing_oru);

    let part_path = dest_path.with_extension("oru.part");
    let mut omitted: BTreeMap<String, OmittedAsset> = BTreeMap::new();
    let mut downloaded_files = 0usize;
    let mut downloaded_bytes = 0u64;
    let mut reused_files = 0usize;
    let mut reused_bytes = 0u64;
    let mut skipped_files = 0usize;
    let mut skipped_bytes = 0u64;

    let build_res: Result<(String, String)> = async {
        let out_file = std::fs::File::create(&part_path)?;
        let mut zw = ZipWriter::new(out_file);

        for cd in &cd_entries {
            if cd.path.ends_with('/') {
                continue;
            }
            validate_archive_path(&cd.path)?;
            let mime = mime_for_path(&cd.path).to_string();
            let category = classify_sync_category(&cd.path, &mime);
            let store_flag = matches!(CompressionClass::for_path(&cd.path), CompressionClass::Store);

            if !policy.allows(category, cd.uncompressed_size) {
                skipped_files += 1;
                skipped_bytes += cd.uncompressed_size;
                omitted.insert(
                    cd.path.clone(),
                    OmittedAsset {
                        path: cd.path.clone(),
                        sha256: None,
                        size: cd.uncompressed_size,
                        mime,
                        category,
                        store: store_flag,
                        object_url: None,
                        zip_url: Some(zip_url.to_string()),
                        zip_local_header_offset: Some(cd.local_header_offset),
                        zip_compressed_size: Some(cd.compressed_size),
                        zip_compression_method: Some(cd.compression_method),
                        zip_crc32: Some(cd.crc32),
                    },
                );
                continue;
            }

            let data = if let Some(cached) =
                local_index.get(&(cd.path.clone(), cd.crc32, cd.uncompressed_size))
            {
                reused_files += 1;
                reused_bytes += cached.len() as u64;
                cached.clone()
            } else {
                let fetched = fetch_zip_entry_using_cd(client, zip_url, cd, total_len).await?;
                downloaded_files += 1;
                downloaded_bytes += cd.compressed_size;
                fetched
            };

            let method = if store_flag {
                CompressionMethod::Stored
            } else {
                CompressionMethod::Deflated
            };
            let opts = SimpleFileOptions::default().compression_method(method);
            zw.start_file(&cd.path, opts)?;
            zw.write_all(&data)?;
        }

        zw.finish()?;

        let arc = OruArchive::open(&part_path)?;
        let book_id = arc.manifest().id.clone();
        let edition = arc.manifest().edition.clone();
        if let Some(exp) = expected_id {
            if book_id != exp {
                return Err(SubscribeError::ManifestIdMismatch {
                    expected: exp.to_string(),
                    actual: book_id,
                });
            }
        }
        drop(arc);
        std::fs::rename(&part_path, dest_path)?;
        Ok((book_id, edition))
    }
    .await;

    let (book_id, edition) = match build_res {
        Ok(pair) => pair,
        Err(e) => {
            let _ = std::fs::remove_file(&part_path);
            return Err(e);
        }
    };

    Ok((
        BookSyncReport {
            book_id,
            edition,
            strategy: "zip_range_delta".to_string(),
            downloaded_files,
            downloaded_bytes,
            reused_files,
            reused_bytes,
            skipped_files,
            skipped_bytes,
            total_files: cd_entries.len(),
        },
        omitted,
    ))
}

fn repack_bytes_with_policy(
    raw_zip_bytes: &[u8],
    source_url: &str,
    expected_id: Option<&str>,
    dest_path: &Path,
    policy: &SyncPolicy,
) -> Result<(BookSyncReport, BTreeMap<String, OmittedAsset>)> {
    let mut reader = ZipArchive::new(Cursor::new(raw_zip_bytes))?;
    let total_files = reader.len();
    let part_path = dest_path.with_extension("oru.part");
    let mut omitted = BTreeMap::new();
    let mut skipped_files = 0usize;
    let mut skipped_bytes = 0u64;

    let res: Result<(String, String)> = (|| {
        let out = std::fs::File::create(&part_path)?;
        let mut zw = ZipWriter::new(out);

        for i in 0..reader.len() {
            let mut entry = reader.by_index(i)?;
            if entry.is_dir() {
                continue;
            }
            let path = entry.name().to_string();
            validate_archive_path(&path)?;
            let mime = mime_for_path(&path).to_string();
            let category = classify_sync_category(&path, &mime);
            let store_flag = matches!(CompressionClass::for_path(&path), CompressionClass::Store);

            if !policy.allows(category, entry.size()) {
                skipped_files += 1;
                skipped_bytes += entry.size();
                omitted.insert(
                    path.clone(),
                    OmittedAsset {
                        path,
                        sha256: None,
                        size: entry.size(),
                        mime,
                        category,
                        store: store_flag,
                        object_url: None,
                        zip_url: Some(source_url.to_string()),
                        zip_local_header_offset: Some(entry.header_start()),
                        zip_compressed_size: Some(entry.compressed_size()),
                        zip_compression_method: Some(match entry.compression() {
                            CompressionMethod::Stored => 0,
                            _ => 8,
                        }),
                        zip_crc32: Some(entry.crc32()),
                    },
                );
                continue;
            }

            let mut buf = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut buf)?;
            let method = if store_flag {
                CompressionMethod::Stored
            } else {
                CompressionMethod::Deflated
            };
            zw.start_file(&path, SimpleFileOptions::default().compression_method(method))?;
            zw.write_all(&buf)?;
        }

        zw.finish()?;
        let arc = OruArchive::open(&part_path)?;
        let book_id = arc.manifest().id.clone();
        let edition = arc.manifest().edition.clone();
        if let Some(exp) = expected_id {
            if book_id != exp {
                return Err(SubscribeError::ManifestIdMismatch {
                    expected: exp.to_string(),
                    actual: book_id,
                });
            }
        }
        drop(arc);
        std::fs::rename(&part_path, dest_path)?;
        Ok((book_id, edition))
    })();

    let (book_id, edition) = match res {
        Ok(p) => p,
        Err(e) => {
            let _ = std::fs::remove_file(&part_path);
            return Err(e);
        }
    };

    Ok((
        BookSyncReport {
            book_id,
            edition,
            strategy: "full_download".to_string(),
            downloaded_files: total_files.saturating_sub(skipped_files),
            downloaded_bytes: raw_zip_bytes.len() as u64,
            reused_files: 0,
            reused_bytes: 0,
            skipped_files,
            skipped_bytes,
            total_files,
        },
        omitted,
    ))
}

fn merge_single_entry_into_oru(
    oru_path: &Path,
    new_path: &str,
    new_bytes: &[u8],
    store_uncompressed: bool,
) -> Result<()> {
    let part_path = oru_path.with_extension("oru.part");
    let res: Result<()> = (|| {
        let src_file = std::fs::File::open(oru_path)?;
        let mut src_zip = ZipArchive::new(src_file)?;
        let dst_file = std::fs::File::create(&part_path)?;
        let mut zw = ZipWriter::new(dst_file);

        for i in 0..src_zip.len() {
            let mut entry = src_zip.by_index(i)?;
            if entry.is_dir() || entry.name() == new_path {
                continue;
            }
            let name = entry.name().to_string();
            let method = entry.compression();
            let mut buf = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut buf)?;
            zw.start_file(&name, SimpleFileOptions::default().compression_method(method))?;
            zw.write_all(&buf)?;
        }

        let method = if store_uncompressed {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        zw.start_file(new_path, SimpleFileOptions::default().compression_method(method))?;
        zw.write_all(new_bytes)?;
        zw.finish()?;

        // Validate archive integrity before atomic swap
        let _ = OruArchive::open(&part_path)?;
        std::fs::rename(&part_path, oru_path)?;
        Ok(())
    })();

    if res.is_err() {
        let _ = std::fs::remove_file(&part_path);
    }
    res
}

async fn fetch_http_range(client: &Client, url: &str, start: u64, end_inclusive: u64) -> Result<Vec<u8>> {
    let resp = client
        .get(url)
        .header(RANGE, format!("bytes={start}-{end_inclusive}"))
        .send()
        .await?;
    if resp.status() != StatusCode::PARTIAL_CONTENT && resp.status() != StatusCode::OK {
        return Err(SubscribeError::UnexpectedStatus(resp.status()));
    }
    Ok(resp.bytes().await?.to_vec())
}

fn parse_zip_eocd(tail: &[u8]) -> Option<(u64, u64)> {
    if tail.len() < 22 {
        return None;
    }
    for i in (0..=tail.len() - 22).rev() {
        if tail[i..i + 4] == [0x50, 0x4b, 0x05, 0x06] {
            let cd_size = u32::from_le_bytes(tail[i + 12..i + 16].try_into().ok()?) as u64;
            let cd_offset = u32::from_le_bytes(tail[i + 16..i + 20].try_into().ok()?) as u64;
            return Some((cd_offset, cd_size));
        }
    }
    None
}

fn parse_zip_central_directory(cd: &[u8]) -> Result<Vec<RemoteZipCdEntry>> {
    let mut entries = Vec::new();
    let mut i = 0usize;
    while i + 46 <= cd.len() {
        if cd[i..i + 4] != [0x50, 0x4b, 0x01, 0x02] {
            break;
        }
        let compression_method = u16::from_le_bytes([cd[i + 10], cd[i + 11]]);
        let crc32 = u32::from_le_bytes([cd[i + 16], cd[i + 17], cd[i + 18], cd[i + 19]]);
        let compressed_size = u32::from_le_bytes([cd[i + 20], cd[i + 21], cd[i + 22], cd[i + 23]]) as u64;
        let uncompressed_size = u32::from_le_bytes([cd[i + 24], cd[i + 25], cd[i + 26], cd[i + 27]]) as u64;
        let fname_len = u16::from_le_bytes([cd[i + 28], cd[i + 29]]) as usize;
        let extra_len = u16::from_le_bytes([cd[i + 30], cd[i + 31]]) as usize;
        let comment_len = u16::from_le_bytes([cd[i + 32], cd[i + 33]]) as usize;
        let local_header_offset =
            u32::from_le_bytes([cd[i + 42], cd[i + 43], cd[i + 44], cd[i + 45]]) as u64;

        let total_rec = 46 + fname_len + extra_len + comment_len;
        if i + total_rec > cd.len() {
            return Err(SubscribeError::Delta("truncated ZIP Central Directory record".into()));
        }
        let path = String::from_utf8_lossy(&cd[i + 46..i + 46 + fname_len]).into_owned();
        let raw_cd_record = cd[i..i + total_rec].to_vec();

        entries.push(RemoteZipCdEntry {
            path,
            compression_method,
            crc32,
            compressed_size,
            uncompressed_size,
            local_header_offset,
            raw_cd_record,
        });
        i += total_rec;
    }
    Ok(entries)
}

async fn fetch_zip_entry_using_cd(
    client: &Client,
    zip_url: &str,
    cd: &RemoteZipCdEntry,
    total_zip_len: u64,
) -> Result<Vec<u8>> {
    // Local file header is 30 + local_fname_len + local_extra_len (usually <= 512 bytes over fname).
    let est_end = (cd.local_header_offset + 30 + cd.path.len() as u64 + 512 + cd.compressed_size)
        .min(total_zip_len.saturating_sub(1));
    let mut chunk = fetch_http_range(client, zip_url, cd.local_header_offset, est_end).await?;
    if chunk.len() < 30 || chunk[0..4] != [0x50, 0x4b, 0x03, 0x04] {
        return Err(SubscribeError::Delta(format!(
            "invalid ZIP local file header for '{}'",
            cd.path
        )));
    }
    let ln = u16::from_le_bytes([chunk[26], chunk[27]]) as usize;
    let lm = u16::from_le_bytes([chunk[28], chunk[29]]) as usize;
    let needed = 30 + ln + lm + cd.compressed_size as usize;
    if chunk.len() < needed {
        let exact_end = cd.local_header_offset + needed as u64 - 1;
        chunk = fetch_http_range(client, zip_url, cd.local_header_offset, exact_end).await?;
    }
    decompress_synthetic_single_entry_zip(&chunk[..needed], &cd.raw_cd_record, cd.crc32, cd.compressed_size as u32, cd.uncompressed_size as u32)
}

#[allow(clippy::too_many_arguments)]
async fn fetch_single_zip_entry_by_range(
    client: &Client,
    zip_url: &str,
    path: &str,
    local_header_offset: u64,
    compressed_size: u64,
    uncompressed_size: u64,
    compression_method: u16,
    crc32: u32,
) -> Result<Vec<u8>> {
    // First read 30-byte local header to learn exact local extra_len
    let hdr = fetch_http_range(client, zip_url, local_header_offset, local_header_offset + 29).await?;
    if hdr.len() < 30 || hdr[0..4] != [0x50, 0x4b, 0x03, 0x04] {
        return Err(SubscribeError::Delta("invalid remote ZIP local header".into()));
    }
    let ln = u16::from_le_bytes([hdr[26], hdr[27]]) as u64;
    let lm = u16::from_le_bytes([hdr[28], hdr[29]]) as u64;
    let needed = 30 + ln + lm + compressed_size;
    let entry_bytes = fetch_http_range(
        client,
        zip_url,
        local_header_offset,
        local_header_offset + needed - 1,
    )
    .await?;

    // Build synthetic 46-byte Central Directory record
    let name_bytes = path.as_bytes();
    let mut cd = Vec::with_capacity(46 + name_bytes.len());
    cd.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]); // signature
    cd.extend_from_slice(&20u16.to_le_bytes()); // version made by
    cd.extend_from_slice(&20u16.to_le_bytes()); // version needed
    cd.extend_from_slice(&0u16.to_le_bytes()); // flags
    cd.extend_from_slice(&compression_method.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes()); // mod time
    cd.extend_from_slice(&0u16.to_le_bytes()); // mod date
    cd.extend_from_slice(&crc32.to_le_bytes());
    cd.extend_from_slice(&(compressed_size as u32).to_le_bytes());
    cd.extend_from_slice(&(uncompressed_size as u32).to_le_bytes());
    cd.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes()); // extra len
    cd.extend_from_slice(&0u16.to_le_bytes()); // comment len
    cd.extend_from_slice(&0u16.to_le_bytes()); // disk start
    cd.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
    cd.extend_from_slice(&0u32.to_le_bytes()); // external attrs
    cd.extend_from_slice(&0u32.to_le_bytes()); // local header offset = 0
    cd.extend_from_slice(name_bytes);

    decompress_synthetic_single_entry_zip(
        &entry_bytes,
        &cd,
        crc32,
        compressed_size as u32,
        uncompressed_size as u32,
    )
}

fn decompress_synthetic_single_entry_zip(
    local_slice: &[u8],
    raw_cd: &[u8],
    crc32: u32,
    comp_size: u32,
    uncomp_size: u32,
) -> Result<Vec<u8>> {
    let mut local = local_slice.to_vec();
    // Clear bit 3 (data descriptor) if set, and stamp authoritative CRC/sizes from CD
    if local.len() >= 26 {
        let flags = u16::from_le_bytes([local[6], local[7]]) & !0x0008;
        local[6..8].copy_from_slice(&flags.to_le_bytes());
        local[14..18].copy_from_slice(&crc32.to_le_bytes());
        local[18..22].copy_from_slice(&comp_size.to_le_bytes());
        local[22..26].copy_from_slice(&uncomp_size.to_le_bytes());
    }

    let mut cd = raw_cd.to_vec();
    if cd.len() >= 46 {
        let flags = u16::from_le_bytes([cd[8], cd[9]]) & !0x0008;
        cd[8..10].copy_from_slice(&flags.to_le_bytes());
        cd[42..46].copy_from_slice(&0u32.to_le_bytes());
    }

    let mut synthetic = Vec::with_capacity(local.len() + cd.len() + 22);
    let cd_offset = local.len() as u32;
    synthetic.extend_from_slice(&local);
    synthetic.extend_from_slice(&cd);
    synthetic.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]); // EOCD
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // disk
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // cd disk
    synthetic.extend_from_slice(&1u16.to_le_bytes()); // entries on disk
    synthetic.extend_from_slice(&1u16.to_le_bytes()); // total entries
    synthetic.extend_from_slice(&(cd.len() as u32).to_le_bytes());
    synthetic.extend_from_slice(&cd_offset.to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // comment len

    let mut arc = ZipArchive::new(Cursor::new(synthetic))?;
    let mut entry = arc.by_index(0)?;
    let mut out = Vec::with_capacity(uncomp_size as usize);
    entry.read_to_end(&mut out)?;
    Ok(out)
}

fn index_local_oru_by_sha256(oru_path: Option<&Path>) -> HashMap<String, Vec<u8>> {
    let mut map = HashMap::new();
    let Some(path) = oru_path.filter(|p| p.is_file()) else {
        return map;
    };
    let Ok(file) = std::fs::File::open(path) else {
        return map;
    };
    let Ok(mut zip) = ZipArchive::new(file) else {
        return map;
    };
    for i in 0..zip.len() {
        if let Ok(mut entry) = zip.by_index(i) {
            if entry.is_dir() {
                continue;
            }
            let mut buf = Vec::with_capacity(entry.size() as usize);
            if entry.read_to_end(&mut buf).is_ok() {
                let sha = sha256_hex(&buf);
                map.insert(sha, buf);
            }
        }
    }
    map
}

fn index_local_oru_by_crc(oru_path: Option<&Path>) -> HashMap<(String, u32, u64), Vec<u8>> {
    let mut map = HashMap::new();
    let Some(path) = oru_path.filter(|p| p.is_file()) else {
        return map;
    };
    let Ok(file) = std::fs::File::open(path) else {
        return map;
    };
    let Ok(mut zip) = ZipArchive::new(file) else {
        return map;
    };
    for i in 0..zip.len() {
        if let Ok(mut entry) = zip.by_index(i) {
            if entry.is_dir() {
                continue;
            }
            let key = (entry.name().to_string(), entry.crc32(), entry.size());
            let mut buf = Vec::with_capacity(entry.size() as usize);
            if entry.read_to_end(&mut buf).is_ok() {
                map.insert(key, buf);
            }
        }
    }
    map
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

#[cfg(test)]
mod tests {
    use super::*;
    use oru_format::{
        AssetSyncRule, FeedItem, Manifest, Permissions, ReadingMode, SyncAssetCategory,
        SyncFileEntry, ORU_FEED_VERSION, ORU_SYNC_VERSION,
    };
    use std::sync::{Arc, Mutex};
    use tempfile::TempDir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn make_test_oru(edition: &str, html: &str, small_img: &[u8], big_img: &[u8], video: &[u8]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut buf);
            let manifest = Manifest {
                oru_version: "1.0".into(),
                id: "org.oru.delta.demo".into(),
                title: "Delta Sync Demo".into(),
                subtitle: None,
                description: None,
                authors: vec![],
                license: None,
                edition: edition.into(),
                published_at: Some("2026-12-08T17:00:00Z".into()),
                default_locale: "en".into(),
                reading_mode: ReadingMode::Continuous,
                entry: "site/index.html".into(),
                cover: None,
                locales: BTreeMap::new(),
                search: None,
                toc: vec![],
                subscription: None,
                permissions: Permissions::default(),
                generator: None,
            };
            zw.start_file("manifest.json", SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)).unwrap();
            zw.write_all(&serde_json::to_vec(&manifest).unwrap()).unwrap();

            zw.start_file("site/index.html", SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)).unwrap();
            zw.write_all(html.as_bytes()).unwrap();

            zw.start_file("site/media/small.webp", SimpleFileOptions::default().compression_method(CompressionMethod::Stored)).unwrap();
            zw.write_all(small_img).unwrap();

            zw.start_file("site/media/big.webp", SimpleFileOptions::default().compression_method(CompressionMethod::Stored)).unwrap();
            zw.write_all(big_img).unwrap();

            zw.start_file("site/media/clip.mp4", SimpleFileOptions::default().compression_method(CompressionMethod::Stored)).unwrap();
            zw.write_all(video).unwrap();
            zw.finish().unwrap();
        }
        buf.into_inner()
    }

    async fn spawn_static_range_server(files: Arc<Mutex<HashMap<String, Vec<u8>>>>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else { break };
                let files = files.clone();
                tokio::spawn(async move {
                    let mut req_buf = vec![0u8; 8192];
                    let Ok(n) = sock.read(&mut req_buf).await else { return };
                    let req_str = String::from_utf8_lossy(&req_buf[..n]);
                    let mut lines = req_str.lines();
                    let first = lines.next().unwrap_or("");
                    let parts: Vec<&str> = first.split_whitespace().collect();
                    if parts.len() < 2 {
                        return;
                    }
                    let method = parts[0];
                    let path = parts[1].split('?').next().unwrap_or("/");
                    let mut range_hdr: Option<String> = None;
                    for l in lines {
                        if let Some((k, v)) = l.split_once(':') {
                            if k.eq_ignore_ascii_case("range") {
                                range_hdr = Some(v.trim().to_string());
                            }
                        }
                    }

                    let data_opt = files.lock().unwrap().get(path).cloned();
                    let Some(data) = data_opt else {
                        let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                        return;
                    };

                    if method == "HEAD" {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            data.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes()).await;
                        return;
                    }

                    if let Some(r) = range_hdr {
                        if let Some(spec) = r.strip_prefix("bytes=") {
                            if let Some((s, e)) = spec.split_once('-') {
                                let start: usize = s.parse().unwrap_or(0);
                                let end: usize = e.parse().unwrap_or(data.len().saturating_sub(1)).min(data.len().saturating_sub(1));
                                let slice = &data[start..=end];
                                let hdr = format!(
                                    "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    data.len(),
                                    slice.len()
                                );
                                let _ = sock.write_all(hdr.as_bytes()).await;
                                let _ = sock.write_all(slice).await;
                                return;
                            }
                        }
                    }

                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(&data).await;
                });
            }
        });
        format!("http://{addr}")
    }

    fn publish_cas_to_map(
        files: &Arc<Mutex<HashMap<String, Vec<u8>>>>,
        base_url: &str,
        oru_bytes: &[u8],
        edition: &str,
    ) {
        let mut zip = ZipArchive::new(Cursor::new(oru_bytes)).unwrap();
        let mut entries = Vec::new();
        let mut total = 0u64;
        let mut map = files.lock().unwrap();
        for i in 0..zip.len() {
            let mut e = zip.by_index(i).unwrap();
            let path = e.name().to_string();
            let mut data = Vec::new();
            e.read_to_end(&mut data).unwrap();
            let sha = sha256_hex(&data);
            let mime = mime_for_path(&path).to_string();
            let cat = classify_sync_category(&path, &mime);
            total += data.len() as u64;
            map.insert(format!("/objects/{}/{sha}", &sha[..2]), data.clone());
            entries.push(SyncFileEntry {
                path,
                sha256: sha,
                size: data.len() as u64,
                mime,
                category: cat,
                store: matches!(cat, SyncAssetCategory::Image | SyncAssetCategory::Video | SyncAssetCategory::Audio),
            });
        }
        let sync_manifest = SyncManifest {
            oru_sync_version: ORU_SYNC_VERSION.into(),
            book_id: "org.oru.delta.demo".into(),
            edition: edition.into(),
            published_at: "2026-12-08T17:00:00Z".into(),
            objects_base: "objects/".into(),
            total_bytes: total,
            files: entries,
        };
        let sm_bytes = serde_json::to_vec(&sync_manifest).unwrap();
        let sm_sha = sha256_hex(&sm_bytes);
        map.insert("/oru-sync.json".into(), sm_bytes);

        let feed = OruFeed {
            oru_feed_version: ORU_FEED_VERSION.into(),
            feed_id: "org.oru.delta.feed".into(),
            title: "Delta Feed".into(),
            description: None,
            authors: vec![],
            language: Some("en".into()),
            dir: Some("ltr".into()),
            cover_url: None,
            updated_at: "2026-12-08T17:00:00Z".into(),
            items: vec![FeedItem {
                id: "org.oru.delta.demo".into(),
                title: "Delta Sync Demo".into(),
                edition: edition.into(),
                published_at: "2026-12-08T17:00:00Z".into(),
                changelog: None,
                download_url: format!("{base_url}/book.oru"),
                size_bytes: oru_bytes.len() as u64,
                sha256: sha256_hex(oru_bytes),
                sync_manifest_url: Some(format!("{base_url}/oru-sync.json")),
                sync_manifest_sha256: Some(sm_sha),
            }],
        };
        map.insert("/oru-feed.json".into(), serde_json::to_vec(&feed).unwrap());
    }

    #[tokio::test]
    async fn cas_delta_sync_filters_by_policy_reuses_unchanged_and_fetches_on_demand() {
        let dir = TempDir::new().unwrap();
        let books_dir = dir.path().join("books");
        let mut store = StateStore::open(dir.path().join("state.json")).unwrap();
        let mut settings = store.settings().clone();
        settings.sync_policy = SyncPolicy {
            images: AssetSyncRule::max_bytes(4096), // allow small.webp (1024 B), skip big.webp (10000 B)
            audio: AssetSyncRule::unlimited(),
            video: AssetSyncRule::disabled(), // skip clip.mp4
            attachments: AssetSyncRule::disabled(),
        };
        store.update_settings(settings).unwrap();

        let small_img = vec![1u8; 1024];
        let big_img = vec![2u8; 10_000];
        let video = vec![3u8; 20_000];

        let files = Arc::new(Mutex::new(HashMap::new()));
        let base_url = spawn_static_range_server(files.clone()).await;

        let v1 = make_test_oru("1.0.0", "<h1>V1</h1>", &small_img, &big_img, &video);
        publish_cas_to_map(&files, &base_url, &v1, "1.0.0");

        let feed_url = format!("{base_url}/oru-feed.json");
        let out1 = sync_subscription(&feed_url, &books_dir, &mut store).await.unwrap();
        assert_eq!(out1.reports.len(), 1);
        assert_eq!(out1.reports[0].strategy, "cas_delta");
        assert_eq!(out1.reports[0].downloaded_files, 3); // manifest.json + index.html + small.webp
        assert_eq!(out1.reports[0].skipped_files, 2); // big.webp + clip.mp4

        // Now publish v2 with ONLY index.html changed; small.webp is identical!
        let v2 = make_test_oru("1.0.1", "<h1>V2 Updated!</h1>", &small_img, &big_img, &video);
        publish_cas_to_map(&files, &base_url, &v2, "1.0.1");

        let out2 = sync_subscription(&feed_url, &books_dir, &mut store).await.unwrap();
        assert_eq!(out2.reports[0].strategy, "cas_delta");
        assert_eq!(out2.reports[0].reused_files, 1); // small.webp reused with 0 bytes downloaded!
        assert_eq!(out2.reports[0].downloaded_files, 2); // manifest.json (edition bump) + index.html
        assert_eq!(out2.reports[0].skipped_files, 2);

        // On-demand fetch of the skipped big.webp!
        fetch_omitted_asset("org.oru.delta.demo", "site/media/big.webp", &mut store)
            .await
            .unwrap();
        assert!(store.omitted_asset("org.oru.delta.demo", "site/media/big.webp").is_none());
        let lib = store.snapshot().library.get("org.oru.delta.demo").unwrap();
        let arc = OruArchive::open(&lib.file_path).unwrap();
        assert_eq!(arc.read_entry("site/media/big.webp").unwrap().bytes, big_img);
    }

    #[tokio::test]
    async fn zip_range_delta_sync_works_on_single_oru_url_without_sync_manifest() {
        let dir = TempDir::new().unwrap();
        let books_dir = dir.path().join("books");
        let mut store = StateStore::open(dir.path().join("state.json")).unwrap();
        let mut settings = store.settings().clone();
        settings.sync_policy = SyncPolicy {
            images: AssetSyncRule::max_bytes(4096),
            audio: AssetSyncRule::unlimited(),
            video: AssetSyncRule::disabled(),
            attachments: AssetSyncRule::disabled(),
        };
        store.update_settings(settings).unwrap();

        let small_img = vec![7u8; 1024];
        let big_img = vec![8u8; 12_000];
        let video = vec![9u8; 25_000];

        let files = Arc::new(Mutex::new(HashMap::new()));
        let base_url = spawn_static_range_server(files.clone()).await;

        let v1 = make_test_oru("1.0.0", "<h1>Range V1</h1>", &small_img, &big_img, &video);
        files.lock().unwrap().insert("/book.oru".into(), v1);

        let direct_url = format!("{base_url}/book.oru");
        let out1 = sync_subscription(&direct_url, &books_dir, &mut store).await.unwrap();
        assert_eq!(out1.reports[0].strategy, "zip_range_delta");
        assert_eq!(out1.reports[0].downloaded_files, 3);
        assert_eq!(out1.reports[0].skipped_files, 2);

        // Update remote single `.oru` file with ONLY index.html changed!
        let v2 = make_test_oru("1.0.1", "<h1>Range V2</h1>", &small_img, &big_img, &video);
        files.lock().unwrap().insert("/book.oru".into(), v2);

        let out2 = sync_subscription(&direct_url, &books_dir, &mut store).await.unwrap();
        assert_eq!(out2.reports[0].strategy, "zip_range_delta");
        assert_eq!(out2.reports[0].reused_files, 1); // small.webp reused via CRC-32 match!
        assert_eq!(out2.reports[0].downloaded_files, 2); // manifest.json + index.html only!
        assert_eq!(out2.reports[0].skipped_files, 2);

        // On-demand single-entry HTTP Range fetch of skipped clip.mp4!
        fetch_omitted_asset("org.oru.delta.demo", "site/media/clip.mp4", &mut store)
            .await
            .unwrap();
        let lib = store.snapshot().library.get("org.oru.delta.demo").unwrap();
        let arc = OruArchive::open(&lib.file_path).unwrap();
        assert_eq!(arc.read_entry("site/media/clip.mp4").unwrap().bytes, video);
    }
}
