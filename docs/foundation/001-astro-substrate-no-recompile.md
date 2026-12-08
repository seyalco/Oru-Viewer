# 001 — Astro Static Sites as the Document Substrate (No On-Device Recompilation)

- **Status:** Accepted
- **Date:** 2026-12-08

## Decision

`.oru` books contain standard static web assets compiled ahead of time from **Astro** projects by **Oru Maker**. Oru Viewer renders these assets directly inside a sandboxed WebView without any custom layout compiler or on-device document recompilation pass.

## Why

- HTML, modern CSS (Flexbox, Grid, Container Queries, logical RTL/LTR properties, CSS custom properties), and SVG already solve responsive reflow across mobile phones, tablets, desktops, and e-ink displays natively.
- Astro compiles MDX and component islands into minimal, zero-bloat static HTML/CSS while letting creators craft their own dark/light themes, interactive quizzes, spoilers, copyable code blocks, KaTeX math, animations, and video/YouTube embeds using mature web tooling.
- Eliminating an on-device typesetting/recompilation engine removes massive binary size, CPU/battery drain on mobile devices, and years of layout-engine maintenance.

## Rejected Alternatives

- **Custom typesetting DSL with per-device recompilation (TeX/ConTeXt-style reflow on client):** Powerful for print PDFs, but heavy, slow on mobile hardware, hostile to rich interactive media/animations, and redundant once reflowable HTML/CSS is embraced.
- **PDF with interactive overlays:** Still trapped in fixed page coordinates that break mobile ergonomics and dynamic content expansion (spoilers, expandable quizzes, live translation).

## Consequences

- Creators have 100% control over visual identity, animations, embeds, and dark/light themes inside their Astro project.
- Oru Viewer remains fast, lightweight, and focused on archive streaming, sandbox security, reading ergonomics, annotations, subscriptions, and translation.
