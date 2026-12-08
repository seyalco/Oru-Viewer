//! Sidecar state persistence for Oru Viewer.
//!
//! `.oru` archives remain strictly immutable on disk; all user progress, bookmarks, highlights,
//! margin notes, guest `window.oru` KV entries, subscription metadata, and cached AI translations
//! live here, keyed by stable `manifest.id`.

use chrono::Utc;
use oru_format::{sha256_file, OmittedAsset, OruArchive, SyncPolicy};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Default per-book quota for untrusted guest `window.oru.setState` payloads (4 MiB).
pub const MAX_BOOK_KV_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_KV_KEY_BYTES: usize = 256;

#[derive(Debug, Error)]
pub enum StateError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("format error: {0}")]
    Format(#[from] oru_format::FormatError),

    #[error("invalid KV key: {0}")]
    InvalidKey(String),

    #[error("book KV quota exceeded (limit {MAX_BOOK_KV_BYTES} bytes)")]
    QuotaExceeded,

    #[error("book not found in library: {0}")]
    BookNotFound(String),
}

pub type Result<T> = std::result::Result<T, StateError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub edition: String,
    pub default_locale: String,
    pub entry: String,
    pub cover: Option<String>,
    pub file_path: PathBuf,
    pub sha256: String,
    pub size_bytes: u64,
    pub added_at: String,
    pub last_opened_at: Option<String>,
    pub subscription_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_policy_fingerprint: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReadingProgress {
    pub route: String,
    pub percent: Option<f32>,
    pub anchor: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Annotation {
    pub id: String,
    pub route: String,
    pub quote: String,
    pub note: String,
    pub color: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: String,
    pub route: String,
    pub title: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BookState {
    pub progress: Option<ReadingProgress>,
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
    #[serde(default)]
    pub annotations: Vec<Annotation>,
    #[serde(default)]
    pub guest_kv: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub translation_cache: BTreeMap<String, String>,
    /// Media/attachment entries intentionally skipped by the reader's `SyncPolicy` (enables 1-click on-demand download).
    #[serde(default)]
    pub omitted_assets: BTreeMap<String, OmittedAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscriptionRecord {
    pub url: String,
    pub feed_id: Option<String>,
    pub title: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub last_checked_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewerSettings {
    pub theme: String,
    pub ui_locale: String,
    pub font_scale: u16,
    pub typography_override: bool,
    pub e_ink_mode: bool,
    pub allow_declared_embeds: bool,
    pub proxy_url: Option<String>,
    pub ai_provider: String,
    pub ai_base_url: String,
    pub ai_model: String,
    pub ai_target_lang: String,
    pub ai_cache_translations: bool,
    #[serde(default)]
    pub sync_policy: SyncPolicy,
}

impl Default for ViewerSettings {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            ui_locale: "en".to_string(),
            font_scale: 100,
            typography_override: false,
            e_ink_mode: false,
            allow_declared_embeds: false,
            proxy_url: None,
            ai_provider: "openai-compatible".to_string(),
            ai_base_url: "https://api.openai.com/v1".to_string(),
            ai_model: "gpt-4o-mini".to_string(),
            ai_target_lang: "Persian".to_string(),
            ai_cache_translations: true,
            sync_policy: SyncPolicy::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreSnapshot {
    pub schema_version: u32,
    pub library: BTreeMap<String, LibraryEntry>,
    pub books: BTreeMap<String, BookState>,
    pub subscriptions: BTreeMap<String, SubscriptionRecord>,
    pub settings: ViewerSettings,
}

impl Default for StoreSnapshot {
    fn default() -> Self {
        Self {
            schema_version: 1,
            library: BTreeMap::new(),
            books: BTreeMap::new(),
            subscriptions: BTreeMap::new(),
            settings: ViewerSettings::default(),
        }
    }
}

/// Atomic file-backed sidecar state store.
#[derive(Debug, Clone)]
pub struct StateStore {
    state_file: PathBuf,
    snapshot: StoreSnapshot,
}

impl StateStore {
    pub fn open(state_file: impl AsRef<Path>) -> Result<Self> {
        let state_file = state_file.as_ref().to_path_buf();
        let snapshot = if state_file.is_file() {
            let raw = std::fs::read_to_string(&state_file)?;
            serde_json::from_str(&raw)?
        } else {
            StoreSnapshot::default()
        };
        Ok(Self {
            state_file,
            snapshot,
        })
    }

    pub fn snapshot(&self) -> &StoreSnapshot {
        &self.snapshot
    }

    pub fn settings(&self) -> &ViewerSettings {
        &self.snapshot.settings
    }

    pub fn update_settings(&mut self, settings: ViewerSettings) -> Result<()> {
        self.snapshot.settings = settings;
        self.save()
    }

    /// Registers or refreshes an immutable `.oru` file in the library catalog while preserving all
    /// existing reading progress, highlights, notes, and quiz state for the same `manifest.id`.
    pub fn register_book(
        &mut self,
        oru_path: impl AsRef<Path>,
        subscription_url: Option<String>,
    ) -> Result<LibraryEntry> {
        let path = oru_path.as_ref().canonicalize()?;
        let archive = OruArchive::open(&path)?;
        let m = archive.manifest();
        let sha256 = sha256_file(&path)?;
        let size_bytes = std::fs::metadata(&path)?.len();
        let now = now_rfc3339();

        let prev = self.snapshot.library.get(&m.id);
        let entry = LibraryEntry {
            id: m.id.clone(),
            title: m.title.clone(),
            subtitle: m.subtitle.clone(),
            description: m.description.clone(),
            edition: m.edition.clone(),
            default_locale: m.default_locale.clone(),
            entry: m.entry.clone(),
            cover: m.cover.clone(),
            file_path: path,
            sha256,
            size_bytes,
            added_at: prev.map(|p| p.added_at.clone()).unwrap_or_else(|| now.clone()),
            last_opened_at: prev.and_then(|p| p.last_opened_at.clone()),
            subscription_url: subscription_url
                .or_else(|| m.subscription.as_ref().map(|s| s.feed_url.clone()))
                .or_else(|| prev.and_then(|p| p.subscription_url.clone())),
            sync_policy_fingerprint: prev.and_then(|p| p.sync_policy_fingerprint.clone()),
        };

        self.snapshot.library.insert(m.id.clone(), entry.clone());
        self.snapshot.books.entry(m.id.clone()).or_default();
        self.save()?;
        Ok(entry)
    }

    /// Validates raw `.oru` bytes (e.g. imported from Android/iOS file pickers or browser upload),
    /// writes them atomically into `books_dir`, and registers the book while preserving any
    /// existing annotations/progress for the same `manifest.id`.
    pub fn import_book_bytes(
        &mut self,
        books_dir: &Path,
        bytes: &[u8],
        subscription_url: Option<String>,
    ) -> Result<LibraryEntry> {
        std::fs::create_dir_all(books_dir)?;
        let part = books_dir.join(format!(
            "import-{}.oru.part",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::write(&part, bytes)?;

        let open_res = OruArchive::open(&part);
        let archive = match open_res {
            Ok(a) => a,
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                return Err(e.into());
            }
        };

        let safe_id: String = archive
            .manifest()
            .id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let dest = books_dir.join(format!("{safe_id}.oru"));
        drop(archive);
        std::fs::rename(&part, &dest)?;
        self.register_book(&dest, subscription_url)
    }

    pub fn remove_book(&mut self, book_id: &str, clear_state: bool) -> Result<()> {
        self.snapshot.library.remove(book_id);
        if clear_state {
            self.snapshot.books.remove(book_id);
        }
        self.save()
    }

    pub fn book_state(&self, book_id: &str) -> BookState {
        self.snapshot.books.get(book_id).cloned().unwrap_or_default()
    }

    pub fn report_progress(
        &mut self,
        book_id: &str,
        route: String,
        percent: Option<f32>,
        anchor: Option<String>,
    ) -> Result<ReadingProgress> {
        let now = now_rfc3339();
        if let Some(lib) = self.snapshot.library.get_mut(book_id) {
            lib.last_opened_at = Some(now.clone());
        }
        let progress = ReadingProgress {
            route,
            percent,
            anchor,
            updated_at: now,
        };
        let state = self.snapshot.books.entry(book_id.to_string()).or_default();
        state.progress = Some(progress.clone());
        self.save()?;
        Ok(progress)
    }

    pub fn get_kv(&self, book_id: &str, key: &str) -> Option<&serde_json::Value> {
        self.snapshot.books.get(book_id)?.guest_kv.get(key)
    }

    pub fn set_kv(
        &mut self,
        book_id: &str,
        key: String,
        value: serde_json::Value,
    ) -> Result<()> {
        if key.is_empty() || key.len() > MAX_KV_KEY_BYTES {
            return Err(StateError::InvalidKey(format!(
                "key length must be 1..={MAX_KV_KEY_BYTES} bytes"
            )));
        }

        let state = self.snapshot.books.entry(book_id.to_string()).or_default();
        let mut next_kv = state.guest_kv.clone();
        next_kv.insert(key, value);
        let serialized_len = serde_json::to_vec(&next_kv)?.len();
        if serialized_len > MAX_BOOK_KV_BYTES {
            return Err(StateError::QuotaExceeded);
        }
        state.guest_kv = next_kv;
        self.save()
    }

    pub fn delete_kv(&mut self, book_id: &str, key: &str) -> Result<()> {
        if let Some(state) = self.snapshot.books.get_mut(book_id) {
            state.guest_kv.remove(key);
            self.save()?;
        }
        Ok(())
    }

    pub fn add_annotation(
        &mut self,
        book_id: &str,
        route: String,
        quote: String,
        note: String,
        color: String,
    ) -> Result<Annotation> {
        let state = self.snapshot.books.entry(book_id.to_string()).or_default();
        let ann = Annotation {
            id: format!("ann-{}", Utc::now().timestamp_nanos_opt().unwrap_or(0)),
            route,
            quote,
            note,
            color,
            created_at: now_rfc3339(),
        };
        state.annotations.push(ann.clone());
        self.save()?;
        Ok(ann)
    }

    pub fn delete_annotation(&mut self, book_id: &str, ann_id: &str) -> Result<()> {
        if let Some(state) = self.snapshot.books.get_mut(book_id) {
            state.annotations.retain(|a| a.id != ann_id);
            self.save()?;
        }
        Ok(())
    }

    pub fn add_bookmark(&mut self, book_id: &str, route: String, title: String) -> Result<Bookmark> {
        let state = self.snapshot.books.entry(book_id.to_string()).or_default();
        let bm = Bookmark {
            id: format!("bm-{}", Utc::now().timestamp_nanos_opt().unwrap_or(0)),
            route,
            title,
            created_at: now_rfc3339(),
        };
        state.bookmarks.push(bm.clone());
        self.save()?;
        Ok(bm)
    }

    /// Resets interactive `window.oru` component state and reading progress for a book without
    /// touching the immutable `.oru` file. Optionally preserves personal notes and bookmarks.
    pub fn reset_book_state(&mut self, book_id: &str, keep_notes: bool) -> Result<()> {
        let state = self.snapshot.books.entry(book_id.to_string()).or_default();
        state.progress = None;
        state.guest_kv.clear();
        if !keep_notes {
            state.annotations.clear();
            state.bookmarks.clear();
            state.translation_cache.clear();
        }
        self.save()
    }

    pub fn get_cached_translation(&self, book_id: &str, cache_key: &str) -> Option<&str> {
        self.snapshot
            .books
            .get(book_id)?
            .translation_cache
            .get(cache_key)
            .map(String::as_str)
    }

    pub fn put_cached_translation(
        &mut self,
        book_id: &str,
        cache_key: String,
        translated: String,
    ) -> Result<()> {
        let state = self.snapshot.books.entry(book_id.to_string()).or_default();
        state.translation_cache.insert(cache_key, translated);
        self.save()
    }

    pub fn upsert_subscription(&mut self, rec: SubscriptionRecord) -> Result<()> {
        self.snapshot.subscriptions.insert(rec.url.clone(), rec);
        self.save()
    }

    pub fn remove_subscription(&mut self, url: &str) -> Result<()> {
        self.snapshot.subscriptions.remove(url);
        self.save()
    }

    pub fn set_omitted_assets(
        &mut self,
        book_id: &str,
        omitted: BTreeMap<String, OmittedAsset>,
    ) -> Result<()> {
        let state = self.snapshot.books.entry(book_id.to_string()).or_default();
        state.omitted_assets = omitted;
        self.save()
    }

    pub fn remove_omitted_asset(&mut self, book_id: &str, path: &str) -> Result<()> {
        if let Some(state) = self.snapshot.books.get_mut(book_id) {
            state.omitted_assets.remove(path);
            self.save()?;
        }
        Ok(())
    }

    pub fn omitted_asset(&self, book_id: &str, path: &str) -> Option<&OmittedAsset> {
        self.snapshot.books.get(book_id)?.omitted_assets.get(path)
    }

    pub fn set_book_sync_policy_fingerprint(
        &mut self,
        book_id: &str,
        fp: Option<String>,
    ) -> Result<()> {
        if let Some(lib) = self.snapshot.library.get_mut(book_id) {
            lib.sync_policy_fingerprint = fp;
            self.save()?;
        }
        Ok(())
    }

    pub fn export_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(&self.snapshot)?)
    }

    pub fn import_json(&mut self, json: &str) -> Result<()> {
        let imported: StoreSnapshot = serde_json::from_str(json)?;
        for (book_id, bstate) in imported.books {
            self.snapshot.books.insert(book_id, bstate);
        }
        for (url, sub) in imported.subscriptions {
            self.snapshot.subscriptions.entry(url).or_insert(sub);
        }
        self.save()
    }

    fn save(&self) -> Result<()> {
        if let Some(parent) = self.state_file.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let tmp = self.state_file.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(&self.snapshot)?;
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &self.state_file)?;
        Ok(())
    }
}

fn now_rfc3339() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    #[test]
    fn enforces_kv_quota_and_supports_reset_preserving_notes() {
        let dir = TempDir::new().unwrap();
        let mut store = StateStore::open(dir.path().join("state.json")).unwrap();
        let book_id = "org.oru.test.book";

        store
            .set_kv(book_id, "quiz:1".into(), json!({"selected": 1, "solved": true}))
            .unwrap();
        store
            .add_annotation(
                book_id,
                "site/fa/index.html".into(),
                "نکته مهم".into(),
                "یادداشت شخصی".into(),
                "amber".into(),
            )
            .unwrap();

        // Oversized KV payload must fail cleanly.
        let huge = "x".repeat(MAX_BOOK_KV_BYTES + 10);
        let err = store.set_kv(book_id, "huge".into(), json!(huge)).unwrap_err();
        assert!(matches!(err, StateError::QuotaExceeded));

        // Reset progress/quiz while keeping notes.
        store.reset_book_state(book_id, true).unwrap();
        assert!(store.get_kv(book_id, "quiz:1").is_none());
        assert_eq!(store.book_state(book_id).annotations.len(), 1);
    }
}
