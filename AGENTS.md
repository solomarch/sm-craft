# SM Craft UI Guidelines (Pure Rust / Iced)

## Architecture
- **100% pure Rust desktop launcher:** `smcraft-ui` (`ui/`) built directly on **Iced 0.14** and **`solocraft-core`** (`core/`). No Tauri, no WebView, no React/HTML/JS.
- **Design System (Penumbra):** Deep obsidian canvas (`#080a10`), subtle hairline borders, bone/warm-ivory text (`#f3f1eb`), and cyan beacon accents (`#38bdf8`) in `ui/src/theme.rs`.

## Performance & Responsiveness Invariants
1. **No blocking I/O on the UI thread:** Offload disk scans, file copies, process control, and network calls via `Task::perform` and `tokio::task::spawn_blocking`.
2. **Idle cost zero:** Animations (`Msg::Frame`) and status polling (`Msg::TickServers`) only run when actually animating or viewing an active server.
3. **Respect `lite_mode`:** Disable motion and heavy transitions when `lite_mode` is enabled.
4. **Safe state & dialogs:** Reset delete confirmations when selection changes, block destructive closes during active installs, and handle `Escape` consistently.

> See [docs/AI_CONTEXT.md](docs/AI_CONTEXT.md) for full symbol maps, locks, and do-not-break invariants across `core/`, `ui/`, and `android-bridge/`.

## License & Attribution Invariant (Required Notice)
- **License:** PolyForm Noncommercial License 1.0.0 ([LICENSE](LICENSE)) + [NOTICE](NOTICE).
- **Mandatory Attribution:** All builds, forks, and AI-assisted edits must preserve `LICENSE`, `NOTICE`, and visible attribution to **SM Craft by solomarch** in the application UI and docs. Do not remove attribution or repackage this codebase for commercial/paid distribution.
