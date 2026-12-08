# Oru Viewer

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg?style=flat-square)](LICENSE)
[![Format: .oru v1](https://img.shields.io/badge/Format-.oru%20v1-0ea5e9?style=flat-square)](docs/format-spec.md)
[![Desktop Studio: Oru Studio](https://img.shields.io/badge/Studio-Oru--Studio-10b981?style=flat-square)](https://github.com/seyalco/Oru-Studio)
[![Packaging Core: Oru Maker Core](https://img.shields.io/badge/Core-Oru--Maker--Core-6366f1?style=flat-square)](https://github.com/seyalco/Oru-Maker-Core)

> **A distraction-free, cross-platform reader and serverless subscription library for `.oru` interactive Astro books.**

**Oru Viewer** is the permissive, open-source (**Apache-2.0**) reference reader application for the **Oru (`.oru`)** interactive document ecosystem. Instead of reinventing a proprietary layout compiler or trapping content inside static PDFs, Oru uses **compiled Astro static sites** packaged into a single shareable `.oru` container—bringing native responsive reflow, interactive quizzes, spoilers, copyable code, KaTeX math, rich media, embedded fonts, and creator-authored dark/light themes to desktop and mobile with one unified experience.

Companion repositories in the Oru ecosystem:
- **[Oru Studio](https://github.com/seyalco/Oru-Studio)** — Zero-friction standalone desktop authoring app & hackable base Astro book template for non-technical creators.
- **[Oru Maker Core](https://github.com/seyalco/Oru-Maker-Core)** — Headless Rust packaging engine, CLI (`--json`), TUI (`ratatui`), and `@oru/astro` component kit.

---

## Why Oru Exists

Static PDFs were designed for paper printers, not interactive learning or serialized digital publishing:

1. **Fixed pages fight modern screens:** Reading an A4/Letter PDF on a phone, tablet, or split-screen desktop forces constant pinching and panning, while preventing interactive feedback, audio/video sync, or expandable spoilers.
2. **Custom document engines reinvent the web poorly:** Building a bespoke markup language and on-device layout recompiler adds years of complexity while lagging behind what HTML, CSS, SVG, and Astro already render natively at 60–120 fps.
3. **Serialized creators lose their archives in chat apps:** Educators publishing living courses and writers publishing serialized novels on messaging channels struggle with buried back-catalogs, broken search, platform censorship, and multi-gigabyte re-downloads.

**Oru solves this by pairing Astro's static web substrate with a dedicated offline-first container and reader:**
- Creators build standard **Astro** sites (with full creative control over layout, animations, embeds, dark/light themes, and multilingual editions) and package them into `.oru` files + static `oru-feed.json` subscription links using **[Oru Maker](https://github.com/seyalco/Oru-Maker)**.
- Readers open `.oru` files or subscribe to author feeds in **Oru Viewer** across **Linux, Windows, macOS, Android, and iOS**—with zero temp-folder extraction, persistent local notes/progress, and optional Bring-Your-Own-Key (BYOK) AI translation.

Read the full background in **[The Story & Philosophy Behind Oru](docs/story.md)**.

---

## Core Capabilities

- **Zero-Extract Random-Access Streaming (`oru://`):** `.oru` archives store text/markup with `Deflate` and pre-compressed media/fonts with `STORE`. Oru Viewer streams pages, fonts, audio, and `HTTP 206` byte-range video directly from the archive index in Rust—opening large media-rich books instantaneously without unpacking gigabytes to temporary folders.
- **Immutable Books + Sidecar Reader State:** `.oru` files are never mutated on disk (`SHA-256` hashes stay intact across shares and updates). Reading progress, multi-tab sessions, bookmarks, highlights, margin notes, and interactive quiz states live in an isolated local state store (inspired by KOReader's `.sdr` model) with one-click progress reset and portable JSON state backup.
- **Serverless Subscription Feeds (`oru-feed.json`):** No centralized app store, no accounts, and no middleman. Subscribe directly to any static URL (GitHub Pages/Releases, S3/R2, personal server) via link or QR code—with optional HTTP/SOCKS5 proxy support—to receive new novel chapters or textbook updates while preserving your highlights and reading position.
- **Dual-Mode Translation:**
  1. **Native Multi-Edition Locales:** Switch seamlessly between author-crafted language trees inside a single `.oru` book (Wikipedia-style, with first-class `rtl`/`ltr` switching).
  2. **BYOK Live AI Translator:** Configure your own API key, endpoint, and model (OpenAI-compatible, Gemini, Anthropic, or local Ollama) in Settings—stored strictly in the OS keyring—to translate selected passages or pages on demand.
- **Creator Typography + Comfortable Fallbacks:** Supports creator-embedded fonts and online font links out of the box, backed by curated high-legibility fallback stacks (including Persian/Arabic RTL and Latin serif/sans/mono) plus optional reader font-size and e-ink/low-motion accessibility overrides.
- **Unified Desktop & Mobile UX:** One responsive **Tauri v2 (Rust + WebView)** architecture with consistent navigation, distraction-free fullscreen reading, multi-book tabs, offline full-text search, and link hover/tap previews across desktop and mobile platforms.
- **Honest Security (Strict Sandbox, Zero Fake DRM):** Every book runs inside an isolated origin and Content Security Policy (CSP). Undeclared network access is blocked, external links show a clear target preview before opening in the system browser, and book scripts never touch host secrets or the filesystem. Oru ships zero DRM or artificial file locking.

---

## Ecosystem Overview

```mermaid
flowchart LR
    A["Astro Project (MDX, Components, Media, Themes)"] --> B["Oru Maker (CLI / TUI / GUI)"]
    B -->|Packages| C[".oru Archive (ZIP: manifest.json + site/)"]
    B -->|Optional lightweight export| D["Standalone .html"]
    B -->|Publishes static feed| E["oru-feed.json (Static Host / GitHub / S3)"]
    C --> F["Oru Viewer (Desktop & Mobile)"]
    E -->|Subscribe & SHA-256 Verify| F
    F <-->|Persists progress, notes & cache| G["Local Sidecar State"]
```

---

## Quick Start (v0.1)

### Prerequisites
- **Rust 1.85+** (Cargo)

### Run the Zero-Extract Local Reader Immediately

```bash
# Launch Oru Viewer on http://127.0.0.1:3340 (optionally passing one or more .oru files)
cargo run -p oru-viewer-server -- /path/to/welcome-to-oru.oru
```

Open `http://127.0.0.1:3340` in any desktop or mobile browser on your machine to experience:
- Zero-extraction `HTTP 206` byte-range streaming directly from immutable `.oru` archives
- Strict per-book Content Security Policy (CSP) & external link preview confirmation
- Live `window.oru` v1 capability bridge (persistent quiz answers, reading progress, and 1-click Reset State)
- Multi-tab reading, TOC drawer, native bilingual locale switcher, bookmarks & margin notes
- Serverless `oru-feed.json` subscription syncing (with optional HTTP/SOCKS5 proxy)
- Host-side BYOK AI translation (OpenAI-compatible / Ollama, Gemini, Anthropic)

### Native Desktop & Mobile Wrapper (`apps/viewer-tauri`)

The Tauri v2 wrapper in `apps/viewer-tauri/src-tauri` shares the exact same Rust crates (`oru-format`, `oru-state`, `oru-subscribe`, `oru-translate`) and unified responsive `ui/` with a native `oru://` custom URI scheme handler for Linux, Windows, macOS, Android, and iOS builds.

---

## Repository Documentation Map

| Document | Purpose |
| :--- | :--- |
| **[docs/story.md](docs/story.md)** | Origin story, pedagogical motivation, and why Oru chose Astro over custom compilers and stores |
| **[docs/architecture.md](docs/architecture.md)** | Runtime architecture, Rust crate boundaries, `oru://` protocol, `window.oru` bridge, and UI layers |
| **[docs/mobile.md](docs/mobile.md)** | Unified Tauri v2 Android & iOS architecture, scoped-storage `.oru` import, and automated APK builds |
| **[docs/format-spec.md](docs/format-spec.md)** | Canonical `.oru` v1 archive layout, `manifest.json` schema, `window.oru` API, and `oru-feed.json` spec |
| **[docs/roadmap.md](docs/roadmap.md)** | Phased implementation and cross-platform deployment milestones (`M0`–`M5`) |
| **[docs/foundation/](docs/foundation/README.md)** | Numbered Architectural Decision Records (ADRs) explaining **why** key decisions were made and what was rejected |
| **[AGENTS.md](AGENTS.md)** | Contributor and AI coding agent rules, security invariants, and workflow guidance |
| **[skills/](skills/)** | Workspace agent skills for protocol sandboxing, state bridge, BYOK translation/RTL, and subscription sync |

---

## License

Oru Viewer and its underlying Rust format libraries are released under the permissive **[Apache License 2.0 (Apache-2.0)](LICENSE)**—allowing anyone to embed `.oru` support into open-source or commercial applications, build specialized custom viewers, and include explicit patent protection across the ecosystem. Creators retain complete ownership and licensing freedom over the `.oru` books they author, share, or sell.
