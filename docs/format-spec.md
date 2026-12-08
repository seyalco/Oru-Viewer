# Oru Format & Protocol Specification (v1)

This specification defines the wire contract shared between **[Oru Maker](https://github.com/seyalco/Oru-Maker)** (packager & feed publisher) and **[Oru Viewer](https://github.com/seyalco/Oru-Viewer)** (reader & subscription client).

---

## 1. Container Format (`.oru`)

- **File Extension:** `.oru`
- **MIME Type:** `application/vnd.oru+zip`
- **Underlying Archive:** Standard **ZIP** (ISO/IEC 21320-1 compatible, UTF-8 filenames, ZIP64 enabled when archive size exceeds 4 GiB).

### 1.1 Archive Directory Layout

```text
book.oru (ZIP root)
├── manifest.json            # Required: Canonical Oru v1 metadata, entry points, locales, TOC, permissions
├── site/                    # Required: Compiled static Astro output (all internal asset paths relative)
│   ├── index.html           # Default entry HTML (or locale redirect/landing)
│   ├── _astro/              # Hashed CSS, JS islands, bundled fonts, and optimized images
│   ├── media/               # Optional audio, video, GIF, SVG, and downloadable attachments
│   └── pagefind/            # Optional pre-built offline full-text search index
└── cover.webp               # Optional fast-preview cover thumbnail at root (also referenceable inside site/)
```

### 1.2 Compression Strategy (Stream-Ready Rule)

To enable zero-extraction `HTTP 206` byte-range streaming in `Oru-Viewer`:

- **`Deflate` (method `8`):** Applied to compressible text and vector assets (`.html`, `.css`, `.js`, `.mjs`, `.json`, `.svg`, `.txt`, `.xml`, `.vtt`, `.wasm`).
- **`STORE` (method `0`, uncompressed):** Applied to already-compressed binary media and fonts (`.woff2`, `.woff`, `.ttf`, `.otf`, `.webp`, `.avif`, `.png`, `.jpg`, `.jpeg`, `.gif`, `.mp4`, `.webm`, `.mkv`, `.mp3`, `.opus`, `.ogg`, `.m4a`, `.pdf`).
- **Determinism (`Oru-Maker`):** Archive entries are sorted lexicographically with `manifest.json` first, using normalized timestamps (`1980-01-01T00:00:00Z`) and `0644` permissions so identical builds yield identical `SHA-256` digests.

### 1.3 Path Safety Rules

- All entry paths MUST use forward slashes (`/`), MUST NOT start with `/`, and MUST NOT contain `..` segments, null bytes, or symbolic links.
- Readers MUST reject archives containing unsafe paths or `Deflate` entries exceeding configured decompression ratio/size limits.

---

## 2. `manifest.json` Schema (v1)

```json
{
  "oru_version": "1.0",
  "id": "net.seyalcraft.books.interactive-astro-guide",
  "title": "Interactive Learning with Oru",
  "subtitle": "A Practical Guide to Reflowable Educational Books",
  "description": "Reference interactive book showcasing quizzes, math, media, and multilingual editions.",
  "authors": [
    { "name": "Seyal", "url": "https://github.com/seyalco" }
  ],
  "license": "CC-BY-SA-4.0",
  "edition": "1.2.0",
  "published_at": "2026-12-08T00:00:00Z",
  "default_locale": "fa",
  "reading_mode": "continuous",
  "entry": "site/fa/index.html",
  "cover": "cover.webp",
  "locales": {
    "fa": {
      "label": "فارسی",
      "dir": "rtl",
      "entry": "site/fa/index.html"
    },
    "en": {
      "label": "English",
      "dir": "ltr",
      "entry": "site/en/index.html"
    }
  },
  "search": {
    "engine": "pagefind",
    "path": "site/pagefind"
  },
  "toc": [
    {
      "title": "فصل اول: چرا فرمت تعاملی؟",
      "locale": "fa",
      "path": "site/fa/chapter-1/index.html",
      "children": []
    }
  ],
  "subscription": {
    "feed_url": "https://example.org/books/interactive-guide/oru-feed.json"
  },
  "permissions": {
    "network": [
      "https://www.youtube-nocookie.com"
    ]
  },
  "generator": {
    "name": "oru-maker",
    "version": "0.1.0"
  }
}
```

### Field Reference

| Field | Required | Description |
| :--- | :--- | :--- |
| `oru_version` | Yes | Format version string (`"1.0"`). Readers supporting `1.x` MUST accept minor updates in the `1.*` series. |
| `id` | Yes | Stable reverse-DNS or URI/UUID identifier for the work. Preserved across editions so reader highlights, notes, and progress carry forward across updates. |
| `title` | Yes | Primary human-readable title. |
| `edition` | Yes | Semantic version or monotonically increasing edition string (e.g. `"1.2.0"` or `"2026.12.08"`). |
| `default_locale` | Yes | BCP-47 language tag (e.g., `"fa"`, `"en"`, `"ar"`). |
| `reading_mode` | No | Preferred layout hint: `"continuous"` (default fluid scroll) or `"paged"` (chapter/slide step navigation). |
| `entry` | Yes | Archive-relative path inside `site/` opened when launching the book. |
| `locales` | No | Map of author-curated language editions inside the archive, each specifying `label`, `dir` (`"rtl"` / `"ltr"` / `"auto"`), and `entry`. |
| `toc` | No | Hierarchical table of contents used by the Viewer's native TOC drawer. |
| `search` | No | Offline search index descriptor (`pagefind` or `json-index`). |
| `subscription.feed_url` | No | Canonical `oru-feed.json` URL allowing one-click subscription directly from an imported `.oru` file. |
| `permissions.network` | No | Explicit allowlist of external HTTPS origins required for intentional embeds (e.g., `https://www.youtube-nocookie.com`, external font CDN). Empty/omitted means 100% offline CSP. |

---

## 3. Host-Guest Capability Bridge (`window.oru` v1)

Interactive Astro components (such as `<Quiz>`, flashcards, or custom widgets) MAY persist per-reader state through `window.oru`. When a book is opened in a standard web browser (or standalone `--single-html` export) where `Oru-Viewer` is absent, `@oru/astro` helpers gracefully fall back to `localStorage` namespaced by `manifest.id`.

```ts
export interface OruGuestBridgeV1 {
  readonly version: "1.0";
  readonly isViewer: boolean;

  /** Current host theme preference ('light' | 'dark') */
  getTheme(): Promise<"light" | "dark">;
  onThemeChange(cb: (theme: "light" | "dark") => void): () => void;

  /** Scoped key-value state for interactive components (quizzes, spoilers, exercises) */
  getState<T = unknown>(key: string): Promise<T | null>;
  setState<T = unknown>(key: string, value: T): Promise<void>;
  deleteState(key: string): Promise<void>;

  /** Report structured reading progress or chapter completion */
  reportProgress(progress: { route: string; percent?: number; anchor?: string }): Promise<void>;
}
```

Security constraint: `setState` enforces per-key and per-book quota limits (default `4 MiB` per book) and accepts JSON-serializable values only.

---

## 4. Serverless Subscription Feed (`oru-feed.json` v1)

Authors of serialized novels, living courses, or multi-volume documentation can publish updates from any static HTTP host (GitHub Pages, GitHub Releases, Cloudflare Pages/R2, S3, nginx) without running a backend server.

```json
{
  "oru_feed_version": "1.0",
  "feed_id": "net.seyalcraft.feeds.crimson-chronicles",
  "title": "Crimson Chronicles (Serialized Novel)",
  "description": "Weekly chapters updated every Friday.",
  "authors": [{ "name": "Author Name" }],
  "language": "fa",
  "dir": "rtl",
  "cover_url": "https://example.org/crimson/cover.webp",
  "updated_at": "2026-12-08T12:00:00Z",
  "items": [
    {
      "id": "net.seyalcraft.books.crimson-chronicles.vol1",
      "title": "Crimson Chronicles — Volume 1 (Chapters 1–24)",
      "edition": "1.24.0",
      "published_at": "2026-12-08T12:00:00Z",
      "changelog": "Added Chapter 24 and revised glossary notes.",
      "download_url": "https://example.org/crimson/crimson-vol1-1.24.0.oru",
      "size_bytes": 14829104,
      "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    }
  ]
}
```

### Subscription Sync Rules

1. Clients poll `oru-feed.json` using `ETag` / `If-None-Match` and `Last-Modified` headers to minimize bandwidth.
2. An item update is offered (or auto-downloaded per user setting) when `edition` is newer than the locally installed `manifest.edition` for matching `id`.
3. Downloaded `.oru` archives MUST match the declared `sha256` digest and `id` before replacing the local `.oru` file; mismatches MUST be aborted and purged immediately.
4. Existing reader state (reading position, bookmarks, highlights, notes, and component state) attached to `id` MUST be preserved across edition updates.

---

## 5. Optional Standalone HTML Export (`--single-html`)

For short, low-media handouts or instant chat previews, **Oru Maker** supports an optional `--single-html` export target that bundles a single entry route's CSS, inline scripts, SVG/images, and subset fonts into one self-contained `.html` file openable in any standard browser without `Oru-Viewer`. Rich multi-route books, multilingual trees, large media, and `oru-feed.json` subscriptions always use the canonical `.oru` archive container.
