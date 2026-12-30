# AI Agent Context & Architectural Invariants (`sm-craft`)

> **Audience:** AI coding agents and automated reviewers. Keep this file terse, exact, and aligned with current source symbols.

## 1. Crate & Module Map
- `core/` (`solocraft-core`): Pure Rust backend (no GUI).
  - `engine.rs`: Instance launch pipeline (`run_pipeline`), process lifecycle, log pumping.
  - `packs.rs`: Bundled packs (`ensure_bundled_packs`) + `servers.dat` NBT.
  - `clientmod.rs`: Fabric client-mod jar resolution, `refresh`, `remove`, shared `io_lock()`.
  - `modrinth.rs`: Mod install/toggle/remove (`set_mod_enabled`, `remove_mod` acquire `clientmod::io_lock()`).
  - `booster.rs`: Hardware scan (`system_scan`), FPS tiers, `options.txt` / Sodium patching.
  - `launch.rs`: Universal JVM builder (`build_with_options`), multi-core GC/ForkJoin thread caps, and default Java 11+ low-latency G1GC flags (skipped when user supplies a custom `-XX:+Use*GC`).
  - `download.rs`: Shared `reqwest::Client` (`pool_max_idle_per_host(32)`, `tcp_nodelay(true)`), `DlTask`, `download_many`.
  - `update.rs`: GitHub release check + `apply_update` (SHA-256 via `asset.digest` / `sha256sums.txt`).
- `ui/` (`smcraft-ui`): Iced 0.14 desktop launcher.
  - `main.rs`: App state, subscriptions, async startup sync (`ensure_bundled_packs` + `clientmod::refresh` via `tokio::task::spawn_blocking`), `begin_close` (2400 ms animation grace when `launch_animations && !is_low_spec()`).
  - `mods.rs`: `Msg::ClientRemove` offloaded via `tokio::task::spawn_blocking` -> `Msg::ClientRemoved`.
  - `drawer.rs`: `reload_sync` must NOT call `ensure_bundled_packs`.
  - `windows/installer.nsi`: Graceful `taskkill /IM smcraft-ui.exe` with 4 s poll loop before `/F` fallback; never delete `solocraft-client-*.jar` in `Section "SM Craft"`.
- `android-bridge/` (`solocraft-android-bridge`) + `android-app/`:
  - `NativeBridge.kt` <-> `android-bridge/src/lib.rs`:
    - `nativeDownloadRuntime(abi: String, javaMajor: Int, destDir: String)`: Only `javaMajor == 17` is auto-downloaded; streams `.tar.xz` -> `.tar` via temp files under `RUNTIME_DL_ACTIVE` per-dest lock.
    - `nativeLaunchJvm(runtimeDir: String, specJson: String)`: Guarded by `#[cfg(target_os = "android")] static JVM_ACTIVE`; checks `dlopen`/`dlsym` with `dlerror()` before spawning; avoids duplicate `-cp`/main class when `spec.args` is non-empty; null-terminates `argv`.
  - `GameActivity.kt`: `layoutLoaded` gates `"Edit Buttons"`; `touch-layout.json` loads on `Dispatchers.IO`, saves via single-thread `saveExecutor`, preserves `[]`, clamps button coords by `sizeDp`; `busy` serializes download/import/launch; `detectTapGestures` sends release in `finally`.

## 2. Critical Invariants (Do Not Violate)
1. **Client-mod mutex (`clientmod::io_lock`):** Every mutation of `solocraft-client.jar` (`clientmod::refresh`, `clientmod::remove`, `modrinth::set_mod_enabled`, `modrinth::remove_mod`) must hold `io_lock()`, and UI callers (`Msg::ClientRemove`) must run off the Iced UI thread.
2. **Bundled packs marker (`core/src/packs.rs`):** `ensure_bundled_packs` writes `.smcraft-bundled` *after* both pack writes succeed (so transient write failures remain recoverable, while completed syncs keep intentional deletions deleted). Never re-add `ensure_bundled_packs` to `drawer::State::reload_sync` or remove `< 3000` check on `sp_path`.
3. **Android JNI signature parity:** `NativeBridge.kt` and `android-bridge/src/lib.rs` must match exact parameter types (`nativeDownloadRuntime(abi, javaMajor, destDir)`).
4. **Windows NSIS upgrade safety:** Never remove the exit-wait loop after `taskkill /IM smcraft-ui.exe`, and never delete `solocraft-client-*.jar` during install.
5. **Single-process Windows CIM scan (`booster::system_scan`):** Keep `raw.trim_end_matches(&['\r', '\n'][..]).splitn(6, '\t')`—never `.trim()`, which strips leading `\t` when GPU output is empty.
