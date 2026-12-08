use base64::Engine;
use oru_format::{
    build_book_csp, inject_guest_bridge_html, parse_http_range_header, resolve_site_path,
    Manifest, OmittedAsset, OruArchive,
};
use oru_state::{
    Annotation, Bookmark, LibraryEntry, ReadingProgress, StateStore, StoreSnapshot, ViewerSettings,
};
use oru_subscribe::{fetch_omitted_asset, sync_subscription, FeedCheckOutcome};
use oru_translate::{
    translate_passage, MemorySecretStore, SecretStore, TranslateRequest, TranslateResponse,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock as StdRwLock};
use tauri::http::{header, Response, StatusCode};
use tauri::{Manager, State};
use tokio::sync::RwLock as AsyncRwLock;

struct ViewerHost {
    store: AsyncRwLock<StateStore>,
    /// Sync mirror of open archive indexes & read-only settings for the synchronous `oru://` protocol handler.
    archives: StdRwLock<HashMap<String, OruArchive>>,
    protocol_settings: StdRwLock<ViewerSettings>,
    books_dir: PathBuf,
    secrets: Arc<dyn SecretStore>,
}

#[tauri::command]
async fn cmd_snapshot(host: State<'_, Arc<ViewerHost>>) -> Result<StoreSnapshot, String> {
    Ok(host.store.read().await.snapshot().clone())
}

#[tauri::command]
async fn cmd_open_book(
    host: State<'_, Arc<ViewerHost>>,
    path: String,
) -> Result<LibraryEntry, String> {
    let mut store = host.store.write().await;
    let entry = store
        .register_book(PathBuf::from(path), None)
        .map_err(|e| e.to_string())?;
    if let Ok(arc) = OruArchive::open(&entry.file_path) {
        host.archives
            .write()
            .map_err(|e| e.to_string())?
            .insert(entry.id.clone(), arc);
    }
    Ok(entry)
}

#[tauri::command]
async fn cmd_import_book_bytes(
    host: State<'_, Arc<ViewerHost>>,
    bytes_base64: String,
) -> Result<LibraryEntry, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&bytes_base64)
        .map_err(|e| format!("invalid base64: {e}"))?;
    let mut store = host.store.write().await;
    let entry = store
        .import_book_bytes(&host.books_dir, &bytes, None)
        .map_err(|e| e.to_string())?;
    if let Ok(arc) = OruArchive::open(&entry.file_path) {
        host.archives
            .write()
            .map_err(|e| e.to_string())?
            .insert(entry.id.clone(), arc);
    }
    Ok(entry)
}

#[tauri::command]
async fn cmd_book_manifest(
    host: State<'_, Arc<ViewerHost>>,
    book_id: String,
) -> Result<Manifest, String> {
    let arcs = host.archives.read().map_err(|e| e.to_string())?;
    arcs.get(&book_id)
        .map(|a| a.manifest().clone())
        .ok_or_else(|| format!("book '{book_id}' not loaded"))
}

#[tauri::command]
async fn cmd_get_kv(
    host: State<'_, Arc<ViewerHost>>,
    book_id: String,
    key: String,
) -> Result<Option<serde_json::Value>, String> {
    Ok(host.store.read().await.get_kv(&book_id, &key).cloned())
}

#[tauri::command]
async fn cmd_set_kv(
    host: State<'_, Arc<ViewerHost>>,
    book_id: String,
    key: String,
    value: serde_json::Value,
) -> Result<(), String> {
    host.store
        .write()
        .await
        .set_kv(&book_id, key, value)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_delete_kv(
    host: State<'_, Arc<ViewerHost>>,
    book_id: String,
    key: String,
) -> Result<(), String> {
    host.store
        .write()
        .await
        .delete_kv(&book_id, &key)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_report_progress(
    host: State<'_, Arc<ViewerHost>>,
    book_id: String,
    route: String,
    percent: Option<f32>,
    anchor: Option<String>,
) -> Result<ReadingProgress, String> {
    host.store
        .write()
        .await
        .report_progress(&book_id, route, percent, anchor)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_add_annotation(
    host: State<'_, Arc<ViewerHost>>,
    book_id: String,
    route: String,
    quote: String,
    note: String,
    color: String,
) -> Result<Annotation, String> {
    host.store
        .write()
        .await
        .add_annotation(&book_id, route, quote, note, color)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_add_bookmark(
    host: State<'_, Arc<ViewerHost>>,
    book_id: String,
    route: String,
    title: String,
) -> Result<Bookmark, String> {
    host.store
        .write()
        .await
        .add_bookmark(&book_id, route, title)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_reset_book(
    host: State<'_, Arc<ViewerHost>>,
    book_id: String,
    keep_notes: bool,
) -> Result<(), String> {
    host.store
        .write()
        .await
        .reset_book_state(&book_id, keep_notes)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_fetch_omitted_asset(
    host: State<'_, Arc<ViewerHost>>,
    book_id: String,
    path: String,
) -> Result<OmittedAsset, String> {
    let mut store = host.store.write().await;
    let fetched = fetch_omitted_asset(&book_id, &path, &mut store)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(lib) = store.snapshot().library.get(&book_id) {
        if let Ok(arc) = OruArchive::open(&lib.file_path) {
            host.archives
                .write()
                .map_err(|e| e.to_string())?
                .insert(book_id, arc);
        }
    }
    Ok(fetched)
}

#[tauri::command]
async fn cmd_sync_subscription(
    host: State<'_, Arc<ViewerHost>>,
    url: String,
) -> Result<FeedCheckOutcome, String> {
    let mut store = host.store.write().await;
    let outcome = sync_subscription(&url, &host.books_dir, &mut store)
        .await
        .map_err(|e| e.to_string())?;
    let mut arcs = host.archives.write().map_err(|e| e.to_string())?;
    for book_id in &outcome.updated_books {
        if let Some(lib) = store.snapshot().library.get(book_id) {
            if let Ok(arc) = OruArchive::open(&lib.file_path) {
                arcs.insert(book_id.clone(), arc);
            }
        }
    }
    Ok(outcome)
}

#[tauri::command]
async fn cmd_translate(
    host: State<'_, Arc<ViewerHost>>,
    req: TranslateRequest,
) -> Result<TranslateResponse, String> {
    let mut store = host.store.write().await;
    translate_passage(&req, &mut store, &host.secrets)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_update_settings(
    host: State<'_, Arc<ViewerHost>>,
    settings: ViewerSettings,
    api_key: Option<String>,
) -> Result<(), String> {
    if let Some(key) = api_key.filter(|k| !k.trim().is_empty()) {
        host.secrets
            .set_secret(&format!("ai_key:{}", settings.ai_provider), &key);
    }
    if let Ok(mut ps) = host.protocol_settings.write() {
        *ps = settings.clone();
    }
    host.store
        .write()
        .await
        .update_settings(settings)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_export_backup(host: State<'_, Arc<ViewerHost>>) -> Result<String, String> {
    host.store
        .read()
        .await
        .export_json()
        .map_err(|e| e.to_string())
}

fn percent_decode_segment(input: &str) -> String {
    let mut out = Vec::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from("."));
            let books_dir = data_dir.join("books");
            let _ = std::fs::create_dir_all(&books_dir);

            let store = StateStore::open(data_dir.join("oru-state.json"))
                .expect("failed to initialize Oru Viewer state store");
            let initial_settings = store.settings().clone();

            let mut archives = HashMap::new();
            for (id, entry) in &store.snapshot().library {
                if let Ok(arc) = OruArchive::open(&entry.file_path) {
                    archives.insert(id.clone(), arc);
                }
            }

            let host = Arc::new(ViewerHost {
                store: AsyncRwLock::new(store),
                archives: StdRwLock::new(archives),
                protocol_settings: StdRwLock::new(initial_settings),
                books_dir,
                secrets: Arc::new(MemorySecretStore::default()),
            });
            app.manage(host);
            Ok(())
        })
        .register_uri_scheme_protocol("oru", |ctx, req| {
            let host = ctx.app_handle().state::<Arc<ViewerHost>>();
            let raw_path = req.uri().path().trim_start_matches('/');
            let Some((raw_book_id, req_path)) = raw_path.split_once('/') else {
                return Response::builder()
                    .status(StatusCode::BAD_REQUEST)
                    .body(b"expected /<book-id>/<path>".to_vec())
                    .unwrap();
            };
            let book_id = percent_decode_segment(raw_book_id);

            let archives = host.archives.read().unwrap();
            let Some(archive) = archives.get(&book_id) else {
                return Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .body(b"book not loaded".to_vec())
                    .unwrap();
            };

            let lookup_path = if archive.manifest().cover.as_deref() == Some(req_path) {
                req_path.to_string()
            } else {
                match resolve_site_path(req_path) {
                    Ok(p) => p,
                    Err(_) => {
                        return Response::builder()
                            .status(StatusCode::BAD_REQUEST)
                            .body(b"unsafe path".to_vec())
                            .unwrap();
                    }
                }
            };

            let Some(meta) = archive.lookup(&lookup_path) else {
                return Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .body(b"entry not found".to_vec())
                    .unwrap();
            };

            if let Some(range_val) = req.headers().get(header::RANGE).and_then(|v| v.to_str().ok()) {
                if let Ok((start, end)) = parse_http_range_header(range_val, meta.uncompressed_size) {
                    if let Ok(slice) = archive.read_range(&meta.path, start, Some(end)) {
                        return Response::builder()
                            .status(StatusCode::PARTIAL_CONTENT)
                            .header(header::CONTENT_TYPE, slice.mime_type)
                            .header(header::ACCEPT_RANGES, "bytes")
                            .header(
                                header::CONTENT_RANGE,
                                format!("bytes {}-{}/{}", slice.start, slice.end_inclusive, slice.total_size),
                            )
                            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
                            .body(slice.bytes)
                            .unwrap();
                    }
                }
            }

            let Ok(payload) = archive.read_entry(&meta.path) else {
                return Response::builder()
                    .status(StatusCode::INTERNAL_SERVER_ERROR)
                    .body(b"read error".to_vec())
                    .unwrap();
            };

            let mut builder = Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, payload.mime_type)
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");

            if payload.mime_type.starts_with("text/html") {
                let settings = host
                    .protocol_settings
                    .read()
                    .map(|s| s.clone())
                    .unwrap_or_default();
                let csp = build_book_csp(archive.manifest(), settings.allow_declared_embeds);
                builder = builder.header(header::CONTENT_SECURITY_POLICY, csp);
                let html = inject_guest_bridge_html(
                    &String::from_utf8_lossy(&payload.bytes),
                    &settings.theme,
                    settings.typography_override,
                    settings.font_scale,
                );
                return builder.body(html.into_bytes()).unwrap();
            }

            builder.body(payload.bytes).unwrap()
        })
        .invoke_handler(tauri::generate_handler![
            cmd_snapshot,
            cmd_open_book,
            cmd_import_book_bytes,
            cmd_book_manifest,
            cmd_get_kv,
            cmd_set_kv,
            cmd_delete_kv,
            cmd_report_progress,
            cmd_add_annotation,
            cmd_add_bookmark,
            cmd_reset_book,
            cmd_fetch_omitted_asset,
            cmd_sync_subscription,
            cmd_translate,
            cmd_update_settings,
            cmd_export_backup
        ])
        .run(tauri::generate_context!())
        .expect("error while running Oru Viewer");
}
