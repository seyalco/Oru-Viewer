# 002 — Random-Access `.oru` ZIP Container & Immutable Sidecar State

- **Status:** Accepted
- **Date:** 2026-12-08

## Decision

1. The canonical shareable document format is a single `.oru` archive (standard ZIP) where text/markup uses `Deflate` compression and pre-compressed media/fonts use `STORE` (`method = 0`), streamed directly over `oru://` with `HTTP 206` byte-range support and **zero temporary disk extraction**.
2. `.oru` files are **strictly immutable**; all reader state (progress, tabs, highlights, notes, quiz answers, cached translations) is persisted externally in `oru-state` keyed by `manifest.id`.

## Why

- Pure single-file Base64 HTML works only for tiny handouts (supported as an optional export in `Oru-Maker`), whereas multi-chapter courses, multilingual trees, embedded fonts, offline search indices, and audio/video balloon memory usage if forced into a single DOM file.
- Indexing the ZIP Central Directory in Rust lets Oru Viewer open gigabyte-scale books in milliseconds and seek video/audio streams cleanly without doubling storage usage on mobile phones.
- Keeping `.oru` files immutable preserves their `SHA-256` checksum forever—making peer sharing, backups, and subscription updates clean and conflict-free while reader notes survive across book updates.

## Rejected Alternatives

- **Extracting `.oru` archives to `/tmp` on open:** Wastes flash storage, delays startup on large books, and risks leaving sensitive content in world-readable temp directories.
- **Mutating `.oru` archives to save user notes/answers inside the book file:** Breaks `SHA-256` verification, corrupts files on power loss, and causes user notes to be wiped whenever an author publishes a new edition.

## Consequences

- `Oru-Maker` must enforce the `Deflate`/`STORE` compression split when packaging `.oru` files.
- `Oru-Viewer` provides portable JSON state export/import and a one-click "Reset Book Progress" action without ever touching the book file itself.
