use crate::install::InstallPlan;
use crate::mcjson::{flatten_args, McVersion};
use crate::models::{Account, Instance};
use crate::paths::Paths;
use std::collections::HashMap;
use std::path::Path;

pub struct Launch {
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// Optional direct-join target passed at launch time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickPlay {
    Singleplayer(String),
    Multiplayer(String),
}

fn supports_quick_play(mc_version: &str) -> bool {
    let clean = mc_version.trim();
    let mut parts = clean.split('.');
    let Some(maj) = parts.next().and_then(|s| s.parse::<u32>().ok()) else {
        return true;
    };
    let minor_str = parts.next().unwrap_or("0").split(|c: char| !c.is_ascii_digit()).next().unwrap_or("0");
    let min = minor_str.parse::<u32>().unwrap_or(0);
    maj > 1 || (maj == 1 && min >= 20)
}

fn split_host_port(addr: &str) -> (String, Option<String>) {
    let t = addr.trim();
    if t.starts_with('[') {
        if let Some(end) = t.find(']') {
            let host = &t[1..end];
            let rest = t[end + 1..].trim();
            if let Some(port) = rest.strip_prefix(':') {
                return (host.to_string(), (!port.is_empty()).then(|| port.to_string()));
            }
            return (host.to_string(), None);
        }
    }
    if let Some((host, port)) = t.rsplit_once(':') {
        if !host.contains(':') && !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) {
            return (host.to_string(), Some(port.to_string()));
        }
    }
    (t.to_string(), None)
}

/// Splits a user-typed JVM argument string, honouring double quotes.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    for c in s.chars() {
        match c {
            '"' => in_q = !in_q,
            c if c.is_whitespace() && !in_q => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn substitute(s: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        if let Some(end) = after_open.find('}') {
            let key = &after_open[..end];
            if let Some(val) = vars.get(key) {
                out.push_str(val);
                rest = &after_open[end + 1..];
                continue;
            }
        }
        out.push_str("${");
        rest = after_open;
    }
    out.push_str(rest);
    out
}

pub fn allocated_cores(total_cores: usize, pct: u8) -> usize {
    let total = total_cores.max(1);
    let p = pct.clamp(10, 100) as usize;
    ((total * p + 99) / 100).clamp(1, total)
}

fn has_flag_prefix(args: &[String], prefix: &str) -> bool {
    args.iter().any(|a| a.starts_with(prefix))
}

pub fn build(
    paths: &Paths,
    inst: &Instance,
    v: &McVersion,
    plan: &InstallPlan,
    acc: &Account,
    access_token: Option<&str>,
    natives_dir: &Path,
    game_dir: &Path,
) -> Launch {
    build_with_cpu(paths, inst, v, plan, acc, access_token, natives_dir, game_dir, 100)
}

pub fn build_with_cpu(
    paths: &Paths,
    inst: &Instance,
    v: &McVersion,
    plan: &InstallPlan,
    acc: &Account,
    access_token: Option<&str>,
    natives_dir: &Path,
    game_dir: &Path,
    cpu_cores_pct: u8,
) -> Launch {
    build_with_options(paths, inst, v, plan, acc, access_token, natives_dir, game_dir, cpu_cores_pct, None)
}

#[allow(clippy::too_many_arguments)]
pub fn build_with_options(
    paths: &Paths,
    inst: &Instance,
    v: &McVersion,
    plan: &InstallPlan,
    acc: &Account,
    access_token: Option<&str>,
    natives_dir: &Path,
    game_dir: &Path,
    cpu_cores_pct: u8,
    quick_play: Option<&QuickPlay>,
) -> Launch {
    let sep = if cfg!(windows) { ";" } else { ":" };
    let classpath = plan
        .classpath
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join(sep);
    let custom_res = inst.window_width > 0 && inst.window_height > 0;

    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("auth_player_name", acc.username.clone());
    vars.insert("version_name", v.id.clone());
    vars.insert("game_directory", game_dir.to_string_lossy().to_string());
    vars.insert("assets_root", paths.assets().to_string_lossy().to_string());
    vars.insert("assets_index_name", plan.asset_index_id.clone());
    vars.insert("auth_uuid", acc.uuid.clone());
    vars.insert("auth_access_token", access_token.unwrap_or("0").to_string());
    vars.insert("auth_session", access_token.unwrap_or("0").to_string());
    vars.insert("clientid", String::new());
    vars.insert("auth_xuid", String::new());
    vars.insert("user_type", if access_token.is_some() { "msa" } else { "legacy" }.into());
    vars.insert("user_properties", "{}".into());
    vars.insert("profile_properties", "{}".into());
    vars.insert("version_type", v.kind.clone().unwrap_or_else(|| "release".into()));
    vars.insert("launcher_name", "SM Craft".into());
    vars.insert("launcher_version", "1.0".into());
    vars.insert("natives_directory", natives_dir.to_string_lossy().to_string());
    vars.insert("classpath", classpath);
    vars.insert("classpath_separator", sep.into());
    vars.insert("library_directory", paths.libraries().to_string_lossy().to_string());
    vars.insert("game_assets", plan.game_assets.to_string_lossy().to_string());
    vars.insert("resolution_width", inst.window_width.to_string());
    vars.insert("resolution_height", inst.window_height.to_string());

    let mut features: HashMap<String, bool> = HashMap::new();
    features.insert("has_custom_resolution".into(), custom_res);

    let raw_max = if inst.max_ram_mb == 0 { 2048 } else { inst.max_ram_mb.max(256) };
    let raw_min = if inst.min_ram_mb == 0 { 512 } else { inst.min_ram_mb.max(256) };
    let (min, max) = if raw_min > raw_max { (raw_max, raw_max) } else { (raw_min, raw_max) };

    let mut args: Vec<String> = vec![format!("-Xms{min}M"), format!("-Xmx{max}M")];
    let modern_java = v.java_version.as_ref().map(|j| j.major_version >= 16).unwrap_or(false);
    for a in split_args(&inst.jvm_args) {
        if modern_java
            && (a.starts_with("-XX:+UseConcMarkSweepGC")
                || a.starts_with("-XX:+CMSIncrementalMode")
                || a.starts_with("-XX:PermSize=")
                || a.starts_with("-XX:MaxPermSize="))
        {
            continue;
        }
        args.push(a);
    }
    if let Some(l) = &plan.logging_arg {
        args.push(l.clone());
    }

    let jvm_raw: Vec<String> = match v.arguments.as_ref() {
        Some(a) if !a.jvm.is_empty() => flatten_args(&a.jvm, &features),
        _ => vec![
            "-Djava.library.path=${natives_directory}".into(),
            "-cp".into(),
            "${classpath}".into(),
        ],
    };

    // Universal multi-core JVM thread allocation (scales dynamically to allocated host cores).
    let total_cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let cores = allocated_cores(total_cores, cpu_cores_pct);
    let pool_cores = cores;
    let eff_parallel = args
        .iter()
        .chain(jvm_raw.iter())
        .rev()
        .find_map(|a| a.strip_prefix("-XX:ParallelGCThreads=").and_then(|v| v.parse::<usize>().ok()))
        .unwrap_or(pool_cores)
        .max(1);
    let conc = (eff_parallel / 2).max(1).min(eff_parallel);
    if !has_flag_prefix(&args, "-XX:ParallelGCThreads=") && !has_flag_prefix(&jvm_raw, "-XX:ParallelGCThreads=") {
        args.push(format!("-XX:ParallelGCThreads={pool_cores}"));
    }
    if !has_flag_prefix(&args, "-XX:ConcGCThreads=") && !has_flag_prefix(&jvm_raw, "-XX:ConcGCThreads=") {
        args.push(format!("-XX:ConcGCThreads={conc}"));
    }
    if !has_flag_prefix(&args, "-Djava.util.concurrent.ForkJoinPool.common.parallelism=") {
        args.push(format!("-Djava.util.concurrent.ForkJoinPool.common.parallelism={pool_cores}"));
    }
    if !has_flag_prefix(&args, "-Dsmcraft.modpack=") {
        let is_modpack = inst.group.eq_ignore_ascii_case("Modpacks")
            || inst.notes.to_ascii_lowercase().contains("modpack")
            || game_dir.join("manifest.json").exists()
            || game_dir.join("modrinth.index.json").exists()
            || game_dir.join("mmc-pack.json").exists();
        args.push(format!("-Dsmcraft.modpack={is_modpack}"));
    }
    let java_11_plus = v.java_version.as_ref().map(|j| j.major_version >= 11).unwrap_or(false);
    if cpu_cores_pct < 100 && java_11_plus && !has_flag_prefix(&args, "-XX:ActiveProcessorCount=") {
        args.push(format!("-XX:ActiveProcessorCount={cores}"));
    }
    let java_21_plus = v.java_version.as_ref().map(|j| j.major_version >= 21).unwrap_or(false);
    let java_24_plus = v.java_version.as_ref().map(|j| j.major_version >= 24).unwrap_or(false);
    let is_gc_flag = |a: &str| (a.starts_with("-XX:+Use") || a.starts_with("-XX:-Use")) && a.ends_with("GC");
    let has_gc = args.iter().any(|a| is_gc_flag(a)) || jvm_raw.iter().any(|a| is_gc_flag(a));
    let exp_locked = args
        .iter()
        .chain(jvm_raw.iter())
        .any(|a| a == "-XX:-UnlockExperimentalVMOptions");
    if java_24_plus
        && !exp_locked
        && !args.iter().chain(jvm_raw.iter()).any(|a| a == "-XX:+UseCompactObjectHeaders" || a == "-XX:-UseCompactObjectHeaders")
    {
        if !args.iter().any(|a| a == "-XX:+UnlockExperimentalVMOptions") {
            args.push("-XX:+UnlockExperimentalVMOptions".into());
        }
        args.push("-XX:+UseCompactObjectHeaders".into());
    }
    if java_21_plus && args.iter().chain(jvm_raw.iter()).any(|a| a == "-XX:+UseZGC") {
        if !args.iter().chain(jvm_raw.iter()).any(|a| a == "-XX:+ZGenerational" || a == "-XX:-ZGenerational") {
            args.push("-XX:+ZGenerational".into());
        }
        if !args.iter().chain(jvm_raw.iter()).any(|a| a == "-XX:+ExplicitGCInvokesConcurrent" || a == "-XX:-ExplicitGCInvokesConcurrent") {
            args.push("-XX:+ExplicitGCInvokesConcurrent".into());
        }
        let custom_xmx = args.iter().skip(2).chain(jvm_raw.iter()).any(|a| a.starts_with("-Xmx"));
        if !custom_xmx && !has_flag_prefix(&args, "-XX:SoftMaxHeapSize=") && !has_flag_prefix(&jvm_raw, "-XX:SoftMaxHeapSize=") {
            let soft = (max * 9 / 10).max(min);
            args.push(format!("-XX:SoftMaxHeapSize={soft}M"));
        }
    }
    if java_11_plus && !has_gc {
        let has_young_bounds = has_flag_prefix(&args, "-XX:G1NewSizePercent=")
            || has_flag_prefix(&jvm_raw, "-XX:G1NewSizePercent=")
            || has_flag_prefix(&args, "-XX:G1MaxNewSizePercent=")
            || has_flag_prefix(&jvm_raw, "-XX:G1MaxNewSizePercent=");
        if !exp_locked && !has_young_bounds && !args.iter().any(|a| a == "-XX:+UnlockExperimentalVMOptions") {
            args.push("-XX:+UnlockExperimentalVMOptions".into());
        }
        let region_flag = if max >= 8192 {
            "-XX:G1HeapRegionSize=16M"
        } else if max >= 4096 {
            "-XX:G1HeapRegionSize=8M"
        } else {
            "-XX:G1HeapRegionSize=4M"
        };
        let host_ram = crate::booster::host_ram_mb();
        let pretouch = max >= 4096 && (host_ram == 0 || host_ram >= 8192);
        let mut flags = vec![
            "-XX:+UseG1GC",
            "-XX:+ParallelRefProcEnabled",
            "-XX:MaxGCPauseMillis=20",
            "-XX:+DisableExplicitGC",
            "-XX:G1NewSizePercent=30",
            "-XX:G1MaxNewSizePercent=40",
            region_flag,
            "-XX:G1ReservePercent=15",
            "-XX:G1HeapWastePercent=5",
            "-XX:InitiatingHeapOccupancyPercent=20",
            "-XX:+UseStringDeduplication",
            "-XX:+PerfDisableSharedMem",
        ];
        if pretouch {
            flags.push("-XX:+AlwaysPreTouch");
        }
        for flag in flags {
            if (exp_locked || has_young_bounds)
                && (flag.starts_with("-XX:G1NewSizePercent=") || flag.starts_with("-XX:G1MaxNewSizePercent="))
            {
                continue;
            }
            let skip = if let Some(name) = flag.strip_prefix("-XX:+") {
                args.iter().chain(jvm_raw.iter()).any(|a| a.strip_prefix("-XX:+").or_else(|| a.strip_prefix("-XX:-")) == Some(name))
            } else {
                let prefix = flag.split('=').next().unwrap_or(flag);
                has_flag_prefix(&args, prefix) || has_flag_prefix(&jvm_raw, prefix)
            };
            if !skip {
                args.push(flag.into());
            }
        }
    }

    let jvm: Vec<String> = jvm_raw.iter().map(|s| substitute(s, &vars)).collect();
    let has_cp = jvm.iter().any(|a| a == "-cp" || a == "-classpath");
    args.extend(jvm);
    if !has_cp {
        args.push("-cp".into());
        args.push(vars["classpath"].clone());
    }

    args.push(v.main_class.clone());

    let game_raw: Vec<String> = if let Some(a) = v.arguments.as_ref() {
        flatten_args(&a.game, &features)
    } else if let Some(m) = &v.minecraft_arguments {
        let mut g: Vec<String> = m.split_whitespace().map(|s| s.to_string()).collect();
        if custom_res {
            g.extend(["--width".into(), "${resolution_width}".into()]);
            g.extend(["--height".into(), "${resolution_height}".into()]);
        }
        g
    } else {
        Vec::new()
    };
    args.extend(game_raw.iter().map(|s| substitute(s, &vars)));

    if let Some(qp) = quick_play {
        match qp {
            QuickPlay::Singleplayer(world) if !world.trim().is_empty() => {
                args.push("--quickPlaySingleplayer".into());
                args.push(world.clone());
            }
            QuickPlay::Multiplayer(addr) if !addr.trim().is_empty() => {
                if supports_quick_play(&inst.mc_version) {
                    args.push("--quickPlayMultiplayer".into());
                    args.push(addr.trim().to_string());
                } else {
                    let (host, port) = split_host_port(addr);
                    args.push("--server".into());
                    args.push(host);
                    if let Some(p) = port {
                        args.push("--port".into());
                        args.push(p);
                    }
                }
            }
            _ => {}
        }
    }

    let mut env: Vec<(String, String)> = Vec::new();
    if inst.use_nvidia_gpu {
        env.push(("__GL_SYNC_TO_VBLANK".into(), "0".into()));
        if cfg!(target_os = "linux") {
            env.push(("__NV_PRIME_RENDER_OFFLOAD".into(), "1".into()));
            env.push(("__GLX_VENDOR_LIBRARY_NAME".into(), "nvidia".into()));
            env.push(("__VK_LAYER_NV_optimus".into(), "NVIDIA_only".into()));
            env.push(("__GL_THREADED_OPTIMIZATIONS".into(), "0".into()));
        }
    }
    Launch { args, env }
}

/// Windows: ask the OS to run this Java on the high-performance GPU.
#[cfg(windows)]
pub fn set_gpu_preference(exe: &str) {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) = hkcu.create_subkey("Software\\Microsoft\\DirectX\\UserGpuPreferences") {
        let _ = key.set_value(exe, &"GpuPreference=2;");
    }
}

#[cfg(not(windows))]
pub fn set_gpu_preference(_exe: &str) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcjson::McVersion;
    use std::path::PathBuf;

    #[test]
    fn splits_quoted_args() {
        assert_eq!(
            split_args(r#"-Dfoo="a b" -XX:+UseG1GC  -Dx=1"#),
            vec!["-Dfoo=a b", "-XX:+UseG1GC", "-Dx=1"]
        );
    }

    #[test]
    fn builds_modern_command() {
        let j = r#"{"id":"1.21.4","type":"release","mainClass":"net.minecraft.client.main.Main",
          "arguments":{"game":["--username","${auth_player_name}","--uuid","${auth_uuid}"],
          "jvm":["-Djava.library.path=${natives_directory}","-cp","${classpath}"]}}"#;
        let v: McVersion = serde_json::from_str(j).unwrap();
        let plan = InstallPlan {
            classpath: vec![PathBuf::from("/a.jar"), PathBuf::from("/b.jar")],
            natives: vec![],
            asset_index_id: "19".into(),
            game_assets: PathBuf::from("/assets"),
            logging_arg: None,
        };
        let acc = Account {
            id: "x".into(),
            username: "Steve_Pi".into(),
            uuid: "abc".into(),
            kind: "offline".into(),
        };
        let inst = Instance { min_ram_mb: 512, max_ram_mb: 2048, ..Default::default() };
        let paths = Paths::new(PathBuf::from("/root"));
        let l = build(&paths, &inst, &v, &plan, &acc, None, Path::new("/n"), Path::new("/g"));
        assert_eq!(l.args[0], "-Xms512M");
        assert_eq!(l.args[1], "-Xmx2048M");
        assert!(l.args.contains(&"-Djava.library.path=/n".to_string()));
        let main_pos = l.args.iter().position(|a| a == "net.minecraft.client.main.Main").unwrap();
        assert_eq!(l.args[main_pos + 1], "--username");
        assert_eq!(l.args[main_pos + 2], "Steve_Pi");
        assert_eq!(l.args[main_pos + 4], "abc");
    }

    #[test]
    fn cpu_allocation_scales_and_sets_jvm_threads() {
        assert_eq!(allocated_cores(8, 25), 2);
        assert_eq!(allocated_cores(8, 50), 4);
        assert_eq!(allocated_cores(8, 75), 6);
        assert_eq!(allocated_cores(8, 100), 8);
        assert_eq!(allocated_cores(4, 10), 1);

        let j = r#"{"id":"1.21.4","type":"release","mainClass":"net.minecraft.client.main.Main","javaVersion":{"majorVersion":21}}"#;
        let v: McVersion = serde_json::from_str(j).unwrap();
        let plan = InstallPlan {
            classpath: vec![PathBuf::from("/a.jar")],
            natives: vec![],
            asset_index_id: "19".into(),
            game_assets: PathBuf::from("/assets"),
            logging_arg: None,
        };
        let acc = Account { id: "x".into(), username: "Steve".into(), uuid: "abc".into(), kind: "offline".into() };
        let inst = Instance { min_ram_mb: 512, max_ram_mb: 2048, ..Default::default() };
        let paths = Paths::new(PathBuf::from("/root"));
        let l = build_with_cpu(&paths, &inst, &v, &plan, &acc, None, Path::new("/n"), Path::new("/g"), 50);
        assert!(l.args.iter().any(|a| a.starts_with("-XX:ActiveProcessorCount=")));
        assert!(l.args.iter().any(|a| a.starts_with("-XX:ParallelGCThreads=")));
        assert!(l.args.iter().any(|a| a.starts_with("-Djava.util.concurrent.ForkJoinPool.common.parallelism=")));
    }

    #[test]
    fn substitute_is_single_pass() {
        let mut vars = HashMap::new();
        vars.insert("auth_player_name", "${auth_access_token}".to_string());
        vars.insert("auth_access_token", "SECRET_TOKEN".to_string());
        assert_eq!(
            substitute("--user=${auth_player_name} --unknown=${nope}", &vars),
            "--user=${auth_access_token} --unknown=${nope}"
        );
    }

    #[test]
    fn quick_play_args_handle_modern_and_legacy_versions() {
        let j = r#"{"id":"1.21.4","type":"release","mainClass":"net.minecraft.client.main.Main","arguments":{"game":[]}}"#;
        let v: McVersion = serde_json::from_str(j).unwrap();
        let plan = InstallPlan {
            classpath: vec![PathBuf::from("/a.jar")],
            natives: vec![],
            asset_index_id: "19".into(),
            game_assets: PathBuf::from("/assets"),
            logging_arg: None,
        };
        let acc = Account { id: "x".into(), username: "Steve".into(), uuid: "abc".into(), kind: "offline".into() };
        let paths = Paths::new(PathBuf::from("/root"));

        let inst_new = Instance { mc_version: "1.21.4".into(), min_ram_mb: 512, max_ram_mb: 2048, ..Default::default() };
        let l1 = build_with_options(&paths, &inst_new, &v, &plan, &acc, None, Path::new("/n"), Path::new("/g"), 100, Some(&QuickPlay::Singleplayer("Survival".into())));
        assert!(l1.args.windows(2).any(|w| w == ["--quickPlaySingleplayer", "Survival"]));

        let inst_old = Instance { mc_version: "1.19.4".into(), min_ram_mb: 512, max_ram_mb: 2048, ..Default::default() };
        let l2 = build_with_options(&paths, &inst_old, &v, &plan, &acc, None, Path::new("/n"), Path::new("/g"), 100, Some(&QuickPlay::Multiplayer("mc.example.net:25565".into())));
        assert!(l2.args.windows(2).any(|w| w == ["--server", "mc.example.net"]));
        assert!(l2.args.windows(2).any(|w| w == ["--port", "25565"]));
    }

    #[test]
    fn default_gc_flags_apply_and_respect_custom_gc() {
        let j = r#"{"id":"1.21.4","type":"release","mainClass":"net.minecraft.client.main.Main","javaVersion":{"majorVersion":21}}"#;
        let v: McVersion = serde_json::from_str(j).unwrap();
        let plan = InstallPlan {
            classpath: vec![PathBuf::from("/a.jar")],
            natives: vec![],
            asset_index_id: "19".into(),
            game_assets: PathBuf::from("/assets"),
            logging_arg: None,
        };
        let acc = Account { id: "x".into(), username: "Steve".into(), uuid: "abc".into(), kind: "offline".into() };
        let paths = Paths::new(PathBuf::from("/root"));

        let default_inst = Instance { min_ram_mb: 512, max_ram_mb: 2048, ..Default::default() };
        let l1 = build_with_cpu(&paths, &default_inst, &v, &plan, &acc, None, Path::new("/n"), Path::new("/g"), 100);
        assert!(l1.args.contains(&"-XX:+UseG1GC".to_string()));
        assert!(l1.args.contains(&"-XX:MaxGCPauseMillis=20".to_string()));
        assert!(l1.args.contains(&"-XX:+DisableExplicitGC".to_string()));
        assert!(l1.args.contains(&"-XX:+UseStringDeduplication".to_string()));

        let custom_inst = Instance { jvm_args: "-XX:+UseZGC".into(), min_ram_mb: 512, max_ram_mb: 2048, ..Default::default() };
        let l2 = build_with_cpu(&paths, &custom_inst, &v, &plan, &acc, None, Path::new("/n"), Path::new("/g"), 100);
        assert!(l2.args.contains(&"-XX:+UseZGC".to_string()));
        assert!(!l2.args.contains(&"-XX:+UseG1GC".to_string()));

        let neg_inst = Instance { jvm_args: "-XX:-AlwaysPreTouch -XX:-DisableExplicitGC -XX:MaxGCPauseMillis=35".into(), min_ram_mb: 512, max_ram_mb: 2048, ..Default::default() };
        let l3 = build_with_cpu(&paths, &neg_inst, &v, &plan, &acc, None, Path::new("/n"), Path::new("/g"), 100);
        assert!(l3.args.contains(&"-XX:-AlwaysPreTouch".to_string()));
        assert!(!l3.args.contains(&"-XX:+AlwaysPreTouch".to_string()));
        assert!(!l3.args.contains(&"-XX:+DisableExplicitGC".to_string()));
        assert!(!l3.args.contains(&"-XX:MaxGCPauseMillis=20".to_string()));

        let profile_gc_json = r#"{"id":"1.21.4","type":"release","mainClass":"net.minecraft.client.main.Main","javaVersion":{"majorVersion":21},"arguments":{"jvm":["-XX:+UseZGC","-cp","${classpath}"]}}"#;
        let v_profile: McVersion = serde_json::from_str(profile_gc_json).unwrap();
        let l4 = build_with_cpu(&paths, &default_inst, &v_profile, &plan, &acc, None, Path::new("/n"), Path::new("/g"), 100);
        assert!(l4.args.contains(&"-XX:+UseZGC".to_string()));
        assert!(!l4.args.contains(&"-XX:+UseG1GC".to_string()));
        assert!(l4.args.contains(&"-XX:+ZGenerational".to_string()));
        assert!(l4.args.contains(&"-XX:+ExplicitGCInvokesConcurrent".to_string()));
        assert!(l4.args.iter().any(|a| a.starts_with("-XX:SoftMaxHeapSize=")));

        let java24_json = r#"{"id":"1.21.5","type":"release","mainClass":"net.minecraft.client.main.Main","javaVersion":{"majorVersion":24},"arguments":{"jvm":["-cp","${classpath}"]}}"#;
        let v24: McVersion = serde_json::from_str(java24_json).unwrap();
        let l5 = build_with_cpu(&paths, &default_inst, &v24, &plan, &acc, None, Path::new("/n"), Path::new("/g"), 100);
        assert!(l5.args.contains(&"-XX:+UseCompactObjectHeaders".to_string()));
    }
}
