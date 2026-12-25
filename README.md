# SM Craft

A fast, lightweight desktop launcher for **Minecraft: Java Edition** (Windows & Linux), built with Tauri, Rust, and React.

SM Craft brings instance management, Modrinth & CurseForge mod browsing, safe version switching, hardware-aware FPS optimization, local server hosting, and an optional in-game Fabric HUD into one app.

> **Early software:** Built and actively tested on Windows and Linux. If you run into a bug or packaging issue, please [open an issue](../../issues).

---

## Features

### Launcher & Instances
- **Home Dashboard & Skin Preview:** Quick launch for your active instance, playtime tracking, and player skin display.
- **Instances & Groups:** Grid and list views, group filters, sorting by recent/playtime/name, and per-instance Java, RAM, and JVM argument settings.
- **Safe Version & Loader Switching:** Upgrade or downgrade an instance's Minecraft version or mod loader (**Vanilla**, **Fabric**, **Quilt**, **Forge**, **NeoForge**). Choose **Convert a copy** (keeps the original untouched) or **Convert original**, preview which mods will auto-migrate, and confirm before incompatible mods are moved to `mods-backup/`.
- **Quick Command Palette (`Ctrl+K`):** Jump to any instance, page, or action from anywhere in the launcher.
- **Import & PC Scan:** Import `.mrpack`, Modrinth `.zip`, and Prism/MultiMC instance archives, or scan existing Minecraft installations.

### Mods, Modpacks & Worlds
- **Modrinth & CurseForge:** Search and install mods and modpacks with SHA-verified downloads, automatic dependency resolution, instant fuzzy search, and cross-source installed detection.
- **Mod Management:** Enable/disable mods individually or in bulk, filter by enabled/disabled/dependencies, and check for mod updates.
- **Worlds & Maps:** Browse, install, and manage maps and worlds per instance.

### Performance & Diagnostics
- **FPS Lab & FPS Booster:** Detects your hardware and applies a tuned preset (`Potato`, `Balanced`, or `Performance+`), installing compatible optimization mods (Sodium, Lithium, FerriteCore, ModernFix, ImmediatelyFast, Entity Culling, etc.) and tuning JVM/game settings with one-click undo.
- **Live Console & Crash Diagnostics:** Real-time game output, log file viewer, and plain-language crash explanations.
- **Java & Storage Management:** Auto-detects installed Java or downloads the right version per Minecraft release; move all launcher data cleanly to another drive from **Settings → Storage**.
- **Local Server Hosting:** Spin up per-instance Vanilla or Fabric servers with port, authentication, and addon management.

---

## SM Craft Client (In-Game HUD)

An optional Fabric mod (Minecraft `1.20` – `1.21.x`) opened in-game with **Right Shift**:

- **HUD Modules:** FPS, CPS, keystrokes, coordinates, ping, armor status, potion effects, memory, clock, direction, day counter, and server address.
- **Gameplay & Layout:** Toggle Sprint, Fullbright, and draggable **Edit HUD Layout**.
- **Keybind Manager:** Visual keyboard and list view showing every game and mod keybind, highlighting conflicts in red with one-click conflict fixing and key swapping.
- **Install per instance:** Open an instance → **Mods** → **SM Craft Client → Install** (Fabric API is installed automatically).

---

## Install & Update

Run the command for your platform. Running the same command again updates SM Craft without touching your instances, worlds, or accounts.

**Windows (PowerShell)**

```powershell
irm https://raw.githubusercontent.com/solomarch/sm-craft/main/install.ps1 | iex
```

**Windows (Command Prompt)**

```bat
powershell -NoProfile -ExecutionPolicy Bypass -Command "irm https://raw.githubusercontent.com/solomarch/sm-craft/main/install.ps1 | iex"
```

**Linux (`x86_64` AppImage)**

```bash
curl -fsSL https://raw.githubusercontent.com/solomarch/sm-craft/main/install.sh | bash
```

Once installed, SM Craft checks GitHub Releases on startup:
- **Windows:** automatically downloads the latest installer and launches it when an update is available.
- **Linux:** updates the AppImage in place from the in-app update banner (`~/.local/share/solocraft-launcher`).

### Uninstall

- **Windows (PowerShell):** `irm https://raw.githubusercontent.com/solomarch/sm-craft/main/uninstall.ps1 | iex`
- **Linux:** `curl -fsSL https://raw.githubusercontent.com/solomarch/sm-craft/main/uninstall.sh | bash`

Your instances, worlds, and accounts are kept by default. Set `SOLOCRAFT_PURGE=1` first to delete all launcher data (`%APPDATA%\SoloCraft` on Windows, `~/.local/share/SoloCraft` on Linux).

---

## Accounts

- **Offline accounts** work out of the box.
- **Microsoft (premium) sign-in** uses the official OAuth device-code flow. Tokens stay locally on your machine and are sent only to Microsoft/Xbox/Minecraft authentication endpoints. *(Public builds require Mojang app ID approval before Microsoft sign-in succeeds.)*

---

## Build from Source

Requires **Node.js 20+**, **Rust (stable)**, and the [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/).

```bash
git clone https://github.com/solomarch/sm-craft.git
cd sm-craft
npm install

npm run tauri dev             # run in development
npm run tauri build           # build installer / AppImage
npm run build                 # typecheck + Vite frontend build
cargo test -p solocraft-core  # run core Rust tests
```

| Path | Description |
| :--- | :--- |
| `core/` | Rust backend library (instances, loaders, Modrinth, CurseForge, Java, auth, updates, storage) |
| `src-tauri/` | Tauri v2 desktop shell and IPC commands |
| `src/` | React + TypeScript frontend |
| `client-mod/` | Fabric in-game HUD mod (`./gradlew build -Pmc=1.21.4`) |

---

## Disclaimer

SM Craft is an independent open-source project and is not affiliated with or endorsed by Mojang AB or Microsoft Corporation. *Minecraft* is a trademark of Mojang Synergies AB.
