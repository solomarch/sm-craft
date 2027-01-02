//! Modrinth: search, one-click mod install with dependencies, FPS stack,
//! mod management (enable / disable / remove / update) and .mrpack modpacks.
//!
//! Every file that is downloaded is verified against the SHA-512 (or SHA-1)
//! that Modrinth publishes, written to a `.part` file first and renamed only
//! when it matches. Modpack paths are validated so a pack can never write
//! outside its own instance folder.

use crate::download::{client, download_file, download_many, file_sha1, DlTask};
use crate::events::{emit_progress, EventSink};
use crate::models::Instance;
use crate::paths::Paths;
use crate::store::Store;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

fn modrinth_api_is_loopback_http() -> bool {
    std::env::var("MODRINTH_API").is_ok_and(|v| {
        v.to_ascii_lowercase().starts_with("http://")
            && crate::paths::url_matches_host(&v, &[], true)
    })
}

fn validate_inst_id(id: &str) -> Result<()> {
    if !crate::paths::is_valid_segment(id) {
        return Err(anyhow!("Invalid instance ID"));
    }
    Ok(())
}

fn api() -> String {
    std::env::var("MODRINTH_API").unwrap_or_else(|_| "https://api.modrinth.com/v2".into())
}

/// Mods for these loaders are accepted by the given instance loader.
pub async fn resolve_files_by_sha1(hashes: &[String]) -> HashMap<String, VFile> {
    let clean: Vec<String> = hashes
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .filter(|h| h.len() == 40)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    if clean.is_empty() {
        return HashMap::new();
    }
    let mut out = HashMap::new();
    for chunk in clean.chunks(100) {
        let Ok(found) = post::<HashMap<String, Version>>(
            "/version_files",
            &serde_json::json!({ "hashes": chunk, "algorithm": "sha1" }),
        )
        .await
        else {
            continue;
        };
        for (hash, v) in found {
            let picked = v.files.iter().find(|f| f.primary).or_else(|| v.files.first()).cloned();
            if let Some(f) = picked.filter(|f| host_allowed(&f.url)) {
                out.insert(hash.to_ascii_lowercase(), f);
            }
        }
    }
    out
}

pub async fn resolve_cf_mirror(sha1: &str) -> Option<VFile> {
    resolve_files_by_sha1(&[sha1.to_string()]).await.remove(&sha1.trim().to_ascii_lowercase())
}

pub fn loader_filter(loader: &str) -> Vec<&'static str> {
    match loader {
        "quilt" => vec!["quilt", "fabric"],
        "fabric" => vec!["fabric"],
        "forge" => vec!["forge"],
        "neoforge" => vec!["neoforge"],
        "paper" => vec!["paper", "purpur", "spigot", "bukkit"],
        "purpur" => vec!["purpur", "paper", "spigot", "bukkit"],
        _ => vec![],
    }
}

/// Mods that raise FPS without changing gameplay. Installed best effort:
/// anything without a build for the instance's Minecraft version is skipped.
// Cull Leaves was dropped: it patches renderer internals and breaks on new versions.
pub const FPS_STACK: [&str; 13] = [
    "sodium",
    "sodium-extra",
    "lithium",
    "ferrite-core",
    "modernfix",
    "immediatelyfast",
    "entityculling",
    "moreculling",
    "better-block-entities",
    "dynamic-fps",
    "c2me-fabric",
    "noisium",
    "scalablelux",
];

// ---------- API types (serialize camelCase for the UI, accept Modrinth's snake_case) ----------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchHit {
    #[serde(alias = "project_id")]
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    #[serde(alias = "icon_url")]
    pub icon_url: Option<String>,
    pub downloads: u64,
    pub follows: u64,
    pub author: String,
    pub categories: Vec<String>,
    #[serde(alias = "project_type")]
    pub project_type: String,
    #[serde(alias = "date_modified")]
    pub date_modified: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchResult {
    pub hits: Vec<SearchHit>,
    pub offset: u32,
    pub limit: u32,
    #[serde(alias = "total_hits")]
    pub total_hits: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Project {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub body: String,
    #[serde(alias = "icon_url")]
    pub icon_url: Option<String>,
    pub downloads: u64,
    pub followers: u64,
    pub categories: Vec<String>,
    #[serde(alias = "game_versions")]
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    #[serde(alias = "source_url")]
    pub source_url: Option<String>,
    #[serde(alias = "issues_url")]
    pub issues_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Hashes {
    pub sha1: Option<String>,
    pub sha512: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct VFile {
    pub url: String,
    pub filename: String,
    pub primary: bool,
    pub size: u64,
    pub hashes: Hashes,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Dependency {
    #[serde(alias = "version_id")]
    pub version_id: Option<String>,
    #[serde(alias = "project_id")]
    pub project_id: Option<String>,
    #[serde(alias = "dependency_type")]
    pub dependency_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Version {
    pub id: String,
    #[serde(alias = "project_id")]
    pub project_id: String,
    pub name: String,
    #[serde(alias = "version_number")]
    pub version_number: String,
    #[serde(alias = "version_type")]
    pub version_type: String,
    #[serde(alias = "game_versions")]
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    #[serde(alias = "date_published")]
    pub date_published: String,
    pub downloads: u64,
    pub files: Vec<VFile>,
    pub dependencies: Vec<Dependency>,
}

impl Version {
    pub fn primary_file(&self) -> Option<&VFile> {
        self.files.iter().find(|f| f.primary).or_else(|| self.files.first())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedMod {
    pub project_id: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub version_id: String,
    pub version_number: String,
    pub filename: String,
    pub is_dependency: bool,
}

// ---------- HTTP ----------

async fn get<T: serde::de::DeserializeOwned>(path: &str, query: &[(&str, String)]) -> Result<T> {
    let url = format!("{}{}", api(), path);
    let r = client()
        .get(&url)
        .query(query)
        .send()
        .await
        .map_err(|e| crate::download::annotate_tls_clock_hint(anyhow::Error::new(e)))
        .with_context(|| format!("reaching Modrinth ({path})"))?;
    if !r.status().is_success() {
        return Err(anyhow!("Modrinth returned {} for {}", r.status(), path));
    }
    Ok(r.json::<T>().await?)
}

async fn post<T: serde::de::DeserializeOwned>(path: &str, body: &serde_json::Value) -> Result<T> {
    let url = format!("{}{}", api(), path);
    let r = client()
        .post(&url)
        .json(body)
        .send()
        .await
        .map_err(|e| crate::download::annotate_tls_clock_hint(anyhow::Error::new(e)))
        .with_context(|| format!("reaching Modrinth ({path})"))?;
    if !r.status().is_success() {
        return Err(anyhow!("Modrinth returned {} for {}", r.status(), path));
    }
    Ok(r.json::<T>().await?)
}

pub struct SearchQuery {
    pub query: String,
    /// "mod" or "modpack"
    pub project_type: String,
    pub mc_version: Option<String>,
    pub loader: Option<String>,
    pub categories: Vec<String>,
    /// relevance | downloads | follows | newest | updated
    pub sort: String,
    pub offset: u32,
    pub limit: u32,
}

pub async fn search(q: &SearchQuery) -> Result<SearchResult> {
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{}", q.project_type)]];
    if let Some(v) = q.mc_version.as_ref().filter(|v| !v.is_empty()) {
        facets.push(vec![format!("versions:{v}")]);
    }
    if let Some(l) = q.loader.as_ref().filter(|l| !l.is_empty() && *l != "vanilla") {
        let ors: Vec<String> = loader_filter(l).iter().map(|x| format!("categories:{x}")).collect();
        if !ors.is_empty() {
            facets.push(ors);
        }
    }
    for c in &q.categories {
        facets.push(vec![format!("categories:{c}")]);
    }
    let index = match q.sort.as_str() {
        "downloads" | "follows" | "newest" | "updated" => q.sort.clone(),
        _ => "relevance".into(),
    };
    get(
        "/search",
        &[
            ("query", q.query.clone()),
            ("facets", serde_json::to_string(&facets)?),
            ("index", index),
            ("offset", q.offset.to_string()),
            ("limit", q.limit.clamp(1, 50).to_string()),
        ],
    )
    .await
}

pub async fn get_project(id: &str) -> Result<Project> {
    get(&format!("/project/{id}"), &[]).await
}

pub async fn list_versions(
    project: &str,
    loaders: &[&str],
    mc: Option<&str>,
) -> Result<Vec<Version>> {
    let mut q: Vec<(&str, String)> = vec![];
    if !loaders.is_empty() {
        q.push(("loaders", serde_json::to_string(loaders)?));
    }
    if let Some(m) = mc.filter(|m| !m.is_empty()) {
        q.push(("game_versions", serde_json::to_string(&[m])?));
    }
    get(&format!("/project/{project}/version"), &q).await
}

async fn get_version(id: &str) -> Result<Version> {
    get(&format!("/version/{id}"), &[]).await
}

async fn get_projects(ids: &[String]) -> HashMap<String, Project> {
    if ids.is_empty() {
        return HashMap::new();
    }
    let r: Result<Vec<Project>> = get("/projects", &[("ids", serde_json::to_string(ids).unwrap_or_default())]).await;
    r.map(|v| v.into_iter().map(|p| (p.id.clone(), p)).collect()).unwrap_or_default()
}

/// Newest release, else beta, else alpha. Modrinth lists newest first.
fn pick_best(versions: &[Version]) -> Option<&Version> {
    for t in ["release", "beta", "alpha"] {
        if let Some(v) = versions.iter().find(|v| v.version_type == t) {
            return Some(v);
        }
    }
    versions.first()
}

// ---------- installed-mod records ----------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ModRecord {
    pub project_id: String,
    pub version_id: String,
    pub version_number: String,
    pub title: String,
    pub icon_url: Option<String>,
    /// false when the mod was only installed because another mod needs it
    pub explicit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ModManifest {
    /// keyed by SHA-1 of the jar
    pub(crate) mods: HashMap<String, ModRecord>,
}

fn manifest_path(paths: &Paths, id: &str) -> PathBuf {
    paths.instance_dir(id).join("mods.json")
}

pub(crate) fn load_manifest(paths: &Paths, id: &str) -> ModManifest {
    std::fs::read(manifest_path(paths, id))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub(crate) fn save_manifest(paths: &Paths, id: &str, m: &ModManifest) -> Result<()> {
    validate_inst_id(id)?;
    let b = serde_json::to_vec_pretty(m)?;
    crate::paths::atomic_write(&manifest_path(paths, id), &b)
        .with_context(|| format!("saving mod manifest for {id}"))
}

pub(crate) fn mods_dir(paths: &Paths, id: &str) -> PathBuf {
    paths.game_dir(id).join("mods")
}

/// A file name that is safe to create inside the mods folder.
pub(crate) fn safe_filename(name: &str) -> Result<String> {
    crate::paths::safe_filename(name).ok_or_else(|| anyhow!("Unsafe file name in download: {name}"))
}

fn move_to_backup(src: &Path, backup_dir: &Path, name: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(backup_dir)?;
    let mut dest = backup_dir.join(name);
    if dest.exists() {
        let mut n = 1u32;
        loop {
            let cand = backup_dir.join(format!("{name}.bak{n}"));
            if !cand.exists() {
                dest = cand;
                break;
            }
            n = n.saturating_add(1);
        }
    }
    std::fs::rename(src, &dest)
        .with_context(|| format!("backing up {} to {}", src.display(), dest.display()))?;
    Ok(dest)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModEntry {
    pub filename: String,
    pub enabled: bool,
    pub size: u64,
    pub sha1: String,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub version_number: Option<String>,
    pub title: String,
    pub icon_url: Option<String>,
    pub explicit: bool,
}

/// Lists the mods folder. Jars that Modrinth recognises by hash (including
/// ones the user dropped in by hand or that came with a modpack) get their
/// real name, icon and version; the result is remembered for next time.
pub async fn list_mods(paths: &Paths, inst_id: &str) -> Result<Vec<ModEntry>> {
    validate_inst_id(inst_id)?;
    let dir = mods_dir(paths, inst_id);
    let scan_dir = dir.clone();
    let files: Vec<(String, bool, u64, String)> = tokio::task::spawn_blocking(move || {
        let mut out = vec![];
        if let Ok(rd) = std::fs::read_dir(&scan_dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                let (enabled, is_mod) = if name.ends_with(".jar") {
                    (true, true)
                } else if name.ends_with(".jar.disabled") {
                    (false, true)
                } else {
                    (false, false)
                };
                if !is_mod || !e.path().is_file() {
                    continue;
                }
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                if let Ok(h) = file_sha1(&e.path()) {
                    out.push((name, enabled, size, h));
                }
            }
        }
        out
    })
    .await?;

    let mut manifest = load_manifest(paths, inst_id);
    let unknown: Vec<String> = files
        .iter()
        .filter(|f| !manifest.mods.contains_key(&f.3))
        .map(|f| f.3.clone())
        .collect();
    if !unknown.is_empty() {
        let found: Result<HashMap<String, Version>> = post(
            "/version_files",
            &serde_json::json!({"hashes": unknown, "algorithm": "sha1"}),
        )
        .await;
        if let Ok(found) = found {
            let pids: Vec<String> = found.values().map(|v| v.project_id.clone()).collect::<HashSet<_>>().into_iter().collect();
            let projects = get_projects(&pids).await;
            for (hash, v) in found {
                let p = projects.get(&v.project_id);
                manifest.mods.insert(
                    hash,
                    ModRecord {
                        project_id: v.project_id.clone(),
                        version_id: v.id.clone(),
                        version_number: v.version_number.clone(),
                        title: p.map(|p| p.title.clone()).unwrap_or_default(),
                        icon_url: p.and_then(|p| p.icon_url.clone()),
                        explicit: true,
                    },
                );
            }
            save_manifest(paths, inst_id, &manifest)?;
        }
    }

    let mut out: Vec<ModEntry> = files
        .into_iter()
        .map(|(name, enabled, size, sha1)| {
            let rec = manifest.mods.get(&sha1);
            ModEntry {
                title: rec
                    .map(|r| r.title.clone())
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| {
                        name.strip_suffix(".jar.disabled")
                            .or_else(|| name.strip_suffix(".jar"))
                            .unwrap_or(&name)
                            .to_string()
                    }),
                project_id: rec.map(|r| r.project_id.clone()),
                version_id: rec.map(|r| r.version_id.clone()),
                version_number: rec.map(|r| r.version_number.clone()),
                icon_url: rec.and_then(|r| r.icon_url.clone()),
                explicit: rec.map(|r| r.explicit).unwrap_or(true),
                filename: name,
                enabled,
                size,
                sha1,
            }
        })
        .collect();
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocalModFile {
    pub filename: String,
    pub size_bytes: u64,
    pub enabled: bool,
}

pub fn list_mod_files_sync(paths: &Paths, inst_id: &str) -> Vec<LocalModFile> {
    if validate_inst_id(inst_id).is_err() {
        return vec![];
    }
    let dir = mods_dir(paths, inst_id);
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            let enabled = if name.ends_with(".jar") {
                true
            } else if name.ends_with(".jar.disabled") {
                false
            } else {
                continue;
            };
            let size_bytes = e.metadata().map(|m| m.len()).unwrap_or(0);
            out.push(LocalModFile { filename: name, size_bytes, enabled });
        }
    }
    out.sort_by(|a, b| a.filename.to_lowercase().cmp(&b.filename.to_lowercase()));
    out
}

pub fn install_jar_files(paths: &Paths, inst_id: &str, files: &[std::path::PathBuf]) -> Result<Vec<String>> {
    validate_inst_id(inst_id)?;
    let dir = mods_dir(paths, inst_id);
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let mut installed = vec![];
    for src in files {
        let raw_name = src
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| anyhow!("Invalid mod filename: {}", src.display()))?;
        let name = safe_filename(raw_name)?;
        if !name.ends_with(".jar") && !name.ends_with(".jar.disabled") {
            return Err(anyhow!("Only .jar mod files can be added ({name})"));
        }
        let dst = dir.join(&name);
        let tmp = dir.join(format!(".{name}.part"));
        std::fs::copy(src, &tmp).with_context(|| format!("copying {}", src.display()))?;
        if let Err(e) = std::fs::rename(&tmp, &dst) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e).with_context(|| format!("saving {}", dst.display()));
        }
        installed.push(name);
    }
    Ok(installed)
}

fn map_mod_io_err(e: std::io::Error, verb: &str, target: &std::path::Path) -> anyhow::Error {
    if e.kind() == std::io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(32 | 33 | 5)) {
        anyhow!("Mod jar is locked while Minecraft is running — close or relaunch the game to modify it ({})", target.display())
    } else {
        anyhow!(e).context(format!("{verb} {}", target.display()))
    }
}

pub fn set_mod_enabled(paths: &Paths, inst_id: &str, filename: &str, enabled: bool) -> Result<()> {
    let _guard = crate::clientmod::io_lock();
    validate_inst_id(inst_id)?;
    let name = safe_filename(filename)?;
    if !name.ends_with(".jar") && !name.ends_with(".jar.disabled") {
        return Err(anyhow!("Only .jar mod files can be toggled: {name}"));
    }
    let dir = mods_dir(paths, inst_id);
    let to_name = if enabled {
        name.strip_suffix(".disabled").unwrap_or(&name).to_string()
    } else if name.ends_with(".disabled") {
        name.clone()
    } else {
        format!("{name}.disabled")
    };
    let from = dir.join(&name);
    let to = dir.join(&to_name);
    if from == to {
        return Ok(());
    }
    std::fs::rename(&from, &to).map_err(|e| map_mod_io_err(e, "renaming", &from))?;
    Ok(())
}

pub fn remove_mod(paths: &Paths, inst_id: &str, filename: &str) -> Result<()> {
    let _guard = crate::clientmod::io_lock();
    validate_inst_id(inst_id)?;
    let name = safe_filename(filename)?;
    let p = mods_dir(paths, inst_id).join(&name);
    if p.is_file() {
        std::fs::remove_file(&p).map_err(|e| map_mod_io_err(e, "removing", &p))?;
    }
    Ok(())
}

// ---------- install with dependencies ----------

struct Resolved {
    planned: Vec<(PlannedMod, VFile)>,
}

async fn resolve(
    project_id: &str,
    mc: &str,
    loader: &str,
    already: &HashSet<String>,
) -> Result<Resolved> {
    let filter = loader_filter(loader);
    if filter.is_empty() {
        return Err(anyhow!("Mods need a mod loader. Create the instance with Fabric or Quilt first."));
    }
    let mut planned: Vec<(PlannedMod, VFile)> = vec![];
    let mut seen: HashSet<String> = already.clone();
    // (project id, optional pinned version id, is dependency)
    let mut queue: Vec<(String, Option<String>, bool)> = vec![(project_id.to_string(), None, false)];
    let mut prefetched: HashMap<String, Version> = HashMap::new();
    let mut wanted_ids: Vec<String> = vec![];
    while let Some((pid, pinned, is_dep)) = queue.pop() {
        if !seen.insert(pid.clone()) {
            continue;
        }
        let version = if let Some(vid) = pinned {
            let fetched = match prefetched.remove(&vid) {
                Some(v) => Ok(v),
                None => get_version(&vid).await,
            };
            let compatible = fetched.ok().filter(|v| {
                let mc_ok = v.game_versions.is_empty() || v.game_versions.iter().any(|g| g == mc);
                let loader_ok = v.loaders.is_empty()
                    || v.loaders.iter().any(|l| filter.contains(&l.as_str()));
                mc_ok && loader_ok
            });
            match compatible {
                Some(v) => v,
                None => {
                    let vs = list_versions(&pid, &filter, Some(mc)).await?;
                    match pick_best(&vs) {
                        Some(v) => v.clone(),
                        None => {
                            if is_dep {
                                return Err(anyhow!(
                                    "A required dependency ({pid}) has no build for Minecraft {mc} with {loader}"
                                ));
                            }
                            return Err(anyhow!("This mod has no version for Minecraft {mc} with {loader}"));
                        }
                    }
                }
            }
        } else {
            let vs = list_versions(&pid, &filter, Some(mc)).await?;
            match pick_best(&vs) {
                Some(v) => v.clone(),
                None => {
                    if is_dep {
                        return Err(anyhow!(
                            "A required dependency ({pid}) has no build for Minecraft {mc} with {loader}"
                        ));
                    }
                    return Err(anyhow!("This mod has no version for Minecraft {mc} with {loader}"));
                }
            }
        };
        // Input may be a slug (e.g. "sodium", "fabric-api") while `already` stores base62 project IDs.
        if !seen.insert(version.project_id.clone()) && pid != version.project_id {
            continue;
        }
        if already.contains(&version.project_id) {
            continue;
        }
        let file = version
            .primary_file()
            .ok_or_else(|| anyhow!("Version {} has no downloadable file", version.version_number))?
            .clone();
        safe_filename(&file.filename)?;
        for d in &version.dependencies {
            if d.dependency_type == "required" {
                if let Some(dp) = &d.project_id {
                    queue.push((dp.clone(), d.version_id.clone(), true));
                } else if let Some(dv) = &d.version_id {
                    let v = get_version(dv).await?;
                    let vpid = v.project_id.clone();
                    prefetched.insert(dv.clone(), v);
                    queue.push((vpid, Some(dv.clone()), true));
                }
            }
        }
        wanted_ids.push(version.project_id.clone());
        planned.push((
            PlannedMod {
                project_id: version.project_id.clone(),
                title: String::new(),
                icon_url: None,
                version_id: version.id.clone(),
                version_number: version.version_number.clone(),
                filename: file.filename.clone(),
                is_dependency: is_dep,
            },
            file,
        ));
    }
    let projects = get_projects(&wanted_ids).await;
    for (p, _) in planned.iter_mut() {
        if let Some(pr) = projects.get(&p.project_id) {
            p.title = pr.title.clone();
            p.icon_url = pr.icon_url.clone();
        }
        if p.title.is_empty() {
            p.title = p.filename.clone();
        }
    }
    Ok(Resolved { planned })
}

fn fps_mod_prefixes(slug: &str) -> &'static [&'static str] {
    match slug {
        "sodium" | "embeddium" => &[
            "sodium-fabric",
            "sodium-neoforge",
            "sodium-forge",
            "sodium-mc",
            "embeddium",
            "rubidium",
            "xenon",
            "magnesium",
            "optifine",
        ],
        "sodium-extra" => &["sodium-extra", "sodiumextra", "embeddium-extra", "rubidium-extra"],
        "lithium" => &["lithium", "canary", "radium"],
        "ferrite-core" => &["ferritecore", "ferrite-core"],
        "modernfix" => &["modernfix"],
        "immediatelyfast" => &["immediatelyfast"],
        "entityculling" => &["entityculling", "entity_culling"],
        "moreculling" => &["moreculling", "more-culling"],
        "better-block-entities" => &["betterblockentities", "better-block-entities", "bbe"],
        "dynamic-fps" => &["dynamic-fps", "dynamicfps"],
        "c2me-fabric" | "c2me" => &["c2me-fabric", "c2me"],
        "noisium" => &["noisium"],
        "scalablelux" => &["scalablelux"],
        "chunky" => &["chunky"],
        "nvidium" => &["nvidium"],
        "vulkanmod" => &["vulkanmod", "vulkan-mod"],
        "iris" => &["iris", "oculus"],
        "zoomify" => &["zoomify"],
        _ => &[],
    }
}

fn fps_mod_titles(slug: &str) -> &'static [&'static str] {
    match slug {
        "sodium" | "embeddium" => &["sodium", "embeddium", "rubidium", "xenon", "magnesium"],
        "sodium-extra" => &["sodium extra", "embeddium extra", "rubidium extra"],
        "lithium" => &["lithium", "canary", "radium"],
        "ferrite-core" => &["ferritecore", "ferrite core"],
        "modernfix" => &["modernfix", "modernfix-mvus"],
        "immediatelyfast" => &["immediatelyfast"],
        "entityculling" => &["entity culling", "entityculling"],
        "moreculling" => &["more culling", "moreculling"],
        "better-block-entities" => &["better block entities", "betterblockentities"],
        "dynamic-fps" => &["dynamic fps"],
        "c2me-fabric" | "c2me" => &["c2me", "concurrent chunk management"],
        "noisium" => &["noisium"],
        "scalablelux" => &["scalablelux"],
        "chunky" => &["chunky"],
        "nvidium" => &["nvidium"],
        "vulkanmod" => &["vulkanmod"],
        "iris" => &["iris", "oculus"],
        "zoomify" => &["zoomify"],
        _ => &[],
    }
}

pub fn slug_matches_filename(slug: &str, filename: &str) -> bool {
    let prefixes = fps_mod_prefixes(slug);
    if prefixes.is_empty() {
        let key = slug.replace("-fabric", "").replace('-', "");
        return filename.to_ascii_lowercase().replace('-', "").contains(&key);
    }
    prefixes.iter().any(|p| jar_matches_prefix(filename, p))
}

fn jar_matches_prefix(filename: &str, prefix: &str) -> bool {
    let lower = filename.to_ascii_lowercase();
    let stem = lower
        .strip_suffix(".jar.disabled")
        .or_else(|| lower.strip_suffix(".jar"))
        .unwrap_or(&lower);
    stem == prefix
        || stem.starts_with(&format!("{prefix}-"))
        || stem.starts_with(&format!("{prefix}_"))
        || stem.starts_with(&format!("{prefix}+"))
}

struct InstalledModsScan {
    jar_names: Vec<String>,
    titles: HashSet<String>,
    project_ids: HashSet<String>,
}

fn scan_installed_mods(paths: &Paths, inst_id: &str) -> InstalledModsScan {
    let dir = mods_dir(paths, inst_id);
    let m = load_manifest(paths, inst_id);
    let mut jar_names = Vec::new();
    let mut titles = HashSet::new();
    let mut project_ids = HashSet::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            if !name.ends_with(".jar") && !name.ends_with(".jar.disabled") {
                continue;
            }
            jar_names.push(name);
            if let Ok(h) = file_sha1(&p) {
                if let Some(rec) = m.mods.get(&h) {
                    project_ids.insert(rec.project_id.clone());
                    let t = rec.title.trim().to_ascii_lowercase();
                    if !t.is_empty() {
                        titles.insert(t);
                    }
                }
            }
        }
    }
    InstalledModsScan { jar_names, titles, project_ids }
}

fn fps_mod_in_scan(scan: &InstalledModsScan, slug: &str) -> bool {
    let prefixes = fps_mod_prefixes(slug);
    let titles = fps_mod_titles(slug);
    if scan.jar_names.iter().any(|name| prefixes.iter().any(|p| jar_matches_prefix(name, p))) {
        return true;
    }
    titles.iter().any(|t| scan.titles.contains(*t))
}

#[cfg(test)]
pub(crate) fn has_fps_mod_installed(paths: &Paths, inst_id: &str, slug: &str) -> bool {
    let scan = scan_installed_mods(paths, inst_id);
    fps_mod_in_scan(&scan, slug)
}

pub(crate) fn installed_project_ids(paths: &Paths, inst_id: &str) -> HashSet<String> {
    scan_installed_mods(paths, inst_id).project_ids
}

/// What would be installed for a mod (the mod plus every required dependency
/// that is not already present). Used for the confirmation list in the UI.
pub async fn plan_mod_install(paths: &Paths, inst: &Instance, project_id: &str) -> Result<Vec<PlannedMod>> {
    validate_inst_id(&inst.id)?;
    let have = installed_project_ids(paths, &inst.id);
    Ok(resolve(project_id, &inst.mc_version, &inst.loader, &have)
        .await?
        .planned
        .into_iter()
        .map(|(p, _)| p)
        .collect())
}

async fn install_planned(
    paths: &Paths,
    inst_id: &str,
    planned: Vec<(PlannedMod, VFile)>,
    sink: &dyn EventSink,
    task: &str,
) -> Result<Vec<PlannedMod>> {
    let dir = mods_dir(paths, inst_id);
    tokio::fs::create_dir_all(&dir).await?;
    let tasks: Vec<DlTask> = planned
        .iter()
        .map(|(_, f)| {
            DlTask::new(f.url.clone(), dir.join(&f.filename))
                .with_sha1(f.hashes.sha1.clone())
                .with_sha512(f.hashes.sha512.clone())
                .with_size(Some(f.size).filter(|s| *s > 0))
        })
        .collect();
    emit_progress(sink, task, "Downloading mods", 0, tasks.len() as u64);
    download_many(tasks, 6, |d, t| emit_progress(sink, task, "Downloading mods", d, t)).await?;
    let mut manifest = load_manifest(paths, inst_id);
    for (p, f) in &planned {
        let hash = match &f.hashes.sha1 {
            Some(h) => h.clone(),
            None => file_sha1(&dir.join(&f.filename))?,
        };
        manifest.mods.insert(
            hash,
            ModRecord {
                project_id: p.project_id.clone(),
                version_id: p.version_id.clone(),
                version_number: p.version_number.clone(),
                title: p.title.clone(),
                icon_url: p.icon_url.clone(),
                explicit: !p.is_dependency,
            },
        );
    }
    save_manifest(paths, inst_id, &manifest)?;
    Ok(planned.into_iter().map(|(p, _)| p).collect())
}

pub async fn install_mod(
    paths: &Paths,
    inst: &Instance,
    project_id: &str,
    sink: &dyn EventSink,
) -> Result<Vec<PlannedMod>> {
    validate_inst_id(&inst.id)?;
    let have = installed_project_ids(paths, &inst.id);
    let r = resolve(project_id, &inst.mc_version, &inst.loader, &have).await?;
    install_planned(paths, &inst.id, r.planned, sink, &inst.id).await
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FpsReport {
    pub installed: Vec<PlannedMod>,
    pub skipped: Vec<String>,
}

/// Installs the FPS stack, skipping members already installed or without a build for this version.
pub async fn install_fps_stack(
    paths: &Paths,
    inst: &Instance,
    sink: &dyn EventSink,
) -> Result<FpsReport> {
    install_mod_slugs(paths, inst, &FPS_STACK, sink).await
}

/// Installs an arbitrary list of Modrinth slugs (best effort per MC version/loader),
/// skipping any mod already installed or incompatible.
pub async fn install_mod_slugs(
    paths: &Paths,
    inst: &Instance,
    slugs: &[&str],
    sink: &dyn EventSink,
) -> Result<FpsReport> {
    validate_inst_id(&inst.id)?;
    if loader_filter(&inst.loader).is_empty() {
        return Err(anyhow!("Mod installation needs Fabric, Quilt, Forge, or NeoForge"));
    }
    let scan = scan_installed_mods(paths, &inst.id);
    let mut have = scan.project_ids.clone();
    let dir = mods_dir(paths, &inst.id);
    let mut all: Vec<(PlannedMod, VFile)> = vec![];
    let mut skipped = vec![];
    let mut seen_files: HashSet<String> = HashSet::new();
    let forge_family = matches!(inst.loader.as_str(), "forge" | "neoforge");
    let iris_present = fps_mod_in_scan(&scan, "iris") || slugs.contains(&"iris");
    let vulkan_present = fps_mod_in_scan(&scan, "vulkanmod") || slugs.contains(&"vulkanmod");
    for &slug in slugs {
        if slug == "nvidium" && (iris_present || vulkan_present) {
            skipped.push("nvidium (conflicts with Iris/VulkanMod)".into());
            continue;
        }
        if fps_mod_in_scan(&scan, slug) {
            continue;
        }
        let res = match resolve(slug, &inst.mc_version, &inst.loader, &have).await {
            Ok(r) => Ok(r),
            Err(_) if slug == "sodium" && forge_family => {
                resolve("embeddium", &inst.mc_version, &inst.loader, &have).await
            }
            Err(_) if slug == "lithium" && forge_family => {
                match resolve("radium", &inst.mc_version, &inst.loader, &have).await {
                    Ok(r) => Ok(r),
                    Err(_) => resolve("canary", &inst.mc_version, &inst.loader, &have).await,
                }
            }
            Err(e) => Err(e),
        };
        match res {
            Ok(r) => {
                for (p, f) in r.planned {
                    have.insert(p.project_id.clone());
                    let lower_file = f.filename.to_ascii_lowercase();
                    if dir.join(&f.filename).exists()
                        || dir.join(format!("{}.disabled", f.filename)).exists()
                        || !seen_files.insert(lower_file)
                    {
                        continue;
                    }
                    all.push((p, f));
                }
            }
            Err(_) => skipped.push(slug.to_string()),
        }
    }
    if all.is_empty() {
        return Ok(FpsReport { installed: vec![], skipped });
    }
    let installed = install_planned(paths, &inst.id, all, sink, &inst.id).await?;
    Ok(FpsReport { installed, skipped })
}

// ---------- updates ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModUpdate {
    pub filename: String,
    pub title: String,
    pub project_id: String,
    pub from_version: String,
    pub to_version: String,
    pub to_version_id: String,
}

pub async fn check_updates(paths: &Paths, inst: &Instance) -> Result<Vec<ModUpdate>> {
    let mods = list_mods(paths, &inst.id).await?;
    let hashes: Vec<String> = mods
        .iter()
        .filter(|m| {
            m.enabled
                && m.project_id.as_deref().is_some_and(|p| !p.starts_with("cf:"))
        })
        .map(|m| m.sha1.clone())
        .collect();
    if hashes.is_empty() {
        return Ok(vec![]);
    }
    let latest: HashMap<String, Version> = post(
        "/version_files/update",
        &serde_json::json!({
            "hashes": hashes, "algorithm": "sha1",
            "loaders": loader_filter(&inst.loader), "game_versions": [inst.mc_version]
        }),
    )
    .await?;
    let mut out = vec![];
    for m in mods {
        if let Some(v) = latest.get(&m.sha1) {
            if Some(&v.id) != m.version_id.as_ref() && v.primary_file().is_some() {
                out.push(ModUpdate {
                    filename: m.filename.clone(),
                    title: m.title.clone(),
                    project_id: v.project_id.clone(),
                    from_version: m.version_number.clone().unwrap_or_default(),
                    to_version: v.version_number.clone(),
                    to_version_id: v.id.clone(),
                });
            }
        }
    }
    Ok(out)
}

/// Checks for Modrinth updates matching the instance's loader and Minecraft version,
/// skips any update marked incompatible with another installed mod, and applies all
/// compatible updates automatically. Returns `(updated_count, skipped_incompatible_count)`.
pub async fn check_and_update_all(
    paths: &Paths,
    inst: &Instance,
    sink: &dyn EventSink,
) -> Result<(usize, usize)> {
    let updates = check_updates(paths, inst).await?;
    if updates.is_empty() {
        return Ok((0, 0));
    }
    let installed_mods = list_mods(paths, &inst.id).await?;
    let enabled_mods: Vec<_> = installed_mods.into_iter().filter(|m| m.enabled).collect();
    let installed_pids: std::collections::HashSet<String> = enabled_mods
        .iter()
        .filter_map(|m| m.project_id.clone())
        .collect();
    let mut installed_vids: std::collections::HashSet<String> = enabled_mods
        .iter()
        .filter_map(|m| m.version_id.clone())
        .collect();
    let mut deps_by_owner: std::collections::HashMap<String, Vec<Dependency>> =
        std::collections::HashMap::new();
    for m in &enabled_mods {
        if m.project_id.as_deref().is_some_and(|p| p.starts_with("cf:")) {
            continue;
        }
        let Some(vid) = m.version_id.as_deref() else {
            continue;
        };
        let iv = get_version(vid).await?;
        deps_by_owner.insert(vid.to_string(), iv.dependencies);
    }
    let allowed_loaders = loader_filter(&inst.loader);
    let mut updated = 0usize;
    let mut skipped = 0usize;
    for u in updates {
        let from_vid = enabled_mods
            .iter()
            .find(|m| m.filename == u.filename)
            .and_then(|m| m.version_id.as_deref());
        let is_pinned = from_vid.is_some_and(|fv| {
            deps_by_owner
                .values()
                .flatten()
                .any(|d| d.dependency_type == "required" && d.version_id.as_deref() == Some(fv))
        });
        if is_pinned {
            skipped += 1;
            continue;
        }
        let v = get_version(&u.to_version_id).await?;
        let mc_ok = v.game_versions.iter().any(|g| g == &inst.mc_version);
        let loader_ok = allowed_loaders.is_empty()
            || v.loaders.iter().any(|l| allowed_loaders.contains(&l.as_str()));
        let existing_conflict = deps_by_owner.values().flatten().any(|d| {
            d.dependency_type == "incompatible"
                && match (d.version_id.as_deref(), d.project_id.as_deref()) {
                    (Some(dvid), _) => dvid == u.to_version_id,
                    (None, Some(pid)) => pid == u.project_id,
                    (None, None) => false,
                }
        });
        let has_conflict = existing_conflict
            || v.dependencies.iter().any(|d| {
                d.dependency_type == "incompatible"
                    && match (d.version_id.as_deref(), d.project_id.as_deref()) {
                        (Some(vid), _) => installed_vids.contains(vid),
                        (None, Some(pid)) => installed_pids.contains(pid),
                        (None, None) => false,
                    }
            });
        let missing_req = v.dependencies.iter().any(|d| {
            d.dependency_type == "required"
                && match (d.version_id.as_ref(), d.project_id.as_ref()) {
                    (Some(vid), _) => !installed_vids.contains(vid),
                    (None, Some(pid)) => !installed_pids.contains(pid),
                    (None, None) => false,
                }
        });
        if !mc_ok || !loader_ok || has_conflict || missing_req {
            skipped += 1;
            continue;
        }
        update_mod(paths, inst, &u.filename, &u.to_version_id, sink).await?;
        if let Some(fv) = from_vid {
            installed_vids.remove(fv);
            deps_by_owner.remove(fv);
        }
        installed_vids.insert(u.to_version_id.clone());
        deps_by_owner.insert(u.to_version_id.clone(), v.dependencies);
        updated += 1;
    }
    Ok((updated, skipped))
}

/// Replaces one mod with a newer version. The new file is downloaded and
/// verified first; the old jar is moved to `mods-backup` rather than deleted,
/// so an update can always be rolled back by hand.
pub async fn update_mod(
    paths: &Paths,
    inst: &Instance,
    filename: &str,
    to_version_id: &str,
    sink: &dyn EventSink,
) -> Result<()> {
    validate_inst_id(&inst.id)?;
    let old = safe_filename(filename)?;
    let was_disabled = old.ends_with(".jar.disabled");
    let v = get_version(to_version_id).await?;
    let f = v.primary_file().ok_or_else(|| anyhow!("That version has no file"))?.clone();
    let base_new = safe_filename(&f.filename)?;
    let new_name = if was_disabled && !base_new.ends_with(".disabled") {
        format!("{base_new}.disabled")
    } else {
        base_new
    };
    let dir = mods_dir(paths, &inst.id);
    let dest = dir.join(&new_name);
    let staged = crate::paths::unique_tmp_path(&dest, "part");
    emit_progress(sink, &inst.id, "Updating mod", 0, 1);
    download_file(
        &DlTask::new(f.url.clone(), staged.clone())
            .with_sha1(f.hashes.sha1.clone())
            .with_sha512(f.hashes.sha512.clone())
            .with_size(Some(f.size).filter(|s| *s > 0)),
    )
    .await?;

    let backup = paths.instance_dir(&inst.id).join("mods-backup");
    let src = dir.join(&old);
    let backed_up = if src.is_file() {
        Some(move_to_backup(&src, &backup, &old)?)
    } else {
        None
    };
    if let Err(e) = std::fs::rename(&staged, &dest) {
        let _ = std::fs::remove_file(&staged);
        if let Some(bak) = backed_up {
            let _ = std::fs::rename(&bak, &src);
        }
        return Err(e.into());
    }

    let titles = get_projects(&[v.project_id.clone()]).await;
    let mut manifest = load_manifest(paths, &inst.id);
    let was_explicit = manifest
        .mods
        .values()
        .find(|r| r.project_id == v.project_id)
        .map(|r| r.explicit)
        .unwrap_or(true);
    manifest.mods.retain(|_, r| r.project_id != v.project_id);
    let hash = match &f.hashes.sha1 {
        Some(h) => h.clone(),
        None => file_sha1(&dest)?,
    };
    manifest.mods.insert(
        hash,
        ModRecord {
            project_id: v.project_id.clone(),
            version_id: v.id.clone(),
            version_number: v.version_number.clone(),
            title: titles.get(&v.project_id).map(|p| p.title.clone()).unwrap_or_default(),
            icon_url: titles.get(&v.project_id).and_then(|p| p.icon_url.clone()),
            explicit: was_explicit,
        },
    );
    save_manifest(paths, &inst.id, &manifest)?;
    emit_progress(sink, &inst.id, "Updating mod", 1, 1);
    Ok(())
}

// ---------- modpacks (.mrpack) ----------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackIndex {
    #[serde(default)]
    format_version: u32,
    #[serde(default)]
    game: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    files: Vec<PackFile>,
    #[serde(default)]
    dependencies: HashMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackFile {
    path: String,
    #[serde(default)]
    hashes: Hashes,
    #[serde(default)]
    downloads: Vec<String>,
    #[serde(default)]
    file_size: u64,
    env: Option<PackEnv>,
}

#[derive(Deserialize)]
struct PackEnv {
    client: Option<String>,
}

/// Relative path that stays inside the game folder, or None.
pub fn safe_rel(p: &str) -> Option<PathBuf> {
    crate::paths::safe_rel(p)
}

pub(crate) fn host_allowed(url: &str) -> bool {
    // The mrpack spec limits download hosts; local test servers are allowed
    // only when MODRINTH_API points at a loopback HTTP server.
    const OK: [&str; 5] = [
        "cdn.modrinth.com",
        "github.com",
        "raw.githubusercontent.com",
        "gitlab.com",
        "edge.forgecdn.net",
    ];
    crate::paths::url_matches_host(url, &OK, modrinth_api_is_loopback_http())
}

pub(crate) fn extract_overrides(zip_path: &Path, game_dir: &Path) -> Result<usize> {
    const MAX_OUTPUT: u64 = 8 * 1024 * 1024 * 1024;
    const MAX_ENTRIES: usize = 100_000;
    let f = std::fs::File::open(zip_path)?;
    let mut zip = zip::ZipArchive::new(f)?;
    if zip.len() > MAX_ENTRIES { return Err(anyhow!("archive contains too many entries")); }
    let mut count = 0;
    let mut expanded = 0u64;
    // overrides first, then client-overrides so they win
    for prefix in ["overrides/", "client-overrides/"] {
        for i in 0..zip.len() {
            let e = zip.by_index(i)?;
            let name = e.name().to_string();
            let Some(rest) = name.strip_prefix(prefix) else { continue };
            if e.is_dir() || rest.is_empty() {
                continue;
            }
            let Some(rel) = safe_rel(rest) else { continue };
            let remaining = MAX_OUTPUT.saturating_sub(expanded);
            if remaining == 0 {
                return Err(anyhow!("archive expands beyond the 8 GiB safety limit"));
            }
            let out = game_dir.join(rel);
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p)?;
            }
            let mut w = std::fs::File::create(&out)?;
            let copied = std::io::copy(&mut e.take(remaining.saturating_add(1)), &mut w)?;
            expanded = expanded
                .checked_add(copied)
                .ok_or_else(|| anyhow!("archive expands beyond the 8 GiB safety limit"))?;
            if expanded > MAX_OUTPUT {
                let _ = std::fs::remove_file(&out);
                return Err(anyhow!("archive expands beyond the 8 GiB safety limit"));
            }
            count += 1;
        }
    }
    Ok(count)
}

/// Installs a local .mrpack as a new instance. On any failure the half-built
/// instance is removed again.
pub async fn install_mrpack_file(
    store: &Store,
    pack: &Path,
    name: Option<&str>,
    group: &str,
    sink: &dyn EventSink,
    task: &str,
) -> Result<Instance> {
    let pack_path = pack.to_path_buf();
    let index: PackIndex = tokio::task::spawn_blocking(move || -> Result<PackIndex> {
        let f = std::fs::File::open(&pack_path).context("opening the modpack file")?;
        let mut zip = zip::ZipArchive::new(f).context("the file is not a valid .mrpack (zip)")?;
        let entry = zip
            .by_name("modrinth.index.json")
            .map_err(|_| anyhow!("This is not a Modrinth modpack: modrinth.index.json is missing"))?;
        const MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;
        let mut s = String::new();
        entry.take(MAX_INDEX_BYTES + 1).read_to_string(&mut s)?;
        if s.len() as u64 > MAX_INDEX_BYTES {
            return Err(anyhow!("modrinth.index.json exceeds 8 MiB safety limit"));
        }
        Ok(serde_json::from_str(&s).context("modrinth.index.json is damaged")?)
    })
    .await??;

    if index.format_version != 1 || index.game != "minecraft" {
        return Err(anyhow!("Unsupported modpack format (format {} / game {})", index.format_version, index.game));
    }
    let mc = index
        .dependencies
        .get("minecraft")
        .cloned()
        .ok_or_else(|| anyhow!("The modpack does not say which Minecraft version it needs"))?;
    let (loader, loader_version) = if let Some(v) = index.dependencies.get("fabric-loader") {
        ("fabric", v.clone())
    } else if let Some(v) = index.dependencies.get("quilt-loader") {
        ("quilt", v.clone())
    } else if let Some(v) = index.dependencies.get("neoforge") {
        ("neoforge", v.clone())
    } else if let Some(v) = index.dependencies.get("forge") {
        ("forge", v.clone())
    } else {
        ("vanilla", String::new())
    };

    let display = name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| if index.name.is_empty() { "Modpack".into() } else { index.name.clone() });
    let mut inst = store.create_instance(&display, &mc, group)?;
    inst.loader = loader.to_string();
    inst.loader_version = loader_version;
    store.save_instance(&inst)?;

    let res = fill_pack(store, &inst, &index, pack, sink, task).await;
    if let Err(e) = res {
        let _ = store.delete_instance(&inst.id);
        return Err(e);
    }
    Ok(inst)
}

async fn fill_pack(
    store: &Store,
    inst: &Instance,
    index: &PackIndex,
    pack: &Path,
    sink: &dyn EventSink,
    task_id: &str,
) -> Result<()> {
    let game_dir = store.paths.game_dir(&inst.id);
    let mut tasks = vec![];
    for f in &index.files {
        if f.env.as_ref().and_then(|e| e.client.as_deref()) == Some("unsupported") {
            continue;
        }
        let rel = safe_rel(&f.path).ok_or_else(|| anyhow!("The modpack tries to write to an unsafe path: {}", f.path))?;
        let url = f
            .downloads
            .iter()
            .find(|u| host_allowed(u))
            .ok_or_else(|| anyhow!("No allowed download source for {}", f.path))?;
        if f.hashes.sha512.is_none() && f.hashes.sha1.is_none() {
            return Err(anyhow!("{} has no checksum, refusing to download it", f.path));
        }
        tasks.push(
            DlTask::new(url.clone(), game_dir.join(rel))
                .with_sha1(f.hashes.sha1.clone())
                .with_sha512(f.hashes.sha512.clone())
                .with_size(Some(f.file_size).filter(|s| *s > 0)),
        );
    }
    let task_id = task_id.to_string();
    emit_progress(sink, &task_id, "Downloading modpack files", 0, tasks.len() as u64);
    download_many(tasks, 12, |d, t| emit_progress(sink, &task_id, "Downloading modpack files", d, t)).await?;

    emit_progress(sink, &task_id, "Applying modpack overrides", 0, 0);
    let p = pack.to_path_buf();
    let g = game_dir.clone();
    tokio::task::spawn_blocking(move || extract_overrides(&p, &g)).await??;
    Ok(())
}

/// Downloads a modpack version from Modrinth and installs it.
pub async fn install_modpack(
    store: &Store,
    project_id: &str,
    version_id: Option<&str>,
    name: Option<&str>,
    group: &str,
    sink: &dyn EventSink,
) -> Result<Instance> {
    let version = match version_id.filter(|v| !v.is_empty()) {
        Some(v) => get_version(v).await?,
        None => {
            let vs = list_versions(project_id, &[], None).await?;
            pick_best(&vs).cloned().ok_or_else(|| anyhow!("This modpack has no versions"))?
        }
    };
    let file = version
        .files
        .iter()
        .find(|f| f.filename.ends_with(".mrpack"))
        .or_else(|| version.primary_file())
        .ok_or_else(|| anyhow!("This modpack version has no file"))?
        .clone();
    if !host_allowed(&file.url) {
        return Err(anyhow!("Disallowed download host for modpack: {}", file.url));
    }
    let proj = get_project(project_id).await.ok();
    let tmp_dir = store.paths.root.join("downloads");
    tokio::fs::create_dir_all(&tmp_dir).await?;
    let dest = crate::paths::unique_tmp_path(&tmp_dir.join(safe_filename(&file.filename)?), "mrpack");
    emit_progress(sink, project_id, "Downloading modpack", 0, 0);
    download_file(
        &DlTask::new(file.url.clone(), dest.clone())
            .with_sha1(file.hashes.sha1.clone())
            .with_sha512(file.hashes.sha512.clone())
            .with_size(Some(file.size).filter(|s| *s > 0)),
    )
    .await?;
    let display = name
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| proj.as_ref().map(|p| p.title.clone()));
    let res = install_mrpack_file(store, &dest, display.as_deref(), group, sink, project_id).await;
    let _ = tokio::fs::remove_file(&dest).await;
    let mut inst = res?;
    if let Some(p) = proj {
        inst.notes = format!("Modpack: {} {}", p.title, version.version_number);
        store.save_instance(&inst)?;
    }
    Ok(inst)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigratingMod {
    pub filename: String,
    pub title: String,
    pub project_id: String,
    pub from_version: String,
    pub to_version_id: String,
    pub to_version_number: String,
    pub to_filename: String,
    pub url: String,
    pub sha1: Option<String>,
    pub sha512: Option<String>,
    pub size: u64,
    pub enabled: bool,
    pub explicit: bool,
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncompatibleMod {
    pub filename: String,
    pub title: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionMigrationPlan {
    pub target_mc_version: String,
    pub target_loader: String,
    pub compatible: Vec<MigratingMod>,
    pub incompatible: Vec<IncompatibleMod>,
}

/// Checks every installed mod against `(target_mc, target_loader)` and splits them into
/// mods that can be automatically upgraded/downgraded and mods that have no compatible build.
pub async fn plan_version_migration(
    store: &crate::store::Store,
    inst_id: &str,
    target_mc: &str,
    target_loader: &str,
) -> Result<VersionMigrationPlan> {
    validate_inst_id(inst_id)?;
    let installed = list_mods(&store.paths, inst_id).await?;
    let filter = loader_filter(target_loader);
    let mut compatible = Vec::new();
    let mut incompatible = Vec::new();

    if filter.is_empty() {
        for m in installed {
            incompatible.push(IncompatibleMod {
                filename: m.filename,
                title: m.title,
                reason: "Vanilla has no mod loader".into(),
            });
        }
        return Ok(VersionMigrationPlan {
            target_mc_version: target_mc.to_string(),
            target_loader: target_loader.to_string(),
            compatible,
            incompatible,
        });
    }

    for m in installed {
        let Some(pid) = m.project_id.clone() else {
            incompatible.push(IncompatibleMod {
                filename: m.filename,
                title: m.title,
                reason: "Unrecognized local jar — cannot auto-migrate".into(),
            });
            continue;
        };

        let versions_res = if pid.starts_with("cf:") {
            crate::curseforge::list_versions(store, &pid, &filter, Some(target_mc)).await
        } else {
            list_versions(&pid, &filter, Some(target_mc)).await
        };

        let best = match versions_res {
            Ok(vs) => pick_best(&vs).cloned(),
            Err(_) => None,
        };

        let Some(v) = best else {
            incompatible.push(IncompatibleMod {
                filename: m.filename,
                title: m.title,
                reason: format!("No build for Minecraft {target_mc} ({target_loader})"),
            });
            continue;
        };

        let Some(f) = v.primary_file().cloned() else {
            incompatible.push(IncompatibleMod {
                filename: m.filename,
                title: m.title,
                reason: format!("Version {} has no downloadable file", v.version_number),
            });
            continue;
        };

        if safe_filename(&f.filename).is_err() {
            incompatible.push(IncompatibleMod {
                filename: m.filename,
                title: m.title,
                reason: "Unsafe filename in remote release".into(),
            });
            continue;
        }

        compatible.push(MigratingMod {
            filename: m.filename,
            title: m.title,
            project_id: pid,
            from_version: m.version_number.unwrap_or_else(|| "unknown".into()),
            to_version_id: v.id,
            to_version_number: v.version_number,
            to_filename: f.filename,
            url: f.url,
            sha1: f.hashes.sha1,
            sha512: f.hashes.sha512,
            size: f.size,
            enabled: m.enabled,
            explicit: m.explicit,
            icon_url: m.icon_url,
        });
    }

    Ok(VersionMigrationPlan {
        target_mc_version: target_mc.to_string(),
        target_loader: target_loader.to_string(),
        compatible,
        incompatible,
    })
}

/// Applies a confirmed `VersionMigrationPlan`: downloads compatible builds, moves old/incompatible
/// jars to `mods-backup/`, and updates `mods.json`.
pub async fn apply_version_migration(
    paths: &Paths,
    inst_id: &str,
    plan: &VersionMigrationPlan,
    sink: &dyn EventSink,
) -> Result<()> {
    validate_inst_id(inst_id)?;
    let dir = mods_dir(paths, inst_id);
    let backup = paths.instance_dir(inst_id).join("mods-backup");
    tokio::fs::create_dir_all(&dir).await?;
    tokio::fs::create_dir_all(&backup).await?;

    let mut manifest = load_manifest(paths, inst_id);
    let total = (plan.compatible.len() + plan.incompatible.len()) as u64;
    let mut done: u64 = 0;

    // 1. Move incompatible mods out of active mods/ into mods-backup/
    for inc in &plan.incompatible {
        if let Ok(old_name) = safe_filename(&inc.filename) {
            let src = dir.join(&old_name);
            if src.is_file() {
                let old_hash = file_sha1(&src).ok();
                move_to_backup(&src, &backup, &old_name)?;
                if let Some(h) = old_hash {
                    manifest.mods.remove(&h);
                }
            }
        }
        done += 1;
        emit_progress(sink, inst_id, "Migrating mods", done, total);
    }

    // 2. Download compatible target versions to a staging path, back up old jars, then swap in
    for cm in &plan.compatible {
        let old_name = safe_filename(&cm.filename)?;
        let base_new = safe_filename(&cm.to_filename)?;
        let target_name = if cm.enabled || base_new.ends_with(".disabled") {
            base_new.clone()
        } else {
            format!("{base_new}.disabled")
        };

        let src_old = dir.join(&old_name);
        let old_hash = if src_old.is_file() {
            file_sha1(&src_old).ok()
        } else {
            None
        };

        // Skip re-download only if the exact same jar AND verified hash are already in place
        let dest = dir.join(&target_name);
        let hash_matches = if let Some(want_sha512) = cm.sha512.as_deref().filter(|s| !s.is_empty()) {
            crate::download::file_sha512(&dest)
                .map(|h| h.eq_ignore_ascii_case(want_sha512))
                .unwrap_or(false)
        } else if let Some(want_sha1) = cm.sha1.as_deref().filter(|s| !s.is_empty()) {
            file_sha1(&dest)
                .map(|h| h.eq_ignore_ascii_case(want_sha1))
                .unwrap_or(false)
        } else {
            false
        };
        let already_exact = old_name == target_name && dest.is_file() && hash_matches;
        if !already_exact {
            let staged = crate::paths::unique_tmp_path(&dest, "part");
            download_file(
                &DlTask::new(cm.url.clone(), staged.clone())
                    .with_sha1(cm.sha1.clone())
                    .with_sha512(cm.sha512.clone())
                    .with_size(Some(cm.size).filter(|s| *s > 0)),
            )
            .await?;
            let backed_up = if src_old.is_file() {
                Some(move_to_backup(&src_old, &backup, &old_name)?)
            } else {
                None
            };
            if let Err(e) = std::fs::rename(&staged, &dest) {
                let _ = std::fs::remove_file(&staged);
                if let Some(bak) = backed_up {
                    let _ = std::fs::rename(&bak, &src_old);
                }
                return Err(e.into());
            }
        }

        if let Some(h) = old_hash {
            manifest.mods.remove(&h);
        }
        manifest.mods.retain(|_, r| r.project_id != cm.project_id);
        let hash = match &cm.sha1 {
            Some(h) if !h.is_empty() => h.clone(),
            _ => file_sha1(&dest)?,
        };
        manifest.mods.insert(
            hash,
            ModRecord {
                project_id: cm.project_id.clone(),
                version_id: cm.to_version_id.clone(),
                version_number: cm.to_version_number.clone(),
                title: cm.title.clone(),
                icon_url: cm.icon_url.clone(),
                explicit: cm.explicit,
            },
        );
        done += 1;
        emit_progress(sink, inst_id, "Migrating mods", done, total);
    }

    save_manifest(paths, inst_id, &manifest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_paths() {
        assert!(safe_rel("mods/sodium.jar").is_some());
        assert!(safe_rel("config\\a\\b.toml").is_some());
        assert!(safe_rel("../evil.jar").is_none());
        assert!(safe_rel("mods/../../evil.jar").is_none());
        assert!(safe_rel("/etc/passwd").is_none());
        assert!(safe_rel("C:/Windows/x.dll").is_none());
        assert!(safe_rel("").is_none());
    }

    #[test]
    fn filenames_are_checked() {
        assert!(safe_filename("sodium-0.6.jar").is_ok());
        assert!(safe_filename("../a.jar").is_err());
        assert!(safe_filename("a/b.jar").is_err());
    }

    #[test]
    fn picks_release_over_beta() {
        let v = |id: &str, t: &str| Version { id: id.into(), version_type: t.into(), ..Default::default() };
        let list = vec![v("b", "beta"), v("r", "release"), v("a", "alpha")];
        assert_eq!(pick_best(&list).unwrap().id, "r");
    }

    #[test]
    fn loaders_map() {
        assert_eq!(loader_filter("quilt"), vec!["quilt", "fabric"]);
        assert!(loader_filter("vanilla").is_empty());
    }

    #[test]
    fn fps_mod_detection_catches_untracked_and_equivalent_jars() {
        let base = std::env::temp_dir().join(format!("smcraft-fps-detect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let paths = Paths::new(base.clone());
        let mods = mods_dir(&paths, "pack");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("sodium-extra-0.5.9+mc1.20.1.jar"), b"x").unwrap();
        std::fs::write(mods.join("ferritecore-6.0.1-fabric.jar.disabled"), b"x").unwrap();
        assert!(has_fps_mod_installed(&paths, "pack", "sodium-extra"));
        assert!(has_fps_mod_installed(&paths, "pack", "ferrite-core"));
        // sodium-extra must not falsely mark sodium itself as installed
        assert!(!has_fps_mod_installed(&paths, "pack", "sodium"));
        std::fs::write(mods.join("embeddium-0.3.31+mc1.20.1.jar"), b"x").unwrap();
        assert!(has_fps_mod_installed(&paths, "pack", "sodium"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn install_jar_files_copies_and_rejects_bad_extensions() {
        let base = std::env::temp_dir().join(format!("smcraft-modjar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let paths = Paths::new(base.clone());
        let src_dir = base.join("src");
        std::fs::create_dir_all(&src_dir).unwrap();
        let jar = src_dir.join("iris-1.8.0.jar");
        let txt = src_dir.join("readme.txt");
        std::fs::write(&jar, b"jar-bytes").unwrap();
        std::fs::write(&txt, b"nope").unwrap();

        let added = install_jar_files(&paths, "pack", &[jar]).unwrap();
        assert_eq!(added, vec!["iris-1.8.0.jar"]);
        assert_eq!(list_mod_files_sync(&paths, "pack").len(), 1);
        assert!(install_jar_files(&paths, "pack", &[txt]).is_err());

        set_mod_enabled(&paths, "pack", "iris-1.8.0.jar", false).unwrap();
        assert!(!list_mod_files_sync(&paths, "pack")[0].enabled);
        remove_mod(&paths, "pack", "iris-1.8.0.jar.disabled").unwrap();
        assert!(list_mod_files_sync(&paths, "pack").is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn screen_mods_flags_duplicates_and_bad_mods() {
        let base = std::env::temp_dir().join(format!("smcraft-screen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let paths = Paths::new(base.clone());
        let mods = mods_dir(&paths, "pack");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("sodium-fabric-0.5.8.jar"), b"x").unwrap();
        std::fs::write(mods.join("sodium-fabric-0.6.0.jar"), b"x").unwrap();
        std::fs::write(mods.join("OptiFine_1.20.1.jar"), b"x").unwrap();
        let w = screen_mods(&paths, "pack");
        assert!(w.iter().any(|s| s.contains("Duplicate/shadowed")));
        assert!(w.iter().any(|s| s.contains("OptiFine")));
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Pre-launch mod screening: flags duplicate/shadowed jars and known laggy/conflicting mods.
pub fn screen_mods(paths: &Paths, id: &str) -> Vec<String> {
    let dir = mods_dir(paths, id);
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut jars: Vec<String> = rd
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            (n.ends_with(".jar") && e.path().is_file()).then_some(n)
        })
        .collect();
    jars.sort();
    let mut warnings = Vec::new();
    let mut by_base: HashMap<String, Vec<String>> = HashMap::new();
    let mut has_sodium = false;
    let mut has_ferrite = false;
    let mut has_starlight = false;
    for j in &jars {
        let lower = j.to_ascii_lowercase();
        if lower.contains("sodium") || lower.contains("embeddium") {
            has_sodium = true;
        }
        if lower.contains("ferrite") {
            has_ferrite = true;
        }
        if lower.contains("starlight") || lower.contains("scalpel") {
            has_starlight = true;
        }
        let stem = lower.strip_suffix(".jar").unwrap_or(&lower);
        let base = stem
            .split(['-', '_'])
            .take_while(|seg| !seg.chars().next().is_some_and(|c| c.is_ascii_digit()) && !seg.starts_with("mc1."))
            .collect::<Vec<_>>()
            .join("-");
        let key = if base.is_empty() { stem.to_string() } else { base };
        by_base.entry(key).or_default().push(j.clone());
    }
    for (base, files) in by_base {
        if files.len() > 1 {
            warnings.push(format!("Duplicate/shadowed mod '{base}': {}", files.join(", ")));
        }
    }
    const BAD_MODS: [(&str, &str); 5] = [
        ("performant", "Performant is known to cause chunk/AI bugs on modern MC"),
        ("betterfps", "BetterFPS causes rendering glitches and hurts modern FPS"),
        ("smoothfont", "SmoothFont adds heavy CPU overhead per frame"),
        ("fastcraft", "FastCraft is obsolete and incompatible with modern loaders"),
        ("optifine", "OptiFine conflicts with Sodium/Embeddium and modern Fabric mods"),
    ];
    for j in &jars {
        let lower = j.to_ascii_lowercase();
        for (needle, reason) in BAD_MODS {
            if lower.contains(needle) && (needle != "optifine" || has_sodium) {
                warnings.push(format!("Mod warning ({j}): {reason}"));
            }
        }
        if has_ferrite && lower.contains("foamfix") {
            warnings.push(format!("Redundant mod ({j}): FoamFix overlaps with FerriteCore"));
        }
        if has_starlight && lower.contains("phosphor") {
            warnings.push(format!("Redundant mod ({j}): Phosphor is superseded by Starlight"));
        }
    }
    warnings.extend(check_installed_compatibility(paths, id));
    warnings
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModJarMeta {
    pub id: String,
    pub version: String,
    pub depends: Vec<(String, String)>,
    pub conflicts: Vec<String>,
    pub min_java: Option<u32>,
}

fn parse_java_min_constraint(constraint: &str) -> Option<u32> {
    let mut best: Option<u32> = None;
    for tok in constraint.split_whitespace() {
        let digits: String = tok.trim_start_matches(|c: char| !c.is_ascii_digit()).chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(v) = digits.parse::<u32>() {
            if tok.starts_with('>') && !tok.starts_with(">=") {
                best = Some(best.map_or(v + 1, |b| b.max(v + 1)));
            } else if !tok.starts_with('<') {
                best = Some(best.map_or(v, |b| b.max(v)));
            }
        }
    }
    best
}

fn json_constraint_str(val: &serde_json::Value) -> String {
    match val {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(arr) => arr.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(" || "),
        _ => "*".into(),
    }
}

/// Reads `fabric.mod.json`, `quilt.mod.json`, or `META-INF/*mods.toml` inside a mod `.jar`.
pub fn read_jar_meta(jar_path: &Path) -> Option<ModJarMeta> {
    use std::io::Read;
    let f = std::fs::File::open(jar_path).ok()?;
    let mut zip = zip::ZipArchive::new(f).ok()?;

    if let Ok(mut entry) = zip.by_name("fabric.mod.json") {
        let mut s = String::new();
        entry.by_ref().take(512 * 1024).read_to_string(&mut s).ok()?;
        let v: serde_json::Value = serde_json::from_str(&s).ok()?;
        let mut meta = ModJarMeta {
            id: v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            version: v.get("version").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            ..Default::default()
        };
        if let Some(deps) = v.get("depends").and_then(|x| x.as_object()) {
            for (k, val) in deps {
                let c = json_constraint_str(val);
                if k == "java" {
                    meta.min_java = parse_java_min_constraint(&c);
                } else {
                    meta.depends.push((k.clone(), c));
                }
            }
        }
        for field in ["breaks", "conflicts"] {
            if let Some(obj) = v.get(field).and_then(|x| x.as_object()) {
                for k in obj.keys() {
                    if !meta.conflicts.contains(k) {
                        meta.conflicts.push(k.clone());
                    }
                }
            }
        }
        return (!meta.id.is_empty()).then_some(meta);
    }

    if let Ok(mut entry) = zip.by_name("quilt.mod.json") {
        let mut s = String::new();
        entry.by_ref().take(512 * 1024).read_to_string(&mut s).ok()?;
        let v: serde_json::Value = serde_json::from_str(&s).ok()?;
        let ql = v.get("quilt_loader")?;
        let mut meta = ModJarMeta {
            id: ql.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            version: ql.get("version").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            ..Default::default()
        };
        if let Some(deps) = ql.get("depends").and_then(|x| x.as_array()) {
            for d in deps {
                if let Some(id) = d.get("id").and_then(|x| x.as_str()) {
                    let c = d.get("versions").map(json_constraint_str).unwrap_or_else(|| "*".into());
                    if id == "java" {
                        meta.min_java = parse_java_min_constraint(&c);
                    } else {
                        meta.depends.push((id.to_string(), c));
                    }
                }
            }
        }
        return (!meta.id.is_empty()).then_some(meta);
    }

    for name in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Ok(mut entry) = zip.by_name(name) {
            let mut s = String::new();
            entry.by_ref().take(512 * 1024).read_to_string(&mut s).ok()?;
            let mut id = String::new();
            let mut ver = String::new();
            for line in s.lines() {
                let t = line.trim();
                if id.is_empty() && t.starts_with("modId") {
                    if let Some((_, r)) = t.split_once('=') {
                        id = r.trim().trim_matches('"').to_string();
                    }
                } else if ver.is_empty() && t.starts_with("version") {
                    if let Some((_, r)) = t.split_once('=') {
                        ver = r.trim().trim_matches('"').to_string();
                    }
                }
            }
            if !id.is_empty() {
                return Some(ModJarMeta { id, version: ver, ..Default::default() });
            }
        }
    }
    None
}

/// Scans all enabled `.jar` files in `mods_dir` and returns the highest required Java major version.
pub fn scan_mods_dir_java_requirement(mods_dir: &Path) -> u32 {
    let Ok(rd) = std::fs::read_dir(mods_dir) else { return 0 };
    let mut max_java = 0u32;
    for e in rd.flatten() {
        let p = e.path();
        if p.is_file() && p.extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("jar")) {
            if let Some(meta) = read_jar_meta(&p) {
                if let Some(j) = meta.min_java {
                    max_java = max_java.max(j);
                }
            }
        }
    }
    max_java
}

pub fn required_java_for_instance(paths: &Paths, inst_id: &str, mc_min_java: u32) -> u32 {
    mc_min_java.max(scan_mods_dir_java_requirement(&mods_dir(paths, inst_id)))
}

fn parse_ver_tuple(v: &str) -> Vec<u64> {
    let core = v.split(['+', '-']).next().unwrap_or(v).trim();
    core.split('.').filter_map(|p| p.parse::<u64>().ok()).collect()
}

fn cmp_ver(a: &str, b: &str) -> std::cmp::Ordering {
    let va = parse_ver_tuple(a);
    let vb = parse_ver_tuple(b);
    let len = va.len().max(vb.len());
    for i in 0..len {
        let x = *va.get(i).unwrap_or(&0);
        let y = *vb.get(i).unwrap_or(&0);
        match x.cmp(&y) {
            std::cmp::Ordering::Equal => continue,
            ord => return ord,
        }
    }
    std::cmp::Ordering::Equal
}

pub fn version_satisfies(ver: &str, constraint: &str) -> bool {
    let c = constraint.trim();
    if c.is_empty() || c == "*" {
        return true;
    }
    for branch in c.split("||") {
        let mut ok = true;
        for part in branch.split_whitespace() {
            let p = part.trim();
            if p.is_empty() || p == "*" {
                continue;
            }
            let matched = if let Some(req) = p.strip_prefix(">=") {
                cmp_ver(ver, req) != std::cmp::Ordering::Less
            } else if let Some(req) = p.strip_prefix("<=") {
                cmp_ver(ver, req) != std::cmp::Ordering::Greater
            } else if let Some(req) = p.strip_prefix('>') {
                cmp_ver(ver, req) == std::cmp::Ordering::Greater
            } else if let Some(req) = p.strip_prefix('<') {
                cmp_ver(ver, req) == std::cmp::Ordering::Less
            } else if let Some(req) = p.strip_prefix('=') {
                cmp_ver(ver, req) == std::cmp::Ordering::Equal
            } else if let Some(req) = p.strip_prefix('^') {
                let va = parse_ver_tuple(ver);
                let vb = parse_ver_tuple(req);
                cmp_ver(ver, req) != std::cmp::Ordering::Less && va.first() == vb.first()
            } else if let Some(req) = p.strip_prefix('~') {
                let va = parse_ver_tuple(ver);
                let vb = parse_ver_tuple(req);
                cmp_ver(ver, req) != std::cmp::Ordering::Less && va.first() == vb.first() && va.get(1) == vb.get(1)
            } else {
                cmp_ver(ver, p) == std::cmp::Ordering::Equal
            };
            if !matched {
                ok = false;
                break;
            }
        }
        if ok {
            return true;
        }
    }
    false
}

/// Solves version constraints across all candidates, preferring `release` over `beta`/`alpha`.
pub fn solve_compatible_version<'a>(versions: &'a [Version], constraints: &[&str]) -> Option<&'a Version> {
    let filtered: Vec<&Version> = versions
        .iter()
        .filter(|v| constraints.iter().all(|c| version_satisfies(&v.version_number, c)))
        .collect();
    for t in ["release", "beta", "alpha"] {
        if let Some(v) = filtered.iter().copied().find(|v| v.version_type == t) {
            return Some(v);
        }
    }
    filtered.into_iter().next()
}

pub fn check_installed_compatibility(paths: &Paths, id: &str) -> Vec<String> {
    let dir = mods_dir(paths, id);
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut metas: Vec<(String, ModJarMeta)> = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if p.is_file() && p.extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("jar")) {
            if let Some(m) = read_jar_meta(&p) {
                let fn_str = e.file_name().to_string_lossy().to_string();
                metas.push((fn_str, m));
            }
        }
    }
    let mut installed_by_id: HashMap<&str, (&str, &str)> = HashMap::new();
    for (fname, m) in &metas {
        installed_by_id.insert(m.id.as_str(), (fname.as_str(), m.version.as_str()));
    }
    let mut warnings = Vec::new();
    let ignore_builtin = ["minecraft", "java", "fabricloader", "quilt_loader", "forge", "neoforge"];
    for (fname, m) in &metas {
        for c in &m.conflicts {
            if let Some((other_fn, _)) = installed_by_id.get(c.as_str()) {
                warnings.push(format!("Conflict ({fname}): incompatible with {c} ({other_fn})"));
            }
        }
        for (dep_id, constraint) in &m.depends {
            if ignore_builtin.contains(&dep_id.as_str()) {
                continue;
            }
            match installed_by_id.get(dep_id.as_str()) {
                None => {
                    if dep_id == "fabric-api" || dep_id == "cloth-config" {
                        warnings.push(format!("Missing dependency ({fname}): requires {dep_id} ({constraint})"));
                    }
                }
                Some((dep_fn, dep_ver)) => {
                    if !version_satisfies(dep_ver, constraint) {
                        warnings.push(format!(
                            "Version mismatch ({fname}): requires {dep_id} {constraint}, but {dep_fn} is {dep_ver}"
                        ));
                    }
                }
            }
        }
    }
    warnings
}

#[cfg(test)]
mod solver_tests {
    use super::*;

    fn mk_ver(id: &str, num: &str, kind: &str) -> Version {
        Version {
            id: id.into(),
            project_id: "p".into(),
            name: num.into(),
            version_number: num.into(),
            version_type: kind.into(),
            game_versions: vec![],
            loaders: vec![],
            files: vec![],
            dependencies: vec![],
            date_published: String::new(),
            downloads: 0,
        }
    }

    #[test]
    fn solver_picks_compatible_sodium_and_prefers_release() {
        let sodium_versions = vec![
            mk_ver("v15", "0.8.15", "release"),
            mk_ver("v13b", "0.8.13-beta.1", "beta"),
            mk_ver("v12", "0.8.12", "release"),
            mk_ver("v11", "0.8.11", "release"),
        ];
        let picked = solve_compatible_version(&sodium_versions, &[">=0.8.11 <=0.8.12"]).unwrap();
        assert_eq!(picked.version_number, "0.8.12");

        let mixed = vec![
            mk_ver("b1", "0.4.3-beta13", "beta"),
            mk_ver("r1", "0.4.2", "release"),
        ];
        let rel = solve_compatible_version(&mixed, &["*"]).unwrap();
        assert_eq!(rel.version_number, "0.4.2");
    }

    #[test]
    fn jar_meta_detects_java_requirement_and_conflicts() {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!("sc-jar-meta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mods = root.join("instances").join("demo").join(".minecraft").join("mods");
        std::fs::create_dir_all(&mods).unwrap();

        let write_jar = |name: &str, json: &str| {
            let f = std::fs::File::create(mods.join(name)).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            zw.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
            zw.write_all(json.as_bytes()).unwrap();
            zw.finish().unwrap();
        };

        write_jar("c2me-math.jar", r#"{"id":"c2me-math","version":"0.3.0","depends":{"java":">=22"}}"#);
        write_jar("nvidium.jar", r#"{"id":"nvidium","version":"0.4.2","depends":{"sodium":">=0.8.11 <=0.8.12"},"breaks":{"iris":"*"}}"#);
        write_jar("sodium.jar", r#"{"id":"sodium","version":"0.8.15"}"#);
        write_jar("iris.jar", r#"{"id":"iris","version":"1.8.0"}"#);

        let paths = Paths::new(root.clone());
        assert_eq!(required_java_for_instance(&paths, "demo", 21), 22);
        let warns = check_installed_compatibility(&paths, "demo");
        assert!(warns.iter().any(|w| w.contains("nvidium") && w.contains("sodium")));
        assert!(warns.iter().any(|w| w.contains("iris")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
