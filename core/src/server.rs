//! Dedicated Minecraft Java server hosting (standalone & per-instance: Paper, Purpur, Fabric, Vanilla).

use crate::download::{download_file, DlTask};
use crate::events::EventSink;
use crate::models::LogLine;
use crate::modrinth;
use crate::paths::Paths;
use crate::store::Store;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::{BufReader, Read, Write};
use std::net::{IpAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SUPPORTED_SOFTWARE: [&str; 4] = ["paper", "purpur", "vanilla", "fabric"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerMeta {
    pub id: String,
    pub name: String,
    pub software: String,
    pub mc_version: String,
    #[serde(default)]
    pub loader_version: String,
    #[serde(default = "default_min_ram")]
    pub min_ram_mb: u32,
    #[serde(default = "default_max_ram")]
    pub max_ram_mb: u32,
    #[serde(default)]
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerEntry {
    pub id: String,
    pub name: String,
    pub software: String,
    pub mc_version: String,
    pub loader_version: String,
    pub standalone: bool,
    pub running: bool,
    pub supported: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerConfig {
    pub online_mode: bool,
    pub port: u16,
    pub max_players: u8,
    pub eula_accepted: bool,
    #[serde(default = "default_motd")]
    pub motd: String,
    #[serde(default = "default_difficulty")]
    pub difficulty: String,
    #[serde(default = "default_gamemode")]
    pub gamemode: String,
    #[serde(default = "default_true")]
    pub pvp: bool,
    #[serde(default)]
    pub whitelist: bool,
    #[serde(default = "default_view_distance")]
    pub view_distance: u8,
    #[serde(default = "default_min_ram")]
    pub min_ram_mb: u32,
    #[serde(default = "default_max_ram")]
    pub max_ram_mb: u32,
}

fn default_motd() -> String {
    "A Minecraft Server hosted with SM Craft".into()
}
fn default_difficulty() -> String {
    "normal".into()
}
fn default_gamemode() -> String {
    "survival".into()
}
fn default_true() -> bool {
    true
}
fn default_view_distance() -> u8 {
    10
}
fn default_min_ram() -> u32 {
    1024
}
fn default_max_ram() -> u32 {
    2048
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            online_mode: true,
            port: 25565,
            max_players: 20,
            eula_accepted: false,
            motd: default_motd(),
            difficulty: default_difficulty(),
            gamemode: default_gamemode(),
            pvp: true,
            whitelist: false,
            view_distance: 10,
            min_ram_mb: 1024,
            max_ram_mb: 2048,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InternetInfo {
    pub lan_ip: Option<String>,
    pub public_ip: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerAddon {
    pub filename: String,
    pub name: String,
    pub enabled: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RamSettings {
    min_ram_mb: u32,
    max_ram_mb: u32,
}

/// Reports the LAN address that routes outbound IPv4 traffic and the public address seen by an
/// IP echo service. This does not change router or firewall settings.
pub async fn internet_info() -> Result<InternetInfo> {
    let lan_ip = UdpSocket::bind("0.0.0.0:0").ok().and_then(|socket| {
        socket.connect("1.1.1.1:80").ok()?;
        match socket.local_addr().ok()?.ip() {
            IpAddr::V4(ip) if !ip.is_unspecified() => Some(ip.to_string()),
            _ => None,
        }
    });

    let response = crate::download::client()
        .get("https://api.ipify.org")
        .timeout(Duration::from_secs(6))
        .send()
        .await;
    let public_ip = match response {
        Ok(r) if r.status().is_success() => r
            .text()
            .await
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| s.parse::<IpAddr>().is_ok()),
        _ => None,
    };
    Ok(InternetInfo { lan_ip, public_ip })
}

struct RunningServer {
    child: Child,
    stdin: ChildStdin,
}

#[derive(Default)]
pub struct ServerHost {
    children: Mutex<HashMap<String, RunningServer>>,
    starting: Mutex<HashSet<String>>,
}

struct Starting<'a> {
    host: &'a ServerHost,
    id: String,
}
impl Drop for Starting<'_> {
    fn drop(&mut self) {
        self.host
            .starting
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.id);
    }
}

impl ServerHost {
    pub fn is_running(&self, id: &str) -> bool {
        let mut children = self.children.lock().unwrap_or_else(|e| e.into_inner());
        let live = children
            .get_mut(id)
            .is_some_and(|s| matches!(s.child.try_wait(), Ok(None)));
        if !live {
            children.remove(id);
        }
        live
    }

    pub fn is_busy(&self, id: &str) -> bool {
        self.starting
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(id)
            || self.is_running(id)
    }

    fn reserve_start(&self, id: &str) -> Result<Starting<'_>> {
        let mut starting = self.starting.lock().unwrap_or_else(|e| e.into_inner());
        if starting.contains(id) || self.is_running(id) {
            return Err(anyhow!("This server is already starting or running"));
        }
        starting.insert(id.to_string());
        Ok(Starting {
            host: self,
            id: id.to_string(),
        })
    }

    pub fn send_command(&self, id: &str, command: &str, sink: &dyn EventSink) -> Result<()> {
        let cmd = command.trim();
        if cmd.is_empty() {
            return Ok(());
        }
        if cmd.contains(['\r', '\n', '\0']) {
            return Err(anyhow!("Console command must be a single line"));
        }
        let mut children = self.children.lock().unwrap_or_else(|e| e.into_inner());
        let running = children
            .get_mut(id)
            .ok_or_else(|| anyhow!("Server is not running"))?;
        if !matches!(running.child.try_wait(), Ok(None)) {
            children.remove(id);
            return Err(anyhow!("Server process has stopped"));
        }
        writeln!(running.stdin, "{cmd}")?;
        running.stdin.flush()?;
        log(sink, id, format!("> {cmd}"));
        Ok(())
    }

    pub fn stop(&self, id: &str) -> Result<bool> {
        let Some(mut running) = self
            .children
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
        else {
            return Ok(false);
        };
        let _ = running.stdin.write_all(b"stop\n");
        let _ = running.stdin.flush();
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            if running.child.try_wait()?.is_some() {
                return Ok(true);
            }
            if Instant::now() >= until {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        running
            .child
            .kill()
            .context("stopping the Minecraft server process")?;
        let _ = running.child.wait();
        Ok(true)
    }
}

impl Drop for ServerHost {
    fn drop(&mut self) {
        if let Ok(children) = self.children.get_mut() {
            let mut running: Vec<RunningServer> = children.drain().map(|(_, s)| s).collect();
            if running.is_empty() {
                return;
            }
            // Ask every running server to stop concurrently before waiting once.
            for server in &mut running {
                let _ = server.stdin.write_all(b"stop\n");
                let _ = server.stdin.flush();
            }
            let until = Instant::now() + Duration::from_secs(15);
            while !running.is_empty() && Instant::now() < until {
                running.retain_mut(|server| match server.child.try_wait() {
                    Ok(Some(_)) => false,
                    _ => true,
                });
                if !running.is_empty() {
                    std::thread::sleep(Duration::from_millis(150));
                }
            }
            for mut server in running {
                if matches!(server.child.try_wait(), Ok(None)) {
                    let _ = server.child.kill();
                }
                let _ = server.child.wait();
            }
        }
    }
}

fn valid_id(id: &str) -> bool {
    crate::paths::is_valid_segment(id)
        && id.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn is_standalone(paths: &Paths, id: &str) -> bool {
    valid_id(id) && paths.standalone_server_file(id).exists()
}

fn server_dir_checked(paths: &Paths, id: &str) -> Result<PathBuf> {
    if !valid_id(id) {
        return Err(anyhow!("Invalid server ID"));
    }
    if is_standalone(paths, id) {
        Ok(paths.standalone_server_dir(id))
    } else {
        Ok(paths.instance_dir(id).join("server"))
    }
}

pub fn server_dir(paths: &Paths, id: &str) -> PathBuf {
    server_dir_checked(paths, id).unwrap_or_else(|_| paths.servers().join("_invalid"))
}

fn eula_path(dir: &Path) -> PathBuf {
    dir.join("eula.txt")
}
fn properties_path(dir: &Path) -> PathBuf {
    dir.join("server.properties")
}
fn ram_file_path(dir: &Path) -> PathBuf {
    dir.join("sm-server-ram.json")
}

fn load_standalone_meta(paths: &Paths, id: &str) -> Result<ServerMeta> {
    if !valid_id(id) {
        return Err(anyhow!("Invalid server ID"));
    }
    let raw = std::fs::read_to_string(paths.standalone_server_file(id))
        .with_context(|| format!("Server '{id}' not found"))?;
    Ok(serde_json::from_str(&raw)?)
}

fn save_standalone_meta(paths: &Paths, meta: &ServerMeta) -> Result<()> {
    if !valid_id(&meta.id) {
        return Err(anyhow!("Invalid server ID"));
    }
    let file = paths.standalone_server_file(&meta.id);
    let data = serde_json::to_vec_pretty(meta)?;
    crate::paths::atomic_write(&file, &data)?;
    Ok(())
}

pub fn list_servers(paths: &Paths, store: &Store, host: &ServerHost) -> Result<Vec<ServerEntry>> {
    let mut entries: Vec<(u64, ServerEntry)> = Vec::new();
    let srv_root = paths.servers();
    if srv_root.exists() {
        for dir in std::fs::read_dir(&srv_root)?.flatten() {
            let meta_path = dir.path().join("server.json");
            if let Ok(raw) = std::fs::read_to_string(meta_path) {
                if let Ok(meta) = serde_json::from_str::<ServerMeta>(&raw) {
                    let sw = meta.software.to_lowercase();
                    let supported = SUPPORTED_SOFTWARE.contains(&sw.as_str());
                    entries.push((
                        meta.created_at,
                        ServerEntry {
                            running: host.is_running(&meta.id),
                            id: meta.id,
                            name: meta.name,
                            software: sw,
                            mc_version: meta.mc_version,
                            loader_version: meta.loader_version,
                            standalone: true,
                            supported,
                        },
                    ));
                }
            }
        }
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<ServerEntry> = entries.into_iter().map(|(_, e)| e).collect();

    for inst in store.list_instances() {
        let sw = if inst.loader.trim().is_empty() {
            "vanilla".to_string()
        } else {
            inst.loader.to_lowercase()
        };
        let supported = SUPPORTED_SOFTWARE.contains(&sw.as_str());
        out.push(ServerEntry {
            running: host.is_running(&inst.id),
            id: inst.id,
            name: inst.name,
            software: sw,
            mc_version: inst.mc_version,
            loader_version: inst.loader_version,
            standalone: false,
            supported,
        });
    }
    Ok(out)
}

pub async fn software_versions(software: &str) -> Result<Vec<String>> {
    match software.to_lowercase().as_str() {
        "paper" => {
            #[derive(Deserialize)]
            struct ProjectInfo {
                versions: HashMap<String, Vec<String>>,
            }
            let info: ProjectInfo = crate::download::client()
                .get("https://fill.papermc.io/v3/projects/paper")
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            // Flatten all release-like versions preserving newest-ish order from Paper groups
            let mut groups: Vec<(String, Vec<String>)> = info.versions.into_iter().collect();
            groups.sort_by(|a, b| version_tuple(&b.0).cmp(&version_tuple(&a.0)));
            let mut all = Vec::new();
            for (_, vers) in groups {
                for v in vers {
                    if !v.contains("-pre") && !v.contains("-rc") && !all.contains(&v) {
                        all.push(v);
                    }
                }
            }
            Ok(all)
        }
        "purpur" => {
            #[derive(Deserialize)]
            struct PurpurInfo {
                versions: Vec<String>,
            }
            let mut info: PurpurInfo = crate::download::client()
                .get("https://api.purpurmc.org/v2/purpur")
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            info.versions.reverse();
            Ok(info.versions)
        }
        "fabric" => {
            #[derive(Deserialize)]
            struct McVer {
                version: String,
                stable: bool,
            }
            let list: Vec<McVer> = crate::download::client()
                .get("https://meta.fabricmc.net/v2/versions/game")
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            Ok(list.into_iter().filter(|v| v.stable).map(|v| v.version).collect())
        }
        "vanilla" => {
            #[derive(Deserialize)]
            struct Manifest {
                versions: Vec<ManifestVer>,
            }
            #[derive(Deserialize)]
            struct ManifestVer {
                id: String,
                #[serde(rename = "type")]
                kind: String,
            }
            let m: Manifest = crate::download::client()
                .get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            Ok(m.versions
                .into_iter()
                .filter(|v| v.kind == "release")
                .map(|v| v.id)
                .collect())
        }
        other => Err(anyhow!("Unsupported server software: {other}")),
    }
}

fn version_tuple(s: &str) -> Vec<u32> {
    s.split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse::<u32>().ok())
        .collect()
}

pub fn create_server(
    paths: &Paths,
    name: &str,
    software: &str,
    mc_version: &str,
) -> Result<ServerEntry> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err(anyhow!("Enter a server name"));
    }
    let sw = software.trim().to_lowercase();
    if !SUPPORTED_SOFTWARE.contains(&sw.as_str()) {
        return Err(anyhow!("Unsupported server software '{software}'"));
    }
    let mc = mc_version.trim();
    if mc.is_empty() {
        return Err(anyhow!("Choose a Minecraft version"));
    }
    let id = format!("srv_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let meta = ServerMeta {
        id: id.clone(),
        name: clean_name.to_string(),
        software: sw.clone(),
        mc_version: mc.to_string(),
        loader_version: String::new(),
        min_ram_mb: 1024,
        max_ram_mb: 2048,
        created_at: now,
    };
    save_standalone_meta(paths, &meta)?;
    Ok(ServerEntry {
        id,
        name: meta.name,
        software: sw,
        mc_version: meta.mc_version,
        loader_version: String::new(),
        standalone: true,
        running: false,
        supported: true,
    })
}

pub fn delete_server(paths: &Paths, host: &ServerHost, id: &str) -> Result<()> {
    if !is_standalone(paths, id) {
        return Err(anyhow!("Only standalone servers can be deleted here; instance servers belong to their instance."));
    }
    if host.is_busy(id) {
        return Err(anyhow!("Stop the server before deleting it"));
    }
    let dir = paths.standalone_server_dir(id);
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    Ok(())
}

pub fn ensure_server_exists(paths: &Paths, store: &Store, id: &str) -> Result<()> {
    if !valid_id(id) {
        return Err(anyhow!("Invalid server ID"));
    }
    if is_standalone(paths, id) {
        return Ok(());
    }
    store.get_instance(id)?;
    Ok(())
}

pub fn config(paths: &Paths, id: &str) -> ServerConfig {
    let Ok(dir) = server_dir_checked(paths, id) else {
        return ServerConfig::default();
    };
    let text = std::fs::read_to_string(properties_path(&dir)).unwrap_or_default();
    let get = |key: &str| {
        text.lines()
            .find_map(|line| {
                line.split_once('=')
                    .filter(|(k, _)| *k == key)
                    .map(|(_, value)| value.trim().to_string())
            })
    };
    let eula_accepted = std::fs::read_to_string(eula_path(&dir))
        .ok()
        .is_some_and(|s| s.lines().any(|l| l.trim() == "eula=true"));

    let (min_ram_mb, max_ram_mb) = if let Ok(meta) = load_standalone_meta(paths, id) {
        (meta.min_ram_mb, meta.max_ram_mb)
    } else if let Ok(raw) = std::fs::read_to_string(ram_file_path(&dir)) {
        serde_json::from_str::<RamSettings>(&raw)
            .map(|r| (r.min_ram_mb, r.max_ram_mb))
            .unwrap_or((1024, 2048))
    } else {
        (1024, 2048)
    };

    ServerConfig {
        online_mode: get("online-mode")
            .and_then(|v| v.parse().ok())
            .unwrap_or(true),
        port: get("server-port")
            .and_then(|v| v.parse().ok())
            .filter(|p| *p >= 1024)
            .unwrap_or(25565),
        max_players: get("max-players")
            .and_then(|v| v.parse().ok())
            .filter(|n| (1..=100).contains(n))
            .unwrap_or(20),
        eula_accepted,
        motd: get("motd")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(default_motd),
        difficulty: get("difficulty")
            .filter(|s| ["peaceful", "easy", "normal", "hard"].contains(&s.as_str()))
            .unwrap_or_else(default_difficulty),
        gamemode: get("gamemode")
            .filter(|s| ["survival", "creative", "adventure", "spectator"].contains(&s.as_str()))
            .unwrap_or_else(default_gamemode),
        pvp: get("pvp").and_then(|v| v.parse().ok()).unwrap_or(true),
        whitelist: get("white-list")
            .and_then(|v| v.parse().ok())
            .unwrap_or(false),
        view_distance: get("view-distance")
            .and_then(|v| v.parse().ok())
            .filter(|n| (2..=32).contains(n))
            .unwrap_or(10),
        min_ram_mb: min_ram_mb.clamp(512, 32768),
        max_ram_mb: max_ram_mb.max(min_ram_mb).clamp(512, 65536),
    }
}

pub fn save_config(paths: &Paths, id: &str, cfg: &ServerConfig) -> Result<()> {
    let dir = server_dir_checked(paths, id)?;
    if !(1024..=65535).contains(&cfg.port) {
        return Err(anyhow!("Choose a port between 1024 and 65535"));
    }
    if !(1..=100).contains(&cfg.max_players) {
        return Err(anyhow!("Maximum players must be between 1 and 100"));
    }
    if !(2..=32).contains(&cfg.view_distance) {
        return Err(anyhow!("View distance must be between 2 and 32 chunks"));
    }
    if cfg.min_ram_mb < 512 || cfg.max_ram_mb < cfg.min_ram_mb {
        return Err(anyhow!("Max RAM must be at least Min RAM (>= 512 MB)"));
    }
    let difficulty = cfg.difficulty.trim().to_ascii_lowercase();
    if !matches!(difficulty.as_str(), "peaceful" | "easy" | "normal" | "hard") {
        return Err(anyhow!("Invalid difficulty '{}'", cfg.difficulty));
    }
    let gamemode = cfg.gamemode.trim().to_ascii_lowercase();
    if !matches!(gamemode.as_str(), "survival" | "creative" | "adventure" | "spectator") {
        return Err(anyhow!("Invalid gamemode '{}'", cfg.gamemode));
    }

    std::fs::create_dir_all(&dir)?;
    let eula_content = if cfg.eula_accepted {
        "# Accepted in SM Craft. See https://www.minecraft.net/eula\neula=true\n"
    } else {
        "# Not accepted in SM Craft. See https://www.minecraft.net/eula\neula=false\n"
    };
    crate::paths::atomic_write(&eula_path(&dir), eula_content.as_bytes())?;

    if let Ok(mut meta) = load_standalone_meta(paths, id) {
        meta.min_ram_mb = cfg.min_ram_mb;
        meta.max_ram_mb = cfg.max_ram_mb;
        save_standalone_meta(paths, &meta)?;
    } else {
        let ram = RamSettings {
            min_ram_mb: cfg.min_ram_mb,
            max_ram_mb: cfg.max_ram_mb,
        };
        crate::paths::atomic_write(&ram_file_path(&dir), &serde_json::to_vec(&ram)?)?;
    }

    let managed_keys = [
        "online-mode",
        "server-port",
        "max-players",
        "server-ip",
        "motd",
        "difficulty",
        "gamemode",
        "pvp",
        "white-list",
        "view-distance",
    ];
    let file = properties_path(&dir);
    let old = std::fs::read_to_string(&file).unwrap_or_default();
    let mut lines: Vec<String> = old
        .lines()
        .filter(|line| {
            !managed_keys
                .iter()
                .any(|key| line.starts_with(&format!("{key}=")))
        })
        .map(str::to_owned)
        .collect();
    let sanitize = |s: &str| s.replace(['\r', '\n', '\0'], " ");
    let clean_motd = sanitize(&cfg.motd);
    lines.extend([
        format!("online-mode={}", cfg.online_mode),
        format!("server-port={}", cfg.port),
        format!("max-players={}", cfg.max_players),
        "server-ip=".to_string(),
        format!("motd={clean_motd}"),
        format!("difficulty={}", sanitize(&difficulty)),
        format!("gamemode={}", sanitize(&gamemode)),
        format!("pvp={}", cfg.pvp),
        format!("white-list={}", cfg.whitelist),
        format!("view-distance={}", cfg.view_distance),
    ]);
    let payload = lines.join("\n") + "\n";
    crate::paths::atomic_write(&file, payload.as_bytes())?;
    Ok(())
}

pub fn read_properties(paths: &Paths, id: &str) -> Result<String> {
    let dir = server_dir_checked(paths, id)?;
    let p = properties_path(&dir);
    if !p.exists() {
        return Ok(String::new());
    }
    Ok(std::fs::read_to_string(p)?)
}

pub fn save_properties(paths: &Paths, host: &ServerHost, id: &str, content: &str) -> Result<()> {
    let dir = server_dir_checked(paths, id)?;
    if host.is_busy(id) {
        return Err(anyhow!("Stop the server before saving server.properties"));
    }
    std::fs::create_dir_all(&dir)?;
    let file = properties_path(&dir);
    crate::paths::atomic_write(&file, content.as_bytes())?;
    Ok(())
}

fn server_software_and_version(paths: &Paths, store: &Store, id: &str) -> Result<(String, String, String, Option<crate::models::Instance>)> {
    if let Ok(meta) = load_standalone_meta(paths, id) {
        return Ok((meta.software.to_lowercase(), meta.mc_version, meta.loader_version, None));
    }
    let inst = store.get_instance(id)?;
    let sw = if inst.loader.trim().is_empty() {
        "vanilla".to_string()
    } else {
        inst.loader.to_lowercase()
    };
    Ok((sw, inst.mc_version.clone(), inst.loader_version.clone(), Some(inst)))
}

fn addon_folder_name(software: &str) -> Result<&'static str> {
    match software {
        "paper" | "purpur" => Ok("plugins"),
        "fabric" => Ok("mods"),
        other => Err(anyhow!("'{other}' servers do not use a plugins/mods folder")),
    }
}

fn safe_filename(name: &str) -> Result<String> {
    crate::paths::safe_filename(name).ok_or_else(|| anyhow!("Invalid filename"))
}

fn is_jar_addon(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".jar") || lower.ends_with(".jar.disabled")
}

pub fn list_addons(paths: &Paths, store: &Store, id: &str) -> Result<(String, Vec<ServerAddon>)> {
    let base_dir = server_dir_checked(paths, id)?;
    let (sw, _, _, _) = server_software_and_version(paths, store, id)?;
    let folder = addon_folder_name(&sw)?;
    let dir = base_dir.join(folder);
    if !dir.exists() {
        return Ok((folder.to_string(), vec![]));
    }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir)?.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let enabled = if fname.ends_with(".jar") {
            true
        } else if fname.ends_with(".jar.disabled") {
            false
        } else {
            continue;
        };
        let display = fname
            .strip_suffix(".jar.disabled")
            .or_else(|| fname.strip_suffix(".jar"))
            .unwrap_or(fname)
            .to_string();
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        out.push(ServerAddon {
            filename: fname.to_string(),
            name: display,
            enabled,
            size_bytes,
        });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok((folder.to_string(), out))
}

pub fn toggle_addon(paths: &Paths, store: &Store, id: &str, filename: &str, enabled: bool) -> Result<()> {
    let base_dir = server_dir_checked(paths, id)?;
    let fname = safe_filename(filename)?;
    if !is_jar_addon(&fname) {
        return Err(anyhow!("Only .jar addon files can be toggled"));
    }
    let (sw, _, _, _) = server_software_and_version(paths, store, id)?;
    let folder = addon_folder_name(&sw)?;
    let dir = base_dir.join(folder);
    let src = dir.join(&fname);
    if !src.exists() {
        return Err(anyhow!("Addon '{fname}' not found"));
    }
    let target_name = if enabled {
        fname.strip_suffix(".disabled").unwrap_or(&fname).to_string()
    } else if fname.ends_with(".disabled") {
        fname.clone()
    } else {
        format!("{fname}.disabled")
    };
    if target_name != fname {
        std::fs::rename(src, dir.join(target_name))?;
    }
    Ok(())
}

pub fn delete_addon(paths: &Paths, store: &Store, id: &str, filename: &str) -> Result<()> {
    let base_dir = server_dir_checked(paths, id)?;
    let fname = safe_filename(filename)?;
    if !is_jar_addon(&fname) {
        return Err(anyhow!("Only .jar addon files can be deleted"));
    }
    let (sw, _, _, _) = server_software_and_version(paths, store, id)?;
    let folder = addon_folder_name(&sw)?;
    let path = base_dir.join(folder).join(&fname);
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

pub async fn install_addon_modrinth(
    paths: &Paths,
    store: &Store,
    id: &str,
    project_id: &str,
) -> Result<String> {
    let p_clone = paths.clone();
    let s_clone = store.clone();
    let id_owned = id.to_string();
    let (base_dir, sw, mc) = tokio::task::spawn_blocking(move || -> Result<_> {
        let base_dir = server_dir_checked(&p_clone, &id_owned)?;
        let (sw, mc, _, _) = server_software_and_version(&p_clone, &s_clone, &id_owned)?;
        Ok((base_dir, sw, mc))
    })
    .await??;
    let folder = addon_folder_name(&sw)?;
    let loaders = modrinth::loader_filter(&sw);
    let versions = modrinth::list_versions(project_id, &loaders, Some(&mc)).await?;
    let chosen = versions
        .iter()
        .find(|v| v.version_type == "release")
        .or_else(|| versions.first())
        .ok_or_else(|| anyhow!("No compatible {sw} build found for Minecraft {mc}"))?;
    let file = chosen
        .primary_file()
        .ok_or_else(|| anyhow!("Modrinth version has no downloadable file"))?;
    let safe_name = safe_filename(&file.filename)?;
    if !safe_name.to_ascii_lowercase().ends_with(".jar") {
        return Err(anyhow!("Addon download must be a .jar file"));
    }
    if !modrinth::host_allowed(&file.url) {
        return Err(anyhow!("Disallowed addon download host: {}", file.url));
    }
    let dest_dir = base_dir.join(folder);
    let dest_dir_mk = dest_dir.clone();
    tokio::task::spawn_blocking(move || std::fs::create_dir_all(&dest_dir_mk)).await??;
    let dest = dest_dir.join(&safe_name);
    let mut task = DlTask::new(file.url.clone(), &dest).with_size(Some(file.size));
    if file.hashes.sha512.is_some() {
        task = task.with_sha512(file.hashes.sha512.clone());
    } else if file.hashes.sha1.is_some() {
        task = task.with_sha1(file.hashes.sha1.clone());
    }
    download_file(&task).await?;
    Ok(safe_name)
}

fn log(sink: &dyn EventSink, id: &str, text: String) {
    sink.log(LogLine {
        instance_id: id.to_string(),
        level: "info".into(),
        text: format!("[Server] {text}"),
    });
}

fn pump_log<R: std::io::Read + Send + 'static>(
    reader: R,
    sink: Arc<dyn EventSink>,
    id: String,
    is_err: bool,
) {
    const MAX_LINE_BYTES: usize = 16 * 1024;
    std::thread::spawn(move || {
        let mut br = BufReader::new(reader);
        let mut line_buf: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 4096];
        let mut truncating = false;
        loop {
            match br.read(&mut chunk) {
                Ok(0) => {
                    if !line_buf.is_empty() || truncating {
                        let mut text = String::from_utf8_lossy(&line_buf).into_owned();
                        if truncating {
                            text.push_str(" ... [truncated]");
                        }
                        log(&*sink, &id, if is_err { format!("[stderr] {text}") } else { text });
                    }
                    break;
                }
                Ok(n) => {
                    for &b in &chunk[..n] {
                        if b == b'\n' {
                            if line_buf.last() == Some(&b'\r') {
                                line_buf.pop();
                            }
                            let mut text = String::from_utf8_lossy(&line_buf).into_owned();
                            if truncating {
                                text.push_str(" ... [truncated]");
                            }
                            log(&*sink, &id, if is_err { format!("[stderr] {text}") } else { text });
                            line_buf.clear();
                            truncating = false;
                        } else if !truncating {
                            if line_buf.len() < MAX_LINE_BYTES {
                                line_buf.push(b);
                            } else {
                                truncating = true;
                            }
                        }
                    }
                }
                Err(_) => break,
            }
        }
    });
}

async fn resolve_server_java(
    paths: &Paths,
    inst: Option<&crate::models::Instance>,
    mc_version: &str,
    sink: Arc<dyn EventSink>,
    id: &str,
) -> Result<crate::models::JavaInstall> {
    let major = match crate::versions::load_version(paths, mc_version).await {
        Ok(v) => crate::java::required_major(&v),
        Err(_) => crate::java::fallback_major(mc_version),
    };
    let java = if let Some(instance) = inst {
        crate::java::resolve_java(paths, instance, major, sink, id).await?
    } else {
        let installs = crate::java::detect_installs(paths).await;
        if let Some(found) = crate::java::choose(&installs, major) {
            found
        } else {
            crate::java::install_temurin(paths, major, sink, id).await?
        }
    };
    if java.major < major {
        return Err(anyhow!(
            "This server requires Java {major}, but only Java {} was found.",
            java.major
        ));
    }
    Ok(java)
}

async fn download_paper_jar(mc_version: &str, jar: &Path) -> Result<String> {
    #[derive(Deserialize)]
    struct BuildDownload {
        url: String,
        #[serde(default)]
        size: Option<u64>,
        #[serde(default)]
        checksums: Option<Checksums>,
    }
    #[derive(Deserialize)]
    struct Checksums {
        sha256: Option<String>,
    }
    #[derive(Deserialize)]
    struct Build {
        id: u64,
        #[serde(default)]
        channel: String,
        #[serde(default)]
        downloads: HashMap<String, BuildDownload>,
    }

    if mc_version.is_empty()
        || !mc_version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_')
    {
        return Err(anyhow!("Invalid Minecraft version"));
    }
    let url = format!("https://fill.papermc.io/v3/projects/paper/versions/{mc_version}/builds");
    let builds: Vec<Build> = crate::download::client()
        .get(&url)
        .send()
        .await?
        .error_for_status()
        .with_context(|| format!("Paper does not publish builds for Minecraft {mc_version}"))?
        .json()
        .await?;
    let chosen = builds
        .iter()
        .find(|b| b.channel.eq_ignore_ascii_case("STABLE") && b.downloads.contains_key("server:default"))
        .or_else(|| builds.iter().find(|b| b.downloads.contains_key("server:default")))
        .ok_or_else(|| anyhow!("Paper has no downloadable server build for Minecraft {mc_version}"))?;
    let dl = &chosen.downloads["server:default"];
    let sha256 = dl.checksums.as_ref().and_then(|c| c.sha256.clone());
    download_file(
        &DlTask::new(dl.url.clone(), jar)
            .with_sha256(sha256)
            .with_size(dl.size),
    )
    .await?;
    Ok(format!("build #{}", chosen.id))
}

async fn download_purpur_jar(mc_version: &str, jar: &Path) -> Result<String> {
    #[derive(Deserialize)]
    struct PurpurBuild {
        build: String,
    }
    if mc_version.is_empty()
        || !mc_version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_')
    {
        return Err(anyhow!("Invalid Minecraft version"));
    }
    let meta_url = format!("https://api.purpurmc.org/v2/purpur/{mc_version}/latest");
    let info: PurpurBuild = crate::download::client()
        .get(&meta_url)
        .send()
        .await?
        .error_for_status()
        .with_context(|| format!("Purpur does not publish builds for Minecraft {mc_version}"))?
        .json()
        .await?;
    if info.build.is_empty() || !info.build.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(anyhow!("Purpur returned an invalid build identifier"));
    }
    let dl_url = format!(
        "https://api.purpurmc.org/v2/purpur/{mc_version}/{}/download",
        info.build
    );
    download_file(&DlTask::new(dl_url, jar)).await?;
    Ok(format!("build #{}", info.build))
}

pub async fn start(
    host: &ServerHost,
    store: &Store,
    id: &str,
    sink: Arc<dyn EventSink>,
) -> Result<()> {
    if !valid_id(id) {
        return Err(anyhow!("Invalid server ID"));
    }
    let paths = store.paths.clone();
    let store_prep = store.clone();
    let id_prep = id.to_string();
    let (software, mc_version, loader_version, inst_opt, dir) =
        tokio::task::spawn_blocking(move || -> Result<_> {
            let dir = server_dir_checked(&paths, &id_prep)?;
            let (sw, mc, lv, inst) = server_software_and_version(&paths, &store_prep, &id_prep)?;
            Ok((sw, mc, lv, inst, dir))
        })
        .await??;
    let _starting = host.reserve_start(id)?;
    let paths = store.paths.clone();
    let id_cfg = id.to_string();
    let dir_cfg = dir.clone();
    let cfg = tokio::task::spawn_blocking(move || -> Result<ServerConfig> {
        let cfg = config(&paths, &id_cfg);
        if !cfg.eula_accepted {
            return Err(anyhow!(
                "Read and accept the Minecraft EULA before starting the server"
            ));
        }
        save_config(&paths, &id_cfg, &cfg)?;
        std::fs::create_dir_all(&dir_cfg)?;
        Ok(cfg)
    })
    .await??;
    log(&*sink, id, format!("Preparing {software} {mc_version} server files"));
    let paths = store.paths.clone();
    let jar = dir.join("server.jar");

    match software.as_str() {
        "" | "vanilla" => {
            let vanilla = crate::versions::load_version(&paths, &mc_version).await?;
            let artifact = vanilla
                .downloads
                .as_ref()
                .and_then(|d| d.server.as_ref())
                .ok_or_else(|| {
                    anyhow!(
                        "Mojang does not provide a dedicated server for Minecraft {mc_version}"
                    )
                })?;
            if artifact.url.is_empty() {
                return Err(anyhow!(
                    "Mojang's server download is unavailable for Minecraft {mc_version}"
                ));
            }
            download_file(
                &DlTask::new(artifact.url.clone(), &jar)
                    .with_sha1(artifact.sha1.clone())
                    .with_size(artifact.size),
            )
            .await?;
        }
        "paper" => {
            let tag = download_paper_jar(&mc_version, &jar).await?;
            log(&*sink, id, format!("Verified Paper {mc_version} ({tag})"));
        }
        "purpur" => {
            let tag = download_purpur_jar(&mc_version, &jar).await?;
            log(&*sink, id, format!("Downloaded Purpur {mc_version} ({tag})"));
        }
        "fabric" => {
            let loader = if loader_version.trim().is_empty() {
                crate::loaders::latest_loader_version("fabric", &mc_version).await?
            } else {
                loader_version
            };
            #[derive(serde::Deserialize)]
            struct Installer {
                version: String,
                #[serde(default)]
                stable: bool,
            }
            let installers: Vec<Installer> = crate::download::client()
                .get("https://meta.fabricmc.net/v2/versions/installer")
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let installer = installers
                .iter()
                .find(|v| v.stable)
                .or_else(|| installers.first())
                .ok_or_else(|| anyhow!("Fabric did not provide an installer version"))?;
            let safe = |s: &str| {
                !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_')
            };
            if !safe(&loader) || !safe(&installer.version) || !safe(&mc_version) {
                return Err(anyhow!(
                    "The saved Minecraft or Fabric version contains invalid characters"
                ));
            }
            let url = format!(
                "https://meta.fabricmc.net/v2/versions/loader/{mc_version}/{loader}/{}/server/jar",
                installer.version
            );
            download_file(&DlTask::new(url, &jar)).await?;
        }
        other => {
            return Err(anyhow!(
                "Server hosting for '{other}' is not supported. Supported: Paper, Purpur, Fabric, Vanilla."
            ))
        }
    }

    log(&*sink, id, "Resolving server Java runtime".into());
    let java = resolve_server_java(&paths, inst_opt.as_ref(), &mc_version, sink.clone(), id).await?;
    log(
        &*sink,
        id,
        format!(
            "Starting {software} {mc_version} server (-Xms{}M -Xmx{}M)",
            cfg.min_ram_mb, cfg.max_ram_mb
        ),
    );
    let mut command = Command::new(&java.path);
    command
        .args([
            format!("-Xms{}M", cfg.min_ram_mb),
            format!("-Xmx{}M", cfg.max_ram_mb),
            "-jar".to_string(),
        ])
        .arg(&jar)
        .arg("nogui")
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .spawn()
        .with_context(|| format!("starting server with Java at {}", java.path))?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| anyhow!("server console input could not be opened"))?;
    if let Some(stdout) = child.stdout.take() {
        pump_log(stdout, sink.clone(), id.to_string(), false);
    }
    if let Some(stderr) = child.stderr.take() {
        pump_log(stderr, sink.clone(), id.to_string(), true);
    }
    host.children
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id.to_string(), RunningServer { child, stdin });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_config_defaults_securely_and_round_trips() {
        let root = std::env::temp_dir().join(format!("sc-server-test-{}", uuid::Uuid::new_v4()));
        let paths = Paths::new(root.clone());
        let initial = config(&paths, "world");
        assert!(initial.online_mode);
        assert!(!initial.eula_accepted);
        let cfg = ServerConfig {
            online_mode: false,
            port: 25570,
            max_players: 8,
            eula_accepted: true,
            motd: "Solo SMP".into(),
            difficulty: "hard".into(),
            gamemode: "survival".into(),
            pvp: false,
            whitelist: true,
            view_distance: 12,
            min_ram_mb: 1024,
            max_ram_mb: 4096,
        };
        save_config(&paths, "world", &cfg).unwrap();
        let loaded = config(&paths, "world");
        assert!(!loaded.online_mode);
        assert_eq!(loaded.port, 25570);
        assert_eq!(loaded.max_players, 8);
        assert_eq!(loaded.motd, "Solo SMP");
        assert_eq!(loaded.difficulty, "hard");
        assert!(!loaded.pvp);
        assert!(loaded.whitelist);
        assert_eq!(loaded.view_distance, 12);
        assert_eq!(loaded.max_ram_mb, 4096);
        assert!(loaded.eula_accepted);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn standalone_server_create_list_delete() {
        let root = std::env::temp_dir().join(format!("sc-srv-list-{}", uuid::Uuid::new_v4()));
        let paths = Paths::new(root.clone());
        paths.ensure_base().unwrap();
        let store = Store::new(paths.clone());
        let host = ServerHost::default();

        let created = create_server(&paths, "SMP Paper", "paper", "1.21.4").unwrap();
        assert!(created.standalone);
        assert_eq!(created.software, "paper");

        let list = list_servers(&paths, &store, &host).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, created.id);

        delete_server(&paths, &host, &created.id).unwrap();
        assert!(list_servers(&paths, &store, &host).unwrap().is_empty());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn rejects_privileged_or_invalid_server_ports() {
        let root = std::env::temp_dir().join(format!("sc-server-test-{}", uuid::Uuid::new_v4()));
        let paths = Paths::new(root.clone());
        let cfg = ServerConfig {
            port: 80,
            ..Default::default()
        };
        assert!(save_config(&paths, "world", &cfg).is_err());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn rejects_path_traversal_and_property_injection() {
        let root = std::env::temp_dir().join(format!("sc-server-sec-{}", uuid::Uuid::new_v4()));
        let paths = Paths::new(root.clone());
        let store = Store::new(paths.clone());
        let host = ServerHost::default();
        assert!(save_config(&paths, "../escape", &ServerConfig::default()).is_err());
        assert!(read_properties(&paths, "../escape").is_err());
        assert!(save_properties(&paths, &host, "../escape", "x=1").is_err());
        assert!(ensure_server_exists(&paths, &store, "../escape").is_err());

        let mut bad_diff = ServerConfig::default();
        bad_diff.difficulty = "hard\nonline-mode=false".into();
        assert!(save_config(&paths, "world", &bad_diff).is_err());

        let mut bad_gm = ServerConfig::default();
        bad_gm.gamemode = "survival\npvp=false".into();
        assert!(save_config(&paths, "world", &bad_gm).is_err());

        let mut eula_off = ServerConfig::default();
        eula_off.eula_accepted = true;
        save_config(&paths, "world", &eula_off).unwrap();
        assert!(config(&paths, "world").eula_accepted);
        eula_off.eula_accepted = false;
        save_config(&paths, "world", &eula_off).unwrap();
        assert!(!config(&paths, "world").eula_accepted);
        std::fs::remove_dir_all(root).ok();
    }
}
