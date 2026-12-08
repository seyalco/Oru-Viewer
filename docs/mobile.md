# Mobile Architecture (Android & iOS)

## Why Mobile Lives Inside `Oru-Viewer` (Not a Separate Repository)

Instead of splitting Android and iOS into a separate repository that duplicates format parsing, subscription syncing, BYOK translation, and frontend UI, **Oru Viewer uses a unified Tauri v2 single-codebase architecture** (`apps/viewer-tauri`):

- **Zero format or UX drift:** Every improvement to `oru-format` (`HTTP 206` zero-extract streaming, CSP sandboxing), `oru-state`, `oru-subscribe`, `oru-translate`, and `ui/` automatically ships to **Linux, Windows, macOS, Android, and iOS** from the same commit.
- **Identical mental model across devices:** Desktop and mobile share the same visual language, RTL/LTR logical layout, multi-tab reading, and settings, while mobile screens (`<= 768px`) automatically switch to a fixed bottom navigation bar, `>= 44px` touch targets, and `env(safe-area-inset-*)` notch padding.
- **Scoped-storage safe `.oru` import:** On Android and iOS, tapping **`+ Import .oru`** invokes the system file picker, validates the `.oru` archive in Rust (`StateStore::import_book_bytes`), stores it immutably in `app.path().app_data_dir()/books/`, and streams it directly without unpacking temporary files.
- **Cross-WebView `oru://` protocol routing:** Tauri v2 serves custom protocols over `http://oru.localhost/<book-id>/<path>` on Android & Windows and `oru://localhost/<book-id>/<path>` on iOS, macOS, and Linux. Keeping `<book-id>` in the URL path avoids hostname lowercasing/normalization issues across WebViews, and guest `window.oru` RPC calls flow strictly via `postMessage` so untrusted book scripts never receive Tauri IPC privileges.

---

## Building for Android Locally

### Prerequisites
- Rust toolchain + Android targets:
  ```bash
  rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
  ```
- Android SDK (API 34+) and Android NDK (`ANDROID_HOME` and `NDK_HOME` exported)
- Tauri CLI v2:
  ```bash
  cargo install tauri-cli --version "^2" --locked
  ```

### Initialize & Build APK / AAB

```bash
cd apps/viewer-tauri/src-tauri
cargo tauri android init
cargo tauri android build --apk --target aarch64
```

The generated Android package is written under `apps/viewer-tauri/src-tauri/gen/android/app/build/outputs/apk/`.

---

## Building for iOS (macOS host with Xcode)

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
cd apps/viewer-tauri/src-tauri
cargo tauri ios init
cargo tauri ios build
```

---

## Automated Android CI Builds

Every push to `main` touching `crates/`, `ui/`, or `apps/viewer-tauri/` triggers [`.github/workflows/build-mobile.yml`](../.github/workflows/build-mobile.yml), which compiles an `aarch64` Android APK on GitHub Actions and publishes it as a downloadable workflow artifact.
