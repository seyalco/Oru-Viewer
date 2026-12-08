---
name: oru-protocol-and-sandbox
description: >-
  Implement, audit, or debug Oru Viewer's Rust .oru ZIP random-access archive
  reader, HTTP 206 byte-range media streaming, manifest.json validation, custom
  oru:// URI protocol, and per-book Content Security Policy (CSP) sandboxing.
  Use whenever modifying crates/oru-format or custom protocol handlers.
---

# `.oru` Protocol Streaming & Guest Sandbox

Read [../../docs/format-spec.md](../../docs/format-spec.md), [../../docs/architecture.md](../../docs/architecture.md), and [../../docs/foundation/005-sandbox-security-no-drm.md](../../docs/foundation/005-sandbox-security-no-drm.md) before modifying protocol or archive handling.

## Implementation Procedure

1. **Index Only, Never Extract:**
   - Parse the ZIP Central Directory once on archive open and build an in-memory index mapping normalized relative paths to `{data_offset, compressed_size, uncompressed_size, method, mime_type}`.
   - Reject archives missing `manifest.json` or `manifest.entry`, or containing leading `/`, `..` segments, backslashes, null bytes, or symlink file modes.
2. **Enforce Compression Budgets & Byte-Range Streaming:**
   - For `Deflate` (`method = 8`) entries, enforce a strict uncompressed size ceiling (e.g., `32 MiB` per entry) and abort decompression immediately if actual output exceeds `uncompressed_size` or the ceiling.
   - For `STORE` (`method = 0`) binary entries (`.mp4`, `.webm`, `.opus`, `.mp3`, `.woff2`, `.webp`, `.png`), honor incoming `Range: bytes=start-end` headers by seeking directly to `entry.data_offset + start` and returning `206 Partial Content` with `Accept-Ranges: bytes`, `Content-Range`, and exact `Content-Length`.
3. **Isolate Origin & Inject CSP Headers:**
   - Serve each opened book under its own host authority (`oru://<book-instance-id>/...`) so `localStorage`/cookies/DOM origins never collide across books.
   - Attach `X-Content-Type-Options: nosniff` on every response and inject a strict `Content-Security-Policy` header on HTML documents.
   - Start from an offline-only CSP (`connect-src 'self'; frame-src 'self'; ...`). Expand `frame-src`, `font-src`, or `media-src` **only** with validated `https://` origins declared in `manifest.permissions.network` when external embeds are enabled by user policy.
4. **Guard External Navigation:**
   - Intercept top-level navigations and `window.open` calls targeting non-`oru://` schemes. Never invoke OS shell open directly from unvalidated schemes; allow only `https://` / `http://` after explicit user URL preview confirmation.

## Verification Checklist

- Confirm opening a `.oru` archive creates **zero** extracted files in `/tmp` or app cache directories.
- Run unit tests covering: path traversal (`../`), zip-bomb ratio rejection, `Range: bytes=0-1023` partial responses (`206`), missing/invalid `manifest.json`, and CSP generation with and without `permissions.network`.
- Verify `.oru` file `SHA-256` before and after opening, seeking video, and closing the viewer to confirm immutability.
