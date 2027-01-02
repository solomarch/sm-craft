use crate::diagnose::diagnose;
use crate::events::{emit_progress, emit_state, EventSink};
use crate::models::LogLine;
use crate::paths::Paths;
use crate::store::Store;
use crate::{install, java, launch, loaders};
use anyhow::{anyhow, Result};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

const TAIL_LINES: usize = 600;
const MAX_LINE_BYTES: usize = 16 * 1024;

pub struct Engine {
    pub store: Store,
    running: Mutex<HashMap<String, Option<oneshot::Sender<()>>>>,
}

struct RunningGuard {
    engine: Arc<Engine>,
    id: String,
}

impl Drop for RunningGuard {
    fn drop(&mut self) {
        self.engine
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.id);
    }
}

fn classify(line: &str, from_stderr: bool) -> &'static str {
    if line.contains("/FATAL]")
        || line.contains("/ERROR]")
        || line.starts_with("Exception")
        || line.starts_with("Caused by")
        || line.starts_with("\tat ")
        || line.contains("Exception in thread")
    {
        "error"
    } else if line.contains("/WARN]") || line.starts_with("WARNING") {
        "warn"
    } else if from_stderr {
        "warn"
    } else {
        "info"
    }
}

fn emit_pumped_line(
    buf: &mut Vec<u8>,
    truncated: bool,
    sink: &Arc<dyn EventSink>,
    id: &str,
    tail: &Arc<Mutex<VecDeque<String>>>,
    from_stderr: bool,
) {
    let mut text = String::from_utf8_lossy(buf).trim_end().to_string();
    if truncated {
        text.push_str("…");
    }
    buf.clear();
    {
        let mut t = tail.lock().unwrap_or_else(|e| e.into_inner());
        if t.len() >= TAIL_LINES {
            t.pop_front();
        }
        t.push_back(text.clone());
    }
    sink.log(LogLine {
        instance_id: id.to_string(),
        level: classify(&text, from_stderr).to_string(),
        text,
    });
}

fn pump_sync<R: std::io::Read>(
    reader: R,
    sink: Arc<dyn EventSink>,
    id: String,
    tail: Arc<Mutex<VecDeque<String>>>,
    from_stderr: bool,
) {
    use std::io::BufRead;
    let mut r = std::io::BufReader::new(reader);
    let mut buf: Vec<u8> = Vec::new();
    let mut truncated = false;
    loop {
        let avail = match r.fill_buf() {
            Ok(b) if b.is_empty() => {
                if !buf.is_empty() || truncated {
                    emit_pumped_line(&mut buf, truncated, &sink, &id, &tail, from_stderr);
                }
                break;
            }
            Ok(b) => b,
            Err(_) => break,
        };
        let (slice, consumed, done) = match avail.iter().position(|&b| b == b'\n') {
            Some(pos) => (&avail[..pos], pos + 1, true),
            None => (avail, avail.len(), false),
        };
        if buf.len() < MAX_LINE_BYTES {
            let take = slice.len().min(MAX_LINE_BYTES - buf.len());
            buf.extend_from_slice(&slice[..take]);
            if take < slice.len() {
                truncated = true;
            }
        } else if !slice.is_empty() {
            truncated = true;
        }
        r.consume(consumed);
        if done {
            emit_pumped_line(&mut buf, truncated, &sink, &id, &tail, from_stderr);
            truncated = false;
        }
    }
}

fn log_info(sink: &dyn EventSink, id: &str, text: String) {
    sink.log(LogLine {
        instance_id: id.to_string(),
        level: "info".into(),
        text,
    });
}

impl Engine {
    pub fn new(root: PathBuf) -> Result<Arc<Engine>> {
        let paths = Paths::new(root);
        paths.ensure_base()?;
        Ok(Arc::new(Engine {
            store: Store::new(paths),
            running: Mutex::new(HashMap::new()),
        }))
    }

    pub fn paths(&self) -> &Paths {
        &self.store.paths
    }

    pub fn running_ids(&self) -> Vec<String> {
        self.running.lock().unwrap_or_else(|e| e.into_inner()).keys().cloned().collect()
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.running.lock().unwrap_or_else(|e| e.into_inner()).contains_key(id)
    }

    /// Stops a running game. Returns false when the instance is not running.
    pub fn kill(&self, id: &str) -> bool {
        let mut r = self.running.lock().unwrap_or_else(|e| e.into_inner());
        match r.get_mut(id) {
            Some(slot) => {
                if let Some(tx) = slot.take() {
                    let _ = tx.send(());
                }
                true
            }
            None => false,
        }
    }

    /// Runs the full pipeline for one instance and returns when the game exits.
    /// All progress and failures are reported through the sink.
    pub async fn launch(self: &Arc<Self>, id: &str, sink: Arc<dyn EventSink>) {
        self.launch_with_quick_play(id, None, sink).await;
    }

    /// Launches an instance and optionally joins a specific world or server directly.
    pub async fn launch_with_quick_play(
        self: &Arc<Self>,
        id: &str,
        quick_play: Option<launch::QuickPlay>,
        sink: Arc<dyn EventSink>,
    ) {
        let (tx, rx) = oneshot::channel();
        {
            let mut r = self.running.lock().unwrap_or_else(|e| e.into_inner());
            if r.contains_key(id) {
                drop(r);
                emit_state(&*sink, id, "error", "This instance is already running");
                return;
            }
            r.insert(id.to_string(), Some(tx));
        }
        let _running_guard = RunningGuard {
            engine: Arc::clone(self),
            id: id.to_string(),
        };
        // keep a copy of everything the launcher prints in launcher.log
        let sink: Arc<dyn EventSink> = Arc::new(crate::logs::TeeSink::new(sink, &self.store.paths, id));
        emit_state(&*sink, id, "preparing", "Preparing");
        let res = self.run_pipeline(id, quick_play, sink.clone(), rx).await;
        drop(_running_guard);
        if let Err(e) = res {
            let msg = format!("{e:#}");
            sink.log(LogLine {
                instance_id: id.to_string(),
                level: "error".into(),
                text: format!("[SM Craft] Launch failed: {msg}"),
            });
            emit_state(&*sink, id, "error", &msg);
        }
    }

    async fn run_pipeline(
        &self,
        id: &str,
        quick_play: Option<launch::QuickPlay>,
        sink: Arc<dyn EventSink>,
        mut kill_rx: oneshot::Receiver<()>,
    ) -> Result<()> {
        let paths = self.store.paths.clone();
        let inst = self.store.get_instance(id)?;
        let account = match self.store.resolve_account(&inst) {
            Some(a) => a,
            None => self.store.add_offline_account("Player")?,
        };

        let loader = inst.loader.trim().to_lowercase();
        if matches!(loader.as_str(), "forge" | "neoforge") {
            let lv = if inst.loader_version.trim().is_empty() {
                loaders::latest_loader_version(&loader, &inst.mc_version).await?
            } else {
                inst.loader_version.clone()
            };
            let pid = loaders::profile_id(&loader, &lv, &inst.mc_version)?;
            if !crate::forge::has_all_libs(&paths, &pid) {
                emit_state(&*sink, id, "preparing", "Setting up the mod loader");
                let vanilla = crate::versions::load_version(&paths, &inst.mc_version).await?;
                let j = java::resolve_java(&paths, &inst, java::required_major(&vanilla), sink.clone(), id).await?;
                crate::forge::ensure_installed(&paths, &loader, &inst.mc_version, &lv, &j.path, &*sink, id).await?;
            }
        }
        if crate::clientmod::is_installed(&paths, id) {
            emit_state(&*sink, id, "preparing", "Checking SM Craft Client");
            if let Ok(Ok(true)) = tokio::time::timeout(
                std::time::Duration::from_secs(8),
                crate::clientmod::sync_latest(&paths, &inst.mc_version, false),
            )
            .await
            {
                log_info(&*sink, id, "[SM Craft] Downloaded latest SM Craft Client build".to_string());
            }
            if crate::clientmod::refresh(&paths, &inst) {
                log_info(&*sink, id, "[SM Craft] Updated SM Craft Client to the newest build".to_string());
            }
        }
        for warn in crate::modrinth::screen_mods(&paths, id) {
            sink.log(LogLine {
                instance_id: id.to_string(),
                level: "warn".into(),
                text: format!("[SM Craft] {warn}"),
            });
        }
        emit_state(&*sink, id, "preparing", "Reading version data");
        let (version, loader_ver) = loaders::load_effective_version(&paths, &inst).await?;
        if !loader_ver.is_empty() {
            log_info(&*sink, id, format!("[SM Craft] Loader: {} {}", inst.loader, loader_ver));
        }
        let mc_major = java::required_major(&version);
        let mod_major = crate::modrinth::scan_mods_dir_java_requirement(&crate::modrinth::mods_dir(&paths, id));
        let major = mc_major.max(mod_major);
        if mod_major > mc_major {
            log_info(&*sink, id, format!("[SM Craft] Installed mods require Java >= {mod_major} (MC minimum {mc_major})"));
        }

        emit_state(&*sink, id, "preparing", &format!("Finding Java {major}"));
        let java = java::resolve_java(&paths, &inst, major, sink.clone(), id).await?;
        log_info(
            &*sink,
            id,
            format!("[SM Craft] Using Java {} ({}) at {}", java.version, java.vendor, java.path),
        );

        emit_state(&*sink, id, "downloading", "Downloading game files");
        let game_dir = paths.game_dir(id);
        tokio::fs::create_dir_all(&game_dir).await?;
        if let Err(e) = crate::packs::ensure_bundled_packs(&paths, id) {
            log_info(&*sink, id, format!("[SM Craft] Bundled pack sync warning: {e:#}"));
        }
        let plan = install::install_version(&paths, &version, &game_dir, &*sink, id).await?;

        emit_progress(&*sink, id, "Preparing natives", 0, 0);
        let natives_dir = paths.natives_dir(id);
        {
            let n = plan.natives.clone();
            let d = natives_dir.clone();
            tokio::task::spawn_blocking(move || install::extract_natives(&n, &d)).await??;
        }

        let mut account = account;
        let mut mc_token: Option<String> = None;
        if account.kind == "microsoft" {
            emit_state(&*sink, id, "preparing", "Refreshing Microsoft sign-in");
            let (tok, session) = crate::msauth::ensure_token(&self.store, &account).await?;
            account.username = session.username;
            mc_token = Some(tok);
        }
        let settings = self.store.load_settings();
        let built = launch::build_with_options(
            &paths,
            &inst,
            &version,
            &plan,
            &account,
            mc_token.as_deref(),
            &natives_dir,
            &game_dir,
            settings.cpu_cores_pct,
            quick_play.as_ref(),
        );
        if inst.use_nvidia_gpu {
            launch::set_gpu_preference(&java.path);
        }

        emit_state(&*sink, id, "launching", "Starting Minecraft");
        log_info(
            &*sink,
            id,
            format!("[SM Craft] Starting {} as {}", version.id, account.username),
        );
        let mut cmd = std::process::Command::new(&java.path);
        cmd.args(&built.args)
            .current_dir(&game_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in &built.env {
            cmd.env(k, v);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000 | 0x0000_0200);
        }
        if inst.override_global_hooks && !inst.pre_launch.trim().is_empty() {
            let mut parts = inst.pre_launch.split_whitespace();
            if let Some(prog) = parts.next() {
                let args: Vec<&str> = parts.collect();
                let mut hc = std::process::Command::new(prog);
                hc.args(&args).current_dir(&game_dir);
                match hc.status() {
                    Ok(st) if !st.success() => {
                        return Err(anyhow!("Pre-launch hook exited with {}", st));
                    }
                    Err(e) => {
                        return Err(anyhow!("Could not run pre-launch hook '{}': {e}", prog));
                    }
                    _ => {}
                }
            }
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| anyhow!("Could not start Java at {}: {e}", java.path))?;
        let pid = child.id();
        {
            let cpu_pct = settings.cpu_cores_pct;
            let high_prio = settings.game_high_priority;
            if let Ok(note) = tokio::task::spawn_blocking(move || apply_process_cpu_tuning(pid, cpu_pct, high_prio)).await {
                log_info(&*sink, id, note);
            }
        }

        let tail: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::new()));
        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();
        let (out_tx, out_rx) = oneshot::channel();
        if let Some(s) = stdout_pipe {
            let sink_c = sink.clone();
            let id_s = id.to_string();
            let tail_c = tail.clone();
            std::thread::spawn(move || {
                pump_sync(s, sink_c, id_s, tail_c, false);
                let _ = out_tx.send(());
            });
        } else {
            let _ = out_tx.send(());
        }
        let (err_tx, err_rx) = oneshot::channel();
        if let Some(s) = stderr_pipe {
            let sink_c = sink.clone();
            let id_s = id.to_string();
            let tail_c = tail.clone();
            std::thread::spawn(move || {
                pump_sync(s, sink_c, id_s, tail_c, true);
                let _ = err_tx.send(());
            });
        } else {
            let _ = err_tx.send(());
        }

        emit_state(&*sink, id, "running", "Minecraft is running");
        let started = std::time::Instant::now();
        let mut killed = false;
        let (kill_fwd_tx, kill_fwd_rx) = std::sync::mpsc::channel::<()>();
        let (done_tx, mut done_rx) = oneshot::channel();
        std::thread::spawn(move || {
            let res = loop {
                match child.try_wait() {
                    Ok(Some(st)) => break Ok(st),
                    Ok(None) => {
                        if kill_fwd_rx.try_recv().is_ok() {
                            kill_tree(Some(pid));
                            if let Err(e) = child.kill() {
                                match child.try_wait() {
                                    Ok(Some(st)) => break Ok(st),
                                    _ => {
                                        let _ = done_tx.send(Err(anyhow!("Could not terminate game process: {e}")));
                                        return;
                                    }
                                }
                            }
                            break child.wait().map_err(anyhow::Error::from);
                        }
                        std::thread::sleep(std::time::Duration::from_millis(80));
                    }
                    Err(e) => break Err(anyhow::Error::from(e)),
                }
            };
            let _ = done_tx.send(res);
        });
        let status = tokio::select! {
            res = &mut done_rx => res??,
            r = &mut kill_rx => {
                if r.is_ok() {
                    killed = true;
                    let _ = kill_fwd_tx.send(());
                }
                done_rx.await??
            }
        };
        // A helper process left behind by the game can keep the output pipes open
        // forever, which used to leave the instance stuck on "Running".
        for h in [out_rx, err_rx] {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(3), h).await;
        }

        // Record play time and launch count against the latest saved copy of the instance.
        let mut post_exit_cmd = None;
        if let Ok(mut fresh) = self.store.get_instance(id) {
            fresh.last_played = Some(chrono::Utc::now().timestamp());
            fresh.play_time_secs += started.elapsed().as_secs();
            fresh.launch_count = fresh.launch_count.saturating_add(1);
            if fresh.override_global_hooks && !fresh.post_exit.trim().is_empty() {
                post_exit_cmd = Some(fresh.post_exit.clone());
            }
            crate::home::record_playtime(&self.paths(), started.elapsed().as_secs());
            let _ = self.store.save_instance(&fresh);
        }
        if let Some(hook) = post_exit_cmd {
            let mut parts = hook.split_whitespace();
            if let Some(prog) = parts.next() {
                let args: Vec<&str> = parts.collect();
                let _ = std::process::Command::new(prog).args(&args).current_dir(&game_dir).status();
            }
        }

        let code = status.code();
        if killed {
            emit_state(&*sink, id, "stopped", "Stopped");
        } else if status.success() {
            emit_state(&*sink, id, "stopped", "Game closed");
        } else {
            let text = tail.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect::<Vec<_>>().join("\n");
            let msg = diagnose(&text).unwrap_or_else(|| {
                format!(
                    "The game exited with code {}. Open the console for details.",
                    code.map(|c| c.to_string()).unwrap_or_else(|| "unknown".into())
                )
            });
            emit_state(&*sink, id, "crashed", &msg);
        }
        Ok(())
    }
}

/// Ends the game process and anything it started (Windows keeps children alive otherwise).
fn kill_tree(pid: Option<u32>) {
    let Some(pid) = pid else { return };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000)
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("pkill").args(["-9", "-P", &pid.to_string()]).status();
        let _ = std::process::Command::new("kill").args(["-9", &pid.to_string()]).status();
    }
}

/// Applies OS-level CPU core affinity and process scheduling priority to the spawned Minecraft JVM.
/// Works on all Minecraft versions, mod loaders, and modpacks without modifying game jars.
fn apply_process_cpu_tuning(pid: u32, cpu_cores_pct: u8, high_priority: bool) -> String {
    let total = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let cores = launch::allocated_cores(total, cpu_cores_pct);
    let mut notes = vec![format!("{cores}/{total} CPU cores ({}%)", cpu_cores_pct.clamp(10, 100))];

    #[cfg(target_os = "linux")]
    {
        if cores < total {
            let range = if cores == 1 { "0".to_string() } else { format!("0-{}", cores - 1) };
            let ok = std::process::Command::new("taskset")
                .args(["-pc", &range, &pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if ok {
                notes.push(format!("pinned to cores {range}"));
            }
        }
        if high_priority {
            let _ = std::process::Command::new("ionice")
                .args(["-c", "2", "-n", "0", "-p", &pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let reniced = std::process::Command::new("renice")
                .args(["-n", "-2", "-p", &pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            notes.push(if reniced { "high CPU/I/O priority".into() } else { "high I/O priority".into() });
        }
    }

    #[cfg(windows)]
    {
        use std::ffi::c_void;
        const PROCESS_SET_INFORMATION: u32 = 0x0200;
        const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;
        extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
            fn SetProcessAffinityMask(process: *mut c_void, mask: usize) -> i32;
            fn SetPriorityClass(process: *mut c_void, priority_class: u32) -> i32;
            fn CloseHandle(handle: *mut c_void) -> i32;
        }
        let mask: usize = if cores >= usize::BITS as usize { usize::MAX } else { (1usize << cores) - 1 };
        unsafe {
            let h = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
            if !h.is_null() {
                if cores < total && SetProcessAffinityMask(h, mask) != 0 {
                    notes.push(format!("affinity mask 0x{mask:x}"));
                }
                if high_priority && SetPriorityClass(h, ABOVE_NORMAL_PRIORITY_CLASS) != 0 {
                    notes.push("AboveNormal priority".into());
                }
                CloseHandle(h);
            }
        }
    }

    format!("[SM Craft] Processing allocation: {}", notes.join(" · "))
}
