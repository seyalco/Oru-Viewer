# Oru Viewer Architecture

Oru Viewer is built on **Tauri v2** with a modular **Rust** host layer and a single **unified responsive frontend** serving Linux, Windows, macOS, Android, and iOS.

---

## 1. High-Level Runtime Diagram

```mermaid
flowchart TB
    subgraph Storage["Local Storage (Immutable + Sidecar)"]
        ORU[".oru Archive (Immutable ZIP)"]
        DB["State Store (SQLite / .oru.state.json)"]
        KEY["OS Keyring (BYOK AI Keys & Proxy Creds)"]
    end

    subgraph RustHost["Rust Host (Tauri v2 Core)"]
        ARCHIVE["oru-format: ZIP Central-Dir & Range Streamer"]
        PROTO["oru:// Custom Protocol & CSP Injector"]
        STATE["oru-state: Progress, Highlights, Notes, Quiz Store"]
        SUB["oru-subscribe: oru-feed.json Poller + SHA-256 Verifier"]
        AI["oru-translate: Streaming BYOK LLM Client"]
    end

    subgraph WebLayer["Unified WebView Layer"]
        SHELL["Viewer Shell UI (Library, Tabs, TOC, Search, Settings)"]
        GUEST["Sandboxed Book Frame (oru://<book-id>/...)"]
        BRIDGE["window.oru Host-Guest Capability Bridge"]
    end

    ORU --> ARCHIVE --> PROTO --> GUEST
    GUEST <--> BRIDGE <--> STATE <--> DB
    SHELL <--> STATE
    SHELL <--> SUB
    SHELL <--> AI
    KEY --> AI
    KEY --> SUB
```

---

## 2. Rust Workspace Boundaries

Keeping business logic in pure Rust crates independent of Tauri window bindings ensures every subsystem can be unit- and integration-tested headlessly in CI:

| Crate / Module | Responsibility |
| :--- | :--- |
| `crates/oru-format` | Parses and validates `manifest.json`, indexes the `.oru` ZIP central directory once upon open, enforces path-safety and decompression budgets, and serves arbitrary entries or `HTTP 206` byte slices (`STORE` media) in $O(1)$ lookup time. |
| `crates/oru-state` | Persists library catalog metadata, multi-tab reading sessions, scroll/page anchors, text highlights, personal notes, guest component key-value state (e.g., quiz completions), and cached AI translations—keyed by `book_id` so subscription updates retain user annotations. Supports full JSON state export/import and per-book state reset. |
| `crates/oru-subscribe` | Polls static `oru-feed.json` URLs (supporting `ETag` / `If-Modified-Since` and optional HTTP/SOCKS5 proxies), compares semantic/edition versions, downloads updated `.oru` archives to a staging file, verifies `SHA-256`, and performs an atomic swap. |
| `crates/oru-translate` | Connects to OpenAI-compatible, Gemini, Anthropic, or local Ollama endpoints using credentials from the OS keyring. Accepts sanitized plain-text/HTML-segment batches from the host shell and streams translated segments back with target language direction metadata (`rtl`/`ltr`). |
| `apps/viewer-tauri` | Thin Tauri v2 adapter registering the `oru://` URI scheme handler, IPC commands for the Viewer Shell, native file-association handlers (`.oru`), deep-link subscription handler (`oru://subscribe?url=...`), and mobile/desktop window lifecycle. |

---

## 3. Zero-Extraction Streaming & Media Performance

Traditional archive readers unpack ZIP files into `/tmp` before opening `index.html`, causing multi-second freezes, double disk usage on mobile devices, and sluggish cleanup.

Oru Viewer avoids extraction completely:
1. When a book is opened, `oru-format` reads the ZIP **End of Central Directory (EOCD)** record and builds an in-memory offset map (`path -> {offset, compressed_size, uncompressed_size, compression_method, mime}`).
2. Small text entries (`HTML`, `CSS`, `JS`, `JSON`, `SVG`) stored with `Deflate` are decompressed on the fly into memory buffers (capped by a strict max-entry budget to prevent zip-bomb memory exhaustion).
3. Heavy binary assets (`.mp4`, `.webm`, `.opus`, `.mp3`, `.woff2`, `.webp`, `.avif`, `.png`) packed by **Oru Maker** with `STORE` (`method = 0`) map directly to contiguous byte ranges inside the `.oru` file. When the WebView `<video>` or `<audio>` element sends `Range: bytes=start-end`, the `oru://` handler seeks directly to `entry_data_offset + start` and streams exact chunks (`206 Partial Content`) with near-zero RAM overhead.

---

## 4. Security & Origin Isolation Model

Every opened book receives a deterministic, isolated origin: `oru://<book-instance-id>/`.

- **Content Security Policy (CSP):** Injected as a response header on every HTML response served from `oru://`:
  - Default offline policy: `default-src 'self' oru: data: blob:; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; frame-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self';`
  - When a book's `manifest.json` declares specific external embed origins under `permissions.network` (for example `https://www.youtube-nocookie.com` or a font CDN), and the user permits external embeds (globally or per-book), only those declared origins are added to `frame-src` / `font-src` / `media-src`.
- **Navigation Guard:** Top-level navigation outside `oru://<book-instance-id>/` is intercepted. Clicking an external `https://` link displays a compact host confirmation toast/dialog showing the full destination URL before delegating to the OS browser.
- **Secret Isolation:** Guest pages communicate only through the narrow, structured `window.oru` message channel—never raw Tauri IPC privileges. Guest JavaScript cannot read other books, inspect local directories, or access BYOK AI keys.

---

## 5. Typography, Themes & Accessibility Layer

- **Theme Sync:** Astro sites natively manage their dark and light themes via standard `prefers-color-scheme` media queries and/or `[data-theme="dark"|"light"]`. Oru Viewer propagates the active shell theme (`system`, `light`, `dark`) and exposes `window.oru.getTheme()` / `onThemeChange` so creator-built theme toggles and host controls stay harmonized.
- **Font Fallback & Comfort Overrides:**
  - Creator-embedded fonts inside `site/` work natively with zero configuration.
  - Oru Viewer exposes curated local fallback fonts via `oru://__host/fonts/...` and optional root CSS variables (`--oru-font-sans`, `--oru-font-serif`, `--oru-font-mono`), featuring crisp Persian/Arabic RTL (`Vazirmatn`) alongside Latin (`Inter` / `Literata`) and code (`JetBrains Mono`) metrics.
  - Users who need accessibility adjustments can enable **Reader Typography Override** (font scale `80%–200%`, custom imported `.ttf`/`.woff2` font, contrast tuning, or **E-Ink / Reduced-Motion Mode** which forces `prefers-reduced-motion: reduce` and high-contrast page stepping).

---

## 6. Unified Shell UI Structure

A single responsive interface adapts seamlessly from narrow mobile screens (bottom navigation + swipe drawers) to wide desktop monitors (collapsible sidebar + multi-book tab strip + keyboard shortcuts):

1. **Library & Subscriptions View:**
   - Unified grid/list of local `.oru` books and subscribed feeds (`oru-feed.json`) with search, alphabetical/recent sorting, reading progress badges, and one-tap update checks.
   - Quick actions: Open `.oru` file, Add Subscription URL / Scan QR, Manage Watched Folder.
2. **Distraction-Free Reader View:**
   - Fullscreen book canvas with multi-document tabs so readers can cross-reference a reference wiki and a textbook simultaneously without losing scroll position.
   - **Overlay Drawers (summoned on demand):** Table of Contents & Locale Switcher, Offline Full-Text Search (in-book & cross-library), Bookmarks/Highlights/Notes panel, and Book Info / Network Permissions inspector.
   - **Selection Action Bar:** Copy, Highlight + Add Note, Quick Dictionary/Search lookup, and **AI Translate Selection** (streams via BYOK model).
3. **Settings View:**
   - Appearance & Default Typography (theme, default fallback fonts, imported custom fonts, E-Ink / low-motion toggle).
   - BYOK AI Translation (provider preset or custom base URL, model selector, OS-keyring API key entry, target language, local translation caching toggle).
   - Network & Subscriptions (optional HTTP/SOCKS5 proxy for feed sync and permitted embeds, auto-check interval, state backup export/import).
