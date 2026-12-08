---
name: oru-subscription-sync
description: >-
  Implement or maintain serverless subscription feed syncing (oru-feed.json),
  HTTP/SOCKS5 proxy support, ETag caching, mandatory SHA-256 verification, and
  atomic .oru edition updates. Use when working on crates/oru-subscribe or
  subscription UI flows.
---

# Serverless Subscription Feed Sync (`oru-feed.json`)

Read [../../docs/format-spec.md](../../docs/format-spec.md) (Section 4: `oru-feed.json` v1) and [../../docs/foundation/003-serverless-subscriptions-not-central-store.md](../../docs/foundation/003-serverless-subscriptions-not-central-store.md) first.

## Implementation Procedure

1. **Conditional HTTP Polling & Proxy Support:**
   - Route all feed metadata and `.oru` download requests through the shared HTTP client configured with user proxy settings (direct, HTTP, HTTPS, or SOCKS5h so DNS also resolves via proxy when configured).
   - Persist `ETag` and `Last-Modified` per subscription URL and send `If-None-Match` / `If-Modified-Since` so unchanged feeds return `304 Not Modified` with minimal bandwidth.
2. **Validate Feed & Edition Ordering:**
   - Validate `oru-feed.json` schema (`oru_feed_version: "1.0"`, valid HTTPS/HTTP `download_url`, 64-hex-char lowercase `sha256`, positive `size_bytes`).
   - Compare each feed item's `(id, edition)` against installed library items to identify new volumes or updated editions.
3. **Staged Download, `SHA-256` Gate & Atomic Swap:**
   - Stream downloads to a temporary `.part` file in the library staging directory while computing `SHA-256` incrementally and enforcing `size_bytes` bounds.
   - If the final `SHA-256` digest does not match `item.sha256`, **delete the `.part` file immediately** and surface a clear integrity error.
   - Open the verified `.part` archive with `oru-format` to confirm `manifest.json` parses cleanly and `manifest.id == item.id` before atomically renaming it over the previous edition file.
   - If the affected book is currently open in a reader tab, notify the user ("New edition ready — Reload to view") rather than yanking the underlying file handle mid-stream.

## Verification Checklist

- Test `304 Not Modified` handling, tampered `SHA-256` rejection (confirm `.part` file is deleted and existing `.oru` remains intact), and `manifest.id` mismatch rejection.
- Verify that after an edition update (`1.0.0` -> `1.1.0`), user highlights, bookmarks, notes, and reading progress for `manifest.id` remain intact.
