# Foundation Decisions (`Oru-Viewer`)

This folder records **why** Oru Viewer is built the way it is—not merely what exists in code today.

- **What** (current specs, crates, and runtime wiring) lives in [../architecture.md](../architecture.md) and [../format-spec.md](../format-spec.md).
- **Why** (foundational trade-offs, rejected alternatives, and consequences) lives here.

## Maintenance Rules

1. Each decision is one numbered file with a status (`Accepted`, `Superseded`, or `Draft`), a date, and the sections **Decision / Why / Rejected Alternatives / Consequences**.
2. When a decision changes, mark the old file `Superseded` with a link to the new decision rather than erasing history.
3. Any contributor or AI agent proposing a change that contradicts an `Accepted` decision here must state the conflict explicitly and update the decision record in the same change.

## Index

| File | Topic | Key Decision |
| :--- | :--- | :--- |
| [001-astro-substrate-no-recompile.md](001-astro-substrate-no-recompile.md) | Document Substrate | Render compiled Astro static sites directly; no custom typesetting DSL or on-device recompiler |
| [002-zip-streamed-container-and-immutable-state.md](002-zip-streamed-container-and-immutable-state.md) | Container & State | Random-access `.oru` ZIP (`STORE` media + `Deflate` markup) streamed via `oru://`; books stay immutable while state lives in a sidecar store |
| [003-serverless-subscriptions-not-central-store.md](003-serverless-subscriptions-not-central-store.md) | Distribution | Decentralized static `oru-feed.json` subscription links; no in-app store, ads, or monetization middleman |
| [004-dual-translation-locales-and-byok-ai.md](004-dual-translation-locales-and-byok-ai.md) | Translation | Native multi-edition book locales + host-side BYOK AI translation backed by the OS keyring |
| [005-sandbox-security-no-drm.md](005-sandbox-security-no-drm.md) | Security Model | Strict origin/CSP isolation with zero fake DRM or file locking (licensing section superseded by [007](007-permissive-apache-2.0-licensing.md)) |
| [006-unified-cross-platform-ui.md](006-unified-cross-platform-ui.md) | Platforms & UX | Single Tauri v2 codebase and unified responsive UI/UX across Desktop and Mobile with first-class RTL |
| [007-permissive-apache-2.0-licensing.md](007-permissive-apache-2.0-licensing.md) | Licensing | Permissive **Apache-2.0** license enabling unrestricted embedding, custom viewers, and express patent protection |
