//! Looks for a newer SM Craft release on GitHub.
use serde::{Deserialize, Serialize};

/// GitHub repository that publishes the launcher releases (override with SOLOCRAFT_REPO).
pub const DEFAULT_REPO: &str = "solomarch/sm-craft";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub available: bool,
    pub current: String,
    pub latest: String,
    pub page_url: String,
    pub download_url: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInstallResult {
    pub applied: bool,
    pub restart_required: bool,
    pub message: String,
    pub fallback_url: Option<String>,
    #[serde(skip_serializing)]
    pub installer_path: Option<std::path::PathBuf>,
}

#[derive(Clone, Debug)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

fn is_valid_repo(r: &str) -> bool {
    let mut parts = r.split('/');
    let (Some(owner), Some(name), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let ok_seg = |s: &str| {
        !s.is_empty()
            && s != "."
            && s != ".."
            && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    ok_seg(owner) && ok_seg(name)
}

pub fn repo() -> String {
    std::env::var("SMCRAFT_REPO")
        .or_else(|_| std::env::var("SOLOCRAFT_REPO"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| is_valid_repo(s))
        .unwrap_or_else(|| DEFAULT_REPO.to_string())
}

/// "v1.2.3-beta" -> [1,2,3]
pub fn parse_version(v: &str) -> Vec<u64> {
    parse_semver(v).0
}

fn parse_semver(v: &str) -> (Vec<u64>, Option<String>) {
    let trimmed = v.trim().trim_start_matches(['v', 'V']);
    let no_build = trimmed.split('+').next().unwrap_or("");
    let (core, pre) = match no_build.split_once('-') {
        Some((c, p)) => (c, Some(p.to_string()).filter(|s| !s.is_empty())),
        None => (no_build, None),
    };
    let nums = core
        .split('.')
        .map(|p| p.parse::<u64>().unwrap_or(0))
        .collect();
    (nums, pre)
}

fn cmp_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ia = a.split('.');
    let mut ib = b.split('.');
    loop {
        match (ia.next(), ib.next()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(pa), Some(pb)) => {
                if pa == pb {
                    continue;
                }
                let ord = match (pa.parse::<u64>(), pb.parse::<u64>()) {
                    (Ok(na), Ok(nb)) => na.cmp(&nb),
                    (Ok(_), Err(_)) => std::cmp::Ordering::Less,
                    (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
                    (Err(_), Err(_)) => pa.cmp(pb),
                };
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    let (mut a, a_pre) = parse_semver(latest);
    let (mut b, b_pre) = parse_semver(current);
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    match a.cmp(&b) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => match (a_pre.as_deref(), b_pre.as_deref()) {
            (None, Some(_)) => true,
            (Some(_), None) => false,
            (None, None) => false,
            (Some(pa), Some(pb)) => cmp_prerelease(pa, pb) == std::cmp::Ordering::Greater,
        },
    }
}

fn parse_sha256_sums(text: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((hash, rest)) = line.split_once(char::is_whitespace) else { continue };
        let h = hash.trim().to_ascii_lowercase();
        if h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let name = rest.trim().trim_start_matches('*');
        if let Some(safe) = crate::paths::safe_filename(name) {
            map.insert(safe, h);
        }
    }
    map
}

fn extract_asset_sha256(asset: &Asset, sums: &std::collections::HashMap<String, String>) -> Option<String> {
    if let Some(d) = &asset.digest {
        let raw = d.trim();
        let hex_part = raw
            .strip_prefix("sha256:")
            .or_else(|| raw.strip_prefix("SHA256:"))
            .unwrap_or(raw);
        if hex_part.len() == 64 && hex_part.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(hex_part.to_ascii_lowercase());
        }
    }
    sums.get(&asset.name).cloned()
}

async fn fetch_sha256_sums(assets: &[Asset]) -> std::collections::HashMap<String, String> {
    let Some(a) = assets.iter().find(|a| {
        let n = a.name.to_ascii_lowercase();
        (n == "sha256sums" || n == "sha256sums.txt") && url_allowed(&a.browser_download_url)
    }) else {
        return std::collections::HashMap::new();
    };
    let Ok(resp) = crate::download::client()
        .get(&a.browser_download_url)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
    else {
        return std::collections::HashMap::new();
    };
    if !resp.status().is_success() {
        return std::collections::HashMap::new();
    }
    let Ok(text) = resp.text().await else {
        return std::collections::HashMap::new();
    };
    if text.len() > 256 * 1024 {
        return std::collections::HashMap::new();
    }
    parse_sha256_sums(&text)
}

fn pick_asset(assets: &[Asset]) -> Option<&Asset> {
    let want: &[&str] = if cfg!(windows) {
        &[".msi", "setup.exe", ".exe"]
    } else if cfg!(target_os = "macos") {
        &[".dmg"]
    } else {
        &[".appimage", ".deb", ".rpm"]
    };
    for ext in want {
        if let Some(a) = assets.iter().find(|a| a.name.to_lowercase().ends_with(ext)) {
            return Some(a);
        }
    }
    None
}

/// Asks GitHub for the newest published release, and checks/syncs cached SM Craft Client jars.
pub async fn check_with_client(
    paths: &crate::paths::Paths,
    store: &crate::store::Store,
    current: &str,
) -> anyhow::Result<UpdateInfo> {
    let info = check(current).await?;
    let _ = crate::clientmod::check_and_sync_installed(paths, store).await;
    Ok(info)
}

/// Asks GitHub for the newest published release. A missing release is not an error.
pub async fn check(current: &str) -> anyhow::Result<UpdateInfo> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", repo());
    let resp = crate::download::client()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await?;
    let mut info = UpdateInfo { current: current.to_string(), latest: current.to_string(), ..Default::default() };
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(info); // no release published yet
    }
    let rel: Release = resp.error_for_status()?.json().await?;
    if rel.draft || rel.prerelease {
        return Ok(info);
    }
    info.latest = rel.tag_name.trim_start_matches(['v', 'V']).to_string();
    info.available = is_newer(&rel.tag_name, current);
    let page_url = if url_allowed(&rel.html_url) { rel.html_url } else { String::new() };
    let dl_url = pick_asset(&rel.assets)
        .map(|a| a.browser_download_url.as_str())
        .filter(|u| url_allowed(u))
        .map(|u| u.to_string())
        .unwrap_or_else(|| page_url.clone());
    info.page_url = page_url;
    info.download_url = dl_url;
    info.notes = rel.body.unwrap_or_default().chars().take(600).collect();
    Ok(info)
}

/// Lists downloadable assets from the latest published GitHub release (short timeout so offline launches never stall).
pub async fn latest_assets() -> anyhow::Result<Vec<ReleaseAsset>> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", repo());
    let resp = crate::download::client()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(4))
        .send()
        .await?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(Vec::new());
    }
    let rel: Release = resp.error_for_status()?.json().await?;
    if rel.draft || rel.prerelease {
        return Ok(Vec::new());
    }
    Ok(rel
        .assets
        .into_iter()
        .filter(|a| url_allowed(&a.browser_download_url))
        .map(|a| ReleaseAsset {
            name: a.name,
            url: a.browser_download_url,
            size: a.size,
        })
        .collect())
}

/// Only GitHub addresses of the configured repository may be opened from the UI.
pub fn url_allowed(url: &str) -> bool {
    let r = repo();
    if !is_valid_repo(&r) || !crate::paths::url_matches_host(url, &["github.com"], false) {
        return false;
    }
    url.starts_with(&format!("https://github.com/{r}/"))
}

/// Downloads and applies the latest launcher update when possible (Linux AppImage in-place,
/// otherwise downloads the verified installer into `<data>/downloads` and opens it), and refreshes
/// cached SM Craft Client jars while pruning superseded jar versions.
pub async fn apply_update(paths: &crate::paths::Paths, current: &str) -> anyhow::Result<UpdateInstallResult> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", repo());
    let resp = crate::download::client()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(UpdateInstallResult {
            applied: false,
            restart_required: false,
            message: "No published release was found yet.".into(),
            ..Default::default()
        });
    }
    let rel: Release = resp.error_for_status()?.json().await?;
    if rel.draft || rel.prerelease || !is_newer(&rel.tag_name, current) {
        return Ok(UpdateInstallResult {
            applied: false,
            restart_required: false,
            message: format!("SM Craft is already up to date ({current})."),
            ..Default::default()
        });
    }
    let Some(asset) = pick_asset(&rel.assets) else {
        return Ok(UpdateInstallResult {
            applied: false,
            restart_required: false,
            message: format!("No compatible installer found for {}. Opening release page.", rel.tag_name),
            fallback_url: if url_allowed(&rel.html_url) { Some(rel.html_url) } else { None },
            ..Default::default()
        });
    };
    if !url_allowed(&asset.browser_download_url) {
        return Err(anyhow::anyhow!("Refusing to download update from untrusted URL"));
    }
    let sha256_sums = fetch_sha256_sums(&rel.assets).await;

    // Refresh SM Craft Client jars and prune older versions in <data>/client/.
    let client_dir = paths.root.join("client");
    if tokio::fs::create_dir_all(&client_dir).await.is_ok() {
        let mut keep_names = std::collections::HashSet::new();
        for a in &rel.assets {
            let Some(safe_jar) = crate::paths::safe_filename(&a.name) else { continue };
            if (safe_jar.starts_with("smcraft-client-") || safe_jar.starts_with("solocraft-client-"))
                && safe_jar.ends_with(".jar")
                && !safe_jar.contains("sources")
                && !safe_jar.contains("-dev")
                && url_allowed(&a.browser_download_url)
            {
                keep_names.insert(safe_jar.clone());
                let dest = client_dir.join(&safe_jar);
                let task = crate::download::DlTask::new(a.browser_download_url.clone(), dest)
                    .with_size(Some(a.size).filter(|s| *s > 0))
                    .with_sha256(extract_asset_sha256(a, &sha256_sums));
                let _ = crate::download::download_file(&task).await;
            }
        }
        if !keep_names.is_empty() {
            if let Ok(rd) = std::fs::read_dir(&client_dir) {
                for e in rd.flatten() {
                    let n = e.file_name().to_string_lossy().to_string();
                    if (n.starts_with("smcraft-client-") || n.starts_with("solocraft-client-"))
                        && n.ends_with(".jar")
                        && !keep_names.contains(&n)
                    {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            }
        }
    }
    let store = crate::store::Store::new(paths.clone());
    let _ = crate::clientmod::sync_all_installed(paths, &store);

    // Linux AppImage in-place update
    #[cfg(target_os = "linux")]
    if asset.name.to_lowercase().ends_with(".appimage") {
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| dirs::data_local_dir())
            .unwrap_or_else(|| paths.root.clone());
        let install_dir = data_home.join("solocraft-launcher");
        let default_appimage = install_dir.join("SM-Craft-Launcher.AppImage");
        let target = std::env::var_os("APPIMAGE")
            .map(std::path::PathBuf::from)
            .filter(|p| p.exists())
            .unwrap_or(default_appimage);
        if let Some(parent) = target.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let tmp_target = crate::paths::unique_tmp_path(&target, "AppImage.new");
        let task = crate::download::DlTask::new(asset.browser_download_url.clone(), tmp_target.clone())
            .with_size(Some(asset.size).filter(|s| *s > 0))
            .with_sha256(extract_asset_sha256(asset, &sha256_sums));
        crate::download::download_file(&task).await?;
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp_target, std::fs::Permissions::from_mode(0o755))?;
        std::fs::rename(&tmp_target, &target)?;
        let _ = std::fs::create_dir_all(&install_dir);
        let _ = std::fs::write(install_dir.join("version.txt"), format!("{}\n", rel.tag_name));
        return Ok(UpdateInstallResult {
            applied: true,
            restart_required: true,
            message: format!("Updated to {}! Restart SM Craft to run the new version.", rel.tag_name),
            ..Default::default()
        });
    }

    let dl_dir = paths.root.join("downloads");
    tokio::fs::create_dir_all(&dl_dir).await?;
    let safe_name = crate::paths::safe_filename(&asset.name)
        .ok_or_else(|| anyhow::anyhow!("Invalid update asset filename"))?;
    let dest = dl_dir.join(&safe_name);
    let task = crate::download::DlTask::new(asset.browser_download_url.clone(), dest.clone())
        .with_size(Some(asset.size).filter(|s| *s > 0))
        .with_sha256(extract_asset_sha256(asset, &sha256_sums));
    crate::download::download_file(&task).await?;
    Ok(UpdateInstallResult {
        applied: true,
        restart_required: true,
        message: format!("Downloaded {} ({}). Finish the installer to update.", safe_name, rel.tag_name),
        fallback_url: None,
        installer_path: Some(dest),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compares_versions() {
        assert!(is_newer("v1.0.1", "1.0.0"));
        assert!(is_newer("1.1", "1.0.9"));
        assert!(is_newer("2.0.0", "1.9.9"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("v0.9.0", "1.0.0"));
        assert!(is_newer("1.2.0-beta", "1.1.0"));
        assert!(is_newer("1.2.0", "1.2.0-beta"));
        assert!(!is_newer("1.2.0-beta", "1.2.0"));
    }
    #[test]
    fn only_own_repo_urls() {
        assert!(url_allowed(&format!("https://github.com/{}/releases/tag/v1", repo())));
        assert!(!url_allowed("https://evil.example/x"));
        assert!(!url_allowed("https://github.com/someone/else/releases"));
    }
}
