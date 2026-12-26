//! "Scan this PC": finds instances that other launchers already made and imports them as copies.
//! Everything here only READS the other launcher's folders; the import copies files.

use crate::events::{emit_progress, EventSink};
use crate::models::Instance;
use crate::store::Store;
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Found {
    /// Stable id: launcher + folder (used to spot "already imported").
    pub key: String,
    pub launcher: String,
    pub name: String,
    pub game_dir: String,
    pub mc_version: String,
    pub loader: String,
    pub loader_version: String,
    pub mods: u32,
    pub worlds: u32,
    pub has_options: bool,
    pub has_servers: bool,
    pub has_packs: bool,
    pub already: bool,
    /// Shown when the instance cannot be imported (for example the version is unknown).
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportOpts {
    pub mods: bool,
    pub settings: bool,
    pub servers: bool,
    pub packs: bool,
    pub worlds: bool,
    pub screenshots: bool,
}

impl Default for ImportOpts {
    fn default() -> Self {
        ImportOpts { mods: true, settings: true, servers: true, packs: true, worlds: true, screenshots: false }
    }
}

// ---------- small helpers ----------

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|p| !p.as_os_str().is_empty())
}

fn count_mods(game: &Path) -> u32 {
    std::fs::read_dir(game.join("mods"))
        .map(|rd| rd.flatten().filter(|e| e.file_name().to_string_lossy().to_lowercase().ends_with(".jar")).count() as u32)
        .unwrap_or(0)
}

fn count_worlds(game: &Path) -> u32 {
    std::fs::read_dir(game.join("saves"))
        .map(|rd| rd.flatten().filter(|e| e.path().join("level.dat").is_file()).count() as u32)
        .unwrap_or(0)
}

fn fill(f: &mut Found, game: &Path) {
    f.game_dir = game.to_string_lossy().to_string();
    f.mods = count_mods(game);
    f.worlds = count_worlds(game);
    f.has_options = game.join("options.txt").is_file();
    f.has_servers = game.join("servers.dat").is_file();
    f.has_packs = game.join("resourcepacks").is_dir() || game.join("shaderpacks").is_dir();
    f.key = format!("{}|{}|{}", f.launcher, f.game_dir, f.name);
}

fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}

fn subdirs(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
    v.sort();
    v
}

fn dir_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

fn is_mc_version(s: &str) -> bool {
    !s.is_empty() && s.split('.').count() >= 2 && s.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// "21.1.5" (NeoForge) -> "1.21.1"; "20.4.80" -> "1.20.4"; "21.0.3" -> "1.21".
fn neoforge_mc(v: &str) -> Option<String> {
    let mut it = v.split('.');
    let major: u32 = it.next()?.parse().ok()?;
    let minor: u32 = it.next()?.parse().ok()?;
    Some(if minor == 0 { format!("1.{major}") } else { format!("1.{major}.{minor}") })
}

/// Splits a version folder name used by the official launcher into (minecraft, loader, loader version).
pub fn parse_version_id(id: &str) -> Option<(String, String, String)> {
    if is_mc_version(id) {
        return Some((id.to_string(), "vanilla".into(), String::new()));
    }
    for (prefix, loader) in [("fabric-loader-", "fabric"), ("quilt-loader-", "quilt")] {
        if let Some(rest) = id.strip_prefix(prefix) {
            let (lv, mc) = rest.rsplit_once('-')?;
            if is_mc_version(mc) {
                return Some((mc.to_string(), loader.into(), lv.to_string()));
            }
        }
    }
    if let Some(rest) = id.strip_prefix("neoforge-") {
        return Some((neoforge_mc(rest)?, "neoforge".into(), rest.to_string()));
    }
    if let Some((mc, rest)) = id.split_once("-forge") {
        if is_mc_version(mc) {
            let clean = rest.trim_start_matches('-');
            let lv = clean.strip_prefix(&format!("{mc}-")).unwrap_or(clean);
            return Some((mc.to_string(), "forge".into(), lv.to_string()));
        }
    }
    None
}

fn infer_from_mods(game: &Path) -> Option<(String, String, String)> {
    let mut loader = String::new();
    let mut mc = String::new();
    if game.join(".fabric").is_dir() {
        loader = "fabric".into();
    } else if game.join(".quilt").is_dir() {
        loader = "quilt".into();
    }
    let mods_dir = game.join("mods");
    let Ok(rd) = std::fs::read_dir(&mods_dir) else { return None };
    let mut checked = 0usize;
    for e in rd.flatten() {
        let p = e.path();
        if !p.extension().map(|s| s.eq_ignore_ascii_case("jar")).unwrap_or(false) {
            continue;
        }
        checked += 1;
        if checked > 25 {
            break;
        }
        let Ok(f) = std::fs::File::open(&p) else { continue };
        let Ok(mut zip) = zip::ZipArchive::new(f) else { continue };
        let fabric_json = {
            if let Ok(entry) = zip.by_name("fabric.mod.json") {
                const MAX_MOD_JSON: u64 = 1024 * 1024;
                let mut s = String::new();
                if std::io::Read::read_to_string(&mut std::io::Read::take(entry, MAX_MOD_JSON + 1), &mut s).is_ok()
                    && s.len() as u64 <= MAX_MOD_JSON
                {
                    Some(s)
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some(s) = fabric_json {
            if loader.is_empty() {
                loader = "fabric".into();
            }
            if let Ok(j) = serde_json::from_str::<Value>(&s) {
                if let Some(v) = j.pointer("/depends/minecraft").and_then(|v| v.as_str()) {
                    let clean = v.trim_start_matches(|c: char| !c.is_ascii_digit());
                    let cand = clean.split(|c: char| c != '.' && !c.is_ascii_digit()).next().unwrap_or("");
                    if is_mc_version(cand) && cand.len() > mc.len() {
                        mc = cand.to_string();
                    }
                }
            }
        } else if zip.file_names().any(|n| n == "quilt.mod.json") {
            if loader.is_empty() {
                loader = "quilt".into();
            }
        } else if zip.file_names().any(|n| n == "META-INF/neoforge.mods.toml") {
            if loader.is_empty() {
                loader = "neoforge".into();
            }
        } else if loader.is_empty() && zip.file_names().any(|n| n == "META-INF/mods.toml") {
            loader = "forge".into();
        }
        if !mc.is_empty() && !loader.is_empty() {
            break;
        }
    }
    if mc.is_empty() {
        None
    } else {
        Some((mc, if loader.is_empty() { "vanilla".into() } else { loader }, String::new()))
    }
}

fn infer_from_logs(game: &Path) -> Option<(String, String, String)> {
    use std::io::{BufRead, BufReader, Read};
    const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
    let file = std::fs::File::open(game.join("logs/latest.log")).ok()?;
    let reader = BufReader::new(file.take(MAX_LOG_BYTES));
    for line_res in reader.lines().take(500) {
        let Ok(l) = line_res else { break };
        if let Some(i) = l.find("Loading Minecraft ") {
            let rest = &l[i + "Loading Minecraft ".len()..];
            let mut w = rest.split_whitespace();
            let mc = w.next().unwrap_or("").to_string();
            if is_mc_version(&mc) {
                if rest.contains("Fabric Loader") {
                    let lv = rest.split("Fabric Loader").nth(1).and_then(|s| s.split_whitespace().next()).unwrap_or("").to_string();
                    return Some((mc, "fabric".into(), lv));
                } else if rest.contains("Quilt Loader") {
                    let lv = rest.split("Quilt Loader").nth(1).and_then(|s| s.split_whitespace().next()).unwrap_or("").to_string();
                    return Some((mc, "quilt".into(), lv));
                }
                return Some((mc, "vanilla".into(), String::new()));
            }
        } else if l.contains("MinecraftForge v") || l.contains("Forge Mod Loader version") {
            for tok in l.split(|c: char| c.is_whitespace() || c == ',' || c == ')') {
                if is_mc_version(tok) {
                    return Some((tok.to_string(), "forge".into(), String::new()));
                }
            }
        } else if l.contains("NeoForge") {
            for tok in l.split(|c: char| c.is_whitespace() || c == ',') {
                if is_mc_version(tok) {
                    return Some((tok.to_string(), "neoforge".into(), String::new()));
                }
            }
        }
    }
    None
}

// ---------- detectors ----------

fn official(out: &mut Vec<Found>) {
    let mut roots = vec![];
    if let Some(a) = env_path("APPDATA") {
        roots.push(a.join(".minecraft"));
    }
    if let Some(h) = dirs::home_dir() {
        roots.push(h.join(".minecraft"));
        roots.push(h.join(".var/app/com.mojang.Minecraft/data/.minecraft"));
        roots.push(h.join("Library/Application Support/minecraft"));
    }
    if let Some(d) = dirs::data_dir() {
        roots.push(d.join(".minecraft"));
    }
    roots.dedup();
    for root in roots.into_iter().filter(|r| r.is_dir()) {
        let versions = root.join("versions");
        let mut ids: Vec<String> = subdirs(&versions).iter().map(|p| dir_name(p)).collect();
        ids.sort();
        let latest_release = ids.iter().filter(|i| is_mc_version(i)).max_by_key(|i| i.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>()).cloned();
        let mut seen = std::collections::HashSet::new();
        for (pfile, label) in [
            ("launcher_profiles.json", "Official Minecraft Launcher"),
            ("launcher_profiles_microsoft_store.json", "Official Minecraft Launcher"),
            ("TlauncherProfiles.json", "TLauncher"),
        ] {
            if let Some(profiles) = read_json(&root.join(pfile)).and_then(|j| j.get("profiles").cloned()) {
                if let Some(map) = profiles.as_object() {
                    for (_, p) in map {
                        let ty = p.get("type").and_then(|v| v.as_str()).unwrap_or("");
                        if ty == "latest-snapshot" {
                            continue;
                        }
                        let mut vid = p.get("lastVersionId").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        if vid.is_empty() || vid == "latest-release" {
                            vid = latest_release.clone().unwrap_or_default();
                        }
                        let Some((mc, loader, lv)) = parse_version_id(&vid) else { continue };
                        let pname = p.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                        let name = if pname.is_empty() { if ty == "latest-release" { "Latest release".to_string() } else { vid.clone() } } else { pname };
                        let game = p.get("gameDir").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or_else(|| root.clone());
                        if !seen.insert((vid.clone(), game.clone())) {
                            continue;
                        }
                        let mut f = Found { launcher: label.into(), name, mc_version: mc, loader, loader_version: lv, ..Default::default() };
                        fill(&mut f, &game);
                        out.push(f);
                    }
                }
            }
        }
    }
}

fn cfg_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| l.strip_prefix(&format!("{key}="))).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn prism_family(out: &mut Vec<Found>) {
    // (launcher name, data folders)
    let mut homes: Vec<(&str, PathBuf)> = vec![];
    if let Some(a) = env_path("APPDATA") {
        homes.push(("Prism Launcher", a.join("PrismLauncher")));
        homes.push(("PolyMC", a.join("PolyMC")));
        homes.push(("MultiMC", a.join("MultiMC")));
        homes.push(("PollyMC", a.join("PollyMC")));
        homes.push(("ElyPrismLauncher", a.join("ElyPrismLauncher")));
    }
    if let Some(d) = dirs::data_dir() {
        homes.push(("Prism Launcher", d.join("PrismLauncher")));
        homes.push(("PolyMC", d.join("polymc")));
        homes.push(("MultiMC", d.join("multimc")));
        homes.push(("PollyMC", d.join("PollyMC")));
        homes.push(("ElyPrismLauncher", d.join("ElyPrismLauncher")));
    }
    if let Some(h) = dirs::home_dir() {
        homes.push(("Prism Launcher", h.join(".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher")));
        homes.push(("PolyMC", h.join(".var/app/org.polymc.PolyMC/data/polymc")));
        homes.push(("MultiMC", h.join("MultiMC")));
        homes.push(("Prism Launcher", h.join("PrismLauncher")));
    }
    let mut seen = std::collections::HashSet::new();
    for (launcher, home) in homes {
        if !home.is_dir() || !seen.insert(home.clone()) {
            continue;
        }
        let mut inst_dir = home.join("instances");
        for cfg in ["prismlauncher.cfg", "polymc.cfg", "multimc.cfg"] {
            if let Ok(t) = std::fs::read_to_string(home.join(cfg)) {
                if let Some(d) = cfg_value(&t, "InstanceDir") {
                    let p = PathBuf::from(&d);
                    inst_dir = if p.is_absolute() { p } else { home.join(p) };
                }
            }
        }
        for dir in subdirs(&inst_dir) {
            let Some(pack) = read_json(&dir.join("mmc-pack.json")) else { continue };
            let comps = pack.get("components").and_then(|c| c.as_array()).cloned().unwrap_or_default();
            let ver = |uid: &str| comps.iter().find(|c| c.get("uid").and_then(|u| u.as_str()) == Some(uid)).and_then(|c| c.get("version").and_then(|v| v.as_str())).map(|s| s.to_string());
            let Some(mc) = ver("net.minecraft") else { continue };
            let (loader, lv) = if let Some(v) = ver("net.fabricmc.fabric-loader") {
                ("fabric", v)
            } else if let Some(v) = ver("org.quiltmc.quilt-loader") {
                ("quilt", v)
            } else if let Some(v) = ver("net.neoforged") {
                ("neoforge", v)
            } else if let Some(v) = ver("net.minecraftforge") {
                ("forge", v)
            } else {
                ("vanilla", String::new())
            };
            let name = std::fs::read_to_string(dir.join("instance.cfg")).ok().and_then(|t| cfg_value(&t, "name")).unwrap_or_else(|| dir_name(&dir));
            let game = [dir.join("minecraft"), dir.join(".minecraft")].into_iter().find(|p| p.is_dir()).unwrap_or_else(|| dir.join("minecraft"));
            let mut f = Found { launcher: launcher.into(), name, mc_version: mc, loader: loader.into(), loader_version: lv, ..Default::default() };
            fill(&mut f, &game);
            out.push(f);
        }
    }
}

fn curseforge(out: &mut Vec<Found>) {
    let mut roots = vec![];
    if let Some(h) = dirs::home_dir() {
        roots.push(h.join("curseforge/minecraft/Instances"));
        roots.push(h.join("Documents/curseforge/minecraft/Instances"));
    }
    if let Some(d) = dirs::document_dir() {
        roots.push(d.join("curseforge/minecraft/Instances"));
    }
    if let Some(a) = env_path("APPDATA") {
        roots.push(a.join("CurseForge/minecraft/Instances"));
    }
    if let Some(a) = env_path("LOCALAPPDATA") {
        roots.push(a.join("CurseForge/minecraft/Instances"));
    }
    roots.dedup();
    for root in roots {
        for dir in subdirs(&root) {
            let Some(j) = read_json(&dir.join("minecraftinstance.json")) else { continue };
            let mc = j.get("gameVersion").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if mc.is_empty() {
                continue;
            }
            let base = j.get("baseModLoader").and_then(|b| b.get("name")).and_then(|n| n.as_str()).unwrap_or("").to_lowercase();
            let mut parts = base.split('-');
            let (loader, lv) = match parts.next().unwrap_or("") {
                "fabric" => ("fabric", parts.next().unwrap_or("").to_string()),
                "quilt" => ("quilt", parts.next().unwrap_or("").to_string()),
                "neoforge" => ("neoforge", parts.next().unwrap_or("").to_string()),
                "forge" => ("forge", parts.next().unwrap_or("").to_string()),
                _ => ("vanilla", String::new()),
            };
            let name = j.get("name").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| dir_name(&dir));
            let mut f = Found { launcher: "CurseForge app".into(), name, mc_version: mc, loader: loader.into(), loader_version: lv, ..Default::default() };
            fill(&mut f, &dir);
            out.push(f);
        }
    }
}

/// Modrinth App keeps its profile list in a database, so the version is read from profile metadata, logs, or mod jars.
fn modrinth_app(out: &mut Vec<Found>) {
    let mut roots = vec![];
    if let Some(a) = env_path("APPDATA") {
        roots.push(a.join("ModrinthApp/profiles"));
    }
    if let Some(a) = env_path("LOCALAPPDATA") {
        roots.push(a.join("ModrinthApp/profiles"));
    }
    if let Some(d) = dirs::data_dir() {
        roots.push(d.join("ModrinthApp/profiles"));
    }
    if let Some(c) = dirs::config_dir() {
        roots.push(c.join("ModrinthApp/profiles"));
    }
    if let Some(h) = dirs::home_dir() {
        roots.push(h.join(".var/app/com.modrinth.ModrinthApp/data/ModrinthApp/profiles"));
        roots.push(h.join(".var/app/com.modrinth.ModrinthApp/config/ModrinthApp/profiles"));
    }
    roots.dedup();
    let mut seen = std::collections::HashSet::new();
    for root in roots {
        for dir in subdirs(&root) {
            if !seen.insert(dir.clone()) {
                continue;
            }
            let name = dir_name(&dir);
            let mut f = Found { launcher: "Modrinth App".into(), name, loader: "vanilla".into(), ..Default::default() };
            let mut done = false;
            if let Some(j) = read_json(&dir.join("profile.json")).or_else(|| read_json(&dir.join("metadata.json"))) {
                let m = j.get("metadata").unwrap_or(&j);
                if let Some(v) = m.get("game_version").and_then(|v| v.as_str()) {
                    f.mc_version = v.to_string();
                    f.loader = m.get("loader").and_then(|v| v.as_str()).unwrap_or("vanilla").to_lowercase();
                    f.loader_version = m.get("loader_version").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    done = true;
                }
            }
            if !done {
                if let Some((mc, loader, lv)) = infer_from_logs(&dir).or_else(|| infer_from_mods(&dir)) {
                    f.mc_version = mc;
                    f.loader = loader;
                    f.loader_version = lv;
                    done = true;
                }
            }
            fill(&mut f, &dir);
            if !done {
                f.mc_version.clear();
                f.note = "Version unknown: launch once in Modrinth App (or add a mod), then scan again.".into();
            }
            out.push(f);
        }
    }
}

fn atlauncher(out: &mut Vec<Found>) {
    let mut roots = vec![];
    if let Some(a) = env_path("APPDATA") {
        roots.push(a.join("ATLauncher/instances"));
    }
    if let Some(d) = dirs::data_dir() {
        roots.push(d.join("ATLauncher/instances"));
    }
    if let Some(h) = dirs::home_dir() {
        roots.push(h.join("ATLauncher/instances"));
    }
    roots.dedup();
    for root in roots {
        for dir in subdirs(&root) {
            let Some(j) = read_json(&dir.join("instance.json")) else { continue };
            let l = j.get("launcher").unwrap_or(&j);
            let mc = l.get("minecraft").or_else(|| j.get("id")).and_then(|v| v.as_str()).unwrap_or("").to_string();
            if !is_mc_version(&mc) {
                continue;
            }
            let name = l.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            let lv_obj = l.get("loaderVersion");
            let ltype = lv_obj.and_then(|o| o.get("type")).and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
            let lv = lv_obj.and_then(|o| o.get("version")).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let loader = match ltype.as_str() {
                "fabric" | "quilt" | "neoforge" | "forge" => ltype,
                _ => "vanilla".into(),
            };
            let mut f = Found { launcher: "ATLauncher".into(), name: if name.is_empty() { dir_name(&dir) } else { name }, mc_version: mc, loader, loader_version: lv, ..Default::default() };
            fill(&mut f, &dir);
            out.push(f);
        }
    }
}

fn gdlauncher_ftb_technic(out: &mut Vec<Found>) {
    // GDLauncher / GDLauncher Carbon
    let mut gd_roots = vec![];
    if let Some(a) = env_path("APPDATA") {
        gd_roots.push(a.join("gdlauncher_next/instances"));
        gd_roots.push(a.join("gdlauncher_carbon/instances"));
    }
    if let Some(c) = dirs::config_dir() {
        gd_roots.push(c.join("gdlauncher_next/instances"));
    }
    if let Some(d) = dirs::data_dir() {
        gd_roots.push(d.join("gdlauncher_carbon/instances"));
    }
    gd_roots.dedup();
    for root in gd_roots {
        for dir in subdirs(&root) {
            let Some(j) = read_json(&dir.join("config.json")) else { continue };
            let l = j.get("loader").unwrap_or(&j);
            let mc = l.get("mcVersion").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if !is_mc_version(&mc) {
                continue;
            }
            let raw_l = l.get("loaderType").and_then(|v| v.as_str()).unwrap_or("vanilla").to_lowercase();
            let loader = if matches!(raw_l.as_str(), "fabric" | "quilt" | "neoforge" | "forge") { raw_l } else { "vanilla".into() };
            let lv = l.get("loaderVersion").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let mut f = Found { launcher: "GDLauncher".into(), name: dir_name(&dir), mc_version: mc, loader, loader_version: lv, ..Default::default() };
            fill(&mut f, &dir);
            out.push(f);
        }
    }

    // FTB App
    let mut ftb_roots = vec![];
    if let Some(a) = env_path("LOCALAPPDATA") {
        ftb_roots.push(a.join(".ftba/instances"));
    }
    if let Some(d) = dirs::data_dir() {
        ftb_roots.push(d.join(".ftba/instances"));
    }
    if let Some(h) = dirs::home_dir() {
        ftb_roots.push(h.join(".ftba/instances"));
    }
    ftb_roots.dedup();
    for root in ftb_roots {
        for dir in subdirs(&root) {
            let Some(j) = read_json(&dir.join("instance.json")) else { continue };
            let mc = j.get("mcVersion").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if !is_mc_version(&mc) {
                continue;
            }
            let name = j.get("name").and_then(|v| v.as_str()).map(str::to_string).unwrap_or_else(|| dir_name(&dir));
            let ml = j.get("modLoader").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
            let (loader, lv) = infer_from_logs(&dir).or_else(|| infer_from_mods(&dir)).map(|(_, l, v)| (l, v)).unwrap_or_else(|| {
                if ml.contains("fabric") { ("fabric".into(), String::new()) }
                else if ml.contains("neoforge") { ("neoforge".into(), String::new()) }
                else if ml.contains("forge") { ("forge".into(), String::new()) }
                else { ("vanilla".into(), String::new()) }
            });
            let mut f = Found { launcher: "FTB App".into(), name, mc_version: mc, loader, loader_version: lv, ..Default::default() };
            fill(&mut f, &dir);
            out.push(f);
        }
    }

    // Technic Launcher
    let mut tech_roots = vec![];
    if let Some(a) = env_path("APPDATA") {
        tech_roots.push(a.join(".technic/modpacks"));
    }
    if let Some(h) = dirs::home_dir() {
        tech_roots.push(h.join(".technic/modpacks"));
    }
    tech_roots.dedup();
    for root in tech_roots {
        for dir in subdirs(&root) {
            let ver = read_json(&dir.join("bin/version.json"))
                .and_then(|j| j.get("inheritsFrom").or_else(|| j.get("id")).and_then(|v| v.as_str()).map(str::to_string));
            let (mc, loader, lv) = ver
                .as_deref()
                .and_then(parse_version_id)
                .or_else(|| infer_from_logs(&dir))
                .or_else(|| infer_from_mods(&dir))
                .unwrap_or_default();
            if mc.is_empty() {
                continue;
            }
            let mut f = Found { launcher: "Technic Launcher".into(), name: dir_name(&dir), mc_version: mc, loader, loader_version: lv, ..Default::default() };
            fill(&mut f, &dir);
            out.push(f);
        }
    }
}

fn note_matches_key(notes: &str, key: &str) -> bool {
    if key.is_empty() {
        return false;
    }
    for line in notes.lines() {
        let trimmed = line.trim();
        if trimmed == key {
            return true;
        }
        if let Some(after) = trimmed.strip_prefix("Imported from ") {
            if let Some((_, rest)) = after.split_once(": ") {
                if rest == key {
                    return true;
                }
                if let Some(without_tail) = rest.strip_suffix(" files could not be copied, they may have been in use)") {
                    if let Some((k, count)) = without_tail.rsplit_once(" (") {
                        if k == key && !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit()) {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

/// Looks in the known folders of other launchers (a few seconds at most; no full disk search).
pub fn scan(store: &Store) -> Vec<Found> {
    let mut out = vec![];
    official(&mut out);
    prism_family(&mut out);
    curseforge(&mut out);
    modrinth_app(&mut out);
    atlauncher(&mut out);
    gdlauncher_ftb_technic(&mut out);
    let mine = store.paths.instances();
    // do not offer SM Craft's own folders, and mark what was imported before
    out.retain(|f| !Path::new(&f.game_dir).starts_with(&mine));
    let existing = store.list_instances();
    for f in &mut out {
        f.already = existing.iter().any(|i| note_matches_key(&i.notes, &f.key));
    }
    out
}

// ---------- import ----------

fn copy_dir(src: &Path, dst: &Path, skipped: &mut u32) {
    if std::fs::create_dir_all(dst).is_err() {
        *skipped += 1;
        return;
    }
    let Ok(rd) = std::fs::read_dir(src) else { return };
    for e in rd.flatten() {
        let from = e.path();
        let to = dst.join(e.file_name());
        let ty = match e.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        if ty.is_symlink() {
            continue;
        }
        if ty.is_dir() {
            copy_dir(&from, &to, skipped);
        } else if std::fs::copy(&from, &to).is_err() {
            *skipped += 1; // locked or unreadable: leave it out rather than stop
        }
    }
}

fn canonicalize_best_effort(path: &Path) -> PathBuf {
    if let Ok(c) = std::fs::canonicalize(path) {
        return c;
    }
    let mut missing = Vec::new();
    let mut cur = path;
    loop {
        if let Ok(c) = std::fs::canonicalize(cur) {
            let mut out = c;
            for part in missing.into_iter().rev() {
                out.push(part);
            }
            return out;
        }
        let Some(name) = cur.file_name() else {
            return path.to_path_buf();
        };
        missing.push(name.to_os_string());
        let Some(parent) = cur.parent() else {
            return path.to_path_buf();
        };
        cur = parent;
    }
}

fn copy_item(src_game: &Path, dst_game: &Path, rel: &str, skipped: &mut u32) {
    let from = src_game.join(rel);
    let to = dst_game.join(rel);
    let Ok(meta) = std::fs::symlink_metadata(&from) else {
        return;
    };
    if meta.file_type().is_symlink() {
        return;
    }
    if meta.is_dir() {
        copy_dir(&from, &to, skipped);
    } else if meta.is_file() {
        if let Some(p) = to.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        if std::fs::copy(&from, &to).is_err() {
            *skipped += 1;
        }
    }
}

/// Creates a SM Craft instance from what another launcher has and copies the chosen parts.
pub fn import_found(store: &Store, f: &Found, o: &ImportOpts, sink: &dyn EventSink, task: &str) -> Result<Instance> {
    if f.mc_version.is_empty() {
        return Err(anyhow!("{}", if f.note.is_empty() { "This instance has no Minecraft version" } else { &f.note }));
    }
    let src = PathBuf::from(&f.game_dir);
    if !src.is_dir() {
        return Err(anyhow!("The folder {} no longer exists", src.display()));
    }
    let src_canon = canonicalize_best_effort(&src);
    let instances_canon = canonicalize_best_effort(&store.paths.instances());
    if instances_canon.starts_with(&src_canon) || src_canon.starts_with(&instances_canon) {
        return Err(anyhow!("The SM Craft folder overlaps the source folder"));
    }

    let mut settings = store.load_settings();
    if !settings.groups.iter().any(|g| g == "Imported") {
        settings.groups.push("Imported".into());
        store.save_settings(&settings)?;
    }
    let mut inst = store.create_instance(&f.name, &f.mc_version, "Imported")?;
    inst.loader = f.loader.clone();
    inst.loader_version = f.loader_version.clone();
    inst.notes = format!("Imported from {}: {}", f.launcher, f.key);
    if let Err(e) = store.save_instance(&inst) {
        let _ = store.delete_instance(&inst.id);
        return Err(e);
    }

    let dst = store.paths.game_dir(&inst.id);
    let dst_canon = canonicalize_best_effort(&dst);
    if dst_canon.starts_with(&src_canon) {
        let _ = store.delete_instance(&inst.id);
        return Err(anyhow!("The SM Craft folder is inside the source folder"));
    }
    if let Err(e) = std::fs::create_dir_all(&dst) {
        let _ = store.delete_instance(&inst.id);
        return Err(e.into());
    }
    let mut items: Vec<&str> = vec![];
    if o.mods {
        items.extend(["mods", "config"]);
    }
    if o.settings {
        items.extend(["options.txt", "optionsof.txt", "optionsshaders.txt"]);
    }
    if o.servers {
        items.push("servers.dat");
    }
    if o.packs {
        items.extend(["resourcepacks", "shaderpacks"]);
    }
    if o.worlds {
        items.push("saves");
    }
    if o.screenshots {
        items.push("screenshots");
    }
    let mut skipped = 0u32;
    let total = items.len() as u64;
    for (i, rel) in items.iter().enumerate() {
        emit_progress(sink, task, &format!("Copying {rel}"), i as u64, total);
        copy_item(&src, &dst, rel, &mut skipped);
    }
    emit_progress(sink, task, "Done", total, total);
    if skipped > 0 {
        inst.notes.push_str(&format!(" ({skipped} files could not be copied, they may have been in use)"));
        store.save_instance(&inst)?;
    }
    Ok(inst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_ids() {
        assert_eq!(parse_version_id("1.21.11"), Some(("1.21.11".into(), "vanilla".into(), "".into())));
        assert_eq!(parse_version_id("fabric-loader-0.20.1-1.21.11"), Some(("1.21.11".into(), "fabric".into(), "0.20.1".into())));
        assert_eq!(parse_version_id("quilt-loader-0.26.0-1.21.1"), Some(("1.21.1".into(), "quilt".into(), "0.26.0".into())));
        assert_eq!(parse_version_id("1.20.1-forge-47.2.0"), Some(("1.20.1".into(), "forge".into(), "47.2.0".into())));
        assert_eq!(parse_version_id("neoforge-21.1.5"), Some(("1.21.1".into(), "neoforge".into(), "21.1.5".into())));
        assert_eq!(parse_version_id("neoforge-21.0.3"), Some(("1.21".into(), "neoforge".into(), "21.0.3".into())));
        assert_eq!(parse_version_id("OptiFine_1.8"), None);
        assert_eq!(parse_version_id("24w10a"), None);
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sc-scan-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn import_copies_only_what_was_chosen() {
        let src = tmp("src");
        std::fs::create_dir_all(src.join("mods")).unwrap();
        std::fs::create_dir_all(src.join("saves/World1")).unwrap();
        std::fs::write(src.join("mods/a.jar"), "x").unwrap();
        std::fs::write(src.join("options.txt"), "key_key.attack:key.mouse.left\n").unwrap();
        std::fs::write(src.join("saves/World1/level.dat"), "x").unwrap();
        std::fs::write(src.join("servers.dat"), "x").unwrap();
        let store = Store::new(crate::paths::Paths::new(tmp("root")));
        store.paths.ensure_base().unwrap();
        let mut f = Found { launcher: "Test".into(), name: "My Pack".into(), mc_version: "1.21.4".into(), loader: "fabric".into(), loader_version: "0.16.0".into(), ..Default::default() };
        fill(&mut f, &src);
        assert_eq!((f.mods, f.worlds, f.has_options, f.has_servers), (1, 1, true, true));
        struct Null;
        impl EventSink for Null {
            fn log(&self, _: crate::models::LogLine) {}
            fn progress(&self, _: crate::models::Progress) {}
            fn state(&self, _: crate::models::GameState) {}
        }
        let inst = import_found(&store, &f, &ImportOpts::default(), &Null, "scan").unwrap();
        let g = store.paths.game_dir(&inst.id);
        assert!(g.join("mods/a.jar").is_file());
        assert!(g.join("options.txt").is_file());
        assert!(g.join("servers.dat").is_file());
        assert!(g.join("saves/World1/level.dat").is_file(), "worlds are copied by default");
        assert_eq!(inst.loader, "fabric");
        assert_eq!(inst.group, "Imported");
        assert!(inst.notes.contains(&f.key));
        assert!(src.join("options.txt").is_file(), "the original is untouched");
        let _ = std::fs::remove_dir_all(&src);
        let _ = std::fs::remove_dir_all(&store.paths.root);
    }

    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    struct EnvGuard {
        key: &'static str,
        prev: Option<std::ffi::OsString>,
    }
    impl EnvGuard {
        fn set(key: &'static str, val: &Path) -> Self {
            let prev = std::env::var_os(key);
            std::env::set_var(key, val);
            Self { key, prev }
        }
    }
    impl Drop for EnvGuard {
        fn drop(&mut self) {
            match &self.prev {
                Some(v) => std::env::set_var(self.key, v),
                None => std::env::remove_var(self.key),
            }
        }
    }

    #[test]
    fn prism_instance_is_found() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let home = tmp("prism");
        let inst = home.join("instances/Cool");
        std::fs::create_dir_all(inst.join(".minecraft/mods")).unwrap();
        std::fs::write(inst.join("instance.cfg"), "name=Cool Pack\n").unwrap();
        std::fs::write(inst.join("mmc-pack.json"), r#"{"components":[{"uid":"net.minecraft","version":"1.21.4"},{"uid":"net.fabricmc.fabric-loader","version":"0.16.9"}]}"#).unwrap();
        let _env = EnvGuard::set("APPDATA", &home);
        std::fs::rename(home.join("instances"), {
            std::fs::create_dir_all(home.join("PrismLauncher")).unwrap();
            home.join("PrismLauncher/instances")
        })
        .unwrap();
        let mut out = vec![];
        prism_family(&mut out);
        let f = out.iter().find(|f| f.name == "Cool Pack").expect("found");
        assert_eq!((f.mc_version.as_str(), f.loader.as_str(), f.loader_version.as_str()), ("1.21.4", "fabric", "0.16.9"));
        drop(_env);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn infers_loader_from_mod_jars_and_logs() {
        let game = tmp("mod-infer");
        std::fs::create_dir_all(game.join("mods")).unwrap();
        {
            let file = std::fs::File::create(game.join("mods/sodium.jar")).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("fabric.mod.json", opts).unwrap();
            std::io::Write::write_all(
                &mut zip,
                br#"{"id":"sodium","depends":{"minecraft":"~1.21.4","fabricloader":">=0.16.9"}}"#,
            )
            .unwrap();
            zip.finish().unwrap();
        }
        let (mc, loader, _) = infer_from_mods(&game).expect("jar inferred");
        assert_eq!((mc.as_str(), loader.as_str()), ("1.21.4", "fabric"));

        std::fs::create_dir_all(game.join("logs")).unwrap();
        std::fs::write(
            game.join("logs/latest.log"),
            "[main/INFO]: Loading Minecraft 1.20.1 with Quilt Loader 0.26.0\n",
        )
        .unwrap();
        let (mc2, loader2, lv2) = infer_from_logs(&game).expect("log inferred");
        assert_eq!((mc2.as_str(), loader2.as_str(), lv2.as_str()), ("1.20.1", "quilt", "0.26.0"));
        let _ = std::fs::remove_dir_all(&game);
    }

    #[test]
    fn atlauncher_and_gdlauncher_are_found() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let home = tmp("atl-gd");
        let atl = home.join("ATLauncher/instances/SkyFactory");
        std::fs::create_dir_all(atl.join("mods")).unwrap();
        std::fs::write(
            atl.join("instance.json"),
            r#"{"launcher":{"name":"Sky Factory","minecraft":"1.20.1","loaderVersion":{"type":"Forge","version":"47.2.0"}}}"#,
        )
        .unwrap();

        let gd = home.join("gdlauncher_next/instances/Cobble");
        std::fs::create_dir_all(gd.join("mods")).unwrap();
        std::fs::write(
            gd.join("config.json"),
            r#"{"loader":{"mcVersion":"1.21.1","loaderType":"neoforge","loaderVersion":"21.1.50"}}"#,
        )
        .unwrap();

        let _env = EnvGuard::set("APPDATA", &home);
        let mut out = vec![];
        atlauncher(&mut out);
        gdlauncher_ftb_technic(&mut out);

        let a = out.iter().find(|f| f.launcher == "ATLauncher" && f.name == "Sky Factory").expect("ATLauncher found");
        assert_eq!((a.mc_version.as_str(), a.loader.as_str(), a.loader_version.as_str()), ("1.20.1", "forge", "47.2.0"));

        let g = out.iter().find(|f| f.launcher == "GDLauncher" && f.name == "Cobble").expect("GDLauncher found");
        assert_eq!((g.mc_version.as_str(), g.loader.as_str(), g.loader_version.as_str()), ("1.21.1", "neoforge", "21.1.50"));
        drop(_env);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn already_imported_key_does_not_substring_match() {
        let key = "Prism|/tmp/Pack|Pack";
        assert!(note_matches_key("Imported from Prism: Prism|/tmp/Pack|Pack", key));
        assert!(note_matches_key("Imported from Prism: Prism|/tmp/Pack|Pack (3 files could not be copied, they may have been in use)", key));
        assert!(!note_matches_key("Imported from Prism: Prism|/tmp/Pack|Pack2", key));
    }
}
