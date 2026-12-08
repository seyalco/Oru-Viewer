# The Story & Philosophy Behind Oru

## 1. Where It Started: The Limits of Paper-Bound Digital Documents

For decades, digital education, technical publishing, and long-form writing have been split between two unsatisfying worlds:

- **Static page formats (PDF):** Reliable to share as a single file, yet frozen in the era of physical paper. Fixed dimensions punish mobile screens; animations, voice annotations, interactive quizzes, expandable spoilers, and one-click copyable code blocks are either impossible or fragile; and updating a single chapter means redistributing an opaque binary monolith.
- **Ephemeral web & chat channels:** Educators teaching specialized courses and authors writing serialized novels often turn to messaging channels or scattered web pages because they offer rich media, instant updates, and mobile readability. Yet over time, structured knowledge drowns in chronological chat feeds, offline access degrades, platforms get throttled or censored, and archives become impossible to organize or cite cleanly.

The initial vision for Oru emerged from a simple question: **What if an interactive course, a multilingual wiki, or a serialized novel could be shared as effortlessly as a single PDF file, read offline with zero friction on any device, and updated through a simple subscription link—while having the full expressive power of modern interactive media?**

## 2. The Architectural Turning Point: Choosing Astro Over a Custom Engine

Early explorations considered building an entire document stack from scratch: a custom typesetting syntax (inspired by TeX/ConTeXt and MetaPost), an on-device layout recompiler that would reflow documents per screen size, custom DRM encryption schemes, and even an integrated content marketplace.

Stepping back revealed a decisive insight: **the modern static web—specifically Astro—had already solved the hardest half of the problem better than any custom document engine ever could.**

- **No on-device recompilation needed:** HTML and modern CSS Grid/Flexbox/Container Queries are *inherently* fluid and reflowable across phones, tablets, ultrawide monitors, and e-ink screens.
- **Unmatched creative freedom:** With Astro and MDX, a creator (or an AI coding agent assisting them) can already embed interactive quizzes, blurred spoilers, syntax-highlighted copyable code, KaTeX vector math, SVG illustrations, local audio/video, or YouTube embeds, and craft bespoke dark/light themes and animations using the world's most mature ecosystem.
- **Zero runtime bloat by default:** Astro compiles down to clean, deterministic static HTML/CSS with opt-in interactive islands—making its output ideal for fast, low-memory offline reading.

Once Astro became the document substrate, dozens of artificial complexities evaporated overnight.

## 3. Radical Simplification: What Oru Deliberately Leaves Out

Great open-source tools succeed as much by what they refuse to build as by what they include:

1. **No DRM or artificial file locking — and permissive ecosystem adoption (`Apache-2.0`):** Once a document renders as HTML on a reader's screen, pretending to lock or obfuscate it against extraction only punishes legitimate offline users while failing to stop determined copying. Oru embraces permissive openness under **Apache-2.0**: creators own their work and can sell `.oru` files or private subscription feeds directly, while developers, schools, and companies can freely embed Oru's format libraries into their own platforms or build custom `.oru` viewers without copyleft barriers.
2. **No centralized store, ads, or monetization middleman inside the reader:** Embedding a marketplace or ad network bloats the client, introduces censorship and compliance bottlenecks, and turns a focused reading tool into a platform silo. Instead, Oru uses **serverless `oru-feed.json` subscription links**—any creator can publish updates from a static folder on GitHub, S3/R2, or their own domain.
3. **No split desktop vs. mobile silos:** Modern cross-platform toolkits (**Tauri v2** with Rust and a unified responsive UI) combined with AI-accelerated engineering make it practical to ship a single cohesive UX across Linux, Windows, macOS, Android, and iOS rather than maintaining incompatible apps per operating system.
4. **Two honest, friction-free paths for translation:** Rather than building a proprietary translation service, Oru supports **(a)** native multi-language editions authored directly inside the Astro book (like Wikipedia language switchers), and **(b)** a **Bring-Your-Own-Key (BYOK) AI Translator** inside Oru Viewer where readers plug in their own API key and model (cloud LLM or local Ollama) to translate passages on demand.

## 4. Two Focused Repositories, One Seamless Workflow

To keep both reading and authoring sharp, lightweight, and independently maintainable, the ecosystem is divided cleanly into two companion projects:

- **[Oru Maker](https://github.com/seyalco/Oru-Maker) (`CLI` / `TUI` / `GUI`):** Imports any Astro project (or scaffolds one from curated course, wiki, and novel templates), audits offline assets and embedded fonts, generates offline search indices and `manifest.json`, exports stream-ready `.oru` archives (plus optional standalone `.html` files), and updates static `oru-feed.json` subscription feeds.
- **[Oru Viewer](https://github.com/seyalco/Oru-Viewer) (Desktop & Mobile):** Streams `.oru` archives instantaneously with zero disk extraction, isolates untrusted book scripts inside a strict sandbox, persists reader highlights/notes/quiz progress in an immutable-friendly sidecar store, syncs `oru-feed.json` subscriptions (with proxy support), and provides comfortable typography fallbacks and BYOK AI translation.

Together, they turn any Astro static site into a living, portable, offline-first book.
