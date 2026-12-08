# 006 — Unified Cross-Platform Stack & Cohesive Desktop/Mobile UX

- **Status:** Accepted
- **Date:** 2026-12-08

## Decision

Oru Viewer targets **Linux, Windows, macOS, Android, and iOS** from day one using a single **Tauri v2 (Rust + system WebView)** codebase and a **unified responsive UI/UX** with first-class RTL/LTR support and built-in default fallback fonts.

## Why

- Modern cross-platform toolkits and AI-assisted development eliminate the historical need to prototype in Python first, restrict builds to a single desktop OS for years, or maintain diverging mobile and desktop design languages.
- Keeping the same mental model, visual tokens, library shelf, tab management, annotation tools, and settings across laptop and phone lets readers switch devices effortlessly without relearning the app.
- Bundling clean fallback typography (including Persian/Arabic RTL and Latin families) ensures books look refined immediately even when a creator relies on default theme variables rather than embedding custom font files.

## Rejected Alternatives

- **Separate native UIs per OS (e.g., GTK on Linux, Kotlin on Android, Swift on iOS):** Multiplies maintenance burden by 3–5x and causes permanent feature drift between desktop and mobile readers.
- **Electron:** Too heavy in disk footprint and RAM overhead and lacks mobile (Android/iOS) targets.

## Consequences

- Every UI component must be designed responsively (touch-friendly targets + desktop keyboard/mouse ergonomics, logical CSS properties for `rtl`/`ltr`) and verified across viewport breakpoints in CI.
