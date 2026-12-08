---
name: oru-byok-translation-and-rtl
description: >-
  Implement or modify Oru Viewer's dual-mode translation (native manifest.locales
  edition switching and host-side Bring-Your-Own-Key AI translation with OS
  keyring storage) as well as Persian/Arabic RTL layout and typography fallbacks.
  Use when working on crates/oru-translate, settings credentials, or RTL UI.
---

# Dual-Mode Translation, Keyring Security & RTL Typography

Read [../../docs/foundation/004-dual-translation-locales-and-byok-ai.md](../../docs/foundation/004-dual-translation-locales-and-byok-ai.md) and [../../docs/foundation/006-unified-cross-platform-ui.md](../../docs/foundation/006-unified-cross-platform-ui.md) first.

## Implementation Procedure

1. **Native Multi-Edition Switching (`manifest.locales`):**
   - When `manifest.locales` contains two or more entries, surface a fast locale switcher in the Reader toolbar.
   - Switching locale navigates to `locales[code].entry` and updates shell chrome direction hints (`rtl` / `ltr`) smoothly.
2. **Host-Only BYOK AI Execution (`crates/oru-translate`):**
   - Store provider API keys **exclusively in the OS keyring** (Secret Service / Keychain / Credential Manager / Android Keystore). Store only non-secret metadata (provider type, base URL, model ID, target language) in settings JSON.
   - Never pass API keys to the WebView or guest book context, and never log Authorization headers or raw keys.
   - Support standard OpenAI-compatible `/v1/chat/completions` endpoints (covering OpenAI, OpenRouter, local Ollama, vLLM), native Gemini API, and Anthropic Messages API.
3. **Clean Text Extraction & Direction-Aware Rendering:**
   - Extract sanitized plain text or structured paragraph segments (preserving inline code and LaTeX math tokens untranslated).
   - Stream translated output into a non-destructive host popover or parallel translation block tagged with explicit `lang` and `dir="rtl"|"ltr"|"auto"`.
   - Optionally cache completed segment translations in `oru-state` keyed by `(book_id, sha256(source_segment), target_lang, model)` so re-reading costs zero extra tokens.
4. **First-Class Persian/Arabic RTL & Font Fallbacks:**
   - Use CSS logical properties (`padding-inline`, `margin-inline-start`, `inset-inline-end`, `text-align: start`) across every Viewer Shell component.
   - Preserve Zero-Width Non-Joiner (`U+200C` ZWNJ / نیم‌فاصله) and bidirectional isolates (`<bdi>`) during search, copy, highlight anchoring, and AI translation prompts.

## Verification Checklist

- Grep/inspect IPC payloads and WebView storage to verify zero API key exposure outside the Rust keyring adapter.
- Test translation preserving inline code spans and KaTeX formulas inside mixed Persian (`rtl`) + English (`ltr`) paragraphs, including ZWNJ integrity.
- Verify UI layout symmetry in both `dir="rtl"` and `dir="ltr"` across mobile (`360px`) and desktop (`1440px`) viewports.
