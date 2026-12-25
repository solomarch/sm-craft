# SM Craft

A fast, lightweight desktop launcher for **Minecraft: Java Edition** built with Tauri, Rust, and React.

SM Craft combines multi-instance management, Modrinth & CurseForge mod/modpack browsing, safe Minecraft version switching, one-click FPS optimization, and an optional in-game Fabric HUD in a single app.

> **Early software:** Actively developed on Windows and Linux. Please [open an issue](../../issues) if you run into bugs or packaging problems.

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

Once installed, SM Craft checks GitHub Releases automatically on startup:
- **Windows:** automatically downloads the newest installer and launches it when an update is available.
- **Linux:** updates the AppImage in place from the in-app update bar (`~/.local/share/solocraft-launcher`).

### Uninstall

**Windows (PowerShell):**

```powershell
irm https://raw.githubusercontent.com/solomarch/sm-craft/main/uninstall.ps1 | iex
```

**Linux:**

```bash
curl -fsSL https://raw.githubusercontent.com/solomarch/sm-craft/main/uninstall.sh | bash
```

Instances, worlds, and accounts are preserved by default. Set `SOLOCRAFT_PURGE=1` before running the uninstall script to remove all launcher data (`%APPDATA%\SoloCraft` on Windows, `~/.local/share/SoloCraft` on Linux).

---

## Features

- **Instances & Groups:** Grid and list views, sorting by recent/playtime/name, per-instance Java, memory allocation, JVM arguments, and live console/log inspection.
- **Version & Loader Switching:** Upgrade or downgrade an instance's Minecraft version or mod loader directly from **Edit**. Choose **Convert a copy** (keeps the original untouched) or **Convert original**, preview which mods will auto-migrate, and confirm before incompatible mods are moved to `mods-backup/`.
- **Modrinth & CurseForge:** Search and install mods and modpacks with SHA-verified downloads, automatic dependency resolution, instant fuzzy search, and cross-source installed detection.
- **Import & Scan:** Import `.mrpack`, Modrinth `.zip`, and Prism/MultiMC instance archives, or scan existing Minecraft installations on your PC.
- **FPS Booster:** Hardware-aware presets (`Potato`, `Balanced`, `Performance+`) that install compatible optimization mods (Sodium, Lithium, FerriteCore, ModernFix, ImmediatelyFast, Entity Culling, etc.) and tune JVM/game settings with one-click undo.
- **Java & Storage Management:** Auto-detects installed Java runtimes or downloads the required version per Minecraft release; move all launcher data cleanly to another drive from **Settings → Storage**.
- **Local Server Hosting:** Spin up per-instance Vanilla or Fabric servers with port, authentication, and addon management.
- **SM Craft Client (In-Game HUD):** Optional Fabric mod (Minecraft `1.20` – `1.21.x`) opened with **Right Shift** featuring FPS, CPS, keystrokes, coordinates, ping, armor, potion effects, Toggle Sprint, Fullbright, draggable HUD layout, and a visual Keybind Manager with conflict detection.

---

## Accounts

- **Offline accounts** work immediately.
- **Microsoft (premium) sign-in** uses the official OAuth device-code flow. Tokens are stored locally on your machine and sent only to Microsoft/Xbox/Minecraft authentication endpoints. Note: Mojang requires app ID approval (`MS_CLIENT_ID`) before Microsoft sign-in succeeds on public builds.

---

## Building from Source

### Prerequisites

- **Node.js** 20+
- **Rust** (stable toolchain)
- [Tauri v2 system prerequisites](https://v2.tauri.app/start/prerequisites/)

### Commands

```bash
git clone https://github.com/solomarch/sm-craft.git
cd sm-craft
npm install

npm run tauri dev            # run desktop app in development
npm run tauri build          # build release installer / AppImage
npm run build                # typecheck + Vite frontend build
cargo test -p solocraft-core # run core Rust tests
```

### Repository Structure

| Path | Purpose |
| :--- | :--- |
| `core/` | Pure Rust backend library (instances, loaders, Modrinth, CurseForge, Java, auth, updates, storage) |
| `src-tauri/` | Tauri v2 desktop shell and IPC commands |
| `src/` | React + TypeScript UI |
| `client-mod/` | Fabric in-game HUD mod (`./gradlew build -Pmc=1.21.4`) |
| `.github/workflows/` | CI checks and cross-platform release packaging (Linux AppImage + Windows NSIS) |

---

## Releasing a New Version (Maintainers)

1. Update the version string consistently in:
   - `package.json`
   - `core/Cargo.toml`
   - `src-tauri/Cargo.toml`
   - `src-tauri/tauri.conf.json`
   - `ui/Cargo.toml`
   - `src/App.tsx` (`CLIENT <version>` pill)
2. Commit, tag, and push:
   ```bash
   git tag v1.7.6
   git push origin main v1.7.6
   ```
3. GitHub Actions (`.github/workflows/release.yml`) builds and attaches the Linux AppImage, Windows NSIS installer, and Fabric client mod jars to the release.
4. *(Optional)* Set repository variable `MS_CLIENT_ID` and secret `SOLOCRAFT_CURSEFORGE_KEY` in **Settings → Secrets and variables → Actions** for official release builds.

---

## Disclaimer

SM Craft is an independent open-source project and is not affiliated with or endorsed by Mojang AB or Microsoft Corporation. *Minecraft* is a trademark of Mojang Synergies AB.
