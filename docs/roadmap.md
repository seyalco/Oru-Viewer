# Oru Viewer Roadmap

This roadmap tracks engineering milestones from foundation specifications through cross-platform deployment on Linux, Windows, macOS, Android, and iOS.

---

## M0 — Foundation & Shared Format Contract (Completed)

- [x] Establish repository vision, origin story (`docs/story.md`), and permissive Apache-2.0 licensing.
- [x] Record foundational Architectural Decision Records (`docs/foundation/001`–`007`).
- [x] Define canonical `.oru` v1 container, `manifest.json`, `window.oru` bridge, and `oru-feed.json` specs (`docs/format-spec.md`) synchronized with **[Oru-Maker](https://github.com/seyalco/Oru-Maker)**.
- [x] Publish contributor & AI agent rules (`AGENTS.md`) and operational skills (`skills/`).

---

## M1 — Core Archive Streamer & Distraction-Free Reader MVP

- [ ] Scaffold Cargo workspace (`crates/oru-format`, `crates/oru-state`, `apps/viewer-tauri`) + unified responsive frontend (`ui/`).
- [ ] Implement `oru-format`: ZIP central directory indexer, `manifest.json` validator, zip-slip / decompression-bomb guards, and `HTTP 206` byte-range streaming for `STORE` media.
- [ ] Register `oru://` custom URI protocol handler in Tauri v2 with dynamic per-book CSP derived from `manifest.permissions.network` and external link confirmation dialog.
- [ ] Build initial unified Library Shelf (open `.oru` file, scan watched directory, display cover/metadata) and Fullscreen Reader canvas with multi-book tabs and TOC drawer.
- [ ] End-to-end smoke test opening a sample `.oru` interactive Astro book exported by `Oru-Maker`.

---

## M2 — Reader State Bridge, Annotations & Offline Search

- [ ] Implement `oru-state` (SQLite + portable JSON export/import) keyed by `manifest.id` so `.oru` files stay 100% immutable on disk.
- [ ] Wire `window.oru` v1 capability bridge (`getTheme`, `onThemeChange`, `getState`/`setState`, `reportProgress`) with per-book storage quotas and one-click "Reset Book State".
- [ ] Add persistent reading progress restoration, bookmarks, text highlights, and personal margin notes.
- [ ] Integrate offline full-text search (supporting embedded Pagefind indices inside `.oru` plus cross-library title/metadata search) and internal link hover/tap previews.
- [ ] Ship built-in fallback font stacks (Persian/Arabic `Vazirmatn`, Latin `Inter`/`Literata`, `JetBrains Mono`) plus opt-in Reader Typography Overrides (font scale, user-imported font, contrast, and E-Ink / reduced-motion mode).

---

## M3 — Serverless Subscription Feeds & Network Resilience

- [ ] Implement `oru-subscribe`: `oru-feed.json` fetcher with `ETag` / `If-Modified-Since` caching, semantic edition diffing, staged download, mandatory `SHA-256` verification, and atomic archive swap preserving user state.
- [ ] Support adding subscriptions via URL paste, `manifest.subscription.feed_url` one-click subscribe, `oru://subscribe?url=...` deep link, and QR code scanner/view.
- [ ] Add user-configurable HTTP / SOCKS5 proxy routing in Settings for subscription sync and user-approved external embeds.

---

## M4 — Multilingual Editions & BYOK AI Translation

- [ ] Add seamless native locale switching in the Reader header when `manifest.locales` declares multiple language trees (`rtl` / `ltr` aware).
- [ ] Implement `crates/oru-translate` backed by OS keyring credential storage (Linux Secret Service / KWallet, macOS Keychain, Windows Credential Manager, Android Keystore / iOS Keychain).
- [ ] Support OpenAI-compatible APIs, Google Gemini, Anthropic, and local Ollama endpoints with user-selectable model names and target languages.
- [ ] Build non-intrusive selection & page-section translation UI with streaming RTL/LTR output and optional local sidecar caching to avoid duplicate token usage.

---

## M5 — Cross-Platform Packaging, CI/CD & Release Automation

- [ ] GitHub Actions CI pipeline running `cargo test --workspace`, `cargo clippy`, frontend typechecks, and headless reader E2E tests on every pull request.
- [ ] Automated multi-platform release builds with `SHA-256` checksums:
  - **Linux:** `.deb`, `.rpm`, `.AppImage`, and Flatpak manifest
  - **Windows:** `.msi` / NSIS installer (`.exe`) with `.oru` file association
  - **macOS:** Universal `.dmg` / `.app` bundle (Apple Silicon + Intel)
  - **Android:** Signed `.apk` / `.aab` with storage & `.oru` intent filters
  - **iOS:** `.ipa` build workflow
- [ ] Bundle the interactive bilingual (Persian RTL + English) *Welcome to Oru* showcase book inside first-run onboarding.
