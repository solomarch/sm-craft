# SM Craft

A fast, lightweight **pure-Rust** desktop launcher for **Minecraft: Java Edition** (Windows & Linux), built with **Iced 0.14** and **`solocraft-core`**. No Electron, no Tauri, no WebView, no Node.js required.

SM Craft brings instance management, Modrinth & CurseForge mod browsing, safe version switching, hardware-aware FPS optimization, local server hosting, and an optional in-game Fabric HUD into one native binary.

> **Early software:** Built and actively tested on Windows and Linux. If you run into a bug or packaging issue, please [open an issue](../../issues).

---

## Features

### Launcher & Instances
- **Home Dashboard & Skin Preview:** Quick launch for your active instance, playtime tracking, and player skin display.
- **Instances & Groups:** Grid and list views, group filters, sorting, console viewer, and per-instance Java, RAM, and JVM argument settings.
- **Safe Version & Loader Switching:** Upgrade or downgrade an instance's Minecraft version or mod loader (**Vanilla**, **Fabric**, **Quilt**, **Forge**, **NeoForge**).
- **Quick Command Palette (`Ctrl+K`):** Jump to Play, Instances, Servers, FPS Lab, Java, Settings, or PC Scan from anywhere.
- **Import & PC Scan:** Import `.mrpack`, Modrinth/CurseForge `.zip`, and Prism/MultiMC instance archives, or scan existing Minecraft installations.

### Mods, Modpacks & Worlds
- **Modrinth & CurseForge:** Search and install mods and modpacks with hash-verified downloads, automatic dependency resolution, and cross-source detection.
- **Mod Management:** Enable/disable mods, update checks, and one-click SM Craft Client installation.
- **Worlds & Maps:** Browse, install, and manage maps and worlds per instance.

### Performance, Diagnostics & Hosting
- **FPS Lab & FPS Booster:** Detects hardware and applies tuned presets (`Potato`, `Balanced`, `Performance+`, `Max FPS`) with one-click undo.
- **Live Console & Log Viewer:** Real-time game output, log file inspection, and plain-language crash explanations.
- **Java & Storage Management:** Auto-detects installed Java or downloads Temurin per Minecraft release; move all launcher data cleanly to another drive from **Settings**.
- **Local Server Hosting:** Create and host standalone or per-instance **Paper**, **Purpur**, **Fabric**, or **Vanilla** servers with live console, `server.properties` editing, EULA management, and Modrinth addon installs.

---

## SM Craft Client (In-Game HUD)

An optional Fabric mod (Minecraft `1.20` – `1.21.x`) opened in-game with **Right Shift**:
- HUD modules (FPS, CPS, keystrokes, coordinates, ping, armor, potions, memory, clock, direction, compass, day counter, server address, dimension-scoped waypoints)
- Gameplay & layout helpers (Toggle Sprint, Fullbright, draggable HUD Editor)
- Keybind Manager with conflict detection and one-click fixing

---

## Build & Run from Source

Requires **Rust (stable)** (and on Linux: `pkg-config libssl-dev libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev libasound2-dev libfontconfig1-dev libfreetype6-dev libgtk-3-dev`).

```bash
git clone https://github.com/solomarch/sm-craft.git
cd sm-craft

cargo run -p smcraft-ui       # run the pure-Rust launcher
cargo build --release -p smcraft-ui
cargo test -p solocraft-core  # run core Rust tests
```

| Path | Description |
| :--- | :--- |
| `core/` | Rust backend library (instances, loaders, Modrinth, CurseForge, servers, Java, auth, updates, storage) |
| `ui/` | Pure-Rust Iced 0.14 desktop launcher (`smcraft-ui`) |
| `client-mod/` | Fabric in-game HUD mod (`./gradlew build -Pmc=1.21.4`) |
| `android-app/` + `android-bridge/` | Jetpack Compose Android companion app + Rust JNI bridge |

See [docs/FIXES_AND_GUARDRAILS.md](docs/FIXES_AND_GUARDRAILS.md) for what was fixed and what not to touch, and [docs/AI_CONTEXT.md](docs/AI_CONTEXT.md) for AI-agent architecture context.

---

## Disclaimer

SM Craft is an independent open-source project and is not affiliated with or endorsed by Mojang AB or Microsoft Corporation. *Minecraft* is a trademark of Mojang Synergies AB.
