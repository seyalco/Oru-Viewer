# 005 — Strict Origin Sandbox, Zero DRM, and GPL-3.0-or-later

- **Status:** Accepted
- **Date:** 2026-12-08

## Decision

1. Every `.oru` book executes inside an isolated `oru://` origin governed by a strict Content Security Policy (CSP) and explicit network allowlists (`manifest.permissions.network`), with host confirmation for external links.
2. Oru implements **zero DRM, obfuscation, or artificial anti-extraction locks**.
3. Oru Viewer (and Oru Maker) are licensed under **GPL-3.0-or-later**.

## Why

- Downloaded educational files from untrusted sources must never be able to phone home silently, execute OS commands, read local files, or steal credentials. Sandboxing protects the reader.
- Conversely, DRM protects neither the reader nor, in practice, rendered HTML documents—once content renders in a DOM, any obfuscation is trivially bypassed while breaking offline longevity, archival tools, and open-source forks.
- Licensing the software under **GPL-3.0-or-later** guarantees that improvements to the reader and packager remain free for everyone, while content creators remain completely free to license or sell their `.oru` books under any terms they choose (just as documents created or viewed with GPL tools carry no GPL obligation on the content).

## Rejected Alternatives

- **Encrypted/time-locked `.oru` containers with proprietary key servers:** High complexity, hostile to archival longevity, incompatible with open-source forks performing real key hiding, and ineffective once rendered as HTML.

## Consequences

- Security engineering focuses 100% on **protecting the reader's device and privacy** (ZIP parser hardening, CSP enforcement, URL preview, keyring isolation).
