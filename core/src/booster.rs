//! FPS Booster: looks at the PC, picks a performance tier, installs the FPS mods and writes
//! settings that suit that PC, so nobody has to open a config file. Everything it changes is
//! backed up first, and `undo` puts it back.

use crate::events::EventSink;
use crate::models::Instance;
use crate::modrinth::{self, FpsReport};
use crate::paths::Paths;
use crate::store::Store;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    pub ram_mb: u64,
    pub threads: usize,
    pub gpu: String,
    pub discrete_gpu: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GpuVendor {
    NvidiaRtx,
    NvidiaOther,
    Amd,
    Intel,
    Unknown,
}

impl GpuVendor {
    pub fn detect(gpu_name: &str) -> Self {
        let g = gpu_name.to_ascii_lowercase();
        if g.contains("nvidia") || g.contains("geforce") || g.contains("rtx") || g.contains("gtx") {
            if g.contains("rtx") {
                GpuVendor::NvidiaRtx
            } else {
                GpuVendor::NvidiaOther
            }
        } else if g.contains("amd") || g.contains("radeon") {
            GpuVendor::Amd
        } else if g.contains("intel") || g.contains("arc") || g.contains("iris") || g.contains("uhd") {
            GpuVendor::Intel
        } else {
            GpuVendor::Unknown
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GpuVendor::NvidiaRtx => "NVIDIA RTX",
            GpuVendor::NvidiaOther => "NVIDIA",
            GpuVendor::Amd => "AMD Radeon",
            GpuVendor::Intel => "Intel Graphics",
            GpuVendor::Unknown => "Standard GPU",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareRecommendation {
    pub vendor: GpuVendor,
    pub suggest_nvidium: bool,
    pub nvidium_note: String,
    pub suggest_vulkanmod: bool,
    pub prefer_discrete_gpu: bool,
    pub render_distance: u32,
    pub simulation_distance: u32,
    pub min_ram_mb: u32,
    pub max_ram_mb: u32,
    pub gc_preset: String,
    pub c2me_threads: usize,
    pub compact_headers_supported: bool,
}

/// Computes dynamic, non-hardcoded recommendations for any GPU/CPU/RAM profile.
pub fn recommend_for_hardware(hw: &Hardware, java_major: Option<u32>) -> HardwareRecommendation {
    let vendor = GpuVendor::detect(&hw.gpu);
    let ram_mb = if hw.ram_mb == 0 { 8192 } else { hw.ram_mb };
    let threads = hw.threads.max(2);

    let suggest_nvidium = vendor == GpuVendor::NvidiaRtx;
    let nvidium_note = if suggest_nvidium {
        "RTX detected: Nvidium accelerates distant terrain when shaders are off.".into()
    } else {
        "Nvidium requires NVIDIA RTX (active when shaders are off).".into()
    };
    let prefer_discrete_gpu = hw.discrete_gpu && hw.gpu.contains(';');

    let (min_ram_mb, max_ram_mb) = if ram_mb < 6000 {
        (512, 2048)
    } else if ram_mb < 10_000 {
        (1024, 3072)
    } else if ram_mb < 18_000 {
        (1024, 4096)
    } else {
        (2048, 6144)
    };

    let render_distance = if ram_mb < 6000 || threads < 4 {
        8
    } else if ram_mb < 12_000 || !hw.discrete_gpu {
        12
    } else {
        16
    };
    let simulation_distance = if threads < 4 {
        6
    } else if threads < 8 {
        8
    } else {
        10
    };

    let compact_headers_supported = java_major.map(|m| m >= 24).unwrap_or(false);
    let gc_preset = if java_major.map(|m| m >= 21).unwrap_or(true) && ram_mb >= 8192 {
        "Generational ZGC".into()
    } else {
        "G1GC".into()
    };

    let c2me_threads = (threads / 3).clamp(1, 6);

    HardwareRecommendation {
        vendor,
        suggest_nvidium,
        nvidium_note,
        suggest_vulkanmod: false,
        prefer_discrete_gpu,
        render_distance,
        simulation_distance,
        min_ram_mb,
        max_ram_mb,
        gc_preset,
        c2me_threads,
        compact_headers_supported,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessUsage {
    pub pid: u32,
    pub name: String,
    pub mem_mb: u64,
    pub cpu_pct: f32,
}

/// Read-only summary of the host used to explain Minecraft readiness.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemReport {
    pub os: String,
    pub architecture: String,
    pub processor: String,
    pub physical_cores: usize,
    pub graphics_drivers: String,
    pub hardware: Hardware,
    pub available_ram_mb: u64,
    pub free_disk_mb: Option<u64>,
    pub java: Vec<crate::models::JavaInstall>,
    pub diagnoses: Vec<String>,
    pub power_profile: Option<String>,
    pub heavy_processes: Vec<ProcessUsage>,
}

pub fn system_scan(data_root: &Path) -> SystemReport {
    let hardware = detect();
    let (graphics_drivers, os, free_disk_mb, available_ram_mb, processor, physical_cores) = {
        #[cfg(windows)]
        {
            let (_, avail_mb) = win32::memory_mb();
            let (cpu_name, cpu_cores) = win32::cpu_info();
            let (_, drivers) = win32::gpu_info();
            (
                drivers.join("; "),
                win32::os_version(),
                win32::free_disk_mb(data_root),
                avail_mb,
                cpu_name,
                cpu_cores,
            )
        }
        #[cfg(not(windows))]
        {
            let gpu = run("sh", &["-c", "glxinfo -B 2>/dev/null | sed -n '/OpenGL vendor string:/p; /OpenGL renderer string:/p; /OpenGL version string:/p'"]).unwrap_or_default().trim().replace('\n', " · ");
            let os_ver = if cfg!(target_os = "linux") {
                std::fs::read_to_string("/etc/os-release").ok().and_then(|s| s.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=").map(|v| v.trim_matches('"').to_string()))).unwrap_or_else(|| "Linux".into())
            } else {
                std::env::consts::OS.to_string()
            };
            let free = run("df", &["-Pk", &data_root.to_string_lossy()]).and_then(|s| s.lines().last().and_then(|l| l.split_whitespace().nth(3)?.parse::<u64>().ok())).map(|kb| kb / 1024);
            let ram_mb = available_ram_mb();
            let (cpu_name, cpu_cores) = processor_info();
            (gpu, os_ver, free, ram_mb, cpu_name, cpu_cores)
        }
    };
    let java = Vec::new();
    let mut diagnoses = Vec::new();
    if available_ram_mb > 0 && available_ram_mb < 2048 { diagnoses.push("Available memory is below 2 GB. Close memory-heavy apps before launching Minecraft.".into()); }
    if hardware.ram_mb > 0 && hardware.ram_mb < 4096 { diagnoses.push("This device has less than 4 GB of RAM; use a small mod set and keep at least 1.5 GB for the operating system.".into()); }
    if hardware.gpu.is_empty() { diagnoses.push("Could not identify a graphics adapter. Update the graphics driver and check that OpenGL is available.".into()); }
    if cfg!(windows) { diagnose_windows_graphics(&graphics_drivers, !hardware.gpu.is_empty(), &mut diagnoses); }
    if let Some(free) = free_disk_mb { if free < 4096 { diagnoses.push("Less than 4 GB is free on the launcher drive. Free disk space before installing or updating game files.".into()); } }
    if diagnoses.is_empty() { diagnoses.push("No major hardware or storage issue was detected. Mod compatibility and graphics drivers can still affect launch performance.".into()); }
    let power_profile = current_power_profile();
    let heavy_processes = heavy_processes();
    SystemReport { os, architecture: std::env::consts::ARCH.into(), processor, physical_cores, graphics_drivers, hardware, available_ram_mb, free_disk_mb, java, diagnoses, power_profile, heavy_processes }
}

fn diagnose_windows_graphics(details: &str, gpu_detected: bool, diagnoses: &mut Vec<String>) {
    if details.split("; ").any(|g| g.ends_with("status 22") || g.ends_with("status 10")) {
        diagnoses.push("Windows reports that a graphics adapter is disabled or failed to start (Device Manager status 10/22). Enable it or reinstall its driver, then restart the PC.".into());
    }
    if gpu_detected && details.is_empty() {
        diagnoses.push("Windows found a graphics adapter but could not read its driver status through CIM. Check the adapter in Device Manager and install the manufacturer's driver if needed.".into());
    }
    if details.split("; ").any(|g| g.ends_with("driver ") || g.contains("driver  |")) {
        diagnoses.push("Windows did not return a graphics driver version. Install the latest driver from your PC or GPU manufacturer.".into());
    }
}

#[cfg(not(windows))]
fn processor_info() -> (String, usize) {
    let info = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let name = info.lines().find_map(|l| l.strip_prefix("model name\t: ").map(str::to_owned)).unwrap_or_default();
    let cores = info.lines().find_map(|l| l.strip_prefix("cpu cores\t: ").and_then(|s| s.parse().ok())).unwrap_or(0);
    (name, cores)
}

#[cfg(not(windows))]
fn available_ram_mb() -> u64 {
    std::fs::read_to_string("/proc/meminfo").ok().and_then(|s| s.lines().find_map(|l| l.strip_prefix("MemAvailable:").and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok()))).map(|kb| kb / 1024).unwrap_or(0)
}

pub fn host_ram_mb() -> u64 {
    #[cfg(windows)]
    {
        win32::memory_mb().0
    }
    #[cfg(not(windows))]
    {
        std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|m| {
                m.lines().find_map(|l| {
                    l.strip_prefix("MemTotal:")
                        .and_then(|r| r.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
                })
            })
            .map(|kb| kb / 1024)
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Potato,
    Balanced,
    Performance,
    MaxFps,
}

impl Tier {
    pub fn id(self) -> &'static str {
        match self {
            Tier::Potato => "potato",
            Tier::Balanced => "balanced",
            Tier::Performance => "performance",
            Tier::MaxFps => "maxfps",
        }
    }
    pub fn parse(s: &str) -> Option<Tier> {
        match s {
            "potato" => Some(Tier::Potato),
            "balanced" => Some(Tier::Balanced),
            "performance" => Some(Tier::Performance),
            "maxfps" => Some(Tier::MaxFps),
            _ => None,
        }
    }
}

/// Everything the booster would change, shown in the UI before anything is applied.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub tier: String,
    pub recommended: String,
    pub hardware: Hardware,
    pub min_ram_mb: u32,
    pub max_ram_mb: u32,
    pub jvm_args: String,
    /// (setting, value) pairs written to options.txt
    pub options: Vec<(String, String)>,
    pub render_distance: u32,
    pub simulation_distance: u32,
    pub already_boosted: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoostReport {
    pub plan: Plan,
    pub mods: Option<FpsReport>,
    pub notes: Vec<String>,
}

// ---------- looking at the PC ----------

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let mut c = std::process::Command::new(cmd);
    c.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

fn is_essential_process(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    const EXACT_SHELLS: &[&str] = &[
        "sh", "bash", "zsh", "dash", "fish", "ash", "ksh", "csh", "tcsh", "pwsh", "powershell",
    ];
    if EXACT_SHELLS.contains(&stem) {
        return true;
    }
    [
        "smcraft", "systemd", "dbus", "hyprland", "sway", "kwin", "gnome-shell",
        "plasmashell", "xorg", "xwayland", "wayland", "pipewire", "wireplumber",
        "pulseaudio", "xdg-desktop", "quickshell", "waybar", "sshd", "login",
        "explorer", "dwm", "csrss", "wininit", "services", "lsass", "svchost", "smss",
    ]
    .iter()
    .any(|p| stem.contains(p))
}

#[cfg(target_os = "linux")]
fn current_uid() -> Option<u32> {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| {
        s.lines()
            .find_map(|l| l.strip_prefix("Uid:"))
            .and_then(|v| v.split_whitespace().next())
            .and_then(|u| u.parse::<u32>().ok())
    })
}

#[cfg(any(not(windows), test))]
fn parse_ps_processes(raw: &str, my_uid: u32, my_pid: u32) -> Vec<ProcessUsage> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let mut rest = line.trim_start();
        let mut take_tok = || -> Option<&str> {
            let end = rest.find(char::is_whitespace)?;
            let tok = &rest[..end];
            rest = rest[end..].trim_start();
            Some(tok)
        };
        let (Some(pid_s), Some(uid_s), Some(rss_s), Some(cpu_s)) = (take_tok(), take_tok(), take_tok(), take_tok()) else {
            continue;
        };
        let (Ok(pid), Ok(uid), Ok(rss_kb), Ok(cpu_pct)) = (pid_s.parse::<u32>(), uid_s.parse::<u32>(), rss_s.parse::<u64>(), cpu_s.parse::<f32>()) else {
            continue;
        };
        let name = rest.trim();
        if pid == my_pid || uid != my_uid || name.is_empty() || is_essential_process(name) {
            continue;
        }
        let mem_mb = rss_kb / 1024;
        if mem_mb >= 80 || cpu_pct >= 15.0 {
            out.push(ProcessUsage { pid, name: name.to_string(), mem_mb, cpu_pct });
        }
    }
    out.sort_by(|a, b| b.mem_mb.cmp(&a.mem_mb));
    out.truncate(8);
    out
}

/// Lists up to 8 user-owned background processes consuming significant RAM (>= 80 MB) or CPU (>= 15%).
pub fn heavy_processes() -> Vec<ProcessUsage> {
    #[cfg(target_os = "linux")]
    {
        let Some(uid) = current_uid() else { return Vec::new() };
        let Some(raw) = run("ps", &["-eo", "pid=,uid=,rss=,pcpu=,comm=", "--sort=-rss"]) else { return Vec::new() };
        return parse_ps_processes(&raw, uid, std::process::id());
    }
    #[cfg(windows)]
    {
        return win32::heavy_processes(std::process::id());
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        Vec::new()
    }
}

/// Requests a graceful close (SIGTERM / taskkill) for a user-owned non-essential process.
pub fn close_process(pid: u32) -> Result<()> {
    if pid <= 1 || pid == std::process::id() {
        return Err(anyhow!("Refusing to close protected process {pid}"));
    }
    #[cfg(target_os = "linux")]
    {
        let uid = current_uid().ok_or_else(|| anyhow!("Could not determine current user"))?;
        let owner = run("ps", &["-p", &pid.to_string(), "-o", "uid="])
            .and_then(|s| s.trim().parse::<u32>().ok())
            .ok_or_else(|| anyhow!("Process {pid} is no longer running"))?;
        if owner != uid {
            return Err(anyhow!("Process {pid} is not owned by the current user"));
        }
        let comm = run("ps", &["-p", &pid.to_string(), "-o", "comm="]).unwrap_or_default();
        if is_essential_process(&comm) {
            return Err(anyhow!("Refusing to close essential session process {}", comm.trim()));
        }
        let status = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status()
            .context("running kill")?;
        if !status.success() {
            return Err(anyhow!("Could not stop process {pid}"));
        }
        return Ok(());
    }
    #[cfg(windows)]
    {
        let Some((name, same_user)) = win32::process_info(pid) else {
            return Err(anyhow!("Process {pid} is no longer running"));
        };
        if !same_user {
            return Err(anyhow!("Process {pid} is not owned by the current user"));
        }
        if is_essential_process(&name) {
            return Err(anyhow!("Refusing to close essential process {}", name.trim()));
        }
        let pid_str = pid.to_string();
        let mut c = std::process::Command::new("taskkill");
        c.args(["/PID", &pid_str, "/T"]);
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let status = c.status().context("running taskkill")?;
        if !status.success() {
            return Err(anyhow!("Could not stop process {pid}"));
        }
        return Ok(());
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        Err(anyhow!("Closing background processes is not supported on this OS"))
    }
}

pub fn current_power_profile() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        if let Some(p) = run("powerprofilesctl", &["get"]) {
            let t = p.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
        if let Ok(gov) = std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor") {
            let t = gov.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
        return None;
    }
    #[cfg(windows)]
    {
        return run("powercfg", &["/getactivescheme"]).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        None
    }
}

/// Switches the host power profile to performance mode when supported without elevated privileges.
pub fn enable_performance_power() -> Result<Option<String>> {
    #[cfg(target_os = "linux")]
    {
        let Some(cur) = run("powerprofilesctl", &["get"]) else {
            return Ok(None);
        };
        if cur.trim().eq_ignore_ascii_case("performance") {
            return Ok(Some("System power profile is already set to performance".into()));
        }
        let status = std::process::Command::new("powerprofilesctl")
            .args(["set", "performance"])
            .status()?;
        if status.success() {
            return Ok(Some("Switched system power profile to performance".into()));
        }
        return Ok(None);
    }
    #[cfg(windows)]
    {
        let mut c = std::process::Command::new("powercfg");
        c.args(["/setactive", "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"]);
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let status = c.status()?;
        if status.success() {
            return Ok(Some("Switched Windows power plan to High Performance".into()));
        }
        return Ok(None);
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        Ok(None)
    }
}

/// Removes stale `.tmp`/`.part` staging files inside launcher temp/cache directories.
pub fn clean_launcher_temp(paths: &Paths) -> Result<u64> {
    let mut freed = 0u64;
    for dir_name in ["tmp", "cache", "downloads"] {
        let dir = paths.root.join(dir_name);
        if !dir.is_dir() {
            continue;
        }
        for entry in std::fs::read_dir(&dir)? {
            let Ok(entry) = entry else { continue };
            let p = entry.path();
            if p.is_file() {
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
                if matches!(ext, "tmp" | "part") {
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    if std::fs::remove_file(&p).is_ok() {
                        freed += size;
                    }
                }
            }
        }
    }
    Ok(freed)
}

pub fn detect() -> Hardware {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    #[cfg(windows)]
    let (ram_mb, gpu) = (win32::memory_mb().0, win32::gpu_info().0.join(";"));
    #[cfg(not(windows))]
    let (ram_mb, gpu) = {
        let r = host_ram_mb();
        let mut g = String::new();
        if let Some(o) = run("lspci", &[]) {
            let names: Vec<String> = o
                .lines()
                .filter(|l| l.contains("VGA") || l.contains("3D controller"))
                .map(|l| l.splitn(3, ':').nth(2).unwrap_or(l).trim().to_string())
                .collect();
            g = names.join(";");
        }
        (r, g)
    };
    let discrete_gpu = gpu_is_discrete(&gpu);
    Hardware { ram_mb, threads, gpu, discrete_gpu }
}

/// True when any listed GPU looks like a dedicated card (not Intel/AMD integrated graphics).
pub fn gpu_is_discrete(names: &str) -> bool {
    names.split(';').any(|n| {
        let n = n.to_lowercase();
        let nvidia = n.contains("nvidia") || n.contains("geforce") || n.contains("rtx") || n.contains("gtx") || n.contains("quadro");
        let amd = n.contains("radeon rx") || n.contains("radeon pro") || n.contains(" rx ") || n.contains("radeon vii");
        let arc = n.contains("intel") && n.contains("arc");
        nvidia || amd || arc
    })
}

/// Picks the tier that suits this PC.
pub fn recommend(hw: &Hardware) -> Tier {
    // ram_mb == 0 means detection failed: assume an average PC rather than the weakest.
    let ram = if hw.ram_mb == 0 { 8192 } else { hw.ram_mb };
    if ram < 6000 || hw.threads < 4 || (!hw.discrete_gpu && ram < 12000) {
        Tier::Potato
    } else if hw.discrete_gpu && ram >= 12000 && hw.threads >= 8 {
        Tier::Performance
    } else {
        Tier::Balanced
    }
}

// ---------- what each tier sets ----------

pub fn make_plan_for_ram(
    tier: Tier,
    already_boosted: bool,
    min_ram_mb: u32,
    max_ram_mb: u32,
) -> Plan {
    let hw = Hardware { ram_mb: 0, threads: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4), gpu: String::new(), discrete_gpu: false };
    make_plan_inner(&hw, tier, already_boosted, Some((min_ram_mb, max_ram_mb)))
}

pub fn make_plan(hw: &Hardware, tier: Tier, already_boosted: bool) -> Plan {
    make_plan_inner(hw, tier, already_boosted, None)
}

fn make_plan_inner(
    hw: &Hardware,
    tier: Tier,
    already_boosted: bool,
    explicit_ram: Option<(u32, u32)>,
) -> Plan {
    let (render, sim, entity, particles, graphics, clouds, ao, blend, mip, shadows, fps): (u32, u32, &str, u32, u32, &str, bool, u32, u32, bool, u32) = match tier {
        Tier::Potato => (10, 6, "0.5", 2, 0, "false", false, 0, 0, false, 260),
        Tier::Balanced => (12, 8, "0.75", 1, 1, "false", true, 1, 2, false, 260),
        Tier::Performance => (12, 10, "0.85", 2, 1, "false", true, 1, 2, false, 260),
        Tier::MaxFps => (10, 6, "0.55", 2, 0, "false", false, 1, 1, false, 260),
    };
    // Preserve user-configured RAM without automatic host clamping/adaptation
    let (min_ram, max_ram) = explicit_ram.unwrap_or_else(|| {
        let fallback_max = if tier == Tier::Potato { 2048 } else { 4096 };
        let fallback_min = if tier == Tier::Potato { 512 } else { 1024 };
        (fallback_min, fallback_max)
    });
    let max_ram = max_ram.max(min_ram);
    let region_mb = if max_ram >= 8192 { 16 } else if max_ram >= 4096 { 8 } else { 4 };
    let mut jvm = format!(
        "-XX:+UseG1GC -XX:+UnlockExperimentalVMOptions -XX:+ParallelRefProcEnabled -XX:MaxGCPauseMillis=35 \
         -XX:+DisableExplicitGC -XX:+PerfDisableSharedMem \
         -XX:G1NewSizePercent=25 -XX:G1MaxNewSizePercent=45 -XX:G1ReservePercent=15 \
         -XX:InitiatingHeapOccupancyPercent=25 -XX:G1HeapRegionSize={region_mb}M"
    );
    if max_ram >= 4096 && (hw.ram_mb == 0 || hw.ram_mb >= 8192) {
        jvm.push_str(" -XX:+AlwaysPreTouch");
    }
    let b = |v: bool| if v { "true" } else { "false" }.to_string();
    let options = vec![
        ("renderDistance".to_string(), render.to_string()),
        ("simulationDistance".to_string(), sim.to_string()),
        ("entityDistanceScaling".to_string(), entity.to_string()),
        ("particles".to_string(), particles.to_string()),
        ("graphicsMode".to_string(), graphics.to_string()),
        ("renderClouds".to_string(), format!("\"{clouds}\"")),
        ("ao".to_string(), b(ao)),
        ("biomeBlendRadius".to_string(), blend.to_string()),
        ("mipmapLevels".to_string(), mip.to_string()),
        ("entityShadows".to_string(), b(shadows)),
        ("enableVsync".to_string(), "false".to_string()),
        ("maxFps".to_string(), fps.to_string()),
    ];
    Plan {
        tier: tier.id().into(),
        recommended: recommend(hw).id().into(),
        hardware: hw.clone(),
        min_ram_mb: min_ram,
        max_ram_mb: max_ram.max(min_ram),
        jvm_args: jvm,
        options,
        render_distance: render,
        simulation_distance: sim,
        already_boosted,
    }
}

/// Sodium's settings for a tier, merged into the file it already has.
fn sodium_patch(tier: Tier, hw: &Hardware) -> serde_json::Value {
    let fast = matches!(tier, Tier::Potato | Tier::MaxFps);
    let threads = if tier == Tier::Potato {
        1
    } else {
        // Keep chunk meshing capped at <=4 threads so the render thread retains dedicated physical cores.
        (hw.threads / 4).clamp(1, 4)
    };
    let ahead = if fast { 2 } else { 3 };
    serde_json::json!({
        "quality": {
            "weather_quality": if fast { "FAST" } else { "DEFAULT" },
            "leaves_quality": if fast { "FAST" } else { "DEFAULT" },
            "improved_fluid_shaping": false,
            "use_closest_point_entity_sort": false
        },
        "performance": {
            "chunk_builder_threads": threads,
            "chunk_build_defer_mode": "ALWAYS",
            "always_defer_chunk_updates_v2": true,
            "animate_only_visible_textures": true,
            "use_entity_culling": true,
            "use_fog_occlusion": true,
            "use_block_face_culling": true,
            "use_no_error_g_l_context": false
        },
        "advanced": {
            "cpu_render_ahead_limit": ahead
        }
    })
}

/// Sodium Extra tweaks merged when `config/sodium-extra-options.json` is present or installed.
fn sodium_extra_patch(tier: Tier) -> serde_json::Value {
    let potato = tier == Tier::Potato;
    serde_json::json!({
        "animation_settings": {
            "animation": !potato,
            "water": !potato,
            "lava": !potato
        },
        "particle_settings": {
            "particles": true,
            "rain_splash": false,
            "block_break": !potato,
            "block_breaking": !potato
        },
        "extra_settings": {
            "steady_debug_hud": true
        }
    })
}

fn merge_json(base: &mut serde_json::Value, patch: &serde_json::Value) {
    if let (Some(b), Some(p)) = (base.as_object_mut(), patch.as_object()) {
        for (k, v) in p {
            match b.get_mut(k) {
                Some(bv) if bv.is_object() && v.is_object() => merge_json(bv, v),
                _ => {
                    b.insert(k.clone(), v.clone());
                }
            }
        }
    } else {
        *base = patch.clone();
    }
}

/// Sets `key:value` lines in an options.txt text, keeping every other line.
pub fn patch_options(text: &str, set: &[(String, String)]) -> String {
    let mut done = vec![false; set.len()];
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let key = line.split(':').next().unwrap_or("");
        if let Some(i) = set.iter().position(|(k, _)| k == key) {
            out.push(format!("{}:{}", set[i].0, set[i].1));
            done[i] = true;
        } else {
            out.push(line.to_string());
        }
    }
    for (i, (k, v)) in set.iter().enumerate() {
        if !done[i] {
            out.push(format!("{k}:{v}"));
        }
    }
    out.join("\n") + "\n"
}

#[derive(Debug, Clone)]
pub struct StartingPrefs {
    pub gui_scale: u32,
    pub fov_deg: u32,
    pub gamma: f32,
    pub vsync: bool,
    pub particles: u32,
    pub smooth_lighting: bool,
    pub view_bobbing: bool,
    pub render_distance: u32,
    pub simulation_distance: u32,
}

impl Default for StartingPrefs {
    fn default() -> Self {
        StartingPrefs {
            gui_scale: 0,
            fov_deg: 90,
            gamma: 1.0,
            vsync: false,
            particles: 1,
            smooth_lighting: true,
            view_bobbing: true,
            render_distance: 12,
            simulation_distance: 8,
        }
    }
}

/// Patches pre-install starting game preferences into `options.txt`, preserving all other keys.
pub fn patch_starting_prefs(old: &str, p: &StartingPrefs) -> String {
    let fov_norm = ((p.fov_deg.clamp(70, 110) as f32) - 70.0) / 40.0;
    let b = |v: bool| if v { "true" } else { "false" }.to_string();
    patch_options(
        old,
        &[
            ("guiScale".into(), p.gui_scale.min(4).to_string()),
            ("fov".into(), format!("{fov_norm:.2}")),
            ("gamma".into(), format!("{:.1}", p.gamma.clamp(0.0, 1.0))),
            ("enableVsync".into(), b(p.vsync)),
            ("particles".into(), p.particles.min(2).to_string()),
            ("ao".into(), b(p.smooth_lighting)),
            ("bobView".into(), b(p.view_bobbing)),
            ("renderDistance".into(), p.render_distance.clamp(4, 32).to_string()),
            ("simulationDistance".into(), p.simulation_distance.clamp(4, 24).to_string()),
        ],
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionKind {
    Bool,
    Int,
    Text,
}

#[derive(Debug, Clone)]
pub struct GameOption {
    pub key: String,
    pub value: String,
    pub category: &'static str,
    pub kind: OptionKind,
}

fn categorize_option(key: &str) -> &'static str {
    let k = key.to_ascii_lowercase();
    if k.contains("sound") || k.contains("music") || k.contains("voice") {
        "Audio"
    } else if k.contains("key_") || k.contains("mouse") || k.contains("sensitivity") || k.contains("fov") || k.contains("sneak") || k.contains("sprint") {
        "Controls & Camera"
    } else if k.contains("render") || k.contains("fps") || k.contains("vsync") || k.contains("fullscreen") || k.contains("gamma") || k.contains("gui") || k.contains("simulation") {
        "Video & Display"
    } else if k.contains("particle") || k.contains("cloud") || k.contains("graphics") || k.contains("mipmap") || k.contains("ao") || k.contains("biome") || k.contains("entity") {
        "Quality & Particles"
    } else {
        "Other"
    }
}

pub fn parse_options_structured(text: &str) -> Vec<GameOption> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some((k, v)) = line.split_once(':') else { continue };
        let key = k.trim();
        if key.is_empty() {
            continue;
        }
        let val = v.trim();
        let kind = if val == "true" || val == "false" {
            OptionKind::Bool
        } else if val.parse::<i64>().is_ok() {
            OptionKind::Int
        } else {
            OptionKind::Text
        };
        out.push(GameOption {
            key: key.to_string(),
            value: val.to_string(),
            category: categorize_option(key),
            kind,
        });
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotInfo {
    pub id: String,
    pub label: String,
    pub created_at: i64,
    pub files: usize,
}

#[derive(Debug, Serialize, Deserialize)]
struct SnapshotManifest {
    info: SnapshotInfo,
    files: BTreeMap<String, String>,
    mods: Vec<String>,
}

const SNAPSHOT_FILES: [&str; 5] = [
    "options.txt",
    "config/sodium-options.json",
    "config/embeddium-options.json",
    "config/sodium-extra-options.json",
    "config/c2me.toml",
];

fn snapshots_dir(paths: &Paths, inst_id: &str) -> std::path::PathBuf {
    paths.instance_dir(inst_id).join(".smcraft-snapshots")
}

/// Saves a lightweight named snapshot of key configs and mods manifest under `<instance>/.smcraft-snapshots/`.
pub fn create_snapshot(paths: &Paths, inst_id: &str, label: &str) -> Result<SnapshotInfo> {
    if !crate::paths::is_valid_segment(inst_id) {
        return Err(anyhow!("Invalid instance id"));
    }
    let game = paths.game_dir(inst_id);
    let mut files = BTreeMap::new();
    for rel in SNAPSHOT_FILES {
        let p = game.join(rel);
        if p.is_file() {
            if let Ok(txt) = std::fs::read_to_string(&p) {
                files.insert(rel.to_string(), txt);
            }
        }
    }
    let mut mods = Vec::new();
    if let Ok(rd) = std::fs::read_dir(game.join("mods")) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.ends_with(".jar") || n.ends_with(".jar.disabled") {
                mods.push(n);
            }
        }
    }
    mods.sort();
    let now = chrono::Utc::now().timestamp();
    let id = format!("snap-{now}-{}", std::process::id());
    let info = SnapshotInfo {
        id: id.clone(),
        label: label.to_string(),
        created_at: now,
        files: files.len(),
    };
    let dir = snapshots_dir(paths, inst_id);
    std::fs::create_dir_all(&dir)?;
    let manifest = SnapshotManifest { info: info.clone(), files, mods };
    crate::paths::atomic_write(&dir.join(format!("{id}.json")), &serde_json::to_vec_pretty(&manifest)?)?;
    Ok(info)
}

pub fn list_snapshots(paths: &Paths, inst_id: &str) -> Vec<SnapshotInfo> {
    if !crate::paths::is_valid_segment(inst_id) {
        return Vec::new();
    }
    let dir = snapshots_dir(paths, inst_id);
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = std::fs::read(&p) {
            if let Ok(m) = serde_json::from_slice::<SnapshotManifest>(&raw) {
                out.push(m.info);
            }
        }
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    out
}

pub fn restore_snapshot(paths: &Paths, inst_id: &str, snap_id: &str) -> Result<usize> {
    if !crate::paths::is_valid_segment(inst_id) || !crate::paths::is_valid_segment(snap_id) {
        return Err(anyhow!("Invalid snapshot or instance id"));
    }
    let p = snapshots_dir(paths, inst_id).join(format!("{snap_id}.json"));
    let raw = std::fs::read(&p).with_context(|| "reading snapshot")?;
    let m: SnapshotManifest = serde_json::from_slice(&raw).with_context(|| "parsing snapshot")?;
    let game = paths.game_dir(inst_id);
    let mut restored = 0usize;
    for (rel, content) in m.files {
        if crate::paths::safe_rel(&rel).is_none() {
            continue;
        }
        let dst = game.join(&rel);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        crate::paths::atomic_write(&dst, content.as_bytes())?;
        restored += 1;
    }
    Ok(restored)
}

// ---------- backup / undo ----------

#[derive(Debug, Serialize, Deserialize, Default)]
struct Backup {
    min_ram_mb: u32,
    max_ram_mb: u32,
    jvm_args: String,
    #[serde(default)]
    use_nvidia_gpu: bool,
    /// path inside .minecraft -> old content (None = the file did not exist)
    files: BTreeMap<String, Option<String>>,
    installed_mods: Vec<String>,
}

fn backup_path(paths: &Paths, id: &str) -> std::path::PathBuf {
    paths.instance_dir(id).join("booster-backup.json")
}

fn load_backup(paths: &Paths, id: &str) -> Result<Option<Backup>> {
    let p = backup_path(paths, id);
    let raw = match std::fs::read_to_string(&p) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", p.display())),
    };
    let backup = serde_json::from_str(&raw)
        .with_context(|| format!("booster backup {} is corrupted; refusing to overwrite it", p.display()))?;
    Ok(Some(backup))
}

fn save_backup(paths: &Paths, id: &str, backup: &Backup) -> Result<()> {
    let data = serde_json::to_vec_pretty(backup)?;
    crate::paths::atomic_write(&backup_path(paths, id), &data)
        .with_context(|| format!("saving booster backup for {id}"))
}

fn remember_file(b: &mut Backup, game: &Path, rel: &str) -> Result<()> {
    if !b.files.contains_key(rel) {
        let path = game.join(rel);
        let old = match std::fs::read_to_string(&path) {
            Ok(value) => Some(value),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e).with_context(|| format!("backing up {}", path.display())),
        };
        b.files.insert(rel.to_string(), old);
    }
    Ok(())
}

pub fn is_boosted(paths: &Paths, id: &str) -> bool {
    backup_path(paths, id).exists()
}

pub fn plan_for(paths: &Paths, inst: &Instance, tier: Option<&str>) -> Plan {
    let hw = detect();
    let t = tier.and_then(Tier::parse).unwrap_or_else(|| recommend(&hw));
    make_plan_inner(&hw, t, is_boosted(paths, &inst.id), Some((inst.min_ram_mb, inst.max_ram_mb)))
}

fn has_mod_installed(
    mods: Option<&FpsReport>,
    game: &Path,
    project_ids: &[&str],
    title_names: &[&str],
    jar_prefixes: &[&str],
) -> bool {
    let in_report = mods.is_some_and(|r| {
        r.installed.iter().any(|m| {
            let title = m.title.trim().to_ascii_lowercase();
            project_ids.contains(&m.project_id.as_str()) || title_names.contains(&title.as_str())
        })
    });
    if in_report {
        return true;
    }
    std::fs::read_dir(game.join("mods"))
        .map(|d| {
            d.flatten().any(|e| {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                if !name.ends_with(".jar") && !name.ends_with(".jar.disabled") {
                    return false;
                }
                let stem = name.trim_end_matches(".disabled").trim_end_matches(".jar");
                jar_prefixes.iter().any(|p| {
                    stem == *p
                        || stem.starts_with(&format!("{p}-"))
                        || stem.starts_with(&format!("{p}_"))
                        || stem.starts_with(&format!("{p}+"))
                })
            })
        })
        .unwrap_or(false)
}

fn prepare_json_config(backup: &mut Backup, game: &Path, rel: &str, patch: &serde_json::Value) -> Result<Vec<u8>> {
    remember_file(backup, game, rel)?;
    let mut cur: serde_json::Value = std::fs::read_to_string(game.join(rel))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    merge_json(&mut cur, patch);
    Ok(serde_json::to_vec_pretty(&cur)?)
}

pub async fn apply(
    paths: &Paths,
    store: &Store,
    inst: &Instance,
    tier: Option<&str>,
    sink: &dyn EventSink,
) -> Result<BoostReport> {
    if !crate::paths::is_valid_segment(&inst.id) {
        return Err(anyhow!("Invalid instance ID"));
    }
    let _ = create_snapshot(paths, &inst.id, &format!("Before FPS Booster ({})", tier.unwrap_or("auto")));
    let hw = tokio::task::spawn_blocking(detect).await?;
    let t = tier.and_then(Tier::parse).unwrap_or_else(|| recommend(&hw));
    let paths_prep = paths.clone();
    let inst_id_prep = inst.id.clone();
    let (already_boosted, existing_backup) = tokio::task::spawn_blocking(move || -> Result<_> {
        let boosted = is_boosted(&paths_prep, &inst_id_prep);
        let bak = load_backup(&paths_prep, &inst_id_prep)?;
        Ok((boosted, bak))
    })
    .await??;
    let plan = make_plan_inner(&hw, t, already_boosted, Some((inst.min_ram_mb, inst.max_ram_mb)));
    let game = paths.game_dir(&inst.id);
    let game_mk = game.clone();
    tokio::task::spawn_blocking(move || std::fs::create_dir_all(&game_mk)).await??;
    let mut notes = vec![];

    // 1. the mods (Fabric / Quilt / Forge / NeoForge)
    let mut backup = existing_backup.unwrap_or_else(|| Backup {
        min_ram_mb: inst.min_ram_mb,
        max_ram_mb: inst.max_ram_mb,
        jvm_args: inst.jvm_args.clone(),
        use_nvidia_gpu: inst.use_nvidia_gpu,
        ..Default::default()
    });
    let mods = if modrinth::loader_filter(&inst.loader).is_empty() {
        notes.push(format!(
            "The FPS mods need a Fabric, Quilt, Forge, or NeoForge instance (this one is {}). Memory and game settings were still tuned.",
            inst.loader
        ));
        None
    } else {
        let r = modrinth::install_fps_stack(paths, inst, sink).await?;
        for m in &r.installed {
            if !backup.installed_mods.contains(&m.filename) {
                backup.installed_mods.push(m.filename.clone());
            }
        }
        if r.installed.is_empty() && r.skipped.is_empty() {
            notes.push("All supported FPS mods are already installed; tuned game options, Sodium config, and JVM flags.".into());
        } else if !r.skipped.is_empty() {
            notes.push(format!("No build for {} {} yet: {}.", inst.loader, inst.mc_version, r.skipped.join(", ")));
        }
        Some(r)
    };

    // 2. Snapshot every file we are about to mutate and persist the backup BEFORE modifying anything.
    let paths_save = paths.clone();
    let store_save = store.clone();
    let inst_save = inst.clone();
    let opts_base = plan.options.clone();
    let mods_clone = mods.clone();
    let hw_clone = hw.clone();
    let min_ram = plan.min_ram_mb;
    let max_ram = plan.max_ram_mb;
    let jvm_args = plan.jvm_args.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let game = paths_save.game_dir(&inst_save.id);
        let mut pending_writes: Vec<(String, Vec<u8>)> = Vec::new();

        remember_file(&mut backup, &game, "options.txt")?;
        let old = std::fs::read_to_string(game.join("options.txt")).unwrap_or_default();
        let mut opts = opts_base;
        if old.contains("graphicsPreset:") {
            let preset = if matches!(t, Tier::Potato | Tier::MaxFps) { "\"fast\"" } else { "\"fancy\"" };
            opts.push(("graphicsPreset".into(), preset.into()));
        }
        pending_writes.push(("options.txt".into(), patch_options(&old, &opts).into_bytes()));

        let sodium_installed = has_mod_installed(
            mods_clone.as_ref(),
            &game,
            &["AANobbMI"],
            &["sodium"],
            &["sodium-fabric", "sodium-neoforge", "sodium-forge", "sodium-mc"],
        ) || game.join("config/sodium-options.json").is_file();
        if sodium_installed {
            let bytes = prepare_json_config(&mut backup, &game, "config/sodium-options.json", &sodium_patch(t, &hw_clone))?;
            pending_writes.push(("config/sodium-options.json".into(), bytes));
        }

        let embeddium_installed = has_mod_installed(
            mods_clone.as_ref(),
            &game,
            &["sk9r6Axr"],
            &["embeddium"],
            &["embeddium"],
        ) || game.join("config/embeddium-options.json").is_file();
        if embeddium_installed {
            let bytes = prepare_json_config(&mut backup, &game, "config/embeddium-options.json", &sodium_patch(t, &hw_clone))?;
            pending_writes.push(("config/embeddium-options.json".into(), bytes));
        }

        let sodium_extra_installed = has_mod_installed(
            mods_clone.as_ref(),
            &game,
            &["PtjYWJkn"],
            &["sodium extra", "embeddium extra"],
            &["sodium-extra", "sodiumextra", "embeddium-extra"],
        ) || game.join("config/sodium-extra-options.json").is_file();
        if sodium_extra_installed {
            let bytes = prepare_json_config(&mut backup, &game, "config/sodium-extra-options.json", &sodium_extra_patch(t))?;
            pending_writes.push(("config/sodium-extra-options.json".into(), bytes));
        }

        let c2me_installed = has_mod_installed(
            mods_clone.as_ref(),
            &game,
            &["VSNURh3q"],
            &["c2me", "concurrent chunk management"],
            &["c2me-fabric", "c2me"],
        ) || game.join("config/c2me.toml").is_file();
        if c2me_installed {
            let c2me_rel = "config/c2me.toml";
            remember_file(&mut backup, &game, c2me_rel)?;
            let c2me_threads = (hw_clone.threads.max(2) / 3).clamp(1, 6);
            let c2me_toml = format!(
                "# Tuned by SM Craft for {} logical threads\n\
                 [general]\n\
                 defaultTickThreadCount = {}\n\
                 [ioSystem]\n\
                 async = true\n\
                 [threading]\n\
                 worldGenWorkers = {}\n",
                hw_clone.threads.max(2),
                c2me_threads,
                c2me_threads
            );
            pending_writes.push((c2me_rel.into(), c2me_toml.into_bytes()));
        }

        if t == Tier::MaxFps {
            let iris_rel = "config/iris.properties";
            let iris_path = game.join(iris_rel);
            if iris_path.is_file() {
                if let Ok(orig) = std::fs::read_to_string(&iris_path) {
                    remember_file(&mut backup, &game, iris_rel)?;
                    let mut found = false;
                    let mut lines: Vec<String> = orig
                        .lines()
                        .map(|l| {
                            let trimmed = l.trim_start();
                            if trimmed.starts_with("enableShaders")
                                && trimmed["enableShaders".len()..].trim_start().starts_with('=')
                            {
                                found = true;
                                "enableShaders=false".to_string()
                            } else {
                                l.to_string()
                            }
                        })
                        .collect();
                    if !found {
                        lines.push("enableShaders=false".to_string());
                    }
                    let patched = lines.join("\n") + "\n";
                    pending_writes.push((iris_rel.into(), patched.into_bytes()));
                }
            }
        }

        // Write backup atomically BEFORE mutating options.txt or config/*.json.
        save_backup(&paths_save, &inst_save.id, &backup)?;

        for (rel, bytes) in pending_writes {
            crate::paths::atomic_write(&game.join(&rel), &bytes)
                .with_context(|| format!("writing {rel}"))?;
        }

        let mut updated = inst_save;
        updated.min_ram_mb = min_ram;
        updated.max_ram_mb = max_ram;
        updated.jvm_args = jvm_args;
        // Only enable PRIME render offload env vars on hybrid dual-GPU systems (e.g. iGPU + dGPU),
        // never on single-GPU systems where NVIDIA is already the primary display adapter.
        if hw_clone.discrete_gpu && hw_clone.gpu.contains(';') {
            updated.use_nvidia_gpu = true;
        }
        store_save.save_instance(&updated)?;
        Ok(())
    })
    .await??;

    Ok(BoostReport { plan, mods, notes })
}

pub fn undo(paths: &Paths, store: &Store, inst: &Instance) -> Result<()> {
    if !crate::paths::is_valid_segment(&inst.id) {
        return Err(anyhow!("Invalid instance ID"));
    }
    let b = load_backup(paths, &inst.id)?
        .ok_or_else(|| anyhow!("Nothing to undo: the FPS Booster was not applied to this instance."))?;
    let game = paths.game_dir(&inst.id);
    for (rel, content) in &b.files {
        let Some(safe) = crate::paths::safe_rel(rel) else {
            return Err(anyhow!("Refusing to restore unsafe path from backup: {rel}"));
        };
        let p = game.join(safe);
        match content {
            Some(c) => crate::paths::atomic_write(&p, c.as_bytes())
                .with_context(|| format!("restoring {}", p.display()))?,
            None => {
                if p.exists() {
                    std::fs::remove_file(&p)
                        .with_context(|| format!("removing {}", p.display()))?;
                }
            }
        }
    }
    for f in &b.installed_mods {
        modrinth::remove_mod(paths, &inst.id, f)
            .with_context(|| format!("removing boosted mod {f}"))?;
    }
    let mut updated = inst.clone();
    updated.min_ram_mb = b.min_ram_mb;
    updated.max_ram_mb = b.max_ram_mb;
    updated.jvm_args = b.jvm_args.clone();
    updated.use_nvidia_gpu = b.use_nvidia_gpu;
    store.save_instance(&updated)?;
    // Delete backup only after every restoration step succeeded.
    std::fs::remove_file(backup_path(paths, &inst.id))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hw(ram: u64, threads: usize, gpu: &str) -> Hardware {
        Hardware { ram_mb: ram, threads, gpu: gpu.into(), discrete_gpu: gpu_is_discrete(gpu) }
    }

    #[test]
    fn tiers() {
        assert_eq!(recommend(&hw(32000, 12, "NVIDIA GeForce RTX 4050 Laptop GPU;AMD Radeon(TM) Graphics")), Tier::Performance);
        assert_eq!(recommend(&hw(16000, 6, "NVIDIA GeForce GTX 1650")), Tier::Balanced);
        assert_eq!(recommend(&hw(8000, 4, "Intel(R) UHD Graphics")), Tier::Potato);
        assert_eq!(recommend(&hw(4000, 8, "NVIDIA GeForce RTX 3060")), Tier::Potato);
        // RAM unknown (0) is treated as 8 GB: with no dedicated GPU that is the Potato tier
        assert_eq!(recommend(&hw(0, 8, "")), Tier::Potato);
    }

    #[test]
    fn discrete_detection() {
        assert!(gpu_is_discrete("Intel(R) UHD Graphics;NVIDIA GeForce RTX 4050"));
        assert!(!gpu_is_discrete("AMD Radeon(TM) Graphics"));
        assert!(gpu_is_discrete("AMD Radeon RX 6600"));
        assert!(!gpu_is_discrete(""));
    }

    #[test]
    fn explicit_ram_is_preserved_without_adaptation() {
        let p = make_plan_for_ram(Tier::Performance, false, 2150, 102400);
        assert_eq!(p.min_ram_mb, 2150);
        assert_eq!(p.max_ram_mb, 102400);
        assert!(p.jvm_args.contains("G1HeapRegionSize"));
    }

    #[test]
    fn options_are_patched_not_replaced() {
        let old = "version:3955\nrenderDistance:32\nfov:0.5\nmaxFps:60\n";
        let new = patch_options(old, &[("renderDistance".into(), "12".into()), ("particles".into(), "1".into())]);
        assert!(new.contains("renderDistance:12"));
        assert!(new.contains("fov:0.5"));
        assert!(new.contains("maxFps:60"));
        assert!(new.contains("particles:1"));
        assert!(!new.contains("renderDistance:32"));
    }

    #[test]
    fn sodium_json_merges() {
        let mut cur = serde_json::json!({"quality":{"enable_vignette":false,"leaves_quality":"FANCY"},"advanced":{"x":1}});
        merge_json(&mut cur, &sodium_patch(Tier::Balanced, &hw(16000, 8, "")));
        assert_eq!(cur["quality"]["enable_vignette"], false);
        assert_eq!(cur["quality"]["leaves_quality"], "DEFAULT");
        assert_eq!(cur["advanced"]["x"], 1);
        assert_eq!(cur["performance"]["use_block_face_culling"], true);
    }

    #[test]
    fn windows_graphics_failure_is_explained() {
        let mut findings = Vec::new();
        diagnose_windows_graphics("Intel UHD | driver 31.0 | status 22", true, &mut findings);
        assert!(findings.iter().any(|d| d.contains("Device Manager status 10/22")));
    }

    #[test]
    fn maxfps_tier_sets_aggressive_options() {
        assert_eq!(Tier::parse("maxfps"), Some(Tier::MaxFps));
        let p = make_plan(&hw(16000, 12, "NVIDIA GeForce RTX 4060"), Tier::MaxFps, false);
        assert_eq!(p.tier, "maxfps");
        assert!(p.options.iter().any(|(k, v)| k == "ao" && v == "false"));
        assert!(p.options.iter().any(|(k, v)| k == "entityShadows" && v == "false"));
        assert!(p.options.iter().any(|(k, v)| k == "entityDistanceScaling" && v == "0.55"));
        assert!(p.options.iter().any(|(k, v)| k == "maxFps" && v == "260"));
        assert!(p.options.iter().any(|(k, v)| k == "enableVsync" && v == "false"));
    }

    #[cfg(windows)]
    #[test]
    fn starting_prefs_writes_exact_options_txt_keys() {
        let prefs = StartingPrefs {
            gui_scale: 3,
            fov_deg: 90,
            gamma: 1.0,
            vsync: false,
            particles: 2,
            smooth_lighting: true,
            view_bobbing: false,
            render_distance: 14,
            simulation_distance: 8,
        };
        let patched = patch_starting_prefs("soundCategory_master:0.8\n", &prefs);
        assert!(patched.contains("soundCategory_master:0.8"));
        assert!(patched.contains("guiScale:3"));
        assert!(patched.contains("fov:0.50"));
        assert!(patched.contains("gamma:1.0"));
        assert!(patched.contains("enableVsync:false"));
        assert!(patched.contains("particles:2"));
        assert!(patched.contains("ao:true"));
        assert!(patched.contains("bobView:false"));
        assert!(patched.contains("renderDistance:14"));
        assert!(patched.contains("simulationDistance:8"));
    }

    #[test]
    fn hardware_recommendations_adapt_to_vendor_cpu_and_ram() {
        let rtx = Hardware { ram_mb: 32768, threads: 16, gpu: "Intel(R) UHD Graphics; NVIDIA GeForce RTX 4070".into(), discrete_gpu: true };
        let rec_rtx = recommend_for_hardware(&rtx, Some(24));
        assert_eq!(rec_rtx.vendor, GpuVendor::NvidiaRtx);
        assert!(rec_rtx.suggest_nvidium);
        assert!(rec_rtx.prefer_discrete_gpu);
        assert!(rec_rtx.compact_headers_supported);
        assert_eq!(rec_rtx.gc_preset, "Generational ZGC");
        assert_eq!(rec_rtx.render_distance, 16);
        assert_eq!(rec_rtx.simulation_distance, 10);

        let amd = Hardware { ram_mb: 16384, threads: 12, gpu: "AMD Radeon RX 7800 XT".into(), discrete_gpu: true };
        let rec_amd = recommend_for_hardware(&amd, Some(21));
        assert_eq!(rec_amd.vendor, GpuVendor::Amd);
        assert!(!rec_amd.suggest_nvidium);
        assert!(!rec_amd.suggest_vulkanmod);
        assert_eq!(rec_amd.gc_preset, "Generational ZGC");

        let intel = Hardware { ram_mb: 8192, threads: 4, gpu: "Intel(R) Iris(R) Xe Graphics".into(), discrete_gpu: false };
        let rec_intel = recommend_for_hardware(&intel, Some(21));
        assert_eq!(rec_intel.vendor, GpuVendor::Intel);
        assert!(!rec_intel.suggest_nvidium);
        assert_eq!(rec_intel.render_distance, 12);
        assert_eq!(rec_intel.simulation_distance, 8);

        let low = Hardware { ram_mb: 4096, threads: 2, gpu: "Intel UHD Graphics".into(), discrete_gpu: false };
        let rec_low = recommend_for_hardware(&low, Some(17));
        assert_eq!(rec_low.gc_preset, "G1GC");
        assert_eq!(rec_low.max_ram_mb, 2048);
        assert_eq!(rec_low.render_distance, 8);
        assert_eq!(rec_low.simulation_distance, 6);
    }

    #[cfg(windows)]
    #[test]
    fn windows_system_scan_reads_windows_cim_data() {
        let report = system_scan(&std::env::temp_dir());
        assert!(report.os.to_lowercase().contains("windows"));
        assert!(!report.processor.is_empty());
        assert!(report.hardware.ram_mb > 0);
    }

    #[test]
    fn heavy_process_parser_filters_essential_and_small() {
        let raw = "  100  1000 1048576 12.5 chromium\n  101  1000  512000  5.0 Hyprland\n  102  1000   20480  1.0 smallapp\n  103  1000  300000  1.2 smcraft-ui\n  104     0  500000  1.0 rootproc\n";
        let list = parse_ps_processes(raw, 1000, 999);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].pid, 100);
        assert_eq!(list[0].name, "chromium");
        assert_eq!(list[0].mem_mb, 1024);
    }

    #[test]
    fn essential_process_uses_exact_shell_names() {
        assert!(is_essential_process("sh"));
        assert!(is_essential_process("bash"));
        assert!(is_essential_process("powershell.exe"));
        assert!(is_essential_process("pwsh"));
        assert!(!is_essential_process("chromium"));
        assert!(!is_essential_process("shared-helper"));
        assert!(!is_essential_process("crashpad_handler"));
    }

    #[test]
    fn corrupt_backup_is_not_silently_discarded() {
        let base = std::env::temp_dir().join(format!("smcraft-bak-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let paths = Paths::new(base.clone());
        let p = backup_path(&paths, "demo");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"{not json").unwrap();
        assert!(load_backup(&paths, "demo").is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn clean_launcher_temp_only_removes_tmp_and_part() {
        let base = std::env::temp_dir().join(format!("smcraft-clean-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let paths = Paths::new(base.clone());
        std::fs::create_dir_all(base.join("cache")).unwrap();
        std::fs::write(base.join("cache/dl.part"), vec![1u8; 128]).unwrap();
        std::fs::write(base.join("cache/keep.json"), vec![2u8; 64]).unwrap();
        let freed = clean_launcher_temp(&paths).unwrap();
        assert_eq!(freed, 128);
        assert!(!base.join("cache/dl.part").exists());
        assert!(base.join("cache/keep.json").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn sodium_and_neoforge_jar_detection_avoids_sodium_extra_false_positive() {
        let base = std::env::temp_dir().join(format!("smcraft-sodium-detect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let game = base.join("game");
        let mods = game.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("sodium-extra-neoforge-0.9.5+mc1.21.1.jar"), b"x").unwrap();
        assert!(!has_mod_installed(None, &game, &["AANobbMI"], &["sodium"], &["sodium-fabric", "sodium-neoforge", "sodium-forge", "sodium-mc"]));
        assert!(has_mod_installed(None, &game, &["PtjYWJkn"], &["sodium extra"], &["sodium-extra", "sodiumextra"]));
        std::fs::write(mods.join("sodium-neoforge-0.8.13+mc1.21.1.jar"), b"x").unwrap();
        assert!(has_mod_installed(None, &game, &["AANobbMI"], &["sodium"], &["sodium-fabric", "sodium-neoforge", "sodium-forge", "sodium-mc"]));
        let _ = std::fs::remove_dir_all(&base);
    }
}

#[cfg(windows)]
mod win32 {
    use super::{is_essential_process, ProcessUsage};
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    const INVALID_HANDLE: *mut c_void = -1isize as *mut c_void;
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const PROCESS_VM_READ: u32 = 0x0010;
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER: u32 = 1;

    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct SysLogicalProcInfo {
        processor_mask: usize,
        relationship: u32,
        _pad: [u64; 2],
    }

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    extern "system" {
        fn GlobalMemoryStatusEx(buf: *mut MemoryStatusEx) -> i32;
        fn GetDiskFreeSpaceExW(dir: *const u16, avail: *mut u64, total: *mut u64, free: *mut u64) -> i32;
        fn GetLogicalProcessorInformation(buf: *mut SysLogicalProcInfo, len: *mut u32) -> i32;
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
        fn Process32FirstW(snap: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snap: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn K32GetProcessMemoryInfo(process: *mut c_void, ppsmem: *mut ProcessMemoryCounters, cb: u32) -> i32;
        fn QueryFullProcessImageNameW(process: *mut c_void, flags: u32, exe: *mut u16, size: *mut u32) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
        fn CloseHandle(h: *mut c_void) -> i32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(process: *mut c_void, access: u32, token: *mut *mut c_void) -> i32;
        fn GetTokenInformation(token: *mut c_void, class: u32, info: *mut u8, len: u32, ret_len: *mut u32) -> i32;
        fn EqualSid(sid1: *const u8, sid2: *const u8) -> i32;
    }

    pub fn memory_mb() -> (u64, u64) {
        let mut st = MemoryStatusEx {
            dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
            dw_memory_load: 0,
            ull_total_phys: 0,
            ull_avail_phys: 0,
            ull_total_page_file: 0,
            ull_avail_page_file: 0,
            ull_total_virtual: 0,
            ull_avail_virtual: 0,
            ull_avail_extended_virtual: 0,
        };
        if unsafe { GlobalMemoryStatusEx(&mut st) } != 0 {
            (st.ull_total_phys / 1024 / 1024, st.ull_avail_phys / 1024 / 1024)
        } else {
            (0, 0)
        }
    }

    pub fn free_disk_mb(path: &Path) -> Option<u64> {
        let mut target = path.to_path_buf();
        while !target.exists() {
            target = target.parent()?.to_path_buf();
        }
        let wide: Vec<u16> = target.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let mut avail = 0u64;
        if unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, std::ptr::null_mut(), std::ptr::null_mut()) } != 0 {
            Some(avail / 1024 / 1024)
        } else {
            None
        }
    }

    pub fn cpu_info() -> (String, usize) {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let name = hklm
            .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
            .and_then(|k| k.get_value::<String, _>("ProcessorNameString"))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let mut len = 0u32;
        unsafe { GetLogicalProcessorInformation(std::ptr::null_mut(), &mut len) };
        let elem = std::mem::size_of::<SysLogicalProcInfo>();
        let mut cores = 0usize;
        if len as usize >= elem {
            let mut buf = vec![
                SysLogicalProcInfo { processor_mask: 0, relationship: 0, _pad: [0; 2] };
                len as usize / elem
            ];
            if unsafe { GetLogicalProcessorInformation(buf.as_mut_ptr(), &mut len) } != 0 {
                cores = buf.iter().filter(|i| i.relationship == 0).count();
            }
        }
        (name, cores)
    }

    pub fn os_version() -> String {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let Ok(k) = hklm.open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion") else {
            return "Windows".into();
        };
        let name = k.get_value::<String, _>("ProductName").unwrap_or_else(|_| "Windows".into());
        let build = k.get_value::<String, _>("CurrentBuildNumber").unwrap_or_default();
        if build.is_empty() { name } else { format!("{name} (build {build})") }
    }

    pub fn gpu_info() -> (Vec<String>, Vec<String>) {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let Ok(cls) = hklm.open_subkey(r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}") else {
            return (Vec::new(), Vec::new());
        };
        let mut names = Vec::new();
        let mut details = Vec::new();
        for sub in cls.enum_keys().flatten() {
            if sub.len() != 4 || !sub.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let Ok(k) = cls.open_subkey(&sub) else { continue };
            let Ok(desc) = k.get_value::<String, _>("DriverDesc") else { continue };
            let desc = desc.trim().to_string();
            if desc.is_empty() { continue; }
            let ver = k.get_value::<String, _>("DriverVersion").unwrap_or_default();
            let status: u32 = k.get_value("ConfigManagerErrorCode").unwrap_or(0);
            names.push(desc.clone());
            details.push(format!("{desc} | driver {ver} | status {status}"));
        }
        (names, details)
    }

    pub fn heavy_processes(my_pid: u32) -> Vec<ProcessUsage> {
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snap == INVALID_HANDLE || snap.is_null() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut entry = ProcessEntry32W {
            dw_size: std::mem::size_of::<ProcessEntry32W>() as u32,
            cnt_usage: 0,
            th32_process_id: 0,
            th32_default_heap_id: 0,
            th32_module_id: 0,
            cnt_threads: 0,
            th32_parent_process_id: 0,
            pc_pri_class_base: 0,
            dw_flags: 0,
            sz_exe_file: [0; 260],
        };
        if unsafe { Process32FirstW(snap, &mut entry) } != 0 {
            loop {
                let pid = entry.th32_process_id;
                if pid > 4 && pid != my_pid {
                    let end = entry.sz_exe_file.iter().position(|&c| c == 0).unwrap_or(entry.sz_exe_file.len());
                    let name = String::from_utf16_lossy(&entry.sz_exe_file[..end]);
                    if !is_essential_process(&name) {
                        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid) };
                        if !h.is_null() {
                            let mut pmc = ProcessMemoryCounters {
                                cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
                                page_fault_count: 0,
                                peak_working_set_size: 0,
                                working_set_size: 0,
                                quota_peak_paged_pool_usage: 0,
                                quota_paged_pool_usage: 0,
                                quota_peak_non_paged_pool_usage: 0,
                                quota_non_paged_pool_usage: 0,
                                pagefile_usage: 0,
                                peak_pagefile_usage: 0,
                            };
                            if unsafe { K32GetProcessMemoryInfo(h, &mut pmc, pmc.cb) } != 0 && pmc.working_set_size >= 83_886_080 {
                                out.push(ProcessUsage { pid, name, mem_mb: (pmc.working_set_size / (1024 * 1024)) as u64, cpu_pct: 0.0 });
                            }
                            unsafe { CloseHandle(h) };
                        }
                    }
                }
                if unsafe { Process32NextW(snap, &mut entry) } == 0 {
                    break;
                }
            }
        }
        unsafe { CloseHandle(snap) };
        out.sort_by(|a, b| b.mem_mb.cmp(&a.mem_mb));
        out.truncate(8);
        out
    }

    unsafe fn token_user_sid(proc_handle: *mut c_void) -> Option<Vec<u8>> {
        let mut tok = std::ptr::null_mut();
        if OpenProcessToken(proc_handle, TOKEN_QUERY, &mut tok) == 0 {
            return None;
        }
        let mut len = 0u32;
        GetTokenInformation(tok, TOKEN_USER, std::ptr::null_mut(), 0, &mut len);
        let mut buf = vec![0u8; len as usize];
        let ok = len > 0 && GetTokenInformation(tok, TOKEN_USER, buf.as_mut_ptr(), len, &mut len) != 0;
        CloseHandle(tok);
        if ok { Some(buf) } else { None }
    }

    pub fn process_info(pid: u32) -> Option<(String, bool)> {
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 4096];
        let mut sz = buf.len() as u32;
        let name = if unsafe { QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut sz) } != 0 {
            let full = String::from_utf16_lossy(&buf[..sz as usize]);
            Path::new(&full).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or(full)
        } else {
            String::new()
        };
        let same_user = unsafe {
            match (token_user_sid(h), token_user_sid(GetCurrentProcess())) {
                (Some(t), Some(me)) => {
                    let s1 = *(t.as_ptr() as *const *const u8);
                    let s2 = *(me.as_ptr() as *const *const u8);
                    EqualSid(s1, s2) != 0
                }
                _ => false,
            }
        };
        unsafe { CloseHandle(h) };
        if name.is_empty() { None } else { Some((name, same_user)) }
    }
}
