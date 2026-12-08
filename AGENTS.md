# Oru Viewer Contributor & Agent Guidance

Oru Viewer is the cross-platform reader and serverless subscription client for `.oru` interactive books (**Tauri v2 / Rust** host + **unified responsive UI**). Headless Astro project inspection and `.oru` archive packaging belong exclusively to **[Oru-Maker-Core](https://github.com/seyalco/Oru-Maker-Core)**, while visual desktop authoring and local media vaults belong exclusively to **[Oru-Studio](https://github.com/seyalco/Oru-Studio)**.

Before changing architecture, container handling, host-guest bridge contracts, translation security, subscription sync, or UI structure, read **[docs/foundation/](docs/foundation/README.md)** and **[docs/format-spec.md](docs/format-spec.md)**. If a proposed change conflicts with a recorded foundation decision, state the conflict explicitly and update the corresponding decision file in the same change—never bypass it silently.

## Non-Negotiable Architectural Invariants

1. **`.oru` archives are strictly immutable:**
   - Never modify, repack, or append user state inside an opened `.oru` file. Its `SHA-256` digest must remain identical before, during, and after reading so file sharing, backups, and subscription checksum verification remain deterministic.
   - All reader-owned data (reading position, open tabs, bookmarks, highlights, personal notes, interactive component state, and cached AI translations) must be stored outside the `.oru` archive in the local state layer (`crates/oru-state`), keyed by stable `book_id` and content hash, with support for state reset and portable JSON export/import.

2. **Zero-extraction random-access streaming (`oru://`):**
   - Serve book entries directly from the `.oru` ZIP central directory in Rust over the custom URI protocol (`oru://<book-instance-id>/...`).
   - Never unpack entire `.oru` archives into temporary disk directories to open a book.
   - Support `HTTP 206 Partial Content` (`Range` requests) on `STORE`-packed media entries so embedded audio and video seek immediately with bounded memory usage.
   - Guard against ZIP slip, path traversal (`..`), decompression bombs (enforce per-entry uncompressed size budgets on `Deflate` entries), and MIME sniffing (`X-Content-Type-Options: nosniff`).

3. **Strict guest sandbox & secret isolation:**
   - Treat every `.oru` archive as untrusted third-party web content.
   - Isolate each book origin and apply a strict Content Security Policy (CSP) derived from `manifest.json`. By default, outbound network access from guest content is blocked unless explicitly listed in `manifest.json` (`permissions.network`, e.g., embedded YouTube frames or remote fonts) and permitted by user policy.
   - Intercept external navigation (`http://`, `https://`, `mailto:`, custom schemes): never auto-launch external applications or shell commands; show the target URL preview/confirmation before opening `https://` links in the system browser.
   - **Never expose BYOK AI API keys, proxy credentials, or filesystem paths to guest book JavaScript.** All AI translation calls execute exclusively in the Rust host (`crates/oru-translate`), retrieving credentials from the OS keyring / secure credential store.

4. **Creator control first, reader comfort as accessible override:**
   - Astro books control their own layout, animations, interactive islands, and native dark/light themes. Sync the host theme preference (`prefers-color-scheme` and `window.oru.theme`) cleanly without injecting destructive CSS resets into guest content.
   - Provide built-in fallback font stacks (covering Persian/Arabic RTL, Latin, and monospace) via standard CSS custom properties, while offering opt-in reader overrides (font scale, user-imported fallback font, contrast/night filter, and reduced-motion/e-ink mode) only when explicitly toggled by the user.

5. **Unified cross-platform UI, English reference UI until stable, & first-class RTL book content:**
   - Desktop (Linux, Windows, macOS) and Mobile (Android, iOS) share one responsive UI/UX codebase and design token set—never fork separate desktop-only and mobile-only interfaces.
   - **English (`en`, `ltr`) is the default and reference UI language** prior to v1.0 stability; keep optional UI language switching in Settings only and defer full UI translation maintenance until stable.
   - Keep CSS logical properties (`inline-start`, `inline-end`, `margin-inline`, etc.) so both `rtl` (Persian/Arabic) and `ltr` book content and layouts render cleanly.

6. **No store, no telemetry, no DRM, permissive Apache-2.0:**
   - Do not add centralized marketplace backends, ad networks, analytics beacons, or DRM/obfuscation logic. Subscriptions are decentralized HTTP/HTTPS fetches of static `oru-feed.json` manifests (with optional user-configured HTTP/SOCKS5 proxy).
   - Keep all code and linked dependencies strictly compatible with **Apache-2.0** (never link GPL/AGPL libraries into Oru crates, preserving third-party embedding and custom viewer freedom).

## Specialized Workspace Skills

Activate the matching skill in `skills/` (auto-discovered via `.agents/skills.json`) when working on its domain:

- `skills/oru-protocol-and-sandbox/SKILL.md` — `oru://` protocol handler, ZIP random-access & `HTTP 206` range streaming, `manifest.json` validation, and CSP/navigation sandboxing.
- `skills/oru-reader-bridge-and-state/SKILL.md` — `window.oru` capability bridge, sidecar state persistence, highlights/notes, quiz/component state, and browser graceful degradation.
- `skills/oru-byok-translation-and-rtl/SKILL.md` — Host-side BYOK LLM translation, keyring storage, bilingual/multilingual edition switching, and Persian/RTL typography.
- `skills/oru-subscription-sync/SKILL.md` — `oru-feed.json` polling, proxy routing, `SHA-256` verification, and non-destructive book updates.
- `skills/oru-mobile-packaging/SKILL.md` — Unified Tauri v2 Android & iOS mobile builds, path-prefixed `oru://` scheme handling, scoped-storage `.oru` import, and mobile CI.

## Cross-Repository Contract Synchronization

`docs/format-spec.md` defines the shared wire format (`manifest.json`, `.oru` ZIP rules, `window.oru` v1 API, and `oru-feed.json`) between `Oru-Viewer` and `Oru-Maker`. Any schema addition or change must remain backward-compatible within major format version `1` and must be synchronized with `Oru-Maker/docs/format-spec.md`.
