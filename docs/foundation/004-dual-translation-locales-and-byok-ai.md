# 004 — Dual-Mode Translation: Native Multi-Edition Locales & BYOK AI

- **Status:** Accepted
- **Date:** 2026-12-08

## Decision

Oru Viewer supports two complementary translation mechanisms:
1. **Author-curated multi-edition locales** declared in `manifest.locales` (allowing instant switching between native language trees such as Persian `rtl` and English `ltr` inside one `.oru` archive).
2. **Host-side Bring-Your-Own-Key (BYOK) AI translation**, where users configure their own API endpoint, key (stored in the OS keyring), and model in Settings to translate selected passages or pages on demand.

## Why

- Human-authored or author-reviewed multilingual editions always provide the highest pedagogical accuracy and layout fidelity, and Astro's i18n routing supports them naturally.
- When a book exists only in one language, letting readers connect their own LLM API key (or local offline Ollama server) delivers high-quality contextual translation immediately—without Oru operating paid proxy servers, subscriptions, or bundled multi-gigabyte translation models.
- Executing AI requests exclusively in the Rust host keeps API keys completely unreachable from untrusted guest book JavaScript.

## Rejected Alternatives

- **Bundling a proprietary Oru cloud translation backend:** Creates recurring server costs, privacy risks, and account lock-in.
- **Calling LLM APIs directly from inside guest WebView JavaScript:** Would expose the user's secret API key to malicious scripts inside third-party `.oru` files.

## Consequences

- `crates/oru-translate` manages provider adapters (OpenAI-compatible, Gemini, Anthropic, Ollama) and OS keyring integration, streaming translated segments with automatic `rtl`/`ltr` direction attributes and optional local sidecar caching.
