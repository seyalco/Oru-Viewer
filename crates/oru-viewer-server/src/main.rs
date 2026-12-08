//! Local loopback runner for Oru Viewer (`oru-viewer`).
//!
//! Streams immutable `.oru` archives directly from their ZIP central directory with `HTTP 206`
//! byte-range support, strict per-book CSP headers, an injected `window.oru` v1 capability bridge,
//! sidecar state persistence, serverless `oru-feed.json` sync, and host-only BYOK AI translation.

use axum::extract::{DefaultBodyLimit, Path as AxumPath, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use clap::Parser;
use oru_format::{
    build_book_csp, inject_guest_bridge_html, parse_http_range_header, resolve_site_path,
    OruArchive, SyncAssetCategory,
};
use oru_state::{StateStore, ViewerSettings};
use oru_subscribe::{fetch_omitted_asset, sync_subscription};
use oru_translate::{translate_passage, MemorySecretStore, SecretStore, TranslateRequest};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;

const UI_INDEX_HTML: &str = include_str!("../../../ui/index.html");
const UI_STYLES_CSS: &str = include_str!("../../../ui/styles.css");
const UI_APP_JS: &str = include_str!("../../../ui/app.js");
const UI_MANIFEST: &str = include_str!("../../../ui/manifest.webmanifest");

#[derive(Parser)]
#[command(
    name = "oru-viewer",
    version,
    about = "Oru Viewer — zero-extract reader and serverless subscription library for .oru interactive Astro books."
)]
struct Cli {
    /// Optional `.oru` book files to register immediately on launch.
    books: Vec<PathBuf>,

    /// Loopback bind port (default 3340).
    #[arg(long, default_value_t = 3340)]
    port: u16,

    /// Custom state directory (defaults to OS app data directory).
    #[arg(long)]
    data_dir: Option<PathBuf>,
}

#[derive(Clone)]
pub struct AppState {
    pub store: Arc<RwLock<StateStore>>,
    pub archives: Arc<RwLock<HashMap<String, OruArchive>>>,
    pub books_dir: PathBuf,
    pub secrets: Arc<dyn SecretStore>,
}

impl AppState {
    pub fn new(data_dir: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        let state_file = data_dir.join("oru-state.json");
        let books_dir = data_dir.join("books");
        std::fs::create_dir_all(&books_dir)?;
        let store = StateStore::open(&state_file)?;

        let mut archives = HashMap::new();
        for (id, entry) in &store.snapshot().library {
            if let Ok(arc) = OruArchive::open(&entry.file_path) {
                archives.insert(id.clone(), arc);
            }
        }

        Ok(Self {
            store: Arc::new(RwLock::new(store)),
            archives: Arc::new(RwLock::new(archives)),
            books_dir,
            secrets: Arc::new(MemorySecretStore::default()),
        })
    }
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/", get(serve_ui_index))
        .route("/styles.css", get(serve_ui_css))
        .route("/app.js", get(serve_ui_js))
        .route("/manifest.webmanifest", get(serve_ui_manifest))
        .route("/api/snapshot", get(api_snapshot))
        .route("/api/library/open", post(api_open_book))
        .route(
            "/api/library/import",
            post(api_import_book).layer(DefaultBodyLimit::max(256 * 1024 * 1024)),
        )
        .route("/api/books/{id}/manifest", get(api_book_manifest))
        .route("/api/books/{id}/kv/{key}", get(api_get_kv).put(api_set_kv).delete(api_delete_kv))
        .route("/api/books/{id}/progress", post(api_report_progress))
        .route("/api/books/{id}/annotations", post(api_add_annotation))
        .route("/api/books/{id}/bookmarks", post(api_add_bookmark))
        .route("/api/books/{id}/reset", post(api_reset_book))
        .route("/api/books/{id}/fetch-asset", post(api_fetch_omitted_asset))
        .route("/api/subscriptions/sync", post(api_sync_subscription))
        .route("/api/translate", post(api_translate))
        .route("/api/settings", post(api_update_settings))
        .route("/api/backup/export", get(api_export_backup))
        .route("/books/{id}/{*path}", get(serve_book_entry))
        .with_state(state)
}

async fn serve_ui_index() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        UI_INDEX_HTML,
    )
}

async fn serve_ui_css() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        UI_STYLES_CSS,
    )
}

async fn serve_ui_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        UI_APP_JS,
    )
}

async fn serve_ui_manifest() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/manifest+json; charset=utf-8")],
        UI_MANIFEST,
    )
}

async fn api_snapshot(State(state): State<AppState>) -> impl IntoResponse {
    let guard = state.store.read().await;
    Json(guard.snapshot().clone())
}

#[derive(Deserialize)]
struct OpenBookBody {
    path: PathBuf,
}

async fn api_open_book(
    State(state): State<AppState>,
    Json(body): Json<OpenBookBody>,
) -> Response {
    let mut store = state.store.write().await;
    match store.register_book(&body.path, None) {
        Ok(entry) => {
            if let Ok(arc) = OruArchive::open(&entry.file_path) {
                state.archives.write().await.insert(entry.id.clone(), arc);
            }
            (StatusCode::OK, Json(entry)).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct ImportBookBody {
    bytes_base64: String,
}

async fn api_import_book(
    State(state): State<AppState>,
    Json(body): Json<ImportBookBody>,
) -> Response {
    let bytes = match base64::engine::general_purpose::STANDARD.decode(&body.bytes_base64) {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("invalid base64: {e}") })),
            )
                .into_response()
        }
    };
    let mut store = state.store.write().await;
    match store.import_book_bytes(&state.books_dir, &bytes, None) {
        Ok(entry) => {
            if let Ok(arc) = OruArchive::open(&entry.file_path) {
                state.archives.write().await.insert(entry.id.clone(), arc);
            }
            (StatusCode::OK, Json(entry)).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_book_manifest(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let archives = state.archives.read().await;
    if let Some(arc) = archives.get(&id) {
        return (StatusCode::OK, Json(arc.manifest().clone())).into_response();
    }
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": format!("book '{id}' not loaded") })),
    )
        .into_response()
}

async fn api_get_kv(
    State(state): State<AppState>,
    AxumPath((id, key)): AxumPath<(String, String)>,
) -> impl IntoResponse {
    let store = state.store.read().await;
    let val = store.get_kv(&id, &key).cloned();
    Json(json!({ "value": val }))
}

#[derive(Deserialize)]
struct KvBody {
    value: serde_json::Value,
}

async fn api_set_kv(
    State(state): State<AppState>,
    AxumPath((id, key)): AxumPath<(String, String)>,
    Json(body): Json<KvBody>,
) -> Response {
    let mut store = state.store.write().await;
    match store.set_kv(&id, key, body.value) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_delete_kv(
    State(state): State<AppState>,
    AxumPath((id, key)): AxumPath<(String, String)>,
) -> Response {
    let mut store = state.store.write().await;
    match store.delete_kv(&id, &key) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct ProgressBody {
    route: String,
    percent: Option<f32>,
    anchor: Option<String>,
}

async fn api_report_progress(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<ProgressBody>,
) -> Response {
    let mut store = state.store.write().await;
    match store.report_progress(&id, body.route, body.percent, body.anchor) {
        Ok(p) => (StatusCode::OK, Json(p)).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct AnnotationBody {
    route: String,
    quote: String,
    note: String,
    color: String,
}

async fn api_add_annotation(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<AnnotationBody>,
) -> Response {
    let mut store = state.store.write().await;
    match store.add_annotation(&id, body.route, body.quote, body.note, body.color) {
        Ok(a) => (StatusCode::OK, Json(a)).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct BookmarkBody {
    route: String,
    title: String,
}

async fn api_add_bookmark(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<BookmarkBody>,
) -> Response {
    let mut store = state.store.write().await;
    match store.add_bookmark(&id, body.route, body.title) {
        Ok(b) => (StatusCode::OK, Json(b)).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct ResetBody {
    keep_notes: bool,
}

async fn api_reset_book(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<ResetBody>,
) -> Response {
    let mut store = state.store.write().await;
    match store.reset_book_state(&id, body.keep_notes) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct FetchAssetBody {
    path: String,
}

async fn api_fetch_omitted_asset(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<FetchAssetBody>,
) -> Response {
    let mut store = state.store.write().await;
    match fetch_omitted_asset(&id, &body.path, &mut store).await {
        Ok(fetched) => {
            if let Some(lib) = store.snapshot().library.get(&id) {
                if let Ok(arc) = OruArchive::open(&lib.file_path) {
                    state.archives.write().await.insert(id.clone(), arc);
                }
            }
            (StatusCode::OK, Json(fetched)).into_response()
        }
        Err(e) => (StatusCode::BAD_GATEWAY, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct SyncBody {
    url: String,
}

async fn api_sync_subscription(
    State(state): State<AppState>,
    Json(body): Json<SyncBody>,
) -> Response {
    let mut store = state.store.write().await;
    match sync_subscription(&body.url, &state.books_dir, &mut store).await {
        Ok(outcome) => {
            let mut arcs = state.archives.write().await;
            for book_id in &outcome.updated_books {
                if let Some(lib) = store.snapshot().library.get(book_id) {
                    if let Ok(arc) = OruArchive::open(&lib.file_path) {
                        arcs.insert(book_id.clone(), arc);
                    }
                }
            }
            (StatusCode::OK, Json(outcome)).into_response()
        }
        Err(e) => (StatusCode::BAD_GATEWAY, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_translate(
    State(state): State<AppState>,
    Json(req): Json<TranslateRequest>,
) -> Response {
    let mut store = state.store.write().await;
    match translate_passage(&req, &mut store, &state.secrets).await {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct UpdateSettingsBody {
    settings: ViewerSettings,
    api_key: Option<String>,
}

async fn api_update_settings(
    State(state): State<AppState>,
    Json(body): Json<UpdateSettingsBody>,
) -> Response {
    if let Some(key) = body.api_key.filter(|k| !k.trim().is_empty()) {
        state
            .secrets
            .set_secret(&format!("ai_key:{}", body.settings.ai_provider), &key);
    }
    let mut store = state.store.write().await;
    match store.update_settings(body.settings) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_export_backup(State(state): State<AppState>) -> Response {
    let store = state.store.read().await;
    match store.export_json() {
        Ok(json_str) => (
            [
                (header::CONTENT_TYPE, "application/json; charset=utf-8"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"oru-state-backup.json\"",
                ),
            ],
            json_str,
        )
            .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// Streams `.oru` entries zero-extract with `HTTP 206 Partial Content`, strict CSP headers,
/// `X-Content-Type-Options: nosniff`, and an injected frozen `window.oru` v1 capability bridge
/// into HTML documents.
async fn serve_book_entry(
    State(state): State<AppState>,
    AxumPath((id, req_path)): AxumPath<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let archives = state.archives.read().await;
    let Some(archive) = archives.get(&id) else {
        return (StatusCode::NOT_FOUND, "book not loaded").into_response();
    };

    // Allow fetching root cover (e.g., cover.svg / cover.webp) or site/** entries cleanly.
    let lookup_path = if archive.manifest().cover.as_deref() == Some(req_path.as_str()) {
        req_path.clone()
    } else {
        match resolve_site_path(&req_path) {
            Ok(p) => p,
            Err(_) => return (StatusCode::BAD_REQUEST, "unsafe path").into_response(),
        }
    };

    let Some(meta) = archive.lookup(&lookup_path) else {
        // If this entry was intentionally skipped by the reader's SyncPolicy, return a clean
        // inline SVG placeholder for images so pages never render broken image icons.
        if let Some(omitted) = state.store.read().await.omitted_asset(&id, &lookup_path).cloned() {
            if omitted.category == SyncAssetCategory::Image {
                let kb = (omitted.size as f64) / 1024.0;
                let size_label = if kb >= 1024.0 {
                    format!("{:.1} MB", kb / 1024.0)
                } else {
                    format!("{:.0} KB", kb)
                };
                let svg = format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 220" width="640" height="220">
  <rect width="640" height="220" rx="16" fill="#1e293b" stroke="#475569" stroke-width="2" stroke-dasharray="8 6"/>
  <text x="320" y="96" text-anchor="middle" fill="#e2e8f0" font-family="system-ui, sans-serif" font-size="20" font-weight="700">Image skipped by Sync Filter ({size_label})</text>
  <text x="320" y="132" text-anchor="middle" fill="#94a3b8" font-family="system-ui, sans-serif" font-size="14">Open "Skipped Media" in Oru Viewer to download this file on demand</text>
</svg>"##
                );
                return (
                    StatusCode::OK,
                    [
                        (header::CONTENT_TYPE, "image/svg+xml; charset=utf-8"),
                        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                    ],
                    svg,
                )
                    .into_response();
            }
        }
        return (StatusCode::NOT_FOUND, "entry not found in .oru archive").into_response();
    };

    let settings = state.store.read().await.settings().clone();

    // Handle HTTP 206 byte-range requests (critical for STORE-packed video/audio).
    if let Some(range_val) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        match parse_http_range_header(range_val, meta.uncompressed_size) {
            Ok((start, end)) => match archive.read_range(&meta.path, start, Some(end)) {
                Ok(slice) => {
                    let mut resp_headers = HeaderMap::new();
                    resp_headers.insert(
                        header::CONTENT_TYPE,
                        HeaderValue::from_static(slice.mime_type),
                    );
                    resp_headers.insert(
                        header::ACCEPT_RANGES,
                        HeaderValue::from_static("bytes"),
                    );
                    resp_headers.insert(
                        header::CONTENT_RANGE,
                        HeaderValue::from_str(&format!(
                            "bytes {}-{}/{}",
                            slice.start, slice.end_inclusive, slice.total_size
                        ))
                        .unwrap(),
                    );
                    resp_headers.insert(
                        header::X_CONTENT_TYPE_OPTIONS,
                        HeaderValue::from_static("nosniff"),
                    );
                    return (StatusCode::PARTIAL_CONTENT, resp_headers, slice.bytes).into_response();
                }
                Err(_) => return (StatusCode::RANGE_NOT_SATISFIABLE, "invalid range").into_response(),
            },
            Err(_) => return (StatusCode::RANGE_NOT_SATISFIABLE, "invalid range").into_response(),
        }
    }

    let payload = match archive.read_entry(&meta.path) {
        Ok(p) => p,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };

    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(payload.mime_type),
    );
    resp_headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    resp_headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );

    if payload.mime_type.starts_with("text/html") {
        let csp = build_book_csp(archive.manifest(), settings.allow_declared_embeds);
        if let Ok(val) = HeaderValue::from_str(&csp) {
            resp_headers.insert(header::CONTENT_SECURITY_POLICY, val);
        }
        let html = inject_guest_bridge_html(
            &String::from_utf8_lossy(&payload.bytes),
            &settings.theme,
            settings.typography_override,
            settings.font_scale,
        );
        return (StatusCode::OK, resp_headers, html).into_response();
    }

    (StatusCode::OK, resp_headers, payload.bytes).into_response()
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let data_dir = cli.data_dir.unwrap_or_else(|| {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("oru-viewer")
    });

    let state = AppState::new(data_dir)?;
    for book_path in &cli.books {
        let mut store = state.store.write().await;
        match store.register_book(book_path, None) {
            Ok(entry) => {
                if let Ok(arc) = OruArchive::open(&entry.file_path) {
                    state.archives.write().await.insert(entry.id.clone(), arc);
                }
                println!("Loaded .oru book: {} ({})", entry.title, entry.id);
            }
            Err(e) => eprintln!("Warning: could not open '{}': {e}", book_path.display()),
        }
    }

    let addr = SocketAddr::from(([127, 0, 0, 1], cli.port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!("Oru Viewer running at http://{addr}");
    axum::serve(listener, build_router(state)).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use oru_format::{Manifest, Permissions, ReadingMode};
    use std::collections::BTreeMap;
    use std::io::Write;
    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    #[tokio::test]
    async fn streams_200_csp_bridge_and_206_byte_ranges_end_to_end() {
        let dir = TempDir::new().unwrap();
        let oru_path = dir.path().join("demo.oru");
        {
            let mut zw = ZipWriter::new(std::fs::File::create(&oru_path).unwrap());
            let manifest = Manifest {
                oru_version: "1.0".into(),
                id: "org.oru.e2e".into(),
                title: "E2E Demo".into(),
                subtitle: None,
                description: None,
                authors: vec![],
                license: None,
                edition: "1.0.0".into(),
                published_at: None,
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
            let def = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            let sto = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            zw.start_file("manifest.json", def).unwrap();
            zw.write_all(&serde_json::to_vec(&manifest).unwrap()).unwrap();
            zw.start_file("site/index.html", def).unwrap();
            zw.write_all(b"<!doctype html><html><head><title>Hi</title></head><body>OK</body></html>").unwrap();
            zw.start_file("site/media/clip.mp4", sto).unwrap();
            zw.write_all(b"0123456789ABCDEF").unwrap();
            zw.finish().unwrap();
        }

        let state = AppState::new(dir.path().join("data")).unwrap();
        {
            let mut store = state.store.write().await;
            let lib = store.register_book(&oru_path, None).unwrap();
            state
                .archives
                .write()
                .await
                .insert(lib.id.clone(), OruArchive::open(&lib.file_path).unwrap());
        }

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, build_router(state)).await.unwrap();
        });

        let client = reqwest::Client::new();

        // 1. HTML entry includes strict CSP & injected frozen window.oru bridge.
        let r_html = client
            .get(format!("http://{addr}/books/org.oru.e2e/site/index.html"))
            .send()
            .await
            .unwrap();
        assert_eq!(r_html.status(), StatusCode::OK);
        assert!(r_html.headers().contains_key(header::CONTENT_SECURITY_POLICY));
        assert_eq!(
            r_html.headers().get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
            "nosniff"
        );
        let body = r_html.text().await.unwrap();
        assert!(body.contains("Object.defineProperty(window, 'oru'"));

        // 2. STORE-packed MP4 supports HTTP 206 Partial Content byte-range streaming.
        let r_range = client
            .get(format!("http://{addr}/books/org.oru.e2e/site/media/clip.mp4"))
            .header(header::RANGE, "bytes=10-15")
            .send()
            .await
            .unwrap();
        assert_eq!(r_range.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            r_range.headers().get(header::CONTENT_RANGE).unwrap(),
            "bytes 10-15/16"
        );
        assert_eq!(r_range.bytes().await.unwrap().as_ref(), b"ABCDEF");
    }
}
