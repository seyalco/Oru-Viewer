# 007 — Permissive Apache-2.0 Licensing for Maximum Ecosystem Adoption

- **Status:** Accepted (Supersedes the initial licensing clause in [005-sandbox-security-no-drm.md](005-sandbox-security-no-drm.md))
- **Date:** 2026-12-08

## Decision

Oru Viewer, its Rust libraries (`oru-format`, `oru-state`, `oru-subscribe`, `oru-translate`), and the companion **Oru Maker** toolchain are licensed under the permissive **Apache License 2.0 (`Apache-2.0`)**.

## Why

- **Format adoption depends on zero-friction embedding:** For `.oru` to thrive as an open interactive document standard, educational platforms, mobile apps, e-ink firmware vendors, publishers, and independent developers must be free to embed `oru-format` directly into their applications—or build specialized/commercial `.oru` viewers—without copyleft viral obligations forcing them to relicense their entire product.
- **Express patent grant over bare MIT:** Unlike MIT, **Apache-2.0** includes an explicit patent license and patent retaliation clause from all contributors, protecting everyone who adopts or builds a business around the `.oru` format and `oru-feed.json` protocol.
- **Toolchain & ecosystem alignment:** Aligns cleanly with the Rust/Tauri ecosystem (`MIT OR Apache-2.0`) and `@seyalco`'s other flagship open-source tools and protocols (`ConTeXt-Studio`, `Asset-Ledger-Protocol`).

## Rejected Alternatives

- **GPL-3.0-or-later / LGPL:** Discourages third-party apps, mobile platforms (especially iOS/App Store static linking constraints), and commercial educational software from embedding `.oru` libraries or building custom viewers.
- **MIT alone:** Permissive, but lacks Apache-2.0's explicit patent grant and contributor patent termination protection.

## Consequences

- Keep `LICENSE` (`Apache-2.0`) at the repository root.
- Do not link GPL/AGPL crates or libraries into Oru binaries or core crates; enforce permissive license compatibility (`cargo-deny` allowlist: `Apache-2.0`, `MIT`, `BSD-*`, `ISC`, `MPL-2.0`, `Unicode-3.0`, `0BSD`) in CI.
