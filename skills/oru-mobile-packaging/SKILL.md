---
name: oru-mobile-packaging
description: >-
  Maintain, debug, or package Oru Viewer's unified Tauri v2 mobile builds
  (Android APK/AAB and iOS IPA) including custom oru:// URI routing on Android
  WebView, scoped-storage .oru import, safe-area touch UI, and mobile CI. Use
  whenever changing apps/viewer-tauri, mobile CSS breakpoints, or build-mobile.yml.
---

# Unified Mobile Packaging (Android & iOS via Tauri v2)

Read [../../docs/mobile.md](../../docs/mobile.md) and [../../docs/foundation/006-unified-cross-platform-ui.md](../../docs/foundation/006-unified-cross-platform-ui.md) first.

## Key Mobile Invariants

1. **Always Resolve App Data via Tauri `app.path().app_data_dir()`:**
   - Never rely on `dirs::data_local_dir()` inside `apps/viewer-tauri`; on Android and iOS only Tauri's `Manager::path().app_data_dir()` resolves the sandboxed app storage directory cleanly.
2. **Use Path-Prefixed `oru` Scheme URLs (`/<book-id>/<archive-path>`):**
   - Android WebView and Windows WebView2 expose custom protocols as `http://oru.localhost/...`, whereas iOS/macOS/Linux expose `oru://localhost/...`. Always pass `<book-id>` as the first percent-encoded path segment, never the URI authority/host.
3. **Never Expose Tauri IPC to Guest Books:**
   - Guest `.oru` pages communicate strictly via `window.parent.postMessage({ type: 'oru:rpc', ... })`, validated in `ui/app.js` against `ev.source === bookFrame.contentWindow`.
4. **Scoped-Storage Import Only:**
   - On Android/iOS, import `.oru` archives via `cmd_import_book_bytes` (validated by `OruArchive::open` before atomic rename into `books/`). Never request broad legacy `MANAGE_EXTERNAL_STORAGE` permissions.
5. **Responsive Touch Ergonomics & RTL:**
   - Keep bottom tab bar navigation active below `768px` with `env(safe-area-inset-bottom)` padding, minimum `44px` tap targets, and logical CSS properties (`inline-start`, `inline-end`) so Persian RTL and English LTR layouts remain symmetrical on mobile screens.

## Verification Checklist

- Confirm `cargo test --workspace` passes with zero warnings.
- Verify `.github/workflows/build-mobile.yml` succeeds on `ubuntu-latest` and uploads the generated `aarch64` Android APK artifact cleanly.
