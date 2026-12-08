use oru_format::{build_book_csp, parse_http_range_header, resolve_site_path, OruArchive};
use oru_state::{StateStore, StoreSnapshot, ViewerSettings};
use oru_translate::{MemorySecretStore, SecretStore};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tauri::http::{header, Response, StatusCode};
use tauri::State;

struct ViewerHost {
    store: RwLock<StateStore>,
    archives: RwLock<HashMap<String, OruArchive>>,
    secrets: Arc<dyn SecretStore>,
}

#[tauri::command]
fn cmd_snapshot(host: State<'_, Arc<ViewerHost>>) -> Result<StoreSnapshot, String> {
    let guard = host.store.read().map_err(|e| e.to_string())?;
    Ok(guard.snapshot().clone())
}

#[tauri::command]
fn cmd_open_book(host: State<'_, Arc<ViewerHost>>, path: String) -> Result<oru_state::LibraryEntry, String> {
    let mut store = host.store.write().map_err(|e| e.to_string())?;
    let entry = store.register_book(PathBuf::from(path), None).map_err(|e| e.to_string())?;
    if let Ok(arc) = OruArchive::open(&entry.file_path) {
        host.archives
            .write()
            .map_err(|e| e.to_string())?
            .insert(entry.id.clone(), arc);
    }
    Ok(entry)
}

#[tauri::command]
fn cmd_update_settings(
    host: State<'_, Arc<ViewerHost>>,
    settings: ViewerSettings,
    api_key: Option<String>,
) -> Result<(), String> {
    if let Some(key) = api_key.filter(|k| !k.trim().is_empty()) {
        host.secrets
            .set_secret(&format!("ai_key:{}", settings.ai_provider), &key);
    }
    let mut store = host.store.write().map_err(|e| e.to_string())?;
    store.update_settings(settings).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("oru-viewer");
    let _ = std::fs::create_dir_all(&data_dir);
    let store = StateStore::open(data_dir.join("oru-state.json"))
        .expect("failed to initialize Oru Viewer state store");

    let mut archives = HashMap::new();
    for (id, entry) in &store.snapshot().library {
        if let Ok(arc) = OruArchive::open(&entry.file_path) {
            archives.insert(id.clone(), arc);
        }
    }

    let host = Arc::new(ViewerHost {
        store: RwLock::new(store),
        archives: RwLock::new(archives),
        secrets: Arc::new(MemorySecretStore::default()),
    });
    let proto_host = Arc::clone(&host);

    tauri::Builder::default()
        .manage(host)
        .register_uri_scheme_protocol("oru", move |_ctx, req| {
            let uri = req.uri();
            let book_id = uri.host().unwrap_or("");
            let req_path = uri.path().trim_start_matches('/');

            let archives = proto_host.archives.read().unwrap();
            let Some(archive) = archives.get(book_id) else {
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
                let allow_embeds = proto_host
                    .store
                    .read()
                    .map(|s| s.settings().allow_declared_embeds)
                    .unwrap_or(false);
                let csp = build_book_csp(archive.manifest(), allow_embeds);
                builder = builder.header(header::CONTENT_SECURITY_POLICY, csp);
            }

            builder.body(payload.bytes).unwrap()
        })
        .invoke_handler(tauri::generate_handler![
            cmd_snapshot,
            cmd_open_book,
            cmd_update_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running Oru Viewer");
}
