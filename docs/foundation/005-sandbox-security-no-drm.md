# 005 — Strict Origin Sandbox and Zero DRM

- **Status:** Accepted (Licensing bullet superseded by [007-permissive-apache-2.0-licensing.md](007-permissive-apache-2.0-licensing.md))
- **Date:** 2026-12-08

## Decision

1. Every `.oru` book executes inside an isolated `oru://` origin governed by a strict Content Security Policy (CSP) and explicit network allowlists (`manifest.permissions.network`), with host confirmation for external links.
2. Oru implements **zero DRM, obfuscation, or artificial anti-extraction locks**.
3. *(Superseded)* The initial copyleft licensing clause has been superseded by **[007-permissive-apache-2.0-licensing.md](007-permissive-apache-2.0-licensing.md)**, moving the entire Oru codebase to permissive **Apache-2.0**.

## Why

- Downloaded educational files from untrusted sources must never be able to phone home silently, execute OS commands, read local files, or steal credentials. Sandboxing protects the reader.
- Conversely, DRM protects neither the reader nor, in practice, rendered HTML documents—once content renders in a DOM, any obfuscation is trivially bypassed while breaking offline longevity, archival tools, and third-party viewers.

## Rejected Alternatives

- **Encrypted/time-locked `.oru` containers with proprietary key servers:** High complexity, hostile to archival longevity, incompatible with open ecosystems, and ineffective once rendered as HTML.

## Consequences

- Security engineering focuses 100% on **protecting the reader's device and privacy** (ZIP parser hardening, CSP enforcement, URL preview, keyring isolation).
