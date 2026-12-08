---
name: oru-reader-bridge-and-state
description: >-
  Implement or extend the window.oru host-guest capability bridge, immutable
  sidecar state persistence (progress, multi-tab sessions, highlights, notes,
  interactive quiz/widget state), state reset, and portable JSON backup. Use
  when working on crates/oru-state or reader annotations and guest messaging.
---

# Host-Guest Capability Bridge & Sidecar State

Read [../../docs/format-spec.md](../../docs/format-spec.md) (Section 3: `window.oru` v1) and [../../docs/foundation/002-zip-streamed-container-and-immutable-state.md](../../docs/foundation/002-zip-streamed-container-and-immutable-state.md) first.

## Implementation Procedure

1. **Preserve `.oru` Immutability:**
   - Key all persistent reader records by `manifest.id` (tracking last-seen `edition` and archive `sha256` as metadata). Never write into the `.oru` archive.
   - Ensure edition updates from `oru-subscribe` retain existing highlights, notes, bookmarks, and component state for the same `manifest.id`.
2. **Expose Narrow `window.oru` v1 Contract:**
   - Inject a frozen, minimal `window.oru` bridge into the guest book context using structured postMessage/IPC validation—never expose raw Tauri `invoke` or filesystem plugins to guest scripts.
   - Enforce JSON-serializable payloads, key-length bounds (`<= 256` bytes), and a per-book guest KV storage quota (default `4 MiB`) on `window.oru.setState`.
3. **Harmonize Themes & Typography Nondestructively:**
   - Synchronize `getTheme()` and `onThemeChange` with the Viewer Shell theme (`light` / `dark`) and WebView `prefers-color-scheme` so Astro books with native dark/light themes switch seamlessly.
   - Expose host fallback font variables (`--oru-font-sans`, `--oru-font-serif`, `--oru-font-mono`) without overriding creator stylesheets unless the user explicitly enables **Reader Typography Override**.
4. **Support Reset & Portable Backup:**
   - Provide a per-book **Reset Progress & Interactive State** operation (with confirmation option to keep or clear personal notes/highlights).
   - Keep state export/import in a versioned, human-readable JSON schema so users can back up or sync reading logs across desktop and mobile without copying multi-gigabyte `.oru` binaries.

## Verification Checklist

- Test `window.oru.setState` / `getState` persistence across book close/reopen and across a simulated `edition` upgrade of the same `manifest.id`.
- Test quota enforcement (oversized payload rejected cleanly with a structured error, without crashing the WebView).
- Verify that "Reset State" restores interactive components (e.g., quizzes) to their initial unanswered state while leaving the `.oru` file untouched on disk.
