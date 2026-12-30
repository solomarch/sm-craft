# What Was Fixed & Do-Not-Touch Guardrails

This document summarizes the fixes applied across **Windows**, **Linux**, **Android**, and **Launcher Performance**, along with the parts you should **not** change unless you intend to redesign them.

---

## 1. What Was Fixed

### Windows & Linux Launcher (`core/` & `ui/`)
- **Faster Windows Hardware Scan (`core/src/booster.rs`):** Merged multiple sequential `powershell.exe` CIM queries (`Win32_VideoController`, `Win32_OperatingSystem`, `Win32_LogicalDisk`, `Win32_Processor`) into a single PowerShell call inside `system_scan`, cutting scan startup latency.
- **Universal Low-Latency GC Defaults (`core/src/launch.rs`):** Automatically applies G1GC frame-pacing flags (`-XX:+UseG1GC`, `-XX:+ParallelRefProcEnabled`, `-XX:MaxGCPauseMillis=50`, `-XX:+DisableExplicitGC`, `-XX:+AlwaysPreTouch`) on Java 11+ across all loaders (Vanilla, Fabric, Quilt, Forge, NeoForge) unless the user already configured a custom GC flag.
- **Faster Parallel Downloads (`core/src/download.rs`):** Configured `pool_max_idle_per_host(32)` and `tcp_nodelay(true)` on the shared `reqwest::Client` so concurrent asset/library downloads stay warm without Nagle delays.
- **Non-Blocking Startup & UI (`ui/src/main.rs`, `ui/src/drawer.rs`, `ui/src/mods.rs`):**
  - Moved startup bundled-pack sync and client-mod refresh into a background worker (`spawn_blocking`).
  - Removed synchronous pack writes from `drawer.rs` when opening the drawer.
  - Offloaded `SM Craft Client` removal (`Msg::ClientRemove`) to a background worker.
- **Mod & Pack Persistence (`core/src/clientmod.rs`, `core/src/modrinth.rs`, `core/src/packs.rs`):**
  - Added a shared file lock (`io_lock`) so background startup refresh cannot overwrite or resurrect a client mod you just disabled or removed.
  - Added a `.smcraft-bundled` marker (written after both pack writes succeed) so deleted bundled resource/shader packs stay deleted, and user-replaced shader packs `>= 3000` bytes under the bundled filename are preserved.
- **Safe Windows Installer Upgrades (`ui/windows/installer.nsi`):**
  - Replaced immediate `taskkill /F` with a graceful close request + 4-second wait loop (only falling back to `/F` if hung), preventing corrupted/locked `.exe` overwrites while keeping close-time cleanup intact.
  - Stopped deleting cached offline `solocraft-client-*.jar` files during upgrades.

### Android Companion (`android-bridge/` & `android-app/`)
- **Correct Java Version & Streaming Download (`android-bridge/src/lib.rs`, `NativeBridge.kt`, `GameActivity.kt`):**
  - `nativeDownloadRuntime` now checks `javaMajor` and rejects non-17 automatic downloads instead of silently putting Java 17 inside `jre21`.
  - Streams `.tar.xz` -> `.tar` through temp files instead of double-buffering 150+ MB in RAM, guarded by a per-destination lock (`RUNTIME_DL_ACTIVE`).
- **JVM Launch Safety (`android-bridge/src/lib.rs`):**
  - Added a process-wide `JVM_ACTIVE` guard, checks `dlopen`/`dlsym` (`dlerror()`) before spawning, avoids duplicating `-cp`/main class, and null-terminates `argv`.
- **Touch Controls & UI Stability (`GameActivity.kt`):**
  - Serializes `touch-layout.json` saves on a single-thread background executor, loads layout off the UI thread, disables `"Edit Buttons"` until loaded, preserves intentionally empty `[]` layouts, clamps buttons inside viewport bounds using each button's size, serializes download/import/launch with `busy`, and sends button release events in a `finally` block.

---

## 2. Do Not Touch (Will Break If Changed)

1. **`core/src/packs.rs` — `.smcraft-bundled` marker & `drawer.rs`:**
   - Do not remove the `.smcraft-bundled` marker write after both pack writes succeed, and do not re-add `ensure_bundled_packs` to `drawer::State::reload_sync`. Doing so will bring back deleted packs or freeze the UI.
2. **`core/src/booster.rs` — `trim_end_matches(&['\r', '\n'][..])`:**
   - Do not change this to `.trim()`. On systems with empty GPU CIM output, `.trim()` strips the leading `\t` and shifts OS, RAM, CPU, and disk fields into the wrong columns.
3. **`core/src/clientmod.rs` & `core/src/modrinth.rs` — `io_lock()`:**
   - Do not remove `io_lock()` from `refresh`, `remove`, `set_mod_enabled`, or `remove_mod`, and do not call `clientmod::remove` synchronously on the Iced UI thread.
4. **`android-bridge/src/lib.rs` & `NativeBridge.kt` — `nativeDownloadRuntime` signature:**
   - Both Rust and Kotlin must keep the 3-argument signature `(abi, javaMajor, destDir)`. Changing one side without the other causes an `UnsatisfiedLinkError` crash on Android.
5. **`ui/windows/installer.nsi` — exit wait loop:**
   - Do not remove the wait loop after `taskkill /IM smcraft-ui.exe`; without it, NSIS can try to overwrite `smcraft-ui.exe` during its 2.4 s close animation and fail with a file-in-use error.
