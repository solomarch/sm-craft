# Committing & Releasing SM Craft

Follow this checklist for every commit and tagged release so CI builds succeed and secrets stay safe.

---

## 1. Security & Secrets Check
- **Never commit secrets, API keys, or local state:**
  - Do **not** hardcode CurseForge API keys (`$2a$10$...`), Azure tokens, or personal credentials in source or test files.
  - CI injects `SOLOCRAFT_CURSEFORGE_KEY` at compile time from GitHub Actions repository secrets (`Settings → Secrets and variables → Actions`).
  - Keep `ms_secrets.json`, `*.env`, `dist/`, `target/`, `node_modules/`, and `releases/` untracked (already listed in `.gitignore`).
- Quick scan before staging:
  ```bash
  rg -n '\$2a\$10\$[A-Za-z0-9./]{20,}' . --glob '!.git' --glob '!target' --glob '!node_modules'
  ```

## 2. Keep UI & Motion Guidelines Intact
- Follow [AGENTS.md](AGENTS.md):
  - **Zero `backdrop-filter` blurs** and avoid `will-change`, `contain`, `@container`, `filter:`, and `scroll-behavior: smooth` on broad containers.
  - Keep visited tabs mounted (`.tab-on` / `.tab-off`) so switching routes stays instant.

## 3. Run Local Verification After Final Edits
Always build and test **after** your final edit:
```bash
npm run build
cargo test --workspace --offline
```
Both must exit `0` with zero failures.

## 4. Commit Conventions
- Review what you are staging first:
  ```bash
  git status -sb
  git diff --stat
  ```
- Stage intentional files and write a concise, descriptive imperative commit message:
  ```bash
  git add <files>
  git commit -m "Short summary of the change"
  ```
- Keep unrelated cleanup or large temporary artifacts (`*.png`, scratch scripts, local test logs) out of git.

## 5. Versioning & Publishing a Release (`vX.Y.Z`)
When releasing a new version, update the version number identically in all **6** places before committing:
1. `core/Cargo.toml` (`version = "X.Y.Z"`)
2. `src-tauri/Cargo.toml` (`version = "X.Y.Z"`)
3. `src-tauri/tauri.conf.json` (`"version": "X.Y.Z"`)
4. `package.json` (`"version": "X.Y.Z"`)
5. `client-mod/gradle.properties` (`mod_version=X.Y.Z`)
6. `src/App.tsx` (`CLIENT X.Y.Z` pill)

Then run `npm run build` and `cargo test --workspace --offline` (to refresh `Cargo.lock` and verify tests), commit, tag, and push:
```bash
git add -A
git commit -m "SM Craft vX.Y.Z"
git tag vX.Y.Z
git push origin main vX.Y.Z
```

Pushing a `v*` tag triggers [`.github/workflows/release.yml`](.github/workflows/release.yml), which builds and publishes:
- Windows NSIS installer (`--bundles nsis`, with WebView2 bootstrapper & `SOLOCRAFT_CURSEFORGE_KEY`)
- Linux AppImage (`--bundles appimage`, with `SOLOCRAFT_CURSEFORGE_KEY`)
- `client-mod` jars for every supported Minecraft version
