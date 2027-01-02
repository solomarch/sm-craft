//! SM Craft Client: the in-game menu/HUD mod built from `client-mod/`.
//! The launcher finds the built jar and drops it into an instance's mods folder.

use crate::events::EventSink;
use crate::models::Instance;
use crate::modrinth;
use crate::paths::Paths;
use anyhow::{anyhow, Context, Result};
use futures::StreamExt;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Minecraft 1.20.x versions that have their own jar.
const OLD_MC: [&str; 7] = ["1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.20.5", "1.20.6"];
/// Name tag of the one jar that works on every 1.21.x version.
const UNIVERSAL: &str = "1.21.x";

fn is_121(mc: &str) -> bool {
    mc == "1.21" || mc.starts_with("1.21.")
}

/// True when the mod can run on this Minecraft version (Fabric only).
pub fn supports(mc: &str) -> bool {
    OLD_MC.contains(&mc) || is_121(mc)
}
const FILE: &str = "smcraft-client.jar";
const LEGACY_FILE: &str = "solocraft-client.jar";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub jar_found: bool,
    pub supported: bool,
    pub installed: bool,
    /// Why it cannot be installed (empty when it can).
    pub reason: String,
}

/// Version number inside `solocraft-client-<tag>-<version>.jar`, as comparable numbers.
fn jar_version(name: &str, tag: &str) -> Vec<u64> {
    let sm_prefix = format!("smcraft-client-{tag}-");
    let legacy_prefix = format!("solocraft-client-{tag}-");
    let rest = name
        .strip_prefix(&sm_prefix)
        .or_else(|| name.strip_prefix(&legacy_prefix))
        .unwrap_or(name);
    let rest = rest.strip_suffix(".jar").unwrap_or(rest);
    let core = rest.split(['-', '+']).next().unwrap_or(rest);
    core.split('.')
        .filter_map(|p| p.parse::<u64>().ok())
        .collect()
}

/// All jars in `dir` built for this Minecraft version (file name `solocraft-client-<mc>-<version>.jar`),
/// with their version and modified time.
fn jars_in(dir: &Path, mc: &str) -> Vec<(Vec<u64>, std::time::SystemTime, PathBuf)> {
    let mut tags = vec![mc.to_string()];
    if is_121(mc) {
        tags.push(UNIVERSAL.to_string());
    }
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if !n.ends_with(".jar") || n.contains("sources") || n.contains("-dev") {
            continue;
        }
        for tag in &tags {
            if n.starts_with(&format!("smcraft-client-{tag}-"))
                || n.starts_with(&format!("solocraft-client-{tag}-"))
            {
                let t = e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                out.push((jar_version(&n, tag), t, e.path()));
            }
        }
    }
    out
}

fn is_workspace_jar(p: &Path) -> bool {
    let mut prev = "";
    for c in p.components() {
        let s = c.as_os_str().to_string_lossy();
        if prev == "client-mod" && (s == "dist" || s == "build") {
            return true;
        }
        prev = if s == "client-mod" { "client-mod" } else { "" };
    }
    false
}

/// Looks for the jar of this Minecraft version in SOLOCRAFT_CLIENT_JAR, <data>/client/ (where the
/// install script puts downloads) and `client-mod/dist` or `build/libs` next to / above the app or the
/// working directory. When several are found the HIGHEST VERSION wins (then local workspace builds,
/// then newest file), so a freshly built jar is never hidden by an older downloaded one.
pub fn find_jar(paths: &Paths, mc: &str) -> Option<PathBuf> {
    find_jar_info(paths, mc).map(|(_, p)| p)
}

const BUNDLED_JAR_121: &[u8] = include_bytes!("../assets/smcraft-client-1.21.x.jar");
const BUNDLED_JAR_121_NAME: &str = "smcraft-client-1.21.x-1.8.16.jar";

fn ensure_bundled_jar(paths: &Paths, mc: &str) {
    if !is_121(mc) {
        return;
    }
    let dir = paths.root.join("client");
    let dst = dir.join(BUNDLED_JAR_121_NAME);
    if !dst.is_file() && std::fs::create_dir_all(&dir).is_ok() {
        let _ = crate::paths::atomic_write(&dst, BUNDLED_JAR_121);
    }
}

fn find_jar_info(paths: &Paths, mc: &str) -> Option<(Vec<u64>, PathBuf)> {
    if let Ok(p) = std::env::var("SMCRAFT_CLIENT_JAR").or_else(|_| std::env::var("SOLOCRAFT_CLIENT_JAR")) {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some((vec![u64::MAX], p));
        }
    }
    ensure_bundled_jar(paths, mc);
    let mut cands = vec![];
    for base in [paths.root.clone(), crate::storage::default_root()] {
        cands.extend(jars_in(&base.join("client"), mc));
    }
    #[cfg(debug_assertions)]
    {
        let mut starts: Vec<PathBuf> = vec![];
        if let Ok(e) = std::env::current_exe() {
            starts.extend(e.parent().map(|p| p.to_path_buf()));
        }
        if let Ok(c) = std::env::current_dir() {
            starts.push(c);
        }
        for s in starts {
            let mut cur: Option<&Path> = Some(&s);
            for _ in 0..8 {
                let Some(d) = cur else { break };
                for sub in [
                    d.join("client-mod").join("dist"),
                    d.join("client-mod").join("build").join("libs"),
                    d.join("client"),
                ] {
                    cands.extend(jars_in(&sub, mc));
                }
                cur = d.parent();
            }
        }
    }
    cands
        .into_iter()
        .max_by(|a, b| a.0.cmp(&b.0).then(is_workspace_jar(&a.2).cmp(&is_workspace_jar(&b.2))).then(a.1.cmp(&b.1)))
        .map(|c| (c.0, c.2))
}

fn remote_sync_cache() -> &'static Mutex<HashMap<String, (Instant, Duration)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, Duration)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn match_asset<'a>(assets: &'a [crate::update::ReleaseAsset], mc: &str) -> Option<(Vec<u64>, &'a crate::update::ReleaseAsset)> {
    let mut tags = vec![mc.to_string()];
    if is_121(mc) {
        tags.push(UNIVERSAL.to_string());
    }
    let mut best: Option<(Vec<u64>, &crate::update::ReleaseAsset)> = None;
    for a in assets {
        if !a.name.ends_with(".jar") || a.name.contains("sources") || a.name.contains("-dev") {
            continue;
        }
        for tag in &tags {
            if a.name.starts_with(&format!("smcraft-client-{tag}-"))
                || a.name.starts_with(&format!("solocraft-client-{tag}-"))
            {
                let ver = jar_version(&a.name, tag);
                let replace = match &best {
                    None => true,
                    Some((cur, _)) => ver > *cur,
                };
                if replace {
                    best = Some((ver, a));
                }
            }
        }
    }
    best
}

pub fn is_installed(paths: &Paths, id: &str) -> bool {
    let t = target(paths, id);
    let leg = paths.game_dir(id).join("mods").join(LEGACY_FILE);
    t.exists()
        || t.with_extension("jar.disabled").exists()
        || leg.exists()
        || leg.with_extension("jar.disabled").exists()
}

fn record_sync_result(key: &str, ok: bool) {
    let ttl = if ok { Duration::from_secs(600) } else { Duration::from_secs(30) };
    if let Ok(mut cache) = remote_sync_cache().lock() {
        cache.insert(key.to_string(), (Instant::now(), ttl));
    }
}

/// Checks GitHub's latest release for a newer `solocraft-client` jar matching `mc` and caches it in `<data>/client/`.
/// Throttled to once per 10 minutes on success (30s backoff on failure) per MC version and returns silently when offline or using `SOLOCRAFT_CLIENT_JAR`.
pub async fn sync_latest(paths: &Paths, mc: &str, force: bool) -> Result<bool> {
    const MAX_CLIENT_JAR_BYTES: usize = 25 * 1024 * 1024;
    if !supports(mc)
        || std::env::var_os("SMCRAFT_CLIENT_JAR").is_some()
        || std::env::var_os("SOLOCRAFT_CLIENT_JAR").is_some()
    {
        return Ok(false);
    }
    let key = if is_121(mc) { UNIVERSAL.to_string() } else { mc.to_string() };
    if !force {
        if let Ok(cache) = remote_sync_cache().lock() {
            if let Some((prev, ttl)) = cache.get(&key) {
                if prev.elapsed() < *ttl {
                    return Ok(false);
                }
            }
        }
    }

    let assets = match crate::update::latest_assets().await {
        Ok(a) => a,
        Err(e) => {
            record_sync_result(&key, false);
            return Err(e);
        }
    };
    let Some((remote_ver, asset)) = match_asset(&assets, mc) else {
        record_sync_result(&key, true);
        return Ok(false);
    };

    if let Some((local_ver, local_path)) = find_jar_info(paths, mc) {
        if is_workspace_jar(&local_path) && local_ver >= remote_ver {
            record_sync_result(&key, true);
            return Ok(false);
        }
        let same_size = asset.size == 0
            || std::fs::metadata(&local_path).map(|m| m.len() == asset.size).unwrap_or(false);
        if local_ver > remote_ver || (local_ver == remote_ver && same_size) {
            record_sync_result(&key, true);
            return Ok(false);
        }
    }

    let Some(safe_name) = crate::paths::safe_filename(&asset.name) else {
        record_sync_result(&key, false);
        return Err(anyhow!("Unsafe client jar filename from release: {}", asset.name));
    };
    if asset.size > MAX_CLIENT_JAR_BYTES as u64 {
        record_sync_result(&key, false);
        return Err(anyhow!("client jar exceeds {} MiB limit", MAX_CLIENT_JAR_BYTES / (1024 * 1024)));
    }
    if !asset.url.to_ascii_lowercase().starts_with("https://") {
        record_sync_result(&key, false);
        return Err(anyhow!("client jar download URL must use HTTPS"));
    }

    let resp = match crate::download::client()
        .get(&asset.url)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .and_then(|r| r.error_for_status())
    {
        Ok(r) => r,
        Err(e) => {
            record_sync_result(&key, false);
            return Err(e.into());
        }
    };

    let mut bytes = Vec::with_capacity(asset.size.min(MAX_CLIENT_JAR_BYTES as u64) as usize);
    let mut stream = resp.bytes_stream();
    while let Some(chunk_res) = stream.next().await {
        let chunk = match chunk_res {
            Ok(c) => c,
            Err(e) => {
                record_sync_result(&key, false);
                return Err(e.into());
            }
        };
        if bytes.len().saturating_add(chunk.len()) > MAX_CLIENT_JAR_BYTES {
            record_sync_result(&key, false);
            return Err(anyhow!("downloaded client jar exceeds {} MiB limit", MAX_CLIENT_JAR_BYTES / (1024 * 1024)));
        }
        bytes.extend_from_slice(&chunk);
    }
    if asset.size > 0 && bytes.len() as u64 != asset.size {
        record_sync_result(&key, false);
        return Err(anyhow!(
            "downloaded client jar size mismatch: expected {} bytes, got {}",
            asset.size,
            bytes.len()
        ));
    }
    if bytes.len() < 4 || &bytes[0..2] != b"PK" {
        record_sync_result(&key, false);
        return Err(anyhow!("downloaded client jar was not a valid zip archive"));
    }

    let client_dir = paths.root.join("client");
    let dest = client_dir.join(&safe_name);
    let write_res = tokio::task::spawn_blocking(move || crate::paths::atomic_write(&dest, &bytes)).await;
    match write_res {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            record_sync_result(&key, false);
            return Err(e.into());
        }
        Err(e) => {
            record_sync_result(&key, false);
            return Err(e.into());
        }
    }
    prune_old_jars_for_tag(&client_dir, &key);
    record_sync_result(&key, true);
    Ok(true)
}

/// Keeps only the highest-version jar for `tag` in `dir`, pruning superseded downloads.
pub fn prune_old_jars_for_tag(dir: &Path, tag: &str) {
    let sm_prefix = format!("smcraft-client-{tag}-");
    let legacy_prefix = format!("solocraft-client-{tag}-");
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut matches: Vec<(Vec<u64>, std::time::SystemTime, PathBuf)> = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.ends_with(".jar")
            || name.contains("sources")
            || name.contains("-dev")
            || (!name.starts_with(&sm_prefix) && !name.starts_with(&legacy_prefix))
        {
            continue;
        }
        let mtime = e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
        matches.push((jar_version(&name, tag), mtime, e.path()));
    }
    if matches.len() <= 1 {
        return;
    }
    matches.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    for (_, _, old_path) in matches.into_iter().skip(1) {
        let _ = std::fs::remove_file(old_path);
    }
}

fn target(paths: &Paths, id: &str) -> PathBuf {
    paths.game_dir(id).join("mods").join(FILE)
}

fn files_equal(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    let ma = std::fs::metadata(a)?;
    let mb = std::fs::metadata(b)?;
    if ma.len() != mb.len() {
        return Ok(false);
    }
    let mut fa = std::fs::File::open(a)?;
    let mut fb = std::fs::File::open(b)?;
    let mut ba = [0u8; 65536];
    let mut bb = [0u8; 65536];
    loop {
        let na = fa.read(&mut ba)?;
        let nb = fb.read(&mut bb)?;
        if na == 0 && nb == 0 {
            return Ok(true);
        }
        if na != nb || ba[..na] != bb[..nb] {
            return Ok(false);
        }
    }
}

/// Before the game starts: when SM Craft Client is installed and a different build of it is found
/// (for example after you rebuilt the mod), copy the newer one in. Returns true when it was updated.
static CLIENTMOD_IO_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

pub(crate) fn io_lock() -> std::sync::MutexGuard<'static, ()> {
    CLIENTMOD_IO_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(|e| e.into_inner())
}

pub fn refresh(paths: &Paths, inst: &Instance) -> bool {
    refresh_with(paths, inst, |mc| find_jar(paths, mc))
}

fn refresh_with(paths: &Paths, inst: &Instance, locate: impl FnOnce(&str) -> Option<PathBuf>) -> bool {
    let _guard = io_lock();
    if inst.loader != "fabric" || !supports(&inst.mc_version) {
        return false;
    }
    let mods_dir = paths.game_dir(&inst.id).join("mods");
    let dest = target(paths, &inst.id);
    let mut legacy_paths = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&mods_dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if (name.starts_with("solocraft-client") || name.starts_with("smcraft-client-"))
                && name.ends_with(".jar")
            {
                legacy_paths.push(e.path());
            }
        }
    }
    if !dest.exists() && legacy_paths.is_empty() {
        return false; // not installed (or switched off): leave it alone
    }
    let Some(jar) = locate(&inst.mc_version) else { return false };
    if dest.exists() && matches!(files_equal(&jar, &dest), Ok(true)) {
        let removed = !legacy_paths.is_empty();
        for p in legacy_paths {
            let _ = std::fs::remove_file(p);
        }
        return removed;
    }
    let tmp = crate::paths::unique_tmp_path(&dest, "tmp");
    if std::fs::copy(&jar, &tmp).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    if std::fs::rename(&tmp, &dest).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    for p in legacy_paths {
        let _ = std::fs::remove_file(p);
    }
    true
}

pub fn status(paths: &Paths, inst: &Instance) -> Status {
    let jar_found = find_jar(paths, &inst.mc_version).is_some();
    let supported = inst.loader == "fabric" && supports(&inst.mc_version);
    let installed = is_installed(paths, &inst.id);
    let reason = if !supported {
        format!("Needs a Fabric instance on Minecraft 1.20 - 1.21.x (this one is {} {}).", inst.loader, inst.mc_version)
    } else {
        String::new()
    };
    Status { jar_found, supported, installed, reason }
}

pub async fn install(paths: &Paths, inst: &Instance, sink: &dyn EventSink) -> Result<()> {
    let st = status(paths, inst);
    if !st.supported {
        return Err(anyhow!("{}", st.reason));
    }
    let sync_err = sync_latest(paths, &inst.mc_version, !st.jar_found).await.err();
    let jar = find_jar(paths, &inst.mc_version).ok_or_else(|| match sync_err {
        Some(e) => anyhow!(
            "No SM Craft Client jar locally for Minecraft {}, and GitHub lookup failed: {}",
            inst.mc_version,
            e
        ),
        None => anyhow!(
            "No SM Craft Client jar found locally or on GitHub Releases for Minecraft {}.",
            inst.mc_version
        ),
    })?;
    // Install Fabric API first so a failure never leaves solocraft-client.jar broken without its dependency.
    modrinth::install_mod(paths, inst, "fabric-api", sink)
        .await
        .context("installing Fabric API (needed by SM Craft Client)")?;
    let dest = target(paths, &inst.id);
    if let Some(p) = dest.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = crate::paths::unique_tmp_path(&dest, "tmp");
    if let Err(e) = std::fs::copy(&jar, &tmp).with_context(|| format!("copying {}", jar.display())) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

pub fn remove(paths: &Paths, id: &str) -> Result<()> {
    let _guard = io_lock();
    let t = target(paths, id);
    let leg = paths.game_dir(id).join("mods").join(LEGACY_FILE);
    for f in [t.clone(), t.with_extension("jar.disabled"), leg.clone(), leg.with_extension("jar.disabled")] {
        if f.exists() {
            std::fs::remove_file(f)?;
        }
    }
    Ok(())
}

fn remove_client_jars_in(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if (n.starts_with("smcraft-client") || n.starts_with("solocraft-client"))
            && (n.ends_with(".jar") || n.ends_with(".jar.part") || n.ends_with(".jar.disabled"))
        {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Removes all cached SM Craft Client jars and every copy installed in instance `mods/` folders under `paths.root`.
pub fn remove_all_client_files(paths: &Paths) {
    remove_client_jars_in(&paths.root.join("client"));
    let base = paths.root.join("instances");
    if let Ok(rd) = std::fs::read_dir(base) {
        for inst in rd.flatten() {
            let mods = inst.path().join(".minecraft").join("mods");
            if mods.is_dir() {
                remove_client_jars_in(&mods);
            }
        }
    }
}

/// Refreshes SM Craft Client in every instance that already has it installed, using cached jars in `<data>/client/`.
pub fn sync_all_installed(paths: &Paths, store: &crate::store::Store) -> usize {
    let mut updated = 0;
    for inst in store.list_instances() {
        if target(paths, &inst.id).exists() && refresh(paths, &inst) {
            updated += 1;
        }
    }
    updated
}

/// Checks GitHub's latest release for SM Craft Client jars matching any installed instances (plus 1.21.x),
/// caches updates into `<data>/client/`, prunes old jars, and refreshes already-installed instance jars.
pub async fn check_and_sync_installed(paths: &Paths, store: &crate::store::Store) -> usize {
    if std::env::var_os("SMCRAFT_CLIENT_JAR").is_some() || std::env::var_os("SOLOCRAFT_CLIENT_JAR").is_some() {
        return sync_all_installed(paths, store);
    }
    let mut mcs: Vec<String> = store
        .list_instances()
        .into_iter()
        .filter(|i| supports(&i.mc_version) && is_installed(paths, &i.id))
        .map(|i| i.mc_version)
        .collect();
    if mcs.is_empty() {
        mcs.push("1.21.4".to_string());
    }
    for mc in mcs {
        let _ = sync_latest(paths, &mc, false).await;
    }
    sync_all_installed(paths, store)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick_jar(dir: &Path, mc: &str) -> Option<PathBuf> {
        jars_in(dir, mc).into_iter().max_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1))).map(|c| c.2)
    }

    #[test]
    fn higher_version_beats_older_download() {
        let d = std::env::temp_dir().join(format!("sc-cm-ver-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // the older one is written last, so it is the newest FILE: the version must still win
        std::fs::write(d.join("smcraft-client-1.21.x-1.2.0.jar"), "x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(d.join("smcraft-client-1.21.x-1.1.0.jar"), "x").unwrap();
        assert!(pick_jar(&d, "1.21.11").unwrap().ends_with("smcraft-client-1.21.x-1.2.0.jar"));
        assert!(jar_version("smcraft-client-1.21.x-1.10.0.jar", "1.21.x") > jar_version("smcraft-client-1.21.x-1.9.0.jar", "1.21.x"));
        prune_old_jars_for_tag(&d, "1.21.x");
        assert!(d.join("smcraft-client-1.21.x-1.2.0.jar").exists());
        assert!(!d.join("smcraft-client-1.21.x-1.1.0.jar").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn picks_jar_for_the_right_version() {
        let d = std::env::temp_dir().join(format!("sc-cm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for n in ["smcraft-client-1.21.4-1.0.0-sources.jar", "smcraft-client-1.21.4-1.0.0.jar", "smcraft-client-1.20.1-1.0.0.jar"] {
            std::fs::write(d.join(n), "x").unwrap();
        }
        assert!(pick_jar(&d, "1.21.4").unwrap().ends_with("smcraft-client-1.21.4-1.0.0.jar"));
        assert!(pick_jar(&d, "1.20.1").unwrap().ends_with("smcraft-client-1.20.1-1.0.0.jar"));
        assert!(pick_jar(&d, "1.20.4").is_none());
        // the universal jar serves every 1.21.x, an exact jar wins when present
        std::fs::write(d.join("smcraft-client-1.21.x-1.0.0.jar"), "x").unwrap();
        assert!(pick_jar(&d, "1.21.11").unwrap().ends_with("smcraft-client-1.21.x-1.0.0.jar"));
        assert!(pick_jar(&d, "1.21.4").is_some());
        assert!(pick_jar(&d, "1.20.6").is_none());
        assert!(supports("1.21.10") && supports("1.20.2") && !supports("1.19.4") && !supports("26.1"));
        assert_eq!(jar_version("smcraft-client-1.21.x-1.5.2-beta.1.jar", "1.21.x"), vec![1, 5, 2]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn matches_remote_release_assets() {
        use crate::update::ReleaseAsset;
        let assets = vec![
            ReleaseAsset { name: "SM.Craft_1.5.1_amd64.AppImage".into(), url: "u1".into(), size: 10 },
            ReleaseAsset { name: "smcraft-client-1.21.x-1.4.1.jar".into(), url: "u2".into(), size: 10 },
            ReleaseAsset { name: "smcraft-client-1.21.x-1.5.1-sources.jar".into(), url: "u3".into(), size: 10 },
            ReleaseAsset { name: "smcraft-client-1.21.x-1.5.1.jar".into(), url: "u4".into(), size: 10 },
            ReleaseAsset { name: "smcraft-client-1.20.1-1.5.1.jar".into(), url: "u5".into(), size: 10 },
        ];
        let (v21, a21) = match_asset(&assets, "1.21.11").unwrap();
        assert_eq!(v21, vec![1, 5, 1]);
        assert_eq!(a21.name, "smcraft-client-1.21.x-1.5.1.jar");
        let (v20, a20) = match_asset(&assets, "1.20.1").unwrap();
        assert_eq!(v20, vec![1, 5, 1]);
        assert_eq!(a20.name, "smcraft-client-1.20.1-1.5.1.jar");
        assert!(match_asset(&assets, "1.20.6").is_none());
    }

    #[test]
    fn removes_all_cached_and_instance_client_jars() {
        let root = std::env::temp_dir().join(format!("sc-cm-rm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths::new(root.clone());
        let client = root.join("client");
        let mods = root.join("instances").join("demo").join(".minecraft").join("mods");
        std::fs::create_dir_all(&client).unwrap();
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(client.join("smcraft-client-1.21.x-1.8.16.jar"), "x").unwrap();
        std::fs::write(client.join("solocraft-client-1.21.x-1.5.1.jar.part"), "x").unwrap();
        std::fs::write(mods.join("smcraft-client.jar"), "x").unwrap();
        std::fs::write(mods.join("solocraft-client.jar"), "x").unwrap();
        std::fs::write(mods.join("solocraft-client-1.21.x-1.8.13.jar"), "x").unwrap();
        std::fs::write(mods.join("sodium-fabric.jar"), "keep").unwrap();
        remove_all_client_files(&paths);
        assert!(!client.join("smcraft-client-1.21.x-1.8.16.jar").exists());
        assert!(!client.join("solocraft-client-1.21.x-1.5.1.jar.part").exists());
        assert!(!mods.join("smcraft-client.jar").exists());
        assert!(!mods.join("solocraft-client.jar").exists());
        assert!(!mods.join("solocraft-client-1.21.x-1.8.13.jar").exists());
        assert!(mods.join("sodium-fabric.jar").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn refresh_preserves_legacy_jar_if_no_replacement_found() {
        let root = std::env::temp_dir().join(format!("sc-cm-keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths::new(root.clone());
        let mods = paths.game_dir("demo").join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        let legacy = mods.join("solocraft-client.jar");
        std::fs::write(&legacy, "legacy").unwrap();
        let inst = Instance { id: "demo".into(), loader: "fabric".into(), mc_version: "1.20.4".into(), ..Default::default() };
        assert!(!refresh_with(&paths, &inst, |_| None));
        assert!(legacy.exists(), "legacy jar must stay intact when no replacement is cached");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn only_fabric_on_supported_versions() {
        let paths = Paths::new(std::env::temp_dir().join("sc-cm-none"));
        let mut i = Instance { loader: "fabric".into(), mc_version: "1.21.4".into(), ..Default::default() };
        assert!(status(&paths, &i).supported);
        i.mc_version = "1.20.1".into();
        assert!(status(&paths, &i).supported);
        i.mc_version = "1.19.2".into();
        assert!(!status(&paths, &i).supported);
        i.loader = "forge".into();
        i.mc_version = "1.21.4".into();
        assert!(!status(&paths, &i).supported);
    }

    #[test]
    fn recognizes_workspace_client_jars() {
        assert!(is_workspace_jar(Path::new("/repo/client-mod/dist/smcraft-client-1.21.x-1.8.16.jar")));
        assert!(is_workspace_jar(Path::new("/repo/client-mod/build/libs/smcraft-client-1.21.x-1.8.16.jar")));
        assert!(!is_workspace_jar(Path::new("/home/user/.local/share/SMCraft/client/smcraft-client-1.21.x-1.8.16.jar")));
    }
}
