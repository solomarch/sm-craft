//! CurseForge: search mods & modpacks, resolve dependencies, install, and import
//! CurseForge `.zip` packs (`manifest.json` + overrides).
//!
//! Uses CurseForge Core API v1 (`https://api.curseforge.com/v1`), which requires
//! an `x-api-key` header configured in Settings (`curseforgeApiKey`) or via
//! `SOLOCRAFT_CURSEFORGE_KEY` / `CURSEFORGE_API_KEY`.

use crate::download::{client, download_file, download_many, file_sha1, DlTask};
use crate::events::{emit_progress, EventSink};
use crate::models::Instance;
use crate::modrinth::{
    installed_project_ids, load_manifest, mods_dir, safe_filename, safe_rel, save_manifest, Hashes,
    ModRecord, PlannedMod, Project, SearchHit, SearchQuery, SearchResult, VFile, Version,
};
use crate::store::Store;
use anyhow::{anyhow, Context, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

const GAME_MINECRAFT: u32 = 432;
const CLASS_MODS: u32 = 6;
const CLASS_MODPACKS: u32 = 4471;

fn api_base() -> Result<String> {
    match std::env::var("CURSEFORGE_API") {
        Ok(v) if !v.trim().is_empty() => {
            if !crate::paths::url_matches_host(&v, &["api.curseforge.com"], true) {
                return Err(anyhow!(
                    "CURSEFORGE_API must use https://api.curseforge.com or loopback HTTP"
                ));
            }
            Ok(v)
        }
        _ => Ok("https://api.curseforge.com/v1".into()),
    }
}

fn cf_api_is_loopback_http() -> bool {
    std::env::var("CURSEFORGE_API").is_ok_and(|v| {
        v.to_ascii_lowercase().starts_with("http://")
            && crate::paths::url_matches_host(&v, &[], true)
    })
}

fn validate_cf_id<'a>(raw: &'a str, label: &str) -> Result<&'a str> {
    let id = raw.strip_prefix("cf:").unwrap_or(raw);
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(anyhow!("Invalid CurseForge {label}: {raw}"));
    }
    Ok(id)
}

fn download_url_allowed(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    if cf_api_is_loopback_http()
        && lower.starts_with("http://")
        && crate::paths::url_matches_host(url, &[], true)
    {
        return true;
    }
    let Some(rest) = lower.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    !authority.is_empty() && !authority.contains('@')
}

pub fn resolve_api_key(store: Option<&Store>) -> Result<String> {
    for env_name in ["SMCRAFT_CURSEFORGE_KEY", "SOLOCRAFT_CURSEFORGE_KEY", "CURSEFORGE_API_KEY"] {
        if let Ok(v) = std::env::var(env_name) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return Ok(trimmed.to_string());
            }
        }
    }
    if let Some(s) = store {
        let settings = s.load_settings();
        let trimmed = settings.curseforge_api_key.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }
    if let Some(baked) = option_env!("SMCRAFT_CURSEFORGE_KEY").or(option_env!("SOLOCRAFT_CURSEFORGE_KEY")) {
        let trimmed = baked.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }
    Err(anyhow!(
        "CurseForge API key missing. Build with SOLOCRAFT_CURSEFORGE_KEY or set CURSEFORGE_API_KEY."
    ))
}

fn cf_loader_type(loader: &str) -> Option<u32> {
    match loader.to_lowercase().as_str() {
        "forge" => Some(1),
        "cauldron" => Some(2),
        "liteloader" => Some(3),
        "fabric" => Some(4),
        "quilt" => Some(5),
        "neoforge" => Some(6),
        _ => None,
    }
}

fn cf_sort_field(sort: &str) -> u32 {
    match sort {
        "relevance" => 1, // Featured
        "follows" => 2,   // Popularity
        "updated" => 3,   // LastUpdated
        "newest" => 11,   // ReleasedDate
        _ => 6,           // TotalDownloads
    }
}

fn extract_loaders(game_versions: &[String]) -> (Vec<String>, Vec<String>) {
    let mut loaders = vec![];
    let mut mc = vec![];
    for gv in game_versions {
        match gv.to_lowercase().as_str() {
            "fabric" | "forge" | "quilt" | "neoforge" => {
                let l = gv.to_lowercase();
                if !loaders.contains(&l) {
                    loaders.push(l);
                }
            }
            "client" | "server" => {}
            _ => mc.push(gv.clone()),
        }
    }
    (loaders, mc)
}

async fn cf_get<T: DeserializeOwned>(key: &str, path: &str, query: &[(&str, String)]) -> Result<T> {
    let base = api_base()?;
    let url = format!("{base}{path}");
    let r = client()
        .get(&url)
        .header("x-api-key", key)
        .header("Accept", "application/json")
        .query(query)
        .send()
        .await
        .with_context(|| format!("connecting to CurseForge ({url})"))?;
    let status = r.status();
    if status.as_u16() == 403 {
        return Err(anyhow!(
            "CurseForge rejected your API key (HTTP 403). Verify it in Settings → CurseForge API Key."
        ));
    }
    if !status.is_success() {
        return Err(anyhow!("CurseForge returned HTTP {status} for {path}"));
    }
    Ok(r.json().await.context("reading CurseForge response")?)
}

async fn cf_post<T: DeserializeOwned, B: Serialize>(key: &str, path: &str, body: &B) -> Result<T> {
    let base = api_base()?;
    let url = format!("{base}{path}");
    let r = client()
        .post(&url)
        .header("x-api-key", key)
        .header("Accept", "application/json")
        .json(body)
        .send()
        .await
        .with_context(|| format!("connecting to CurseForge ({url})"))?;
    let status = r.status();
    if status.as_u16() == 403 {
        return Err(anyhow!(
            "CurseForge rejected your API key (HTTP 403). Verify it in Settings → CurseForge API Key."
        ));
    }
    if !status.is_success() {
        return Err(anyhow!("CurseForge returned HTTP {status} for {path}"));
    }
    Ok(r.json().await.context("reading CurseForge response")?)
}

// ---------- CurseForge Wire Shapes ----------

#[derive(Deserialize)]
struct CfEnvelope<T> {
    data: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfSearchResp {
    data: Vec<CfMod>,
    pagination: CfPagination,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CfPagination {
    index: u32,
    page_size: u32,
    total_count: u32,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CfMod {
    id: u64,
    name: String,
    slug: String,
    summary: String,
    download_count: u64,
    thumbs_up_count: u64,
    date_modified: String,
    logo: Option<CfLogo>,
    authors: Vec<CfAuthor>,
    categories: Vec<CfCategory>,
    links: Option<CfLinks>,
    latest_files_indexes: Vec<CfFileIndex>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CfLogo {
    thumbnail_url: Option<String>,
    url: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CfAuthor {
    name: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CfCategory {
    name: String,
    slug: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CfLinks {
    website_url: Option<String>,
    issues_url: Option<String>,
    source_url: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CfFileIndex {
    game_version: String,
    mod_loader: Option<u32>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
struct CfFile {
    id: u64,
    mod_id: u64,
    display_name: String,
    file_name: String,
    release_type: u32,
    file_date: String,
    file_length: u64,
    download_url: Option<String>,
    hashes: Vec<CfHash>,
    game_versions: Vec<String>,
    dependencies: Vec<CfDep>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
struct CfHash {
    value: String,
    algo: u32, // 1 = SHA1, 2 = MD5
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
struct CfDep {
    mod_id: u64,
    relation_type: u32, // 3 = RequiredDependency
}

fn map_mod_to_hit(m: &CfMod, project_type: &str) -> SearchHit {
    SearchHit {
        project_id: m.id.to_string(),
        slug: m.slug.clone(),
        title: m.name.clone(),
        description: m.summary.clone(),
        icon_url: m
            .logo
            .as_ref()
            .and_then(|l| l.thumbnail_url.clone().or_else(|| l.url.clone())),
        downloads: m.download_count,
        follows: m.thumbs_up_count,
        author: m
            .authors
            .first()
            .map(|a| a.name.clone())
            .unwrap_or_else(|| "CurseForge".into()),
        categories: m
            .categories
            .iter()
            .map(|c| {
                if !c.slug.is_empty() {
                    c.slug.clone()
                } else {
                    c.name.clone()
                }
            })
            .collect(),
        project_type: project_type.to_string(),
        date_modified: m.date_modified.clone(),
    }
}

fn map_mod_to_project(m: CfMod) -> Project {
    let mut game_versions = vec![];
    let mut loaders = vec![];
    for idx in &m.latest_files_indexes {
        if !idx.game_version.is_empty() && !game_versions.contains(&idx.game_version) {
            game_versions.push(idx.game_version.clone());
        }
        let l = match idx.mod_loader {
            Some(1) => Some("forge"),
            Some(4) => Some("fabric"),
            Some(5) => Some("quilt"),
            Some(6) => Some("neoforge"),
            _ => None,
        };
        if let Some(ls) = l {
            let s = ls.to_string();
            if !loaders.contains(&s) {
                loaders.push(s);
            }
        }
    }
    Project {
        id: m.id.to_string(),
        slug: m.slug,
        title: m.name,
        description: m.summary.clone(),
        body: m.summary,
        icon_url: m.logo.and_then(|l| l.thumbnail_url.or(l.url)),
        downloads: m.download_count,
        followers: m.thumbs_up_count,
        categories: m.categories.into_iter().map(|c| c.name).collect(),
        game_versions,
        loaders,
        source_url: m
            .links
            .as_ref()
            .and_then(|l| l.source_url.clone().or_else(|| l.website_url.clone())),
        issues_url: m.links.and_then(|l| l.issues_url),
    }
}

fn map_file_to_version(f: &CfFile) -> Version {
    let (loaders, mc) = extract_loaders(&f.game_versions);
    let version_type = match f.release_type {
        1 => "release",
        2 => "beta",
        _ => "alpha",
    }
    .to_string();
    let sha1 = f
        .hashes
        .iter()
        .find(|h| h.algo == 1 && !h.value.is_empty())
        .map(|h| h.value.clone());
    let mut files = vec![];
    if let Some(url) = f.download_url.clone().filter(|u| !u.is_empty()) {
        files.push(VFile {
            url,
            filename: f.file_name.clone(),
            primary: true,
            size: f.file_length,
            hashes: Hashes { sha1, sha512: None },
        });
    }
    Version {
        id: f.id.to_string(),
        project_id: f.mod_id.to_string(),
        name: f.display_name.clone(),
        version_number: f.file_name.trim_end_matches(".jar").trim_end_matches(".zip").to_string(),
        version_type,
        downloads: 0,
        date_published: f.file_date.clone(),
        game_versions: mc,
        loaders,
        files,
        dependencies: vec![],
    }
}

// ---------- Search / Project / Versions ----------

pub async fn search(store: &Store, q: &SearchQuery) -> Result<SearchResult> {
    let key = resolve_api_key(Some(store))?;
    let class_id = if q.project_type == "modpack" { CLASS_MODPACKS } else { CLASS_MODS };
    let mut params: Vec<(&str, String)> = vec![
        ("gameId", GAME_MINECRAFT.to_string()),
        ("classId", class_id.to_string()),
        ("index", q.offset.to_string()),
        ("pageSize", q.limit.clamp(1, 50).to_string()),
        ("sortField", cf_sort_field(&q.sort).to_string()),
        ("sortOrder", "desc".into()),
    ];
    if !q.query.trim().is_empty() {
        params.push(("searchFilter", q.query.trim().to_string()));
    }
    if let Some(mc) = q.mc_version.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
        params.push(("gameVersion", mc.to_string()));
    }
    if let Some(loader) = q.loader.as_deref().and_then(cf_loader_type) {
        params.push(("modLoaderType", loader.to_string()));
    }
    let resp: CfSearchResp = cf_get(&key, "/mods/search", &params).await?;
    Ok(SearchResult {
        hits: resp
            .data
            .iter()
            .map(|m| map_mod_to_hit(m, &q.project_type))
            .collect(),
        offset: resp.pagination.index,
        limit: resp.pagination.page_size,
        total_hits: resp.pagination.total_count,
    })
}

pub async fn get_project(store: &Store, project_id: &str) -> Result<Project> {
    let key = resolve_api_key(Some(store))?;
    let id = validate_cf_id(project_id, "project ID")?;
    let env: CfEnvelope<CfMod> = cf_get(&key, &format!("/mods/{id}"), &[]).await?;
    Ok(map_mod_to_project(env.data))
}

async fn get_cf_mods(key: &str, ids: &[u64]) -> HashMap<u64, CfMod> {
    let mut out = HashMap::new();
    for chunk in ids.chunks(50) {
        let body = serde_json::json!({ "modIds": chunk });
        if let Ok(env) = cf_post::<CfEnvelope<Vec<CfMod>>, _>(key, "/mods", &body).await {
            for m in env.data {
                out.insert(m.id, m);
            }
        }
    }
    out
}

async fn list_cf_files(
    key: &str,
    project_id: &str,
    loaders: &[&str],
    mc: Option<&str>,
) -> Result<Vec<CfFile>> {
    let id = validate_cf_id(project_id, "project ID")?;
    let mut params: Vec<(&str, String)> = vec![("pageSize", "30".into())];
    if let Some(m) = mc.map(str::trim).filter(|s| !s.is_empty()) {
        params.push(("gameVersion", m.to_string()));
    }
    if loaders.len() == 1 {
        if let Some(lt) = cf_loader_type(loaders[0]) {
            params.push(("modLoaderType", lt.to_string()));
        }
    }
    let resp: CfEnvelope<Vec<CfFile>> = cf_get(key, &format!("/mods/{id}/files"), &params).await?;
    let mut files = resp.data;
    // Some CurseForge library/dependency mods omit `modLoaderType` metadata on files;
    // if the loader-filtered query returns nothing, retry without `modLoaderType` and filter client-side.
    if files.is_empty() && loaders.len() == 1 {
        let retry_params: Vec<(&str, String)> = params
            .into_iter()
            .filter(|(k, _)| *k != "modLoaderType")
            .collect();
        if let Ok(retry_resp) = cf_get::<CfEnvelope<Vec<CfFile>>>(key, &format!("/mods/{id}/files"), &retry_params).await {
            files = retry_resp.data;
        }
    }
    if !loaders.is_empty() {
        let wanted: Vec<String> = loaders.iter().map(|l| l.to_lowercase()).collect();
        files.retain(|f| {
            let (fl, _) = extract_loaders(&f.game_versions);
            fl.is_empty() || fl.iter().any(|l| wanted.contains(l))
        });
    }
    Ok(files)
}

pub async fn list_versions(
    store: &Store,
    project_id: &str,
    loaders: &[&str],
    mc: Option<&str>,
) -> Result<Vec<Version>> {
    let key = resolve_api_key(Some(store))?;
    let files = list_cf_files(&key, project_id, loaders, mc).await?;
    Ok(files.iter().map(map_file_to_version).collect())
}

fn pick_best_file(files: &[CfFile]) -> Option<&CfFile> {
    for rt in [1u32, 2, 3] {
        if let Some(f) = files.iter().find(|f| f.release_type == rt) {
            return Some(f);
        }
    }
    files.first()
}

// ---------- Mod Install + Dependency Resolution ----------

fn cf_loaders_for(loader: &str) -> Vec<&'static str> {
    match loader {
        "quilt" => vec!["quilt", "fabric"],
        "fabric" => vec!["fabric"],
        "forge" => vec!["forge"],
        "neoforge" => vec!["neoforge"],
        _ => vec![],
    }
}

async fn resolve_cf_mods(
    key: &str,
    project_id: &str,
    mc: &str,
    loader: &str,
    already: &HashSet<String>,
) -> Result<Vec<(PlannedMod, VFile)>> {
    let filter = cf_loaders_for(loader);
    if filter.is_empty() {
        return Err(anyhow!("Mods need a mod loader (Fabric, Quilt, Forge, or NeoForge)."));
    }
    let root_id: u64 = project_id
        .strip_prefix("cf:")
        .unwrap_or(project_id)
        .parse()
        .context("Invalid CurseForge mod ID")?;

    let mut planned: Vec<(PlannedMod, VFile)> = vec![];
    let mut seen: HashSet<u64> = HashSet::new();
    for existing in already {
        if let Some(num) = existing.strip_prefix("cf:").and_then(|s| s.parse::<u64>().ok()) {
            seen.insert(num);
        }
    }
    let mut queue: Vec<(u64, bool)> = vec![(root_id, false)];
    let mut wanted_ids: Vec<u64> = vec![];

    while let Some((mid, is_dep)) = queue.pop() {
        if !seen.insert(mid) {
            continue;
        }
        let files = list_cf_files(key, &mid.to_string(), &filter, Some(mc)).await?;
        let file = pick_best_file(&files).ok_or_else(|| {
            if is_dep {
                anyhow!("Required CurseForge dependency ({mid}) has no file for Minecraft {mc} ({loader})")
            } else {
                anyhow!("This CurseForge mod has no file for Minecraft {mc} ({loader})")
            }
        })?;
        safe_filename(&file.file_name)?;
        let sha1 = file
            .hashes
            .iter()
            .find(|h| h.algo == 1 && !h.value.is_empty())
            .map(|h| h.value.clone());
        let url = if let Some(u) = file.download_url.clone().filter(|u| !u.is_empty()) {
            if !download_url_allowed(&u) {
                return Err(anyhow!("Disallowed download URL for CurseForge file '{}'", file.file_name));
            }
            u
        } else if let Some(mf) = match sha1.as_deref() {
            Some(h) => crate::modrinth::resolve_cf_mirror(h).await,
            None => None,
        } {
            mf.url
        } else {
            return Err(anyhow!(
                "CurseForge author disabled third-party downloads for '{}', and no Modrinth SHA-1 match exists. Download it in your browser and drop it in mods/.",
                file.file_name
            ));
        };

        for dep in &file.dependencies {
            if dep.relation_type == 3 && dep.mod_id > 0 && !seen.contains(&dep.mod_id) {
                queue.push((dep.mod_id, true));
            }
        }
        wanted_ids.push(mid);
        planned.push((
            PlannedMod {
                project_id: format!("cf:{mid}"),
                title: String::new(),
                icon_url: None,
                version_id: file.id.to_string(),
                version_number: file.file_name.trim_end_matches(".jar").to_string(),
                filename: file.file_name.clone(),
                is_dependency: is_dep,
            },
            VFile {
                url,
                filename: file.file_name.clone(),
                primary: true,
                size: file.file_length,
                hashes: Hashes { sha1, sha512: None },
            },
        ));
    }

    let infos = get_cf_mods(key, &wanted_ids).await;
    for (p, _) in planned.iter_mut() {
        if let Some(id) = p.project_id.strip_prefix("cf:").and_then(|s| s.parse::<u64>().ok()) {
            if let Some(m) = infos.get(&id) {
                p.title = m.name.clone();
                p.icon_url = m
                    .logo
                    .as_ref()
                    .and_then(|l| l.thumbnail_url.clone().or_else(|| l.url.clone()));
            }
        }
        if p.title.is_empty() {
            p.title = p.filename.clone();
        }
    }
    Ok(planned)
}

pub async fn plan_mod_install(
    store: &Store,
    inst: &Instance,
    project_id: &str,
) -> Result<Vec<PlannedMod>> {
    let key = resolve_api_key(Some(store))?;
    let have = installed_project_ids(&store.paths, &inst.id);
    let items = resolve_cf_mods(&key, project_id, &inst.mc_version, &inst.loader, &have).await?;
    Ok(items.into_iter().map(|(p, _)| p).collect())
}

pub async fn install_mod(
    store: &Store,
    inst: &Instance,
    project_id: &str,
    sink: &dyn EventSink,
) -> Result<Vec<PlannedMod>> {
    let key = resolve_api_key(Some(store))?;
    let paths = &store.paths;
    let have = installed_project_ids(paths, &inst.id);
    let planned = resolve_cf_mods(&key, project_id, &inst.mc_version, &inst.loader, &have).await?;
    let dir = mods_dir(paths, &inst.id);
    tokio::fs::create_dir_all(&dir).await?;
    let tasks: Vec<DlTask> = planned
        .iter()
        .map(|(_, f)| {
            DlTask::new(f.url.clone(), dir.join(&f.filename))
                .with_sha1(f.hashes.sha1.clone())
                .with_size(Some(f.size).filter(|s| *s > 0))
        })
        .collect();
    emit_progress(sink, &inst.id, "Downloading CurseForge mods", 0, tasks.len() as u64);
    download_many(tasks, 6, |d, t| emit_progress(sink, &inst.id, "Downloading CurseForge mods", d, t))
        .await?;
    let mut manifest = load_manifest(paths, &inst.id);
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
    save_manifest(paths, &inst.id, &manifest)?;
    Ok(planned.into_iter().map(|(p, _)| p).collect())
}

// ---------- CurseForge Modpack Zip Importer & Browser Install ----------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CfManifest {
    pub minecraft: CfManifestMc,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub files: Vec<CfManifestFile>,
    #[serde(default = "default_overrides")]
    pub overrides: String,
}

fn default_overrides() -> String {
    "overrides".into()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CfManifestMc {
    pub version: String,
    #[serde(default)]
    pub mod_loaders: Vec<CfModLoaderRef>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CfModLoaderRef {
    pub id: String,
    #[serde(default)]
    pub primary: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CfManifestFile {
    #[serde(rename = "projectID")]
    pub project_id: u64,
    #[serde(rename = "fileID")]
    pub file_id: u64,
    #[serde(default = "default_true")]
    pub required: bool,
}

fn default_true() -> bool {
    true
}

pub(crate) fn parse_cf_loader(loaders: &[CfModLoaderRef]) -> (&'static str, String) {
    let picked = loaders
        .iter()
        .find(|l| l.primary)
        .or_else(|| loaders.first())
        .map(|l| l.id.trim())
        .unwrap_or("");
    for (prefix, name) in [
        ("fabric-", "fabric"),
        ("quilt-", "quilt"),
        ("neoforge-", "neoforge"),
        ("forge-", "forge"),
    ] {
        if let Some(ver) = picked.strip_prefix(prefix) {
            return (name, ver.to_string());
        }
    }
    ("vanilla", String::new())
}

fn extract_cf_overrides(zip_path: &Path, overrides_dir: &str, game_dir: &Path) -> Result<usize> {
    const MAX_OUTPUT: u64 = 8 * 1024 * 1024 * 1024;
    const MAX_ENTRIES: usize = 100_000;
    let folder = overrides_dir.trim_matches('/');
    if folder.is_empty() {
        return Ok(0);
    }
    let prefix = format!("{folder}/");
    let f = std::fs::File::open(zip_path)?;
    let mut zip = zip::ZipArchive::new(f)?;
    if zip.len() > MAX_ENTRIES {
        return Err(anyhow!("archive contains too many entries"));
    }
    let mut count = 0;
    let mut expanded = 0u64;
    for i in 0..zip.len() {
        let e = zip.by_index(i)?;
        let name = e.name().to_string();
        let Some(rest) = name.strip_prefix(&prefix) else { continue };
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
    Ok(count)
}

async fn get_cf_files_batch(key: &str, file_ids: &[u64]) -> Result<Vec<CfFile>> {
    let mut out = vec![];
    for chunk in file_ids.chunks(50) {
        let body = serde_json::json!({ "fileIds": chunk });
        let resp: CfEnvelope<Vec<CfFile>> = cf_post(key, "/mods/files", &body).await?;
        out.extend(resp.data);
    }
    Ok(out)
}

pub async fn install_zip_file(
    store: &Store,
    pack: &Path,
    name: Option<&str>,
    group: &str,
    sink: &dyn EventSink,
    task: &str,
) -> Result<Instance> {
    let pack_path = pack.to_path_buf();
    let manifest: CfManifest = tokio::task::spawn_blocking(move || -> Result<CfManifest> {
        let f = std::fs::File::open(&pack_path).context("opening CurseForge modpack zip")?;
        let mut zip = zip::ZipArchive::new(f).context("the file is not a valid zip archive")?;
        let entry = zip
            .by_name("manifest.json")
            .map_err(|_| anyhow!("This is not a CurseForge modpack: manifest.json is missing"))?;
        const MAX_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;
        let mut s = String::new();
        entry.take(MAX_MANIFEST_BYTES + 1).read_to_string(&mut s)?;
        if s.len() as u64 > MAX_MANIFEST_BYTES {
            return Err(anyhow!("manifest.json exceeds 8 MiB safety limit"));
        }
        Ok(serde_json::from_str(&s).context("manifest.json is damaged")?)
    })
    .await??;

    let api_key = if manifest.files.is_empty() {
        None
    } else {
        Some(resolve_api_key(Some(store))?)
    };

    let (loader, loader_version) = parse_cf_loader(&manifest.minecraft.mod_loaders);
    let display = name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if manifest.name.trim().is_empty() {
                "CurseForge Modpack".into()
            } else {
                manifest.name.clone()
            }
        });

    let mut inst = store.create_instance(&display, &manifest.minecraft.version, group)?;
    inst.loader = loader.to_string();
    inst.loader_version = loader_version;
    store.save_instance(&inst)?;

    let res = fill_cf_pack(store, &mut inst, &manifest, pack, api_key.as_deref(), sink, task).await;
    if let Err(e) = res {
        let _ = store.delete_instance(&inst.id);
        return Err(e);
    }
    store.save_instance(&inst)?;
    Ok(inst)
}

async fn fill_cf_pack(
    store: &Store,
    inst: &mut Instance,
    manifest: &CfManifest,
    pack: &Path,
    api_key: Option<&str>,
    sink: &dyn EventSink,
    task_id: &str,
) -> Result<()> {
    let game_dir = store.paths.game_dir(&inst.id);
    let mods_folder = game_dir.join("mods");
    tokio::fs::create_dir_all(&mods_folder).await?;

    let mut blocked_mods: Vec<String> = vec![];
    if !manifest.files.is_empty() {
        let key = api_key.ok_or_else(|| anyhow!("CurseForge API key missing"))?;
        emit_progress(sink, task_id, "Resolving CurseForge mod files", 0, manifest.files.len() as u64);
        let file_ids: Vec<u64> = manifest.files.iter().map(|f| f.file_id).collect();
        let files = get_cf_files_batch(key, &file_ids).await?;
        let mut by_id: HashMap<u64, CfFile> = files.into_iter().map(|f| (f.id, f)).collect();

        let mut mirror_hashes: Vec<String> = Vec::new();
        for mf in &manifest.files {
            if !mf.required {
                continue;
            }
            if let Some(cf_file) = by_id.get(&mf.file_id) {
                if cf_file.download_url.as_deref().is_none_or(|u| u.is_empty()) {
                    if let Some(h) = cf_file.hashes.iter().find(|h| h.algo == 1 && !h.value.is_empty()) {
                        mirror_hashes.push(h.value.clone());
                    }
                }
            }
        }
        let modrinth_mirrors = if mirror_hashes.is_empty() {
            HashMap::new()
        } else {
            emit_progress(sink, task_id, "Resolving blocked files via Modrinth SHA-1", 0, mirror_hashes.len() as u64);
            crate::modrinth::resolve_files_by_sha1(&mirror_hashes).await
        };

        let mut tasks = vec![];
        let mut planned_records: Vec<(u64, CfFile)> = vec![];
        for mf in &manifest.files {
            if !mf.required {
                continue;
            }
            if let Some(cf_file) = by_id.remove(&mf.file_id) {
                safe_filename(&cf_file.file_name)?;
                let sha1 = cf_file
                    .hashes
                    .iter()
                    .find(|h| h.algo == 1 && !h.value.is_empty())
                    .map(|h| h.value.clone());
                let direct_url = if let Some(url) = cf_file.download_url.clone().filter(|u| !u.is_empty()) {
                    if !download_url_allowed(&url) {
                        return Err(anyhow!(
                            "Disallowed download URL for CurseForge file '{}'",
                            cf_file.file_name
                        ));
                    }
                    Some(url)
                } else {
                    sha1.as_deref()
                        .and_then(|h| modrinth_mirrors.get(&h.to_ascii_lowercase()))
                        .map(|vf| vf.url.clone())
                };
                if let Some(url) = direct_url {
                    tasks.push(
                        DlTask::new(url, mods_folder.join(&cf_file.file_name))
                            .with_sha1(sha1)
                            .with_size(Some(cf_file.file_length).filter(|s| *s > 0)),
                    );
                    planned_records.push((mf.project_id, cf_file));
                } else {
                    blocked_mods.push(format!(
                        "{} (project {}, file {}) - https://www.curseforge.com/minecraft/mc-mods/{}",
                        cf_file.file_name, mf.project_id, mf.file_id, mf.project_id
                    ));
                }
            }
        }

        if !tasks.is_empty() {
            emit_progress(sink, task_id, "Downloading modpack files", 0, tasks.len() as u64);
            let tid = task_id.to_string();
            download_many(tasks, 10, |d, t| emit_progress(sink, &tid, "Downloading modpack files", d, t))
                .await?;
            let mut mod_manifest = load_manifest(&store.paths, &inst.id);
            for (pid, cf_file) in planned_records {
                let p = mods_folder.join(&cf_file.file_name);
                if let Ok(h) = file_sha1(&p) {
                    mod_manifest.mods.insert(
                        h,
                        ModRecord {
                            project_id: format!("cf:{pid}"),
                            version_id: cf_file.id.to_string(),
                            version_number: cf_file.display_name.clone(),
                            title: cf_file.file_name.trim_end_matches(".jar").to_string(),
                            icon_url: None,
                            explicit: true,
                        },
                    );
                }
            }
            save_manifest(&store.paths, &inst.id, &mod_manifest)?;
        }
    }

    emit_progress(sink, task_id, "Applying modpack overrides", 0, 0);
    let p = pack.to_path_buf();
    let g = game_dir.clone();
    let overrides_dir = manifest.overrides.clone();
    tokio::task::spawn_blocking(move || extract_cf_overrides(&p, &overrides_dir, &g)).await??;

    if !blocked_mods.is_empty() {
        let note_file = store.paths.instance_dir(&inst.id).join("manual-downloads.txt");
        let _ = crate::paths::atomic_write(&note_file, blocked_mods.join("\n").as_bytes());
        inst.notes = format!(
            "{} mod(s) block third-party downloads — see manual-downloads.txt in the instance folder.",
            blocked_mods.len()
        );
    } else if !manifest.version.is_empty() {
        inst.notes = format!("CurseForge Modpack: {} {}", manifest.name, manifest.version);
    }
    Ok(())
}

pub async fn install_modpack(
    store: &Store,
    project_id: &str,
    version_id: Option<&str>,
    name: Option<&str>,
    group: &str,
    sink: &dyn EventSink,
) -> Result<Instance> {
    let key = resolve_api_key(Some(store))?;
    let id = validate_cf_id(project_id, "project ID")?;
    let file = match version_id.filter(|v| !v.is_empty()) {
        Some(vid) => {
            let vid = validate_cf_id(vid, "file ID")?;
            let env: CfEnvelope<CfFile> =
                cf_get(&key, &format!("/mods/{id}/files/{vid}"), &[]).await?;
            env.data
        }
        None => {
            let files = list_cf_files(&key, id, &[], None).await?;
            pick_best_file(&files)
                .cloned()
                .ok_or_else(|| anyhow!("This CurseForge modpack has no downloadable versions"))?
        }
    };
    let url = file.download_url.clone().filter(|u| !u.is_empty()).ok_or_else(|| {
        anyhow!("CurseForge disabled direct download for this modpack file; download the .zip manually and use Import file.")
    })?;
    if !download_url_allowed(&url) {
        return Err(anyhow!(
            "Disallowed download URL for CurseForge modpack '{}'",
            file.file_name
        ));
    }
    let proj = get_project(store, id).await.ok();
    let tmp_dir = store.paths.root.join("downloads");
    tokio::fs::create_dir_all(&tmp_dir).await?;
    let dest = crate::paths::unique_tmp_path(&tmp_dir.join(safe_filename(&file.file_name)?), "zip");
    let sha1 = file
        .hashes
        .iter()
        .find(|h| h.algo == 1 && !h.value.is_empty())
        .map(|h| h.value.clone());
    emit_progress(sink, id, "Downloading CurseForge modpack", 0, 0);
    download_file(
        &DlTask::new(url, dest.clone())
            .with_sha1(sha1)
            .with_size(Some(file.file_length).filter(|s| *s > 0)),
    )
    .await?;
    let display = name
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| proj.as_ref().map(|p| p.title.clone()));
    let res = install_zip_file(store, &dest, display.as_deref(), group, sink, id).await;
    let _ = tokio::fs::remove_file(&dest).await;
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loader_types_and_sorts() {
        assert_eq!(cf_loader_type("fabric"), Some(4));
        assert_eq!(cf_loader_type("Forge"), Some(1));
        assert_eq!(cf_loader_type("neoforge"), Some(6));
        assert_eq!(cf_loader_type("quilt"), Some(5));
        assert_eq!(cf_loader_type("vanilla"), None);
        assert_eq!(cf_sort_field("downloads"), 6);
        assert_eq!(cf_sort_field("updated"), 3);
        assert_eq!(cf_sort_field("newest"), 11);
    }

    #[test]
    fn parses_manifest_loaders() {
        let refs = vec![
            CfModLoaderRef { id: "fabric-0.16.10".into(), primary: true },
        ];
        assert_eq!(parse_cf_loader(&refs), ("fabric", "0.16.10".into()));
        let forge = vec![CfModLoaderRef { id: "forge-47.2.0".into(), primary: false }];
        assert_eq!(parse_cf_loader(&forge), ("forge", "47.2.0".into()));
        assert_eq!(parse_cf_loader(&[]), ("vanilla", String::new()));
    }

    #[test]
    fn maps_file_versions() {
        let f = CfFile {
            id: 99,
            mod_id: 238222,
            display_name: "jei-1.21.4.jar".into(),
            file_name: "jei-1.21.4-19.0.jar".into(),
            release_type: 1,
            file_date: "2026-01-01T00:00:00Z".into(),
            file_length: 1024,
            download_url: Some("https://edge.forgecdn.net/files/99/jei.jar".into()),
            hashes: vec![CfHash { value: "deadbeef".into(), algo: 1 }],
            game_versions: vec!["1.21.4".into(), "Fabric".into(), "Client".into()],
            dependencies: vec![],
        };
        let v = map_file_to_version(&f);
        assert_eq!(v.id, "99");
        assert_eq!(v.project_id, "238222");
        assert_eq!(v.version_type, "release");
        assert_eq!(v.loaders, vec!["fabric"]);
        assert_eq!(v.game_versions, vec!["1.21.4"]);
        assert_eq!(v.files[0].hashes.sha1.as_deref(), Some("deadbeef"));
    }
}
