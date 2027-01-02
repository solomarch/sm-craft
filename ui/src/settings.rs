//! Settings page: accounts (offline + Microsoft), Java, general options and data folder.
use crate::ops::{self, Item, Res};
use crate::{icons, liquid, theme};
use iced::widget::{button, checkbox, column, container, pick_list, row, scrollable, text, text_input, toggler, Space};
use iced::{Element, Fill, Task};
use smcraft_core::booster::{self, Hardware, SystemReport, Tier};
use smcraft_core::models::{AccountStore, JavaInstall, Settings};
use smcraft_core::storage::{DriveInfo, UsageItem};
use smcraft_core::update::UpdateInfo;
use smcraft_core::msauth::{self, DeviceCode, PkceSession};
use smcraft_core::{java, Engine};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub enum Msg {
    OfflineName(String),
    AddOffline,
    UseAccount(String),
    RemoveAccount(String),
    Verify(String),
    Verified(Res<String>),
    MsBegin,
    MsCode(u64, Res<PkceSession>),
    MsDeviceBegin,
    MsDeviceCode(u64, Res<DeviceCode>),
    MsOpenPage,
    MsCopyCode,
    MsCancel,
    MsDone(u64, Res<AccountStore>),
    Rescan,
    JavaList(Vec<JavaInstall>),
    /// handled by the app shell (needs an event sink for download progress)
    InstallJava(u32),
    JavaInstalled(Res<JavaInstall>),
    MinRam(String),
    MaxRam(String),
    CloseOnLaunch(bool),
    CloseGamesOnExit(bool),
    LaunchAnimations(bool),
    MsId(String),
    SaveSettings,
    OpenData,
    Lite(bool),
    CpuPct(u8),
    HighPrio(bool),
    AutoUpd(bool),
    NewGroup(String),
    AddGroup,
    RemoveGroup(String),
    Usage(Vec<UsageItem>),
    CleanLeftovers,
    LeftoversCleaned(Res<smcraft_core::storage::CleanupSummary>),
    OpenSetupWizard,
    Drives(Vec<DriveInfo>),
    ToggleChange,
    StorePath(String),
    StoreBrowse,
    StorePicked(Option<std::path::PathBuf>),
    StoreMove,
    StoreMoved(Res<String>),
    SysScan,
    SysReport(Option<SystemReport>),
    OptTarget(Item),
    OptimizePc,
    OptimizeDone(Option<SystemReport>, Res<OptOutcome>),
    OpenFpsLab,
    CloseProc(u32, String),
    ProcClosed(String, Option<SystemReport>, Res<()>),
    CheckUpd,
    UpdRes(Res<UpdateInfo>),
    OpenUpdate,
    OpenReleases,
    OpenUrlDone(Res<()>),
    Quit,
}

#[derive(Debug, Clone)]
pub struct OptOutcome {
    pub summary: String,
    pub lite_mode: bool,
}

#[derive(Debug, Clone, Copy)]
struct PcOptPlan {
    tier: Tier,
    min_ram_mb: u32,
    max_ram_mb: u32,
    lite_mode: bool,
    close_on_launch: bool,
    cpu_cores_pct: u8,
    high_priority: bool,
}

fn plan_for_pc(hw: &Hardware, avail_ram_mb: u64) -> PcOptPlan {
    let tier = booster::recommend(hw);
    let (min_ram_mb, max_ram_mb) = match hw.ram_mb {
        0 => (512, 4096),
        1..=4095 => (512, 1536),
        4096..=6143 => (512, 2048),
        6144..=10239 => (512, 3072),
        10240..=16383 => (1024, 4096),
        _ => (1024, 6144),
    };
    let lite_mode = !hw.discrete_gpu || (hw.ram_mb > 0 && hw.ram_mb < 6144);
    let close_on_launch = (hw.ram_mb > 0 && hw.ram_mb <= 8192) || (avail_ram_mb > 0 && avail_ram_mb < 3072);
    // Keep 1-2 cores for OS/audio on 6+ thread CPUs; dedicate all cores on <=4 thread CPUs.
    let cpu_cores_pct = if hw.threads >= 6 { 75 } else { 100 };
    PcOptPlan { tier, min_ram_mb, max_ram_mb, lite_mode, close_on_launch, cpu_cores_pct, high_priority: true }
}

fn is_actionable_diagnosis(d: &str) -> bool {
    ["below 2 GB", "less than 4 GB", "Could not identify a graphics adapter", "disabled or failed to start"]
        .iter()
        .any(|pat| d.contains(pat))
}

async fn run_pc_optimization(
    engine: Arc<Engine>,
    existing: Option<SystemReport>,
    target_id: Option<String>,
) -> (Option<SystemReport>, Res<OptOutcome>) {
    let root = engine.paths().root.clone();
    let mut report = match existing {
        Some(r) => r,
        None => match tokio::task::spawn_blocking(move || booster::system_scan(&root)).await {
            Ok(r) => r,
            Err(e) => return (None, Err(ops::err(e))),
        },
    };
    let opt = plan_for_pc(&report.hardware, report.available_ram_mb);
    let mut settings = engine.store.load_settings();
    settings.default_min_ram_mb = opt.min_ram_mb;
    settings.default_max_ram_mb = opt.max_ram_mb;
    settings.lite_mode = opt.lite_mode;
    settings.close_on_launch = opt.close_on_launch;
    settings.cpu_cores_pct = opt.cpu_cores_pct;
    settings.game_high_priority = opt.high_priority;
    if let Err(e) = engine.store.save_settings(&settings) {
        return (Some(report), Err(ops::err(e)));
    }

    let paths_for_dev = engine.paths().clone();
    let (power_note, cleaned_bytes) = tokio::task::spawn_blocking(move || {
        let p = booster::enable_performance_power().ok().flatten();
        let b = booster::clean_launcher_temp(&paths_for_dev).unwrap_or(0);
        (p, b)
    })
    .await
    .unwrap_or((None, 0));

    let root_refresh = engine.paths().root.clone();
    if let Ok(fresh) = tokio::task::spawn_blocking(move || booster::system_scan(&root_refresh)).await {
        report = fresh;
    }

    let tier_label = ops::tier_name(opt.tier.id());
    let mut parts = vec![format!(
        "Defaults set ({tier_label} tier, {}-{} MB RAM, {}% CPU cores, Lite mode {}, close on play {})",
        opt.min_ram_mb,
        opt.max_ram_mb,
        opt.cpu_cores_pct,
        if opt.lite_mode { "on" } else { "off" },
        if opt.close_on_launch { "on" } else { "off" }
    )];
    if let Some(p) = power_note {
        parts.push(p);
    }
    if cleaned_bytes > 0 {
        parts.push(format!("Cleaned {} MB of temp files", (cleaned_bytes / (1024 * 1024)).max(1)));
    }

    if let Some(id) = target_id {
        match engine.store.get_instance(&id) {
            Ok(inst) => {
                let sink = crate::sink();
                match booster::apply(engine.paths(), &engine.store, &inst, Some(opt.tier.id()), &*sink).await {
                    Ok(rep) => {
                        let mods_n = rep.mods.as_ref().map(|m| m.installed.len()).unwrap_or(0);
                        let mut m = format!("Applied {tier_label} FPS tuning to \"{}\"", inst.name);
                        if mods_n > 0 {
                            m.push_str(&format!(" ({mods_n} FPS mod(s) installed)"));
                        }
                        if !rep.notes.is_empty() {
                            m.push_str(&format!(" — {}", rep.notes.join(" ")));
                        }
                        parts.push(m);
                    }
                    Err(e) => parts.push(format!("Could not finish tuning \"{}\": {}", inst.name, ops::err(e))),
                }
            }
            Err(e) => parts.push(format!("Instance lookup skipped ({})", ops::err(e))),
        }
    } else {
        parts.push("Create an instance to also apply in-game FPS tuning".into());
    }

    (Some(report), Ok(OptOutcome { summary: parts.join(". ") + ".", lite_mode: opt.lite_mode }))
}

enum Ms {
    Idle,
    Starting,
    Waiting(PkceSession),
    WaitingDevice(DeviceCode),
}

pub struct State {
    accounts: AccountStore,
    java: Vec<JavaInstall>,
    java_busy: bool,
    pub java_note: Option<String>,
    offline: String,
    ms: Ms,
    ms_cancel: Arc<AtomicBool>,
    ms_gen: u64,
    min_ram: String,
    max_ram: String,
    close_on_launch: bool,
    close_games_on_exit: bool,
    launch_animations: bool,
    ms_id: String,
    verifying: Option<String>,
    lite: bool,
    cpu_pct: u8,
    high_prio: bool,
    auto_upd: bool,
    groups: Vec<String>,
    new_group: String,
    usage: Option<Vec<UsageItem>>,
    drives: Vec<DriveInfo>,
    changing: bool,
    spath: String,
    smoving: bool,
    sdone: Option<String>,
    report: Option<SystemReport>,
    scanning: bool,
    optimizing: bool,
    opt_targets: Vec<Item>,
    opt_target: Option<Item>,
    opt_summary: Option<String>,
    upd: Option<Res<UpdateInfo>>,
    upd_busy: bool,
    note: Option<Result<String, String>>,
}

impl State {
    pub fn take_note(&mut self) -> Option<Result<String, String>> {
        self.note.take()
    }

    pub fn new(engine: &Engine) -> (Self, Task<Msg>) {
        let mut s = engine.store.load_settings();
        s.clamp_optics();
        let opt_targets = ops::items(engine);
        let def_id = ops::default_instance_id(engine);
        let opt_target = def_id
            .as_deref()
            .and_then(|id| opt_targets.iter().find(|it| it.id == id).cloned())
            .or_else(|| opt_targets.first().cloned());
        let st = State {
            accounts: engine.store.load_accounts(),
            java: vec![],
            java_busy: true,
            java_note: None,
            offline: String::new(),
            ms: Ms::Idle,
            ms_cancel: Arc::new(AtomicBool::new(false)),
            ms_gen: 0,
            min_ram: s.default_min_ram_mb.to_string(),
            max_ram: s.default_max_ram_mb.to_string(),
            close_on_launch: s.close_on_launch,
            close_games_on_exit: s.close_games_on_exit,
            launch_animations: s.launch_animations,
            ms_id: s.ms_client_id.clone(),
            verifying: None,
            lite: s.lite_mode,
            cpu_pct: s.cpu_cores_pct.clamp(10, 100),
            high_prio: s.game_high_priority,
            auto_upd: s.auto_update,
            groups: s.groups.clone(),
            new_group: String::new(),
            usage: None,
            drives: vec![],
            changing: false,
            spath: String::new(),
            smoving: false,
            sdone: None,
            report: None,
            scanning: false,
            optimizing: false,
            opt_targets,
            opt_target,
            opt_summary: None,
            upd: None,
            upd_busy: true,
            note: None,
        };
        let paths = engine.paths().clone();
        let root = paths.root.clone();
        let t = Task::batch([
            Task::perform(async move { java::detect_installs(&paths).await }, Msg::JavaList),
            Task::perform(async move { tokio::task::spawn_blocking(move || smcraft_core::storage::usage(&root)).await.unwrap_or_default() }, Msg::Usage),
            Task::perform(async { tokio::task::spawn_blocking(smcraft_core::storage::list_drives).await.unwrap_or_default() }, Msg::Drives),
            Task::perform(async { smcraft_core::update::check(env!("CARGO_PKG_VERSION")).await.map_err(ops::err) }, Msg::UpdRes),
        ]);
        (st, t)
    }

    pub fn update(&mut self, engine: &Arc<Engine>, msg: Msg) -> Task<Msg> {
        self.update_inner(msg, engine)
    }

    fn update_inner(&mut self, msg: Msg, engine: &Arc<Engine>) -> Task<Msg> {
        match msg {
            Msg::OfflineName(v) => self.offline = v,
            Msg::AddOffline => {
                let name = self.offline.trim().to_string();
                if name.is_empty() {
                    self.note = Some(Err("Type a username first".into()));
                } else {
                    match engine.store.add_offline_account(&name) {
                        Ok(_) => {
                            self.offline.clear();
                            self.accounts = engine.store.load_accounts();
                            self.note = Some(Ok(format!("Added offline account {name}")));
                        }
                        Err(e) => self.note = Some(Err(ops::err(e))),
                    }
                }
            }
            Msg::UseAccount(id) => {
                if let Err(e) = engine.store.set_active_account(&id) {
                    self.note = Some(Err(ops::err(e)));
                }
                self.accounts = engine.store.load_accounts();
            }
            Msg::RemoveAccount(id) => {
                if let Some(acc) = self.accounts.accounts.iter().find(|a| a.id == id).cloned() {
                    if acc.kind == "microsoft" {
                        if let Err(e) = msauth::forget(&engine.store, &id) {
                            self.note = Some(Err(ops::err(e)));
                        }
                    }
                }
                if let Err(e) = engine.store.remove_account(&id) {
                    self.note = Some(Err(ops::err(e)));
                }
                self.accounts = engine.store.load_accounts();
            }
            Msg::Verify(id) => {
                if self.verifying.is_some() {
                    return Task::none();
                }
                let Some(acc) = self.accounts.accounts.iter().find(|a| a.id == id).cloned() else { return Task::none() };
                if acc.kind != "microsoft" {
                    self.note = Some(Err("Only Microsoft accounts can be verified".into()));
                    return Task::none();
                }
                self.verifying = Some(id);
                self.note = Some(Ok("Checking the account with Microsoft…".into()));
                let eng = engine.clone();
                return Task::perform(
                    async move {
                        let s = msauth::verify(&eng.store, &acc).await.map_err(ops::err)?;
                        Ok(format!("Signed in as {}. Minecraft: Java Edition is owned and the token works.", s.username))
                    },
                    Msg::Verified,
                );
            }
            Msg::Verified(r) => {
                self.verifying = None;
                self.note = Some(r);
            }
            Msg::MsBegin => {
                // Cancel any prior in-flight login and isolate the new attempt with a fresh flag and generation.
                self.ms_cancel.store(true, Ordering::SeqCst);
                self.ms_gen = self.ms_gen.wrapping_add(1);
                let gen = self.ms_gen;
                self.ms_cancel = Arc::new(AtomicBool::new(false));
                self.ms = Ms::Starting;
                self.note = None;
                let cid = msauth::effective_client_id(&engine.store);
                return Task::perform(async move { msauth::begin_pkce_login(&cid).map_err(ops::err) }, move |r| Msg::MsCode(gen, r));
            }
            Msg::MsCode(gen, r) => {
                if gen != self.ms_gen {
                    return Task::none();
                }
                match r {
                    Ok(pkce) => {
                        let cid = msauth::effective_client_id(&engine.store);
                        let cancel = self.ms_cancel.clone();
                        let eng = engine.clone();
                        let _ = open::that_in_background(pkce.authorize_url.clone());
                        self.ms = Ms::Waiting(pkce.clone());
                        return Task::perform(
                            async move {
                                let tokens = msauth::await_pkce_login(&cid, &pkce, &cancel).await.map_err(ops::err)?;
                                let session = msauth::minecraft_session(&tokens.access).await.map_err(ops::err)?;
                                msauth::save_login(&eng.store, &tokens, &session).map_err(ops::err)?;
                                Ok(eng.store.load_accounts())
                            },
                            move |res| Msg::MsDone(gen, res),
                        );
                    }
                    Err(e) => {
                        self.ms = Ms::Idle;
                        self.note = Some(Err(e));
                    }
                }
            }
            Msg::MsDeviceBegin => {
                self.ms_cancel.store(true, Ordering::SeqCst);
                self.ms_gen = self.ms_gen.wrapping_add(1);
                let gen = self.ms_gen;
                self.ms_cancel = Arc::new(AtomicBool::new(false));
                self.ms = Ms::Starting;
                self.note = None;
                let cid = msauth::effective_client_id(&engine.store);
                return Task::perform(async move { msauth::begin_device_login(&cid).await.map_err(ops::err) }, move |r| Msg::MsDeviceCode(gen, r));
            }
            Msg::MsDeviceCode(gen, r) => {
                if gen != self.ms_gen {
                    return Task::none();
                }
                match r {
                    Ok(dc) => {
                        let cid = msauth::effective_client_id(&engine.store);
                        let cancel = self.ms_cancel.clone();
                        let eng = engine.clone();
                        let _ = open::that_in_background(dc.verification_uri.clone());
                        self.ms = Ms::WaitingDevice(dc.clone());
                        return Task::perform(
                            async move {
                                let tokens = msauth::poll_device_login(&cid, &dc, &cancel).await.map_err(ops::err)?;
                                let session = msauth::minecraft_session(&tokens.access).await.map_err(ops::err)?;
                                msauth::save_login(&eng.store, &tokens, &session).map_err(ops::err)?;
                                Ok(eng.store.load_accounts())
                            },
                            move |res| Msg::MsDone(gen, res),
                        );
                    }
                    Err(e) => {
                        self.ms = Ms::Idle;
                        self.note = Some(Err(e));
                    }
                }
            }
            Msg::MsOpenPage => {
                let url = match &self.ms {
                    Ms::Waiting(pkce) => Some(pkce.authorize_url.as_str()),
                    Ms::WaitingDevice(dc) => Some(dc.verification_uri.as_str()),
                    _ => None,
                };
                if let Some(url) = url {
                    let ok = ["https://www.microsoft.com/", "https://microsoft.com/", "https://login.live.com/", "https://login.microsoftonline.com/", "https://aka.ms/"]
                        .iter()
                        .any(|p| url.starts_with(p));
                    if ok {
                        let _ = open::that_in_background(url.to_string());
                    } else {
                        self.note = Some(Err("Refusing to open a non-Microsoft address".into()));
                    }
                }
            }
            Msg::MsCopyCode => {
                match &self.ms {
                    Ms::Waiting(pkce) => return iced::clipboard::write(pkce.authorize_url.clone()),
                    Ms::WaitingDevice(dc) => return iced::clipboard::write(dc.user_code.clone()),
                    _ => {}
                }
            }
            Msg::MsCancel => {
                self.ms_cancel.store(true, Ordering::SeqCst);
                self.ms_gen = self.ms_gen.wrapping_add(1);
                self.ms = Ms::Idle;
            }
            Msg::MsDone(gen, r) => {
                if gen != self.ms_gen {
                    return Task::none();
                }
                self.ms = Ms::Idle;
                match r {
                    Ok(a) => {
                        self.accounts = a;
                        self.note = Some(Ok("Signed in with Microsoft".into()));
                    }
                    Err(e) => {
                        if !self.ms_cancel.load(Ordering::SeqCst) {
                            self.note = Some(Err(e));
                        }
                    }
                }
            }
            Msg::Rescan => {
                self.java_busy = true;
                let paths = engine.paths().clone();
                return Task::perform(async move { java::detect_installs(&paths).await }, Msg::JavaList);
            }
            Msg::JavaList(l) => {
                self.java = l;
                self.java_busy = false;
            }
            Msg::InstallJava(_) => {
                self.java_busy = true;
                self.java_note = Some("Downloading Java…".into());
            }
            Msg::JavaInstalled(r) => {
                self.java_busy = false;
                match r {
                    Ok(j) => {
                        self.java_note = Some(format!("Installed Java {} ({})", j.major, j.vendor));
                        return self.update_inner(Msg::Rescan, engine);
                    }
                    Err(e) => self.java_note = Some(format!("Java install failed: {e}")),
                }
            }
            Msg::MinRam(v) => self.min_ram = v,
            Msg::MaxRam(v) => self.max_ram = v,
            Msg::CloseOnLaunch(v) => {
                self.close_on_launch = v;
                self.save_with(engine, |s| s.close_on_launch = v);
            }
            Msg::CloseGamesOnExit(v) => {
                self.close_games_on_exit = v;
                self.save_with(engine, |s| s.close_games_on_exit = v);
            }
            Msg::LaunchAnimations(v) => {
                self.launch_animations = v;
                self.save_with(engine, |s| s.launch_animations = v);
            }
            Msg::MsId(v) => self.ms_id = v,
            Msg::SaveSettings => {
                let (Ok(min), Ok(max)) = (self.min_ram.trim().parse::<u32>(), self.max_ram.trim().parse::<u32>()) else {
                    self.note = Some(Err("RAM values must be whole numbers (MB)".into()));
                    return Task::none();
                };
                if min < 256 || max < min {
                    self.note = Some(Err("RAM must be at least 256 MB and Max must be >= Min".into()));
                    return Task::none();
                }
                let mut s: Settings = engine.store.load_settings();
                s.default_min_ram_mb = min;
                s.default_max_ram_mb = max;
                s.close_on_launch = self.close_on_launch;
                s.close_games_on_exit = self.close_games_on_exit;
                s.launch_animations = self.launch_animations;
                s.ms_client_id = self.ms_id.trim().to_string();
                self.note = Some(match engine.store.save_settings(&s) {
                    Ok(()) => Ok("Settings saved".into()),
                    Err(e) => Err(ops::err(e)),
                });
            }
            Msg::OpenData => {
                if let Err(e) = ops::open_dir(engine.paths().root.clone()) {
                    self.note = Some(Err(e));
                }
            }
            Msg::Lite(v) => {
                self.lite = v;
                let pm = if v { "Low Spec" } else { "Eco Smart" }.to_string();
                self.save_with(engine, |s| {
                    s.lite_mode = v;
                    s.perf_mode = pm;
                });
            }
            Msg::CpuPct(pct) => {
                let p = pct.clamp(10, 100);
                self.cpu_pct = p;
                self.save_with(engine, |s| s.cpu_cores_pct = p);
            }
            Msg::HighPrio(v) => {
                self.high_prio = v;
                self.save_with(engine, |s| s.game_high_priority = v);
            }
            Msg::AutoUpd(v) => {
                self.auto_upd = v;
                self.save_with(engine, |s| s.auto_update = v);
            }
            Msg::NewGroup(g) => self.new_group = g,
            Msg::AddGroup => {
                let g = self.new_group.trim().to_string();
                if !g.is_empty() && !self.groups.contains(&g) {
                    self.groups.push(g);
                    let gs = self.groups.clone();
                    self.save_with(engine, |s| s.groups = gs);
                }
                self.new_group.clear();
            }
            Msg::RemoveGroup(g) => {
                self.groups.retain(|x| *x != g);
                let gs = self.groups.clone();
                self.save_with(engine, |s| s.groups = gs);
            }
            Msg::Usage(u) => self.usage = Some(u),
            Msg::CleanLeftovers => {
                let root = engine.paths().root.clone();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || smcraft_core::storage::clean_leftovers(&root).map_err(ops::err))
                            .await
                            .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    Msg::LeftoversCleaned,
                );
            }
            Msg::LeftoversCleaned(r) => {
                match r {
                    Ok(sum) => {
                        let mb = sum.freed_bytes as f64 / (1024.0 * 1024.0);
                        self.note = Some(Ok(format!("Cleaned {} stale file(s), freed {:.1} MB.", sum.removed_files, mb)));
                        let root = engine.paths().root.clone();
                        return Task::perform(async move { tokio::task::spawn_blocking(move || smcraft_core::storage::usage(&root)).await.unwrap_or_default() }, Msg::Usage);
                    }
                    Err(e) => self.note = Some(Err(e)),
                }
            }
            Msg::OpenSetupWizard => {}
            Msg::Drives(d) => self.drives = d,
            Msg::ToggleChange => {
                if !self.smoving {
                    self.changing = !self.changing;
                }
            }
            Msg::StorePath(p) => {
                if !self.smoving {
                    self.spath = p;
                }
            }
            Msg::StoreBrowse => {
                if self.smoving {
                    return Task::none();
                }
                return Task::perform(async { rfd::AsyncFileDialog::new().set_title("Choose where SM Craft stores its data").pick_folder().await.map(|f| f.path().to_path_buf()) }, Msg::StorePicked);
            }
            Msg::StorePicked(p) => {
                if !self.smoving {
                    if let Some(p) = p {
                        self.spath = p.display().to_string();
                    }
                }
            }
            Msg::StoreMove => {
                if self.smoving {
                    return Task::none();
                }
                if !engine.running_ids().is_empty() {
                    self.note = Some(Err("Close the running game first".into()));
                    return Task::none();
                }
                let old = engine.paths().root.clone();
                let target = smcraft_core::storage::normalize_target(&std::path::PathBuf::from(self.spath.trim()));
                if let Some(e) = self.preview_error(engine) {
                    self.note = Some(Err(e));
                    return Task::none();
                }
                self.smoving = true;
                return Task::perform(
                    async move {
                        let t2 = target.clone();
                        tokio::task::spawn_blocking(move || smcraft_core::storage::move_data(&old, &t2, &|_, _| {}).map(|_| t2.to_string_lossy().to_string()).map_err(ops::err)).await.map_err(ops::err)?
                    },
                    Msg::StoreMoved,
                );
            }
            Msg::StoreMoved(r) => {
                self.smoving = false;
                match r {
                    Ok(p) => self.sdone = Some(p),
                    Err(e) => self.note = Some(Err(e)),
                }
            }
            Msg::SysScan => {
                self.scanning = true;
                self.refresh_targets(engine);
                let root = engine.paths().root.clone();
                return Task::perform(async move { tokio::task::spawn_blocking(move || booster::system_scan(&root)).await.ok() }, Msg::SysReport);
            }
            Msg::SysReport(r) => {
                self.scanning = false;
                self.report = r;
            }
            Msg::OptTarget(item) => self.opt_target = Some(item),
            Msg::OptimizePc => {
                if self.scanning || self.optimizing {
                    return Task::none();
                }
                self.refresh_targets(engine);
                if let Some(t) = &self.opt_target {
                    if engine.is_running(&t.id) {
                        self.note = Some(Err("Stop the running game before optimizing this instance.".into()));
                        return Task::none();
                    }
                }
                self.optimizing = true;
                self.opt_summary = None;
                let eng = engine.clone();
                let existing = self.report.clone();
                let target_id = self.opt_target.as_ref().map(|t| t.id.clone());
                return Task::perform(run_pc_optimization(eng, existing, target_id), |(r, res)| Msg::OptimizeDone(r, res));
            }
            Msg::OptimizeDone(report, res) => {
                self.optimizing = false;
                if report.is_some() {
                    self.report = report;
                }
                match res {
                    Ok(out) => {
                        let s = engine.store.load_settings();
                        self.min_ram = s.default_min_ram_mb.to_string();
                        self.max_ram = s.default_max_ram_mb.to_string();
                        self.lite = s.lite_mode;
                        self.cpu_pct = s.cpu_cores_pct.clamp(10, 100);
                        self.high_prio = s.game_high_priority;
                        self.close_on_launch = s.close_on_launch;
                        self.opt_summary = Some(out.summary.clone());
                        self.note = Some(Ok(out.summary));
                    }
                    Err(e) => self.note = Some(Err(e)),
                }
            }
            Msg::OpenFpsLab => {}
            Msg::CloseProc(pid, name) => {
                if self.scanning || self.optimizing {
                    return Task::none();
                }
                let root = engine.paths().root.clone();
                return Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            booster::close_process(pid).map_err(ops::err)?;
                            std::thread::sleep(std::time::Duration::from_millis(250));
                            Ok::<_, String>(booster::system_scan(&root))
                        })
                        .await;
                        match res {
                            Ok(Ok(rep)) => (name, Some(rep), Ok(())),
                            Ok(Err(e)) => (name, None, Err(e)),
                            Err(e) => (name, None, Err(ops::err(e))),
                        }
                    },
                    |(name, rep, r)| Msg::ProcClosed(name, rep, r),
                );
            }
            Msg::ProcClosed(name, rep, res) => {
                if let Some(r) = rep {
                    self.report = Some(r);
                }
                self.note = Some(match res {
                    Ok(()) => Ok(format!("Sent close request to {name}")),
                    Err(e) => Err(e),
                });
            }
            Msg::CheckUpd => {
                self.upd_busy = true;
                return Task::perform(async { smcraft_core::update::check(env!("CARGO_PKG_VERSION")).await.map_err(ops::err) }, Msg::UpdRes);
            }
            Msg::UpdRes(r) => {
                self.upd_busy = false;
                self.upd = Some(r);
            }
            Msg::OpenUpdate => {
                if let Some(Ok(u)) = &self.upd {
                    let url = if u.download_url.is_empty() { u.page_url.clone() } else { u.download_url.clone() };
                    if smcraft_core::update::url_allowed(&url) {
                        let _ = open::that(url);
                    }
                }
            }
            Msg::OpenReleases => {
                let url = match &self.upd {
                    Some(Ok(u)) if !u.page_url.is_empty() && smcraft_core::update::url_allowed(&u.page_url) => u.page_url.clone(),
                    _ => format!("https://github.com/{}/releases", smcraft_core::update::repo()),
                };
                return Task::perform(
                    tokio::task::spawn_blocking(move || open::that(url).map_err(|e| e.to_string())),
                    |res| match res {
                        Ok(r) => Msg::OpenUrlDone(r),
                        Err(e) => Msg::OpenUrlDone(Err(e.to_string())),
                    },
                );
            }
            Msg::OpenUrlDone(r) => {
                if let Err(e) = r {
                    self.note = Some(Err(format!("Could not open releases page: {e}")));
                }
            }
            Msg::Quit => {}
        }
        Task::none()
    }

    pub fn refresh_targets(&mut self, engine: &Engine) {
        self.opt_targets = ops::items(engine);
        let kept = self.opt_target.as_ref().and_then(|cur| self.opt_targets.iter().find(|it| it.id == cur.id)).cloned();
        let def = ops::default_instance_id(engine).and_then(|id| self.opt_targets.iter().find(|it| it.id == id).cloned());
        self.opt_target = kept.or(def).or_else(|| self.opt_targets.first().cloned());
    }

    pub fn sync_optics_from_settings(&mut self, s: &Settings) {
        self.lite = s.lite_mode;
    }

    fn save_with(&mut self, engine: &Engine, f: impl FnOnce(&mut Settings)) {
        let mut s = engine.store.load_settings();
        f(&mut s);
        if let Err(e) = engine.store.save_settings(&s) {
            self.note = Some(Err(ops::err(e)));
        }
    }

    fn preview_error(&self, engine: &Engine) -> Option<String> {
        use smcraft_core::storage as st;
        let target = st::normalize_target(&std::path::PathBuf::from(self.spath.trim()));
        let old = &engine.paths().root;
        if self.spath.trim().is_empty() {
            None
        } else if !target.is_absolute() {
            Some(if cfg!(windows) {
                "Choose a full folder path such as D:\\SMCraft".to_string()
            } else {
                "Choose a full folder path such as /mnt/games/SMCraft".to_string()
            })
        } else if target == *old {
            Some("That is already the current location".to_string())
        } else if target.starts_with(old) || old.starts_with(&target) {
            Some("The new folder cannot be inside the current one (or the other way round)".to_string())
        } else if target.exists() && std::fs::read_dir(&target).map(|mut r| r.next().is_some()).unwrap_or(false) {
            Some("That folder is not empty. Pick an empty folder or a new one.".to_string())
        } else {
            None
        }
    }

    /// Java runtimes card, embedded inside Settings.
    fn java_card<'a>(&'a self, run: &'a crate::Run) -> Element<'a, Msg> {
        let heading = |t: &'static str| text(t).size(13).font(theme::bold()).color(theme::MUTED);
        let mut choices: Vec<Element<'a, Msg>> = Vec::with_capacity(4);
        for m in [8u32, 17, 21, 25] {
            let installed = self.java.iter().any(|j| j.major == m && j.managed);
            let label = format!("Java {}{}", m, if installed { " (installed)" } else { "" });
            let ic: Element<Msg> = icons::icon("download", 14.0, theme::MUTED).into();
            let b = button(row![ic, text(label).size(12.5).font(theme::bold())].spacing(7).align_y(iced::Center)).padding([7, 13]).style(theme::secondary);
            choices.push(if self.java_busy || installed { b } else { b.on_press(Msg::InstallJava(m)) }.into());
        }
        let rescan_ic: Element<Msg> = icons::icon("refresh", 14.0, theme::MUTED).into();
        let rescan = button(row![rescan_ic, text(if self.java_busy { "Scanning…" } else { "Rescan" }).size(12.5).font(theme::bold())].spacing(7).align_y(iced::Center))
            .padding([7, 13])
            .style(theme::secondary);
        let rescan = if self.java_busy { rescan } else { rescan.on_press(Msg::Rescan) };
        let mut col = column![
            row![heading("Download Java"), Space::new().width(Fill), rescan].align_y(iced::Center),
            iced::widget::Row::with_children(choices).spacing(8).wrap().vertical_spacing(8.0),
        ]
        .spacing(10);
        if let Some(p) = run.progress.as_ref().filter(|p| self.java_busy && p.task == "java") {
            let frac = if p.total > 0 { p.current as f32 / p.total as f32 } else { 0.0 };
            col = col.push(text(&p.stage).size(12).color(theme::MUTED));
            col = col.push(iced::widget::progress_bar(0.0..=1.0, frac).girth(6));
        } else if let Some(n) = &self.java_note {
            col = col.push(text(n).size(12).color(theme::MUTED));
        }
        if !self.java.is_empty() {
            col = col.push(container(Space::new()).width(Fill).height(1).style(theme::hairline));
            for (k, j) in self.java.iter().enumerate() {
                if k > 0 {
                    col = col.push(container(Space::new()).width(Fill).height(1).style(theme::hairline));
                }
                let mut head = row![text(format!("Java {}", j.major)).size(13.5).font(theme::bold()), text(format!("· {}", j.version)).size(13).color(theme::MUTED)].spacing(6).align_y(iced::Center);
                if j.managed {
                    head = head.push(container(text("SM Craft").size(11).font(theme::bold()).color(theme::CYAN)).padding([2, 7]).style(theme::chip_accent));
                }
                if !j.arch.contains("64") {
                    head = head.push(container(text("32-bit").size(11).font(theme::bold()).color(theme::MUTED)).padding([2, 7]).style(theme::chip));
                }
                let vendor = if j.vendor.is_empty() { "Unknown vendor" } else { j.vendor.as_str() };
                col = col.push(column![head, text(format!("{} · {}", vendor, j.path)).size(11.5).color(theme::MUTED)].spacing(2));
            }
        } else if !self.java_busy {
            col = col.push(text("No Java found").size(12.5).color(theme::MUTED));
        }
        col.into()
    }

    /// Settings page (includes embedded Java Runtimes).
    pub fn view<'a>(
        &'a self,
        engine: &'a Engine,
        run: &'a crate::Run,
        _telemetry: &'a liquid::Telemetry,
        _animating: bool,
    ) -> Element<'a, Msg> {
        fn card<'a>(title: &'a str, body: Element<'a, Msg>) -> Element<'a, Msg> {
            theme::glass_frame(column![text(title).size(14).font(theme::bold()), body].spacing(10), 16, 14.0)
        }
        fn ico(n: &'static str, c: iced::Color) -> Element<'static, Msg> {
            icons::icon(n, 14.0, c).into()
        }
        let btn = |label: &'a str, m: Option<Msg>| -> Element<'a, Msg> {
            let b = button(text(label).size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([8, 14]).style(theme::plain_btn);
            match m { Some(m) => b.on_press(m).into(), None => b.into() }
        };
        let primary = |label: &'a str, ic: Option<&'static str>, m: Option<Msg>| -> Element<'a, Msg> {
            let mut r = row![].spacing(6).align_y(iced::Center);
            if let Some(i) = ic {
                r = r.push(ico(i, theme::on_accent()));
            }
            r = r.push(text(label).size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None));
            let b = button(r).padding([8, 14]).style(theme::btn_primary);
            match m { Some(m) => b.on_press(m).into(), None => b.into() }
        };
        let muted = |t: String| -> Element<'a, Msg> { text(t).size(12.5).color(theme::MUTED).into() };
        let field = |ph: &'a str, v: &'a str, m: fn(String) -> Msg, w: f32| -> Element<'a, Msg> { text_input(ph, v).style(theme::search_input).padding([8, 11]).size(13).on_input(m).width(w).into() };
        let tag = |t: &'a str| container(text(t).size(10.5).font(theme::bold()).color(theme::CYAN)).padding([2, 7]).style(theme::chip_accent);

        // ── Accounts
        let mut acc = column![].spacing(0);
        if self.accounts.accounts.is_empty() {
            acc = acc.push(container(muted("Add an offline account to start playing.".into())).padding([0, 0]));
        }
        let n = self.accounts.accounts.len();
        for (k, a) in self.accounts.accounts.iter().enumerate() {
            let active = self.accounts.active.as_deref() == Some(a.id.as_str());
            let mut name = row![text(&a.username).size(13.5).font(theme::bold())].spacing(8).align_y(iced::Center);
            if active {
                name = name.push(tag("Active"));
            }
            let mut r = row![ico("user", theme::MUTED), column![name, text(if a.kind == "microsoft" { "Microsoft account (official)" } else { "Offline account" }).size(11.5).color(theme::MUTED)].spacing(2).width(Fill)].spacing(10).align_y(iced::Center);
            if a.kind == "microsoft" {
                let busy = self.verifying.as_deref() == Some(a.id.as_str());
                r = r.push(btn(if busy { "Checking…" } else { "Verify" }, (self.verifying.is_none()).then(|| Msg::Verify(a.id.clone()))));
            }
            if !active {
                r = r.push(btn("Make active", Some(Msg::UseAccount(a.id.clone()))));
            }
            let del: Element<Msg> = button(ico("trash", theme::DANGER)).padding([8, 11]).style(theme::plain_btn).on_press(Msg::RemoveAccount(a.id.clone())).into();
            r = r.push(del);
            acc = acc.push(container(r.spacing(8)).padding([9, 0]));
            if k + 1 < n {
                acc = acc.push(container(Space::new()).width(Fill).height(1).style(theme::hairline));
            }
        }
        acc = acc.push(Space::new().height(10));
        acc = acc.push(
            iced::widget::Row::with_children(vec![
                field("Username", &self.offline, Msg::OfflineName, 220.0),
                primary("Add offline account", Some("plus"), Some(Msg::AddOffline)),
            ])
            .spacing(8)
            .align_y(iced::Center)
            .wrap()
            .vertical_spacing(8.0),
        );
        let ms_body: Element<Msg> = match &self.ms {
            Ms::Idle => iced::widget::Row::with_children(vec![
                primary("Sign in with Microsoft", None, Some(Msg::MsDeviceBegin)),
                btn("Browser PKCE (experimental)", Some(Msg::MsBegin)),
            ])
            .spacing(8)
            .align_y(iced::Center)
            .wrap()
            .vertical_spacing(8.0)
            .into(),
            Ms::Starting => muted("Opening browser sign-in…".into()),
            Ms::Waiting(_) => container(
                column![
                    muted("Complete Microsoft sign-in in your browser (PKCE loopback).".into()),
                    iced::widget::Row::with_children(vec![
                        btn("Copy link", Some(Msg::MsCopyCode)),
                        btn("Open browser", Some(Msg::MsOpenPage)),
                        btn("Use device code", Some(Msg::MsDeviceBegin)),
                        button(text("Cancel").size(12.5).font(theme::bold()).color(theme::DANGER)).padding([8, 14]).style(theme::plain_btn).on_press(Msg::MsCancel).into(),
                        muted("Waiting for browser redirect…".into()),
                    ])
                    .spacing(8)
                    .wrap()
                    .vertical_spacing(8.0),
                ]
                .spacing(6),
            )
            .padding(10)
            .width(Fill)
            .style(theme::box2)
            .into(),
            Ms::WaitingDevice(dc) => container(
                column![
                    row![muted("Enter code".into()), text(dc.user_code.clone()).size(16).font(theme::bold()).color(theme::accent()), muted("in the browser window".into())].spacing(8).align_y(iced::Center),
                    iced::widget::Row::with_children(vec![
                        btn("Copy code", Some(Msg::MsCopyCode)),
                        btn("Open browser", Some(Msg::MsOpenPage)),
                        button(text("Cancel").size(12.5).font(theme::bold()).color(theme::DANGER)).padding([8, 14]).style(theme::plain_btn).on_press(Msg::MsCancel).into(),
                        muted("Waiting for confirmation…".into()),
                    ])
                    .spacing(8)
                    .wrap()
                    .vertical_spacing(8.0),
                ]
                .spacing(6),
            )
            .padding(10)
            .width(Fill)
            .style(theme::box2)
            .into(),
        };
        acc = acc.push(Space::new().height(10));
        acc = acc.push(
            container(column![text("Microsoft account").size(13).font(theme::bold()), ms_body].spacing(7))
                .padding(12)
                .width(Fill)
                .style(theme::box2),
        );

        // ── Storage
        let total: u64 = self.usage.as_ref().map(|u| u.iter().map(|x| x.bytes).sum()).unwrap_or(0);
        let fmt = |b: u64| -> String {
            if b >= 1 << 30 { format!("{:.1} GB", b as f64 / (1u64 << 30) as f64) } else if b >= 1 << 20 { format!("{} MB", b >> 20) } else { format!("{} KB", b >> 10) }
        };
        let mut st = column![
            iced::widget::Row::with_children(vec![
                column![muted("Games, mods, Java and assets are stored in".into()), text(engine.paths().root.display().to_string()).size(13.5).font(theme::bold())].spacing(2).width(Fill).into(),
                muted(format!("Total used: {}", if self.usage.is_some() { fmt(total) } else { "…".into() })),
                btn("Clean Temp & Leftovers", (!self.smoving).then_some(Msg::CleanLeftovers)),
                btn(if self.changing { "Cancel" } else { "Change location…" }, (!self.smoving).then_some(Msg::ToggleChange)),
            ])
            .spacing(12)
            .align_y(iced::Center)
            .wrap()
            .vertical_spacing(8.0),
        ]
        .spacing(10);
        if let Some(u) = &self.usage {
            let chips: Vec<Element<'a, Msg>> = u
                .iter()
                .filter(|x| x.bytes > 0)
                .take(6)
                .map(|it| container(row![text(it.name.clone()).size(12), text(fmt(it.bytes)).size(12).font(theme::bold())].spacing(7)).padding([6, 11]).style(theme::chip).into())
                .collect();
            if !chips.is_empty() {
                st = st.push(iced::widget::Row::with_children(chips).spacing(8).wrap().vertical_spacing(8.0));
            }
        }
        if self.changing {
            let body: Element<Msg> = if let Some(done) = &self.sdone {
                column![text(format!("Done. Data is now in {done}")).size(13).font(theme::bold()), muted("Close SM Craft and open it again so it uses the new location.".into()), primary("Quit SM Craft", None, Some(Msg::Quit))].spacing(7).into()
            } else {
                let mut d = column![].spacing(6);
                for dr in &self.drives {
                    let used = if dr.total > 0 { ((dr.total - dr.free) as f32 / dr.total as f32).clamp(0.0, 1.0) } else { 0.0 };
                    let mut nm = row![text(dr.path.clone()).size(12.5)].spacing(8);
                    if dr.system {
                        nm = nm.push(tag("system drive"));
                    }
                    d = d.push(
                        button(row![ico("folder", theme::MUTED), column![nm, iced::widget::progress_bar(0.0..=1.0, used).girth(4)].spacing(5).width(Fill), muted(format!("{} free of {}", fmt(dr.free), fmt(dr.total)))].spacing(10).align_y(iced::Center))
                            .width(Fill)
                            .padding([8, 10])
                            .style(theme::row_btn(false))
                            .on_press(Msg::StorePath(dr.path.clone())),
                    );
                }
                let err = self.preview_error(engine);
                let ok = !self.spath.trim().is_empty() && err.is_none();
                let spath_ph = if cfg!(windows) { "Folder, for example D:\\SMCraft" } else { "Folder, for example /mnt/games" };
                let path_in = text_input(spath_ph, &self.spath).style(theme::search_input).padding([8, 11]).size(13).width(Fill);
                let path_in = if self.smoving { path_in } else { path_in.on_input(Msg::StorePath) };
                let mut c = column![
                    d,
                    row![path_in, btn("Browse…", (!self.smoving).then_some(Msg::StoreBrowse))].spacing(8).align_y(iced::Center),
                ]
                .spacing(8);
                if let Some(e) = err {
                    c = c.push(text(e).size(12).color(theme::DANGER));
                } else if !self.spath.trim().is_empty() {
                    let t = smcraft_core::storage::normalize_target(&std::path::PathBuf::from(self.spath.trim()));
                    c = c.push(muted(format!("Data will be stored in {} ({} free there)", t.display(), fmt(smcraft_core::storage::free_space(&t)))));
                }
                c = c.push(primary(if self.smoving { "Moving…" } else { "Move data here" }, None, (ok && !self.smoving).then_some(Msg::StoreMove)));
                c.into()
            };
            st = st.push(container(body).padding(12).width(Fill).style(theme::box2));
        }

        // ── System scan & PC optimization
        let busy_scan = self.scanning || self.optimizing;
        let scan_btn = primary(if self.scanning { "Scanning this device…" } else { "Scan this device" }, None, (!busy_scan).then_some(Msg::SysScan));
        let opt_label = if self.optimizing {
            "Optimizing…"
        } else if self.report.is_some() {
            "Optimize PC for Minecraft"
        } else {
            "Scan & Optimize PC"
        };
        let opt_btn = primary(opt_label, Some("bolt"), (!busy_scan).then_some(Msg::OptimizePc));
        let fps_lab_btn = btn("Open FPS Lab", Some(Msg::OpenFpsLab));
        let sys_actions = iced::widget::Row::with_children(vec![scan_btn, opt_btn, fps_lab_btn]).spacing(8).wrap().vertical_spacing(8.0);
        let mut sys = column![sys_actions].spacing(10);
        if !self.opt_targets.is_empty() {
            sys = sys.push(
                iced::widget::Row::with_children(vec![
                    muted("Target instance:".into()),
                    pick_list(self.opt_targets.as_slice(), self.opt_target.as_ref(), Msg::OptTarget).padding([7, 10]).text_size(12.5).width(320).style(theme::pick).into(),
                ])
                .spacing(8)
                .wrap()
                .vertical_spacing(6.0),
            );
        }
        if let Some(r) = &self.report {
            let mut c = column![
                text(format!("{} · {}", r.os, r.architecture)).size(13).font(theme::bold()),
                muted(format!("Processor: {} · {} cores / {} logical threads", if r.processor.is_empty() { "Not identified" } else { &r.processor }, r.physical_cores, r.hardware.threads)),
                muted(format!("RAM: {:.1} GB total, {:.1} GB available", r.hardware.ram_mb as f64 / 1024.0, r.available_ram_mb as f64 / 1024.0)),
                muted(format!("Graphics: {}{}", if r.hardware.gpu.is_empty() { "Not identified" } else { &r.hardware.gpu }, if r.hardware.discrete_gpu { " · dedicated GPU detected" } else { " · integrated/unknown GPU" })),
                muted(format!("Launcher drive: {}", r.free_disk_mb.map(|m| format!("{:.1} GB free", m as f64 / 1024.0)).unwrap_or_else(|| "Free space unavailable".into()))),
                muted(format!("Power profile: {}", r.power_profile.as_deref().unwrap_or("Unavailable"))),
                muted(format!("Java: {}", if self.java.is_empty() { "No Java installation detected".to_string() } else { self.java.iter().map(|j| format!("Java {} ({})", j.major, j.vendor)).collect::<Vec<_>>().join(", ") })),
            ]
            .spacing(4);
            for d in &r.diagnoses {
                if is_actionable_diagnosis(d) {
                    c = c.push(row![ico("bolt", theme::WARN), text(d).size(12.5).color(theme::WARN).width(Fill)].spacing(6).align_y(iced::Center));
                } else {
                    c = c.push(text(format!("•  {d}")).size(12.5).color(theme::MUTED));
                }
            }
            let opt = plan_for_pc(&r.hardware, r.available_ram_mb);
            c = c.push(
                text(format!(
                    "Recommended for this PC: {} FPS Booster · {}-{} MB RAM · Lite mode {} · Close launcher on play {}",
                    ops::tier_name(opt.tier.id()),
                    opt.min_ram_mb,
                    opt.max_ram_mb,
                    if opt.lite_mode { "on" } else { "off" },
                    if opt.close_on_launch { "on" } else { "off" },
                ))
                .size(12.5)
                .color(theme::CYAN),
            );
            if !r.heavy_processes.is_empty() {
                let mut procs = column![text("Background apps using RAM / CPU (close unused ones to free memory):").size(12.5).font(theme::bold())].spacing(5);
                for p in &r.heavy_processes {
                    let meta = if p.cpu_pct > 0.0 {
                        format!("{} MB RAM · {:.1}% CPU", p.mem_mb, p.cpu_pct)
                    } else {
                        format!("{} MB RAM", p.mem_mb)
                    };
                    procs = procs.push(
                        row![
                            text(&p.name).size(12.5).width(Fill),
                            muted(meta),
                            btn("Close", (!busy_scan).then(|| Msg::CloseProc(p.pid, p.name.clone()))),
                        ]
                        .spacing(10)
                        .align_y(iced::Center),
                    );
                }
                c = c.push(container(procs).padding(10).width(Fill).style(theme::box2));
            }
            sys = sys.push(c);
        }
        if let Some(summary) = &self.opt_summary {
            sys = sys.push(container(text(summary).size(12.5)).padding([8, 12]).width(Fill).style(theme::diag_info));
        }

        let total_cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        let cpu_pills: Vec<Element<'a, Msg>> = [25u8, 50, 75, 100]
            .into_iter()
            .map(|pct| {
                let n = smcraft_core::launch::allocated_cores(total_cores, pct);
                let label = if pct == 100 { format!("100% · All {total_cores} cores") } else { format!("{pct}% · {n}/{total_cores} cores") };
                button(text(label).size(11.5).font(theme::bold())).padding([5, 12]).style(theme::gchip(self.cpu_pct == pct)).on_press(Msg::CpuPct(pct)).into()
            })
            .collect();
        let cpu_proc = card(
            "Game Processing",
            column![
                column![text("CPU cores").size(12).font(theme::bold()).color(theme::MUTED), iced::widget::Row::with_children(cpu_pills).spacing(6).wrap().vertical_spacing(6.0)].spacing(6),
                row![toggler(self.high_prio).size(20).style(theme::toggler).on_toggle(Msg::HighPrio), text("High priority").size(12.5).color(theme::MUTED).width(Fill)].spacing(10).align_y(iced::Center),
                row![toggler(self.lite).size(20).style(theme::toggler).on_toggle(Msg::Lite), text("Lite mode (disable background wave animations)").size(12.5).color(theme::MUTED).width(Fill)].spacing(10).align_y(iced::Center),
            ]
            .spacing(10)
            .into(),
        );
        let mut gchips = row![].spacing(6);
        for g in &self.groups {
            gchips = gchips.push(container(row![text(g.clone()).size(11.5), button(ico("x", theme::MUTED)).padding([0, 2]).style(theme::ghost_btn).on_press(Msg::RemoveGroup(g.clone()))].spacing(4).align_y(iced::Center)).padding([3, 8]).style(theme::chip));
        }
        let groups = card(
            "Groups",
            column![
                scrollable(container(gchips).padding(iced::Padding { bottom: 10.0, ..Default::default() })).width(Fill).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(3).scroller_width(3))),
                row![text_input("New group", &self.new_group).style(theme::search_input).padding([8, 11]).size(13).on_input(Msg::NewGroup).on_submit(Msg::AddGroup).width(Fill), btn("Add group", Some(Msg::AddGroup))].spacing(8).align_y(iced::Center),
            ]
            .spacing(10)
            .into(),
        );
        let upd_msg = match (&self.upd, self.upd_busy) {
            (_, true) => "Checking…".to_string(),
            (Some(Err(_)), _) => "Could not check for updates right now.".to_string(),
            (Some(Ok(u)), _) if u.available => format!("Version {} is available (you have {}).", u.latest, u.current),
            (Some(Ok(u)), _) => format!("You are up to date (version {}).", u.current),
            (None, _) => "Checking…".to_string(),
        };
        let mut urow = row![btn(if self.upd_busy { "Checking…" } else { "Check for updates" }, (!self.upd_busy).then_some(Msg::CheckUpd))].spacing(8);
        if matches!(&self.upd, Some(Ok(u)) if u.available) {
            urow = urow.push(primary("Update now", Some("download"), Some(Msg::OpenUpdate)));
        } else {
            urow = urow.push(btn("Releases", (!self.upd_busy).then_some(Msg::OpenReleases)));
        }
        let updates = card(
            "Updates & Publisher",
            column![
                urow,
                text(upd_msg).size(13),
                row![toggler(self.auto_upd).size(20).style(theme::toggler).on_toggle(Msg::AutoUpd), text("Update automatically in the background").size(12.5).color(theme::MUTED).width(Fill)].spacing(10).align_y(iced::Center),
                row![text("Published by ").size(12.5).color(theme::MUTED), text("SoLoMarch").size(12.5).font(theme::bold())],
                text("License: Free & Non-Commercial (PolyForm Noncommercial 1.0.0) · Attribution required").size(11.5).color(theme::MUTED),
            ].spacing(8).into(),
        );
        let data = card("Data", button(row![ico("folder", theme::BONE), text("Open SM Craft data folder").size(12.5).font(theme::bold())].spacing(7).align_y(iced::Center)).padding([8, 14]).style(theme::plain_btn).on_press(Msg::OpenData).into());

        // ── advanced (kept from the first Rust port: the old UI had no place for these)
        let adv = card(
            "Advanced",
            column![
                iced::widget::Row::with_children(vec![
                    column![text("Default min RAM (MB)").size(12).color(theme::MUTED), field("512", &self.min_ram, Msg::MinRam, 140.0)].spacing(4).into(),
                    column![text("Default max RAM (MB)").size(12).color(theme::MUTED), field("4096", &self.max_ram, Msg::MaxRam, 140.0)].spacing(4).into(),
                ])
                .spacing(12)
                .wrap()
                .vertical_spacing(10.0),
                checkbox(self.close_on_launch).label("Close launcher automatically once game starts (keeps game running)").on_toggle(Msg::CloseOnLaunch),
                checkbox(self.close_games_on_exit).label("Close all running instances when launcher closes").on_toggle(Msg::CloseGamesOnExit),
                checkbox(self.launch_animations).label("Play startup, closing & instance loading screen animations (5s)").on_toggle(Msg::LaunchAnimations),
                if msauth::builtin_client_id().trim().is_empty() { column![text("Microsoft app (client) ID").size(12).color(theme::MUTED), field("Optional Azure app client ID", &self.ms_id, Msg::MsId, 420.0)].spacing(4) } else { column![] },
                row![
                    primary("Save settings", None, Some(Msg::SaveSettings)),
                    btn("Run Setup Wizard", Some(Msg::OpenSetupWizard)),
                ]
                .spacing(10),
            ]
            .spacing(10)
            .into(),
        );

        let all_insts = engine.store.list_instances();
        let total_secs: u64 = all_insts.iter().map(|i| i.play_time_secs).sum();
        let total_launches: u32 = all_insts.iter().map(|i| i.launch_count).sum();
        let fmt_time = |secs: u64| {
            let h = secs / 3600;
            let m = (secs % 3600) / 60;
            if h > 0 { format!("{h}h {m:02}m") } else { format!("{m}m") }
        };
        let mut pt_col = column![
            row![
                text(format!("Total Playtime: {}", fmt_time(total_secs))).size(13).font(iced::Font::MONOSPACE).width(Fill),
                text(format!("Total Launches: {total_launches}")).size(13).font(iced::Font::MONOSPACE).color(theme::MUTED),
            ]
            .align_y(iced::Center),
        ]
        .spacing(6);
        let mut sorted_insts = all_insts;
        sorted_insts.sort_by(|a, b| b.play_time_secs.cmp(&a.play_time_secs));
        for inst in sorted_insts.iter().take(6) {
            pt_col = pt_col.push(
                row![
                    text(inst.name.clone()).size(12.5).width(Fill),
                    text(format!("{} launches", inst.launch_count)).size(11.5).font(iced::Font::MONOSPACE).color(theme::DIM),
                    text(fmt_time(inst.play_time_secs)).size(12).font(iced::Font::MONOSPACE).color(theme::CYAN),
                ]
                .spacing(12)
                .align_y(iced::Center),
            );
        }

        let mut page = column![].spacing(14).width(Fill);
        if let Some(n) = &self.note {
            let (m, stl): (&str, fn(&iced::Theme) -> container::Style) = match n { Ok(m) => (m, theme::diag_info), Err(m) => (m, theme::diag_bad) };
            page = page.push(container(text(m).size(13)).padding([9, 12]).width(Fill).style(stl));
        }
        page = page.push(card("Accounts", acc.into())).push(card("Java Runtimes", self.java_card(run))).push(card("Storage", st.into())).push(card("Playtime & Launch Stats", pt_col.into())).push(card("System scan & diagnosis", sys.into())).push(cpu_proc);

        let small_pair_1 = row![container(groups).width(Fill), container(updates).width(Fill)].spacing(14);
        page = page.push(small_pair_1).push(data);
        page = page.push(adv);
        scrollable(container(page).width(Fill).padding(iced::Padding { top: 4.0, right: 14.0, bottom: 14.0, left: 0.0 })).width(Fill).height(Fill).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optimization_plan_scales_with_hardware() {
        let low = Hardware { ram_mb: 3500, threads: 4, gpu: "Intel UHD".into(), discrete_gpu: false };
        let p_low = plan_for_pc(&low, 1500);
        assert_eq!(p_low.tier, Tier::Potato);
        assert_eq!((p_low.min_ram_mb, p_low.max_ram_mb), (512, 1536));
        assert!(p_low.lite_mode);
        assert!(p_low.close_on_launch);

        let high = Hardware { ram_mb: 32768, threads: 16, gpu: "NVIDIA GeForce RTX 4070".into(), discrete_gpu: true };
        let p_high = plan_for_pc(&high, 24000);
        assert_eq!(p_high.tier, Tier::Performance);
        assert_eq!((p_high.min_ram_mb, p_high.max_ram_mb), (1024, 6144));
        assert!(!p_high.lite_mode);
        assert!(!p_high.close_on_launch);
    }

    #[test]
    fn actionable_diagnoses_are_flagged() {
        assert!(is_actionable_diagnosis("Available memory is below 2 GB. Close memory-heavy apps before launching Minecraft."));
        assert!(is_actionable_diagnosis("Could not identify a graphics adapter. Update the graphics driver and check that OpenGL is available."));
        assert!(!is_actionable_diagnosis("No major hardware or storage issue was detected. Mod compatibility and graphics drivers can still affect launch performance."));
    }
}
