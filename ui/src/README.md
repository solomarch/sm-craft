# SM Craft UI - System Scan & PC Optimization

## What Was Done

The "System scan & diagnosis" section in Settings now scans hardware and provides one-click **PC-to-game optimization** in `/home/solo/Work/sm-craft/ui/src/settings.rs`.

### Changes across the UI crate:

1. **Actionable diagnosis highlights (`settings.rs`)**:
   - Diagnoses from `solocraft_core::booster::system_scan` are rendered once without duplication; actionable hardware, memory, driver, or disk warnings are highlighted with a `💡` indicator via `is_actionable_diagnosis()`.

2. **Hardware-matched PC optimization (`settings.rs` & `main.rs`)**:
   - `plan_for_pc()` computes recommended default min/max RAM, `lite_mode`, `close_on_launch`, and FPS Booster tier (`Potato`, `Balanced`, or `Performance`) from `solocraft_core::booster::recommend(&r.hardware)`.
   - Clicking **"Scan & Optimize PC"** / **"Optimize PC for Minecraft"** scans the PC if needed, saves tuned launcher defaults in `Settings` (and syncs `lite_mode` in `main.rs`), and runs `solocraft_core::booster::apply()` on the selected instance to install FPS mods (on Fabric/Quilt), patch `options.txt` / Sodium configs, set tuned JVM flags, and configure GPU offload.

3. **Code cleanup & deduplication (`ops.rs`, `fps.rs`, `tools.rs`, `main.rs`, `settings.rs`)**:
   - Consolidated duplicated `TIERS` metadata into `ui/src/ops.rs` (`TIERS` and `tier_name()`), shared across `fps.rs`, `tools.rs`, and `settings.rs`.
   - Removed unused imports, unused `Msg::ClosePalette`, dead variables, and duplicate diagnosis rendering loops.

### The scan remains read-only
No personal files are scanned. Hardware detection uses system interfaces (`/proc/cpuinfo`, `/proc/meminfo`, `glxinfo`, `df`, etc.) via `solocraft_core::booster::system_scan`.

## How to Build & Run

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test -p smcraft-ui
cargo build -p smcraft-ui
cargo run -p smcraft-ui
```

Running the GUI requires an X11 or Wayland display server.
