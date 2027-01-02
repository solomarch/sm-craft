//! Instances page: list, details, new / edit form, delete.
use crate::ops::{self, Res};
use crate::{dialogs, icons, pixscene, theme, Run};
use iced::widget::{button, checkbox, column, container, opaque, pick_list, progress_bar, responsive, row, scrollable, slider, text, text_input, Space, Stack};
use iced::{Color, Element, Fill, Length, Task};
use std::time::{Duration, Instant};
use smcraft_core::models::{Instance, VersionEntry};
use smcraft_core::Engine;
use std::sync::Arc;

const LOADERS: [&str; 5] = ["vanilla", "fabric", "quilt", "forge", "neoforge"];

#[derive(Debug, Clone)]
pub enum Msg {
    Select(String),
    Play(String),
    Stop(String),
    OpenFolder(String, &'static str),
    New,
    Edit,
    Cancel,
    Name(String),
    Group(String),
    Mc(String),
    #[allow(dead_code)]
    Snaps(bool),
    Loader(String),
    LoaderVersions(Res<Vec<String>>),
    Lv(String),
    MinRam(String),
    MaxRam(String),
    Jvm(String),
    Width(String),
    Height(String),
    Account(String),
    JavaPath(String),
    BrowseJava,
    JavaPicked(Option<std::path::PathBuf>),
    ClearJava,
    Nvidia(bool),
    Fps(bool),
    NextStep,
    PrevStep,
    ResetRec,
    RenderDist(u32),
    SimDist(u32),
    GcPreset(String),
    ModToggle(&'static str, bool),
    GuideSection(u8),
    PrefGuiScale(u32),
    PrefFov(u32),
    PrefGamma(f32),
    PrefVsync(bool),
    PrefParticles(u32),
    PrefAo(bool),
    PrefBob(bool),
    AddTab(AddTab),
    Packs(dialogs::PMsg),
    Imp(dialogs::IMsg),
    Found(dialogs::FMsg),
    OpenScan,
    FileDropped(std::path::PathBuf),
    Notes(String),
    Save,
    Saved(Res<Instance>),
    AskDelete,
    ConfirmDelete,
    Versions(Res<Vec<VersionEntry>>),
    Search(String),
    Filter(Option<String>),
    #[allow(dead_code)]
    ToggleView,
    ToggleConsole,
    /// Select this instance and show its console (launch / status bar's View Console).
    OpenConsole(String),
    SetGrid(bool),
    CancelDelete,
    ConsoleLevel(usize),
    ConsoleQuery(String),
    Follow,
    /// handled by the app shell
    ClearLog(String),
    CopyLog(String),
    VFilter(String),
    VKind(Kind),
    /// handled by the app shell
    Go(GoTo),
    BisectStart,
    BisectStep(smcraft_core::bisect::Outcome),
    BisectRestore,
    BisectUpdated(String, Res<Option<smcraft_core::bisect::BisectState>>),
    DetailTabMsg(DetailTab),
    OptQuery(String),
    OptCat(String),
    OptSet(String, String),
    OptSave,
    CreateSnapshot,
    RestoreSnapshot(String),
    ToggleOverride(&'static str, bool),
    ResetOverride(&'static str),
    UploadLatestLog,
    LogUploaded(Res<String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailTab {
    Overview,
    Options,
    LogsBisect,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddTab {
    Custom,
    Packs,
    Import,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Release,
    Snapshot,
    Beta,
    Alpha,
}

impl Kind {
    fn api(self) -> &'static str {
        match self {
            Kind::Release => "release",
            Kind::Snapshot => "snapshot",
            Kind::Beta => "old_beta",
            Kind::Alpha => "old_alpha",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum GoTo {
    Packs,
    Import,
    Mods,
    Worlds,
    Logs,
    Scan,
    Servers,
}

#[derive(Default, Clone)]
struct Form {
    edit_id: Option<String>,
    name: String,
    group: String,
    mc: Option<String>,
    loader: String,
    loader_versions: Vec<String>,
    lv: Option<String>,
    snaps: bool,
    vfilter: String,
    vkind: Option<Kind>,
    min_ram: String,
    max_ram: String,
    jvm: String,
    width: String,
    height: String,
    account_id: Option<String>,
    java_path: String,
    nvidia: bool,
    fps: bool,
    notes: String,
    busy: bool,
    step: u8,
    hw_summary: String,
    rec_note: String,
    render_distance: u32,
    simulation_distance: u32,
    gc_preset: String,
    mod_fps_base: bool,
    mod_chunk_gen: bool,
    mod_chunky: bool,
    mod_nvidium: bool,
    mod_vulkanmod: bool,
    mod_iris: bool,
    mod_zoom: bool,
    mod_motion_blur: bool,
    mod_smcraft_hud: bool,
    guide_section: u8,
    pref_gui_scale: u32,
    pref_fov: u32,
    pref_gamma: f32,
    pref_vsync: bool,
    pref_particles: u32,
    pref_ao: bool,
    pref_bob: bool,
}

enum Mode {
    View,
    New(Form),
    Edit(Form),
}

pub struct State {
    pub list: Vec<Instance>,
    pub selected: Option<String>,
    mode: Mode,
    versions: Vec<VersionEntry>,
    versions_loading: bool,
    search: String,
    filter: Option<String>,
    grid: bool,
    console: bool,
    cshow: [bool; 3],
    cquery: String,
    follow: bool,
    confirm: bool,
    last_click: Option<(String, Instant)>,
    server_port: Option<u16>,
    groups: Vec<String>,
    accounts: Vec<(String, String)>,
    add_tab: AddTab,
    packs: dialogs::Packs,
    imp: dialogs::ImportTab,
    found: Option<dialogs::FoundState>,
    found_hidden: bool,
    modal_hidden: bool,
    bisect: Option<smcraft_core::bisect::BisectState>,
    bisect_busy: bool,
    detail_tab: DetailTab,
    opt_query: String,
    opt_cat: String,
    options_cache: Vec<smcraft_core::booster::GameOption>,
    options_dirty: bool,
    snapshots: Vec<smcraft_core::booster::SnapshotInfo>,
    pub note: Option<Result<String, String>>,
}

impl State {
    pub fn new(engine: &Engine) -> Self {
        let list = sorted(engine.store.list_instances());
        let selected = ops::default_instance_id(engine).or_else(|| list.first().map(|i| i.id.clone()));
        let server_port = selected.as_deref().map(|id| smcraft_core::server::config(engine.paths(), id).port);
        let bisect = selected.as_deref().and_then(|id| smcraft_core::bisect::load(engine.paths(), id));
        let snapshots = selected.as_deref().map(|id| smcraft_core::booster::list_snapshots(engine.paths(), id)).unwrap_or_default();
        let options_cache = selected.as_deref().map(|id| {
            let txt = std::fs::read_to_string(engine.paths().game_dir(id).join("options.txt")).unwrap_or_default();
            smcraft_core::booster::parse_options_structured(&txt)
        }).unwrap_or_default();
        State {
            selected,
            list,
            mode: Mode::View,
            versions: vec![],
            versions_loading: false,
            search: String::new(),
            filter: None,
            grid: true,
            console: false,
            cshow: [true; 3],
            cquery: String::new(),
            follow: true,
            confirm: false,
            last_click: None,
            add_tab: AddTab::Custom,
            packs: dialogs::Packs::default(),
            imp: dialogs::ImportTab::default(),
            found: None,
            found_hidden: false,
            modal_hidden: false,
            bisect,
            bisect_busy: false,
            detail_tab: DetailTab::Overview,
            opt_query: String::new(),
            opt_cat: "All".into(),
            options_cache,
            options_dirty: false,
            snapshots,
            server_port,
            groups: engine.store.load_settings().groups,
            accounts: vec![],
            note: None,
        }
    }

    pub fn editing_instance_id(&self) -> Option<&str> {
        match &self.mode {
            Mode::Edit(f) => f.edit_id.as_deref(),
            _ => None,
        }
    }

    pub fn is_editing_busy(&self, id: &str) -> bool {
        matches!(&self.mode, Mode::Edit(f) if f.busy && f.edit_id.as_deref() == Some(id))
    }

    pub fn has_modal(&self) -> bool {
        (self.found.is_some() && !self.found_hidden) || (!matches!(self.mode, Mode::View) && !self.modal_hidden)
    }

    pub fn close_modal(&mut self) {
        if !self.found_hidden {
            if let Some(f) = &self.found {
                if f.is_busy() {
                    self.found_hidden = true;
                } else {
                    self.found = None;
                    self.found_hidden = false;
                }
                return;
            }
        }
        if self.add_or_edit_busy() {
            self.modal_hidden = true;
        } else {
            self.mode = Mode::View;
            self.modal_hidden = false;
        }
    }

    fn add_or_edit_busy(&self) -> bool {
        match &self.mode {
            Mode::New(f) => f.busy || self.packs.is_busy() || self.imp.is_busy(),
            Mode::Edit(f) => f.busy,
            Mode::View => false,
        }
    }

    pub fn refresh(&mut self, engine: &Engine) {
        self.groups = engine.store.load_settings().groups;
        self.accounts = engine.store.load_accounts().accounts.into_iter().map(|a| (a.id, a.username)).collect();
        self.list = sorted(engine.store.list_instances());
        if self.selected.as_ref().is_none_or(|id| !self.list.iter().any(|i| &i.id == id)) {
            self.selected = self.list.first().map(|i| i.id.clone());
            self.confirm = false;
        }
        self.server_port = self.selected.as_deref().map(|id| smcraft_core::server::config(engine.paths(), id).port);
        self.bisect = self.selected.as_deref().and_then(|id| smcraft_core::bisect::load(engine.paths(), id));
    }

    fn current(&self) -> Option<&Instance> {
        self.selected.as_ref().and_then(|id| self.list.iter().find(|i| &i.id == id))
    }

    fn version_rows(&self, f: &Form) -> Vec<&VersionEntry> {
        let kind = f.vkind.unwrap_or(Kind::Release).api();
        let q = f.vfilter.trim().to_lowercase();
        self.versions.iter().filter(|v| v.kind == kind && (q.is_empty() || v.id.to_lowercase().contains(&q))).collect()
    }

    fn fetch_loader_versions(loader: &str, mc: &Option<String>) -> Task<Msg> {
        match mc {
            Some(mc) if loader != "vanilla" => Task::perform(ops::list_loader_versions(loader.to_string(), mc.clone()), Msg::LoaderVersions),
            _ => Task::done(Msg::LoaderVersions(Ok(vec![]))),
        }
    }

    pub fn update(&mut self, engine: &Arc<Engine>, msg: Msg) -> Task<Msg> {
        match msg {
            // Play / Stop are handled by the app shell
            Msg::Play(_) | Msg::Stop(_) => {}
            Msg::Select(id) => {
                let now = Instant::now();
                let dbl = matches!(&self.last_click, Some((p, t)) if *p == id && now.duration_since(*t) < Duration::from_millis(450));
                self.last_click = Some((id.clone(), now));
                self.server_port = Some(smcraft_core::server::config(engine.paths(), &id).port);
                self.bisect = smcraft_core::bisect::load(engine.paths(), &id);
                self.snapshots = smcraft_core::booster::list_snapshots(engine.paths(), &id);
                let txt = std::fs::read_to_string(engine.paths().game_dir(&id).join("options.txt")).unwrap_or_default();
                self.options_cache = smcraft_core::booster::parse_options_structured(&txt);
                self.options_dirty = false;
                self.selected = Some(id.clone());
                if !self.add_or_edit_busy() {
                    self.mode = Mode::View;
                    self.modal_hidden = false;
                }
                self.confirm = false;
                self.note = None;
                if dbl {
                    return Task::done(Msg::Play(id));
                }
            }
            Msg::SetGrid(g) => self.grid = g,
            Msg::CancelDelete => self.confirm = false,
            Msg::ConsoleLevel(k) => self.cshow[k] = !self.cshow[k],
            Msg::ConsoleQuery(q) => self.cquery = q,
            Msg::Follow => self.follow = !self.follow,
            Msg::ClearLog(_) | Msg::CopyLog(_) => {}
            Msg::OpenFolder(id, kind) => {
                if let Err(e) = ops::open_instance_sub(engine, &id, kind) {
                    self.note = Some(Err(e));
                }
            }
            Msg::New => {
                if self.add_or_edit_busy() {
                    self.modal_hidden = false;
                    return Task::none();
                }
                let hw = smcraft_core::booster::detect();
                let rec = smcraft_core::booster::recommend_for_hardware(&hw, Some(21));
                let ram_gb = (hw.ram_mb as f32 / 1024.0).max(1.0);
                let hw_summary = format!(
                    "{} · {} threads · {:.0} GB RAM",
                    if hw.gpu.is_empty() { "Standard GPU" } else { &hw.gpu },
                    hw.threads,
                    ram_gb
                );
                self.confirm = false;
                self.modal_hidden = false;
                self.mode = Mode::New(Form {
                    loader: "fabric".into(),
                    fps: true,
                    step: 1,
                    hw_summary,
                    rec_note: rec.nvidium_note,
                    render_distance: rec.render_distance,
                    simulation_distance: rec.simulation_distance,
                    gc_preset: rec.gc_preset,
                    min_ram: rec.min_ram_mb.to_string(),
                    max_ram: rec.max_ram_mb.to_string(),
                    nvidia: rec.prefer_discrete_gpu,
                    mod_fps_base: true,
                    mod_chunk_gen: true,
                    mod_chunky: false,
                    mod_nvidium: rec.suggest_nvidium,
                    mod_vulkanmod: rec.suggest_vulkanmod,
                    mod_iris: false,
                    mod_zoom: true,
                    mod_motion_blur: false,
                    mod_smcraft_hud: true,
                    guide_section: 1,
                    pref_gui_scale: 0,
                    pref_fov: 90,
                    pref_gamma: 1.0,
                    pref_vsync: false,
                    pref_particles: 1,
                    pref_ao: true,
                    pref_bob: true,
                    ..Form::default()
                });
                self.note = None;
                self.add_tab = AddTab::Custom;
                if self.versions.is_empty() && !self.versions_loading {
                    self.versions_loading = true;
                    let e = engine.clone();
                    return Task::perform(ops::list_versions(e), Msg::Versions);
                }
                if let Mode::New(f) = &mut self.mode {
                    f.mc = self.versions.iter().find(|v| v.kind == "release").map(|v| v.id.clone());
                    f.name = f.mc.clone().unwrap_or_default();
                    return Self::fetch_loader_versions("fabric", &f.mc);
                }
            }
            Msg::Versions(r) => {
                self.versions_loading = false;
                match r {
                    Ok(v) => {
                        self.versions = v;
                        let first = self.versions.iter().find(|v| v.kind == "release").map(|v| v.id.clone());
                        if let Mode::New(f) = &mut self.mode {
                            if f.mc.is_none() {
                                f.name = first.clone().unwrap_or_default();
                                f.mc = first;
                            }
                        }
                    }
                    Err(e) => self.note = Some(Err(format!("Could not load Minecraft versions: {e}"))),
                }
            }
            Msg::Edit => {
                if self.add_or_edit_busy() {
                    self.note = Some(Err("Wait for the active instance task to finish first".into()));
                    return Task::none();
                }
                if let Some(i) = self.current().cloned() {
                    self.confirm = false;
                    self.modal_hidden = false;
                    self.accounts = engine.store.load_accounts().accounts.into_iter().map(|a| (a.id, a.username)).collect();
                    self.mode = Mode::Edit(Form {
                        edit_id: Some(i.id.clone()),
                        name: i.name.clone(),
                        group: i.group.clone(),
                        mc: Some(i.mc_version.clone()),
                        loader: i.loader.clone(),
                        lv: (!i.loader_version.is_empty()).then(|| i.loader_version.clone()),
                        min_ram: i.min_ram_mb.to_string(),
                        max_ram: i.max_ram_mb.to_string(),
                        jvm: i.jvm_args.clone(),
                        width: i.window_width.to_string(),
                        height: i.window_height.to_string(),
                        account_id: i.account_id.clone(),
                        java_path: i.java_path.clone().unwrap_or_default(),
                        nvidia: i.use_nvidia_gpu,
                        notes: i.notes.clone(),
                        ..Form::default()
                    });
                    self.note = None;
                    let t_lv = Self::fetch_loader_versions(&i.loader, &Some(i.mc_version));
                    if self.versions.is_empty() && !self.versions_loading {
                        self.versions_loading = true;
                        let e = engine.clone();
                        return Task::batch([t_lv, Task::perform(ops::list_versions(e), Msg::Versions)]);
                    }
                    return t_lv;
                }
            }
            Msg::Cancel => {
                if self.add_or_edit_busy() {
                    self.modal_hidden = true;
                } else {
                    self.mode = Mode::View;
                    self.modal_hidden = false;
                }
            }
            Msg::Name(v) => self.with_form(|f| f.name = v),
            Msg::Group(v) => self.with_form(|f| f.group = v),
            Msg::MinRam(v) => self.with_form(|f| f.min_ram = v),
            Msg::MaxRam(v) => self.with_form(|f| f.max_ram = v),
            Msg::Jvm(v) => self.with_form(|f| f.jvm = v),
            Msg::Width(v) => self.with_form(|f| f.width = v),
            Msg::Height(v) => self.with_form(|f| f.height = v),
            Msg::Account(label) => {
                let id = self.accounts.iter().find(|(_, u)| *u == label).map(|(id, _)| id.clone());
                self.with_form(|f| f.account_id = id);
            }
            Msg::JavaPath(v) => self.with_form(|f| f.java_path = v),
            Msg::BrowseJava => {
                return Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| {
                            let mut d = rfd::FileDialog::new();
                            if cfg!(windows) {
                                d = d.add_filter("Java executable", &["exe"]);
                            }
                            d.pick_file()
                        })
                        .await
                        .ok()
                        .flatten()
                    },
                    Msg::JavaPicked,
                );
            }
            Msg::JavaPicked(Some(p)) => self.with_form(|f| f.java_path = p.display().to_string()),
            Msg::JavaPicked(None) => {}
            Msg::ClearJava => self.with_form(|f| f.java_path.clear()),
            Msg::Nvidia(v) => self.with_form(|f| f.nvidia = v),
            Msg::Fps(v) => self.with_form(|f| f.fps = v),
            Msg::NextStep => {
                if let Mode::New(f) = &mut self.mode {
                    if f.name.trim().is_empty() {
                        self.note = Some(Err("Give the instance a name first".into()));
                        return Task::none();
                    }
                    if f.mc.is_none() {
                        self.note = Some(Err("Pick a Minecraft version first".into()));
                        return Task::none();
                    }
                    self.note = None;
                    f.step = 2;
                }
            }
            Msg::PrevStep => self.with_form(|f| f.step = 1),
            Msg::ResetRec => {
                let hw = smcraft_core::booster::detect();
                let rec = smcraft_core::booster::recommend_for_hardware(&hw, Some(21));
                self.with_form(|f| {
                    f.render_distance = rec.render_distance;
                    f.simulation_distance = rec.simulation_distance;
                    f.min_ram = rec.min_ram_mb.to_string();
                    f.max_ram = rec.max_ram_mb.to_string();
                    f.gc_preset = rec.gc_preset;
                    f.nvidia = rec.prefer_discrete_gpu;
                    f.mod_fps_base = true;
                    f.mod_chunk_gen = true;
                    f.mod_chunky = false;
                    f.mod_nvidium = rec.suggest_nvidium;
                    f.mod_vulkanmod = rec.suggest_vulkanmod;
                    f.mod_iris = false;
                    f.mod_zoom = true;
                    f.mod_motion_blur = false;
                    f.mod_smcraft_hud = true;
                });
            }
            Msg::RenderDist(v) => self.with_form(|f| f.render_distance = v.clamp(4, 32)),
            Msg::SimDist(v) => self.with_form(|f| f.simulation_distance = v.clamp(4, 24)),
            Msg::GcPreset(v) => self.with_form(|f| f.gc_preset = v),
            Msg::ModToggle(key, on) => self.with_form(|f| match key {
                "fps_base" => {
                    f.mod_fps_base = on;
                    if on { f.mod_vulkanmod = false; }
                }
                "chunk_gen" => f.mod_chunk_gen = on,
                "chunky" => f.mod_chunky = on,
                "nvidium" => {
                    f.mod_nvidium = on;
                    if on { f.mod_vulkanmod = false; }
                }
                "vulkanmod" => {
                    f.mod_vulkanmod = on;
                    if on {
                        f.mod_fps_base = false;
                        f.mod_iris = false;
                        f.mod_nvidium = false;
                    }
                }
                "iris" => {
                    f.mod_iris = on;
                    if on { f.mod_vulkanmod = false; }
                }
                "zoom" => f.mod_zoom = on,
                "motion_blur" => f.mod_motion_blur = on,
                "smcraft_hud" => f.mod_smcraft_hud = on,
                _ => {}
            }),
            Msg::GuideSection(s) => self.with_form(|f| f.guide_section = if f.guide_section == s { 0 } else { s }),
            Msg::PrefGuiScale(v) => self.with_form(|f| f.pref_gui_scale = v.min(4)),
            Msg::PrefFov(v) => self.with_form(|f| f.pref_fov = v.clamp(70, 110)),
            Msg::PrefGamma(v) => self.with_form(|f| f.pref_gamma = v.clamp(0.0, 1.0)),
            Msg::PrefVsync(v) => self.with_form(|f| f.pref_vsync = v),
            Msg::PrefParticles(v) => self.with_form(|f| f.pref_particles = v.min(2)),
            Msg::PrefAo(v) => self.with_form(|f| f.pref_ao = v),
            Msg::PrefBob(v) => self.with_form(|f| f.pref_bob = v),
            Msg::AddTab(t) => {
                self.add_tab = t;
                if t == AddTab::Packs {
                    return self.packs.start(engine).map(Msg::Packs);
                }
            }
            Msg::Packs(m) => {
                if matches!(m, dialogs::PMsg::Install(_, _)) && self.add_or_edit_busy() {
                    self.note = Some(Err("Wait for the active install/import to finish first".into()));
                    return Task::none();
                }
                let is_err = matches!(&m, dialogs::PMsg::Installed(Err(_)));
                let g = self.add_group();
                let (t, out) = self.packs.update(engine, &g, m);
                if is_err {
                    self.modal_hidden = false;
                    self.add_tab = AddTab::Packs;
                }
                if let dialogs::POut::Installed(id) = out {
                    self.after_add(engine, id, "Modpack installed");
                }
                return t.map(Msg::Packs);
            }
            Msg::Imp(m) => {
                if matches!(m, dialogs::IMsg::Go) && self.add_or_edit_busy() {
                    self.note = Some(Err("Wait for the active install/import to finish first".into()));
                    return Task::none();
                }
                let is_err = matches!(&m, dialogs::IMsg::Done(Err(_)));
                let g = self.add_group();
                let (t, out) = self.imp.update(engine, &g, m);
                if is_err {
                    self.modal_hidden = false;
                    self.add_tab = AddTab::Import;
                }
                if let Some(id) = out {
                    self.after_add(engine, id, "Imported");
                }
                return t.map(Msg::Imp);
            }
            Msg::FileDropped(p) => {
                if matches!(self.mode, Mode::New(_)) {
                    self.add_tab = AddTab::Import;
                    self.imp.dropped(p);
                }
            }
            Msg::OpenScan => {
                if self.found.as_ref().is_some_and(|f| f.is_busy()) {
                    self.found_hidden = false;
                    return Task::none();
                }
                let (st, t) = dialogs::FoundState::open(engine);
                self.found = Some(st);
                self.found_hidden = false;
                return t.map(Msg::Found);
            }
            Msg::Found(m) => {
                if let Some(f) = &mut self.found {
                    let (t, out) = f.update(engine, m);
                    match out {
                        dialogs::FOut::Close => {
                            if f.is_busy() {
                                self.found_hidden = true;
                            } else {
                                self.found = None;
                                self.found_hidden = false;
                            }
                        }
                        dialogs::FOut::Reload(msg) => {
                            self.refresh(engine);
                            self.note = Some(Ok(msg));
                            self.found_hidden = false;
                        }
                        dialogs::FOut::ReloadDone(msg) => {
                            self.refresh(engine);
                            self.note = Some(Ok(msg));
                            self.found = None;
                            self.found_hidden = false;
                        }
                        dialogs::FOut::None => {
                            if f.has_error() {
                                self.found_hidden = false;
                            }
                        }
                    }
                    return t.map(Msg::Found);
                }
            }
            Msg::Notes(v) => self.with_form(|f| f.notes = v),
            Msg::Snaps(v) => {
                self.with_form(|f| f.snaps = v);
            }
            Msg::Mc(v) => {
                let mut loader = String::new();
                let creating = matches!(self.mode, Mode::New(_));
                self.with_form(|f| {
                    if creating && (f.name.trim().is_empty() || Some(&f.name) == f.mc.as_ref()) {
                        f.name = v.clone();
                    }
                    f.mc = Some(v.clone());
                    f.lv = None;
                    f.loader_versions.clear();
                    loader = f.loader.clone();
                });
                return Self::fetch_loader_versions(&loader, &Some(v));
            }
            Msg::Loader(v) => {
                let mut mc = None;
                self.with_form(|f| {
                    f.loader = v.clone();
                    f.lv = None;
                    f.loader_versions.clear();
                    mc = f.mc.clone();
                });
                return Self::fetch_loader_versions(&v, &mc);
            }
            Msg::LoaderVersions(r) => match r {
                Ok(list) => self.with_form(|f| {
                    if f.lv.as_ref().is_none_or(|cur| !list.contains(cur)) {
                        f.lv = list.first().cloned();
                    }
                    f.loader_versions = list;
                }),
                Err(e) => self.note = Some(Err(format!("Could not load loader versions: {e}"))),
            },
            Msg::Lv(v) => self.with_form(|f| f.lv = Some(v)),
            Msg::Save => return self.save(engine),
            Msg::Saved(r) => {
                match r {
                    Ok(inst) => {
                        self.refresh(engine);
                        self.selected = Some(inst.id.clone());
                        self.confirm = false;
                        self.modal_hidden = false;
                        self.mode = Mode::View;
                        self.note = Some(Ok(format!("Saved {}", inst.name)));
                    }
                    Err(e) => {
                        self.modal_hidden = false;
                        self.with_form(|f| f.busy = false);
                        self.note = Some(Err(e));
                    }
                }
            }
            Msg::Search(q) => self.search = q,
            Msg::Filter(g) => self.filter = g,
            Msg::ToggleView => self.grid = !self.grid,
            Msg::ToggleConsole => self.console = !self.console,
            Msg::OpenConsole(id) => {
                if self.list.iter().any(|i| i.id == id) {
                    if self.selected.as_deref() != Some(id.as_str()) {
                        self.confirm = false;
                        self.server_port = Some(smcraft_core::server::config(engine.paths(), &id).port);
                        self.bisect = smcraft_core::bisect::load(engine.paths(), &id);
                    }
                    self.selected = Some(id);
                }
                self.console = true;
            }
            Msg::VFilter(v) => self.with_form(|f| f.vfilter = v),
            Msg::VKind(k) => self.with_form(|f| f.vkind = Some(k)),
            Msg::Go(_) => {}
            Msg::BisectStart => {
                if self.bisect_busy { return Task::none(); }
                let Some(id) = self.selected.clone() else { return Task::none() };
                if engine.is_running(&id) {
                    self.note = Some(Err("Stop the instance before bisecting mods.".into()));
                    return Task::none();
                }
                self.bisect_busy = true;
                let paths = engine.paths().clone();
                let id_ret = id.clone();
                return Task::perform(
                    async move {
                        let r = tokio::task::spawn_blocking(move || smcraft_core::bisect::start(&paths, &id).map(Some).map_err(ops::err))
                            .await
                            .unwrap_or_else(|e| Err(ops::err(e)));
                        (id_ret, r)
                    },
                    |(id, r)| Msg::BisectUpdated(id, r),
                );
            }
            Msg::DetailTabMsg(t) => {
                self.detail_tab = t;
                if t == DetailTab::Options {
                    if let Some(id) = &self.selected {
                        let txt = std::fs::read_to_string(engine.paths().game_dir(id).join("options.txt")).unwrap_or_default();
                        self.options_cache = smcraft_core::booster::parse_options_structured(&txt);
                        self.options_dirty = false;
                    }
                }
            }
            Msg::OptQuery(q) => self.opt_query = q,
            Msg::OptCat(c) => self.opt_cat = c,
            Msg::OptSet(k, v) => {
                if let Some(opt) = self.options_cache.iter_mut().find(|o| o.key == k) {
                    opt.value = v;
                    self.options_dirty = true;
                }
            }
            Msg::OptSave => {
                let Some(id) = self.selected.clone() else { return Task::none() };
                if engine.is_running(&id) {
                    self.note = Some(Err("Stop the game before editing options.txt".into()));
                    return Task::none();
                }
                let _ = smcraft_core::booster::create_snapshot(engine.paths(), &id, "Before options.txt edit");
                self.snapshots = smcraft_core::booster::list_snapshots(engine.paths(), &id);
                let opt_path = engine.paths().game_dir(&id).join("options.txt");
                let old = std::fs::read_to_string(&opt_path).unwrap_or_default();
                let pairs: Vec<(String, String)> = self.options_cache.iter().map(|o| (o.key.clone(), o.value.clone())).collect();
                let patched = smcraft_core::booster::patch_options(&old, &pairs);
                match std::fs::write(&opt_path, patched) {
                    Ok(()) => {
                        self.options_dirty = false;
                        self.note = Some(Ok("Saved options.txt (snapshot backup created).".into()));
                    }
                    Err(e) => self.note = Some(Err(ops::err(e))),
                }
            }
            Msg::CreateSnapshot => {
                let Some(id) = self.selected.clone() else { return Task::none() };
                match smcraft_core::booster::create_snapshot(engine.paths(), &id, "Manual snapshot") {
                    Ok(info) => {
                        self.snapshots = smcraft_core::booster::list_snapshots(engine.paths(), &id);
                        self.note = Some(Ok(format!("Created snapshot ({} config files).", info.files)));
                    }
                    Err(e) => self.note = Some(Err(ops::err(e))),
                }
            }
            Msg::RestoreSnapshot(snap_id) => {
                let Some(id) = self.selected.clone() else { return Task::none() };
                if engine.is_running(&id) {
                    self.note = Some(Err("Stop the game before restoring a snapshot.".into()));
                    return Task::none();
                }
                match smcraft_core::booster::restore_snapshot(engine.paths(), &id, &snap_id) {
                    Ok(n) => {
                        let txt = std::fs::read_to_string(engine.paths().game_dir(&id).join("options.txt")).unwrap_or_default();
                        self.options_cache = smcraft_core::booster::parse_options_structured(&txt);
                        self.options_dirty = false;
                        self.note = Some(Ok(format!("Restored {n} file(s) from snapshot.")));
                    }
                    Err(e) => self.note = Some(Err(ops::err(e))),
                }
            }
            Msg::ToggleOverride(which, on) => {
                let Some(id) = self.selected.clone() else { return Task::none() };
                if let Ok(mut inst) = engine.store.get_instance(&id) {
                    let s = engine.store.load_settings();
                    match which {
                        "ram" => {
                            inst.override_global_ram = on;
                            if !on {
                                inst.min_ram_mb = s.default_min_ram_mb;
                                inst.max_ram_mb = s.default_max_ram_mb;
                            }
                        }
                        "java" => {
                            inst.override_global_java = on;
                            if !on { inst.java_path = None; }
                        }
                        "gc" => {
                            inst.override_global_gc = on;
                            if !on { inst.jvm_args.clear(); }
                        }
                        "hooks" => {
                            inst.override_global_hooks = on;
                            if !on {
                                inst.pre_launch.clear();
                                inst.post_exit.clear();
                            }
                        }
                        _ => {}
                    }
                    if engine.store.save_instance(&inst).is_ok() {
                        self.list = sorted(engine.store.list_instances());
                    }
                }
            }
            Msg::ResetOverride(which) => {
                let Some(id) = self.selected.clone() else { return Task::none() };
                if let Ok(mut inst) = engine.store.get_instance(&id) {
                    let s = engine.store.load_settings();
                    match which {
                        "ram" => {
                            inst.override_global_ram = false;
                            inst.min_ram_mb = s.default_min_ram_mb;
                            inst.max_ram_mb = s.default_max_ram_mb;
                        }
                        "java" => {
                            inst.override_global_java = false;
                            inst.java_path = None;
                        }
                        "gc" => {
                            inst.override_global_gc = false;
                            inst.jvm_args.clear();
                        }
                        "hooks" => {
                            inst.override_global_hooks = false;
                            inst.pre_launch.clear();
                            inst.post_exit.clear();
                        }
                        _ => {}
                    }
                    if engine.store.save_instance(&inst).is_ok() {
                        self.list = sorted(engine.store.list_instances());
                        self.note = Some(Ok("Reset override to global default.".into()));
                    }
                }
            }
            Msg::UploadLatestLog => {
                let Some(id) = self.selected.clone() else { return Task::none() };
                let paths = engine.paths().clone();
                return Task::perform(
                    async move {
                        let logs = smcraft_core::logs::list_logs(&paths, &id);
                        let latest = logs.first().ok_or_else(|| "No log file found".to_string())?;
                        let content = smcraft_core::logs::read_log(&paths, &id, &latest.kind, &latest.name).map_err(ops::err)?;
                        smcraft_core::logs::upload_mclogs(&content).await.map_err(ops::err)
                    },
                    Msg::LogUploaded,
                );
            }
            Msg::LogUploaded(res) => {
                match res {
                    Ok(url) => {
                        self.note = Some(Ok(format!("Uploaded log: {url} (copied)")));
                        return iced::clipboard::write(url);
                    }
                    Err(e) => self.note = Some(Err(e)),
                }
            }
            Msg::BisectStep(outcome) => {
                if self.bisect_busy { return Task::none(); }
                let Some(id) = self.selected.clone() else { return Task::none() };
                if engine.is_running(&id) {
                    self.note = Some(Err("Stop the instance before stepping mod bisect.".into()));
                    return Task::none();
                }
                self.bisect_busy = true;
                let paths = engine.paths().clone();
                let id_ret = id.clone();
                return Task::perform(
                    async move {
                        let r = tokio::task::spawn_blocking(move || smcraft_core::bisect::step(&paths, &id, outcome).map(Some).map_err(ops::err))
                            .await
                            .unwrap_or_else(|e| Err(ops::err(e)));
                        (id_ret, r)
                    },
                    |(id, r)| Msg::BisectUpdated(id, r),
                );
            }
            Msg::BisectRestore => {
                if self.bisect_busy { return Task::none(); }
                let Some(id) = self.selected.clone() else { return Task::none() };
                if engine.is_running(&id) {
                    self.note = Some(Err("Stop the instance before restoring mods.".into()));
                    return Task::none();
                }
                self.bisect_busy = true;
                let paths = engine.paths().clone();
                let id_ret = id.clone();
                return Task::perform(
                    async move {
                        let r = tokio::task::spawn_blocking(move || smcraft_core::bisect::restore_all(&paths, &id).map(|()| None).map_err(ops::err))
                            .await
                            .unwrap_or_else(|e| Err(ops::err(e)));
                        (id_ret, r)
                    },
                    |(id, r)| Msg::BisectUpdated(id, r),
                );
            }
            Msg::BisectUpdated(id, res) => {
                self.bisect_busy = false;
                let matches_sel = self.selected.as_deref() == Some(id.as_str());
                match res {
                    Ok(Some(st)) => {
                        if let Some(culprit) = &st.culprit {
                            self.note = Some(Ok(format!("Mod Bisect isolated culprit: {culprit} (all mods restored)")));
                            if matches_sel { self.bisect = None; }
                        } else if st.active {
                            self.note = Some(Ok(format!("Bisect Round {}: {} disabled. Launch and test, then pick Works / Broken.", st.round, st.disabled_half.len())));
                            if matches_sel { self.bisect = Some(st); }
                        } else if matches_sel {
                            self.bisect = None;
                        }
                    }
                    Ok(None) => {
                        if matches_sel { self.bisect = None; }
                        self.note = Some(Ok("Restored all bisected mods.".into()));
                    }
                    Err(e) => self.note = Some(Err(e)),
                }
            }
            Msg::AskDelete => self.confirm = true,
            Msg::ConfirmDelete => {
                self.confirm = false;
                if let Some(id) = self.selected.clone() {
                    match ops::delete_instance(engine, &id) {
                        Ok(()) => {
                            self.note = Some(Ok("Instance deleted".into()));
                            self.refresh(engine);
                        }
                        Err(e) => self.note = Some(Err(e)),
                    }
                }
                self.mode = Mode::View;
            }
        }
        Task::none()
    }

    fn add_group(&self) -> String {
        match &self.mode {
            Mode::New(f) => f.group.trim().to_string(),
            _ => String::new(),
        }
    }

    fn after_add(&mut self, engine: &Arc<Engine>, id: String, what: &str) {
        self.refresh(engine);
        self.selected = Some(id);
        self.confirm = false;
        self.modal_hidden = false;
        self.mode = Mode::View;
        self.note = Some(Ok(what.to_string()));
    }

    fn with_form(&mut self, f: impl FnOnce(&mut Form)) {
        match &mut self.mode {
            Mode::New(form) | Mode::Edit(form) => f(form),
            _ => {}
        }
    }

    fn save(&mut self, engine: &Arc<Engine>) -> Task<Msg> {
        let (form, creating) = match &self.mode {
            Mode::New(f) => (f.clone(), true),
            Mode::Edit(f) => (f.clone(), false),
            _ => return Task::none(),
        };
        if form.busy || self.add_or_edit_busy() {
            return Task::none();
        }
        let name = form.name.trim().to_string();
        if name.is_empty() {
            self.note = Some(Err("Give the instance a name".into()));
            return Task::none();
        }
        let num = |s: &str, what: &str| s.trim().parse::<u32>().map_err(|_| format!("{what} must be a whole number"));
        let min = match num(&form.min_ram, "Min RAM") {
            Ok(v) => v,
            Err(e) => {
                self.note = Some(Err(e));
                return Task::none();
            }
        };
        let max = match num(&form.max_ram, "Max RAM") {
            Ok(v) => v,
            Err(e) => {
                self.note = Some(Err(e));
                return Task::none();
            }
        };
        if min < 256 || max < min {
            self.note = Some(Err("RAM must be at least 256 MB and Max must be >= Min".into()));
            return Task::none();
        }
        let (w, h) = if creating {
            (0, 0)
        } else {
            match (num(&form.width, "Width"), num(&form.height, "Height")) {
                (Ok(c), Ok(d)) => (c, d),
                (Err(e), _) | (_, Err(e)) => {
                    self.note = Some(Err(e));
                    return Task::none();
                }
            }
        };
        self.note = None;
        self.with_form(|f| f.busy = true);
        let eng = engine.clone();
        if creating {
            let Some(mc) = form.mc.clone() else {
                self.with_form(|f| f.busy = false);
                self.note = Some(Err("Pick a Minecraft version".into()));
                return Task::none();
            };
            let (group, loader, lv) = (form.group.trim().to_string(), form.loader.clone(), form.lv.clone().unwrap_or_default());
            let mut slugs: Vec<&'static str> = Vec::new();
            if form.mod_vulkanmod {
                slugs.push("vulkanmod");
                slugs.push("lithium");
                slugs.push("ferrite-core");
            } else {
                if form.mod_fps_base {
                    slugs.extend_from_slice(&[
                        "sodium", "sodium-extra", "lithium", "ferrite-core",
                        "modernfix", "immediatelyfast", "entityculling",
                        "moreculling", "better-block-entities", "dynamic-fps",
                    ]);
                }
                if form.mod_nvidium { slugs.push("nvidium"); }
                if form.mod_iris { slugs.push("iris"); }
            }
            if form.mod_chunk_gen {
                slugs.extend_from_slice(&["c2me-fabric", "noisium", "scalablelux"]);
            }
            if form.mod_chunky { slugs.push("chunky"); }
            if form.mod_zoom { slugs.push("zoomify"); }
            if form.mod_motion_blur { slugs.push("motionblur"); }
            let want_hud = form.mod_smcraft_hud;
            let prefs = smcraft_core::booster::StartingPrefs {
                gui_scale: form.pref_gui_scale,
                fov_deg: form.pref_fov.max(70),
                gamma: form.pref_gamma,
                vsync: form.pref_vsync,
                particles: form.pref_particles,
                smooth_lighting: form.pref_ao,
                view_bobbing: form.pref_bob,
                render_distance: form.render_distance,
                simulation_distance: form.simulation_distance,
            };
            let use_nvidia = form.nvidia;
            let jvm_gc = if form.gc_preset == "Generational ZGC" {
                "-XX:+UseZGC".to_string()
            } else {
                "-XX:+UseG1GC".to_string()
            };
            Task::perform(
                async move {
                    let mut inst = ops::create_instance(eng.clone(), name, mc, group, loader, lv).await?;
                    inst.min_ram_mb = min;
                    inst.max_ram_mb = max;
                    inst.use_nvidia_gpu = use_nvidia;
                    if inst.jvm_args.trim().is_empty() {
                        inst.jvm_args = jvm_gc;
                    }
                    eng.store.save_instance(&inst).map_err(ops::err)?;

                    // Write Starting Game Preferences into options.txt before first launch
                    let opt_path = eng.paths().game_dir(&inst.id).join("options.txt");
                    if let Some(parent) = opt_path.parent() {
                        std::fs::create_dir_all(parent).map_err(ops::err)?;
                    }
                    let old_opt = std::fs::read_to_string(&opt_path).unwrap_or_default();
                    let patched_opt = smcraft_core::booster::patch_starting_prefs(&old_opt, &prefs);
                    std::fs::write(&opt_path, patched_opt).map_err(ops::err)?;

                    if !slugs.is_empty() && inst.loader != "vanilla" {
                        let sink = crate::sink();
                        if let Err(e) = smcraft_core::modrinth::install_mod_slugs(eng.paths(), &inst, &slugs, &*sink).await {
                            return Err(format!("Instance created, but mod installation failed: {}", ops::err(e)));
                        }
                    }
                    if want_hud && inst.loader == "fabric" && smcraft_core::clientmod::supports(&inst.mc_version) {
                        let sink = crate::sink();
                        smcraft_core::clientmod::install(eng.paths(), &inst, &*sink)
                            .await
                            .map_err(|e| format!("Instance created, but SM Craft Client HUD failed: {}", ops::err(e)))?;
                    }
                    Ok(inst)
                },
                Msg::Saved,
            )
        } else {
            let Some(id) = form.edit_id.clone() else {
                self.with_form(|f| f.busy = false);
                self.note = Some(Err("No instance selected".into()));
                return Task::none();
            };
            Task::perform(
                async move {
                    let mut inst = eng.store.get_instance(&id).map_err(ops::err)?;
                    inst.name = name;
                    inst.group = form.group.trim().to_string();
                    inst.min_ram_mb = min;
                    inst.max_ram_mb = max;
                    inst.jvm_args = form.jvm.clone();
                    inst.window_width = w;
                    inst.window_height = h;
                    inst.account_id = form.account_id.clone();
                    let jp = form.java_path.trim().to_string();
                    inst.java_path = if jp.is_empty() { None } else { Some(jp) };
                    inst.use_nvidia_gpu = form.nvidia;
                    inst.notes = form.notes.clone();
                    let target_mc = form.mc.clone().unwrap_or_else(|| inst.mc_version.clone());
                    let mc_changed = target_mc != inst.mc_version;
                    let lv = form.lv.clone().unwrap_or_default();
                    let loader_changed = form.loader != inst.loader || (form.loader != "vanilla" && !lv.is_empty() && lv != inst.loader_version);
                    if (mc_changed || loader_changed) && eng.is_running(&id) {
                        eng.store.save_instance(&inst).map_err(ops::err)?;
                        return Err("Settings saved, but stop the game before changing its Minecraft version or mod loader".into());
                    }
                    if mc_changed {
                        let new_loader = form.loader.clone();
                        let new_lv = if new_loader == "vanilla" {
                            String::new()
                        } else if !lv.is_empty() {
                            lv
                        } else {
                            smcraft_core::loaders::latest_loader_version(&new_loader, &target_mc).await.map_err(ops::err)?
                        };
                        if matches!(new_loader.as_str(), "fabric" | "quilt" | "forge" | "neoforge") {
                            let sink = crate::sink();
                            if let Ok(plan) = smcraft_core::modrinth::plan_version_migration(&eng.store, &id, &target_mc, &new_loader).await {
                                if !plan.compatible.is_empty() || !plan.incompatible.is_empty() {
                                    smcraft_core::modrinth::apply_version_migration(eng.paths(), &id, &plan, &*sink)
                                        .await
                                        .map_err(ops::err)?;
                                }
                            }
                        }
                        inst.mc_version = target_mc;
                        inst.loader = new_loader;
                        inst.loader_version = new_lv;
                        eng.store.save_instance(&inst).map_err(ops::err)?;
                        Ok(inst)
                    } else {
                        eng.store.save_instance(&inst).map_err(ops::err)?;
                        if loader_changed {
                            ops::change_loader(eng, id, form.loader.clone(), lv).await
                        } else {
                            Ok(inst)
                        }
                    }
                },
                Msg::Saved,
            )
        }
    }

    pub fn update_console_open(&mut self, id: String) {
        if self.list.iter().any(|i| i.id == id) {
            if self.selected.as_deref() != Some(id.as_str()) {
                self.confirm = false;
            }
            self.selected = Some(id);
        }
        self.console = true;
    }

    pub fn view<'a>(&'a self, engine: &'a Engine, run: &'a Run) -> Element<'a, Msg> {
        let q = self.search.to_lowercase();
        let idxs: Vec<usize> = self
            .list
            .iter()
            .enumerate()
            .filter(|(_, i)| (self.filter.is_none() || self.filter.as_deref() == Some(i.group.as_str())) && (q.is_empty() || i.name.to_lowercase().contains(&q)))
            .map(|(k, _)| k)
            .collect();

        let top: Element<'a, Msg> = responsive(move |size| self.top_bar(size.width >= 640.0)).height(Length::Shrink).into();

        // ---- group chips
        let mut names: Vec<String> = self.groups.clone();
        for i in &self.list {
            if !i.group.is_empty() && !names.contains(&i.group) {
                names.push(i.group.clone());
            }
        }
        let chip = |label: String, n: usize, on: bool, m: Msg| -> Element<'a, Msg> {
            button(row![text(label).size(12).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None), text(n.to_string()).size(10.5).wrapping(iced::widget::text::Wrapping::None)].spacing(6).align_y(iced::Center)).padding([5, 10]).style(theme::gchip(on)).on_press(m).into()
        };
        let mut chip_items: Vec<Element<'a, Msg>> = vec![chip("All".into(), self.list.len(), self.filter.is_none(), Msg::Filter(None))];
        for g in names {
            let n = self.list.iter().filter(|i| i.group == g).count();
            chip_items.push(chip(g.clone(), n, self.filter.as_deref() == Some(g.as_str()), Msg::Filter(Some(g))));
        }
        let chips = iced::widget::Row::with_children(chip_items).spacing(6).wrap().vertical_spacing(6.0);

        // ---- grid / list
        let body: Element<'a, Msg> = if idxs.is_empty() {
            container(column![text(if self.list.is_empty() { "No instances yet" } else { "Nothing matches" }).size(15).font(theme::bold()), text(if self.list.is_empty() { "Press New instance to make one." } else { "Try a different search or group." }).size(13).color(theme::MUTED)].spacing(6).align_x(iced::Center))
                .center_x(Fill)
                .padding(32)
                .into()
        } else if self.grid {
            responsive(move |size| {
                // repeat(auto-fill, minmax(240px, 1fr)), gap 10
                let cols = (((size.width + 10.0) / 250.0).floor() as usize).max(1);
                let mut g = column![].spacing(10);
                for chunk in idxs.chunks(cols) {
                    let mut r = row![].spacing(10);
                    for k in chunk {
                        r = r.push(self.card(engine, run, &self.list[*k]));
                    }
                    for _ in chunk.len()..cols {
                        r = r.push(Space::new().width(Fill));
                    }
                    g = g.push(r);
                }
                scrollable(container(g).padding(iced::Padding { right: 4.0, ..Default::default() })).width(Fill).height(Fill).into()
            })
            .into()
        } else {
            let mut l = column![].spacing(6);
            for k in &idxs {
                l = l.push(self.list_row(engine, run, &self.list[*k]));
            }
            scrollable(container(l).padding(iced::Padding { right: 4.0, ..Default::default() })).width(Fill).height(Fill).into()
        };

        let mut center = column![top, chips, container(body).height(Fill)].spacing(10).width(Fill).height(Fill);
        if self.console {
            if let Some(i) = self.current() {
                center = center.push(self.console_view(run, i));
            }
        }
        let center = container(center).padding(iced::Padding { top: 0.0, right: 10.0, bottom: 0.0, left: 0.0 }).width(Fill).height(Fill);

        let panel = self.side_panel(engine, run);
        let base: Element<Msg> = row![center, container(Space::new()).width(1).height(Fill).style(theme::vline), panel].into();

        // ---- modal
        let modal: Option<Element<Msg>> = if self.modal_hidden {
            None
        } else {
            match &self.mode {
                Mode::New(f) => Some(match self.add_tab {
                    AddTab::Custom => self.form_modal(f, true),
                    _ => self.add_shell(f, run),
                }),
                Mode::Edit(f) => Some(self.form_modal(f, false)),
                Mode::View => None,
            }
        };
        let modal = if !self.found_hidden {
            if let Some(f) = &self.found { Some(f.view().map(Msg::Found)) } else { modal }
        } else {
            modal
        };
        match modal {
            None => base,
            Some(m) => Stack::new().push(base).push(opaque(container(m).width(Fill).height(Fill).center_x(Fill).center_y(Fill).style(theme::scrim))).into(),
        }
    }

    fn top_bar<'a>(&'a self, wide: bool) -> Element<'a, Msg> {
        let title = self.filter.clone().unwrap_or_else(|| "Instances".into());
        let heading = row![
            text(title).size(18).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None),
            container(text(format!("{}", self.list.len())).size(11).font(theme::bold()).color(theme::MUTED))
                .padding([2, 8])
                .style(theme::chip),
        ]
        .spacing(8)
        .align_y(iced::Center);
        let ic = |n: &'static str, c: Color| -> Element<'a, Msg> { icons::icon(n, 14.0, c).into() };
        let view_switch = row![
            button(row![ic("grid", if self.grid { theme::on_accent() } else { theme::MUTED }), text("Grid").size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)].spacing(5).align_y(iced::Center)).padding([8, 11]).style(theme::view_btn(self.grid, true)).on_press(Msg::SetGrid(true)),
            button(row![ic("file", if !self.grid { theme::on_accent() } else { theme::MUTED }), text("List").size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)].spacing(5).align_y(iced::Center)).padding([8, 11]).style(theme::view_btn(!self.grid, false)).on_press(Msg::SetGrid(false)),
        ];
        let search = text_input("Search instances…", &self.search).style(theme::search_input).padding([8, 11]).on_input(Msg::Search).width(Fill);
        let scan_btn = button(row![ic("refresh", theme::BONE), text("Scan").size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)].spacing(5).align_y(iced::Center)).padding([8, 12]).style(theme::plain_btn).on_press(Msg::OpenScan);
        let new_btn = button(row![ic("plus", theme::on_accent()), text("New instance").size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)].spacing(5).align_y(iced::Center)).padding([8, 13]).style(theme::btn_primary).on_press(Msg::New);
        if wide {
            row![heading, search, view_switch, scan_btn, new_btn]
                .align_y(iced::Center)
                .spacing(8)
                .width(Fill)
                .into()
        } else {
            column![
                row![heading, Space::new().width(Fill), view_switch, scan_btn, new_btn].spacing(6).align_y(iced::Center),
                search,
            ]
            .spacing(8)
            .into()
        }
    }

    fn ico<'a>(&'a self, i: &'a Instance, size: f32) -> Element<'a, Msg> {
        container(text(initials(&i.name)).size(13).font(theme::bold()).color(Color::WHITE)).width(size).height(size).center_x(size).center_y(size).style(theme::ico(theme::css_color(&i.icon))).into()
    }

    fn is_active(engine: &Engine, run: &Run, id: &str) -> bool {
        engine.is_running(id) || matches!(run.states.get(id).map(|s| s.state.as_str()), Some("preparing" | "downloading" | "launching" | "running"))
    }

    fn card<'a>(&'a self, engine: &'a Engine, run: &'a Run, i: &'a Instance) -> Element<'a, Msg> {
        let on = self.selected.as_deref() == Some(i.id.as_str());
        let act = Self::is_active(engine, run, &i.id);
        let (sc, dims) = pixscene::scene(&i.id, 280, 72, 3);
        let tag: Element<Msg> = if i.group.is_empty() {
            Space::new().into()
        } else {
            container(text(&i.group).size(10.5).font(theme::bold()).color(Color::WHITE)).padding([2, 8]).style(theme::group_tag).into()
        };
        let art = Stack::new()
            .push(pixscene::cover_rounded(sc, dims, true, iced::border::Radius { top_left: 13.0, top_right: 13.0, bottom_right: 0.0, bottom_left: 0.0 }))
            .push(container(tag).width(Fill).height(Fill).padding(8).align_x(iced::alignment::Horizontal::Right).align_y(iced::alignment::Vertical::Top))
            .push(container(self.ico(i, 34.0)).width(Fill).height(Fill).padding(iced::Padding { left: 10.0, bottom: 8.0, ..Default::default() }).align_y(iced::alignment::Vertical::Bottom));
        let content = row![
            column![
                text(truncate_label(&i.name, 26)).size(13.5).font(theme::bold()),
                text(format!("{} · {}", i.mc_version, loader_name(i))).size(11.5).color(theme::MUTED),
            ]
            .spacing(2)
            .width(Fill)
        ]
        .padding(iced::Padding { top: 12.0, right: 12.0, bottom: 10.0, left: 12.0 });
        let line = || container(Space::new()).width(Fill).height(1).style(theme::vline);
        let foot = row![text(if act { "running".to_string() } else { play_text(i.play_time_secs) }).size(11.5).color(if act { theme::OK } else { theme::MUTED }).width(Fill), Space::new().width(70).height(28)]
            .align_y(iced::Center)
            .padding(iced::Padding { top: 9.0, right: 12.0, bottom: 12.0, left: 12.0 });
        let visual = container(column![container(art).height(82), line(), content, Space::new().height(Fill), line(), foot]).width(Fill).height(184).clip(true).style(theme::panel);
        let click = button(Space::new().width(Fill).height(184)).width(Fill).height(184).padding(0).style(theme::card_border(on)).on_press(Msg::Select(i.id.clone()));
        let play = container(if act {
            button(row![ic_s("stop", Color::WHITE), text("Stop").size(12.5).font(theme::bold())].spacing(5).align_y(iced::Center)).padding([5, 11]).style(theme::btn_danger).on_press(Msg::Stop(i.id.clone()))
        } else {
            button(row![ic_s("play", theme::on_accent()), text("Play").size(12.5).font(theme::bold())].spacing(5).align_y(iced::Center)).padding([5, 11]).style(theme::btn_primary).on_press(Msg::Play(i.id.clone()))
        })
        .width(Fill)
        .height(184)
        .padding(iced::Padding { right: 12.0, bottom: 12.0, ..Default::default() })
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Bottom);
        let mut st = Stack::new().push(visual).push(click).push(play);
        if act {
            st = st.push(container(container(Space::new()).width(9).height(9).style(theme::run_dot)).width(Fill).height(Fill).padding(3).align_x(iced::alignment::Horizontal::Right).align_y(iced::alignment::Vertical::Top));
        }
        st.width(Fill).height(184).into()
    }

    fn list_row<'a>(&'a self, engine: &'a Engine, run: &'a Run, i: &'a Instance) -> Element<'a, Msg> {
        let on = self.selected.as_deref() == Some(i.id.as_str());
        let act = Self::is_active(engine, run, &i.id);
        let btn: Element<Msg> = if act {
            button(text("Stop").size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([5, 11]).style(theme::btn_danger).on_press(Msg::Stop(i.id.clone())).into()
        } else {
            button(row![ic_s("play", theme::on_accent()), text("Launch").size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)].spacing(5).align_y(iced::Center)).padding([5, 11]).style(theme::btn_primary).on_press(Msg::Play(i.id.clone())).into()
        };
        let mut r = row![self.ico(i, 34.0), column![text(&i.name).size(13.5).font(theme::bold()), text(format!("{} · {}", i.mc_version, loader_name(i))).size(11.5).color(theme::MUTED)].spacing(2).width(Fill)].spacing(10).align_y(iced::Center);
        if !i.group.is_empty() {
            r = r.push(container(text(&i.group).size(10.5).font(theme::bold()).color(theme::MUTED).wrapping(iced::widget::text::Wrapping::None)).padding([2, 8]).style(theme::chip));
        }
        r = r.push(text(play_text(i.play_time_secs)).size(11.5).color(theme::MUTED).wrapping(iced::widget::text::Wrapping::None)).push(btn);
        button(r.padding([9, 12]))
            .padding(0)
            .width(Fill)
            .style(move |_, s| {
                let a = theme::accent();
                let hov = matches!(s, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(if on {
                        Color { a: 0.16, ..a }.into()
                    } else if hov {
                        theme::glass_level(2, 0.94).into()
                    } else {
                        theme::glass_level(1, 0.90).into()
                    }),
                    text_color: theme::BONE,
                    border: iced::Border { color: if on { a } else if hov { Color { a: 0.35, ..a } } else { Color::TRANSPARENT }, width: 1.0, radius: 10.0.into() },
                    ..Default::default()
                }
            })
            .on_press(Msg::Select(i.id.clone()))
            .into()
    }

    /// Console.tsx: Info / Warn / Error pills, search, Follow, Copy, Clear, close.
    fn console_view<'a>(&'a self, run: &'a Run, i: &'a Instance) -> Element<'a, Msg> {
        static NONE: Vec<crate::LogEntry> = Vec::new();
        let all = run.logs.get(&i.id).unwrap_or(&NONE);
        let q = self.cquery.to_lowercase();
        let lines: Vec<&crate::LogEntry> = all
            .iter()
            .filter(|l| {
                let lv = match l.level.as_str() { "warn" => 1, "error" => 2, _ => 0 };
                self.cshow[lv] && (q.is_empty() || l.text.to_lowercase().contains(&q))
            })
            .collect();
        let pill = |label: &'static str, kind: &'static str, k: usize| -> Element<'a, Msg> {
            button(text(label).size(11.5).font(theme::bold())).padding([4, 11]).style(theme::pill(kind, self.cshow[k])).on_press(Msg::ConsoleLevel(k)).into()
        };
        let state = run.states.get(&i.id);
        let head = container(
            iced::widget::Row::with_children(vec![
                ic_s("terminal", theme::MUTED),
                text("Console").size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None).into(),
                pill("Info", "info", 0),
                pill("Warn", "warn", 1),
                pill("Error", "error", 2),
                text_input("Search log…", &self.cquery).style(theme::search_input).padding([4, 9]).size(12).on_input(Msg::ConsoleQuery).width(140).into(),
                button(text("Follow").size(11.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([4, 11]).style(theme::pill("info", self.follow)).on_press(Msg::Follow).into(),
                button(text("Copy").size(12).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([4, 10]).style(theme::ghost_btn).on_press(Msg::CopyLog(i.id.clone())).into(),
                button(text("Clear").size(12).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([4, 10]).style(theme::ghost_btn).on_press(Msg::ClearLog(i.id.clone())).into(),
                button(ic_s("x", theme::MUTED)).padding([4, 8]).style(theme::ghost_btn).on_press(Msg::ToggleConsole).into(),
            ])
            .spacing(6)
            .align_y(iced::Center)
            .wrap()
            .vertical_spacing(5.0),
        )
        .padding([7, 10])
        .width(Fill)
        .style(theme::console_head);
        let mut col = column![head];
        if let Some(s) = state.filter(|s| matches!(s.state.as_str(), "crashed" | "error") && !s.detail.is_empty()) {
            col = col.push(container(text(&s.detail).size(12)).padding([7, 10]).width(Fill).style(theme::diag_bad));
        }
        let mut ls = column![].spacing(0);
        if lines.is_empty() {
            ls = ls.push(text("No log output yet.").size(11.5).color(theme::MUTED));
        }
        for l in lines.iter().rev().take(1500).rev() {
            let c = match l.level.as_str() { "warn" => theme::WARN, "error" => theme::DANGER, _ => theme::BONE };
            ls = ls.push(text(&l.text).size(11.5).font(iced::Font::MONOSPACE).color(c));
        }
        let sc = scrollable(container(ls).padding([8, 10]).width(Fill)).width(Fill).height(Fill);
        col = col.push(if self.follow { sc.anchor_bottom() } else { sc });
        container(col).width(Fill).height(220).clip(true).style(theme::console_box).into()
    }

    /// DetailsPanel.tsx
    fn side_panel<'a>(&'a self, engine: &'a Engine, run: &'a Run) -> Element<'a, Msg> {
        let Some(i) = self.current() else {
            return container(column![text("No instance selected").size(15).font(theme::bold()), text("Select an instance to see details, or create a new one.").size(12.5).color(theme::MUTED)].spacing(6).align_x(iced::Center))
                .padding(16)
                .width(320)
                .height(Fill)
                .center_y(Fill)
                .style(theme::panel)
                .into();
        };
        let act = Self::is_active(engine, run, &i.id);
        let state = run.states.get(&i.id);
        let busy = state.is_some_and(|s| matches!(s.state.as_str(), "preparing" | "downloading" | "launching"));
        let account = engine.store.load_accounts();
        let acc = i
            .account_id
            .as_ref()
            .or(account.active.as_ref())
            .and_then(|id| account.accounts.iter().find(|a| &a.id == id))
            .map(|a| a.username.clone())
            .unwrap_or_else(|| "none".into());
        let (sc, dims) = pixscene::scene(&i.id, 320, 70, 2);
        let art = container(pixscene::cover_rounded(sc, dims, true, 10.0.into())).width(Fill).height(76);
        let head = row![
            self.ico(i, 34.0),
            column![
                text("SELECTED INSTANCE").size(10.5).font(theme::bold()).color(theme::CYAN),
                text(&i.name).size(15).font(theme::bold()),
                text(format!("{} · Minecraft {}", loader_name(i), i.mc_version)).size(11.5).color(theme::MUTED),
            ]
            .spacing(2)
            .width(Fill),
        ]
        .spacing(10)
        .align_y(iced::Center);

        let launch: Element<Msg> = if act {
            button(container(row![ic_s("stop", Color::WHITE), text(if busy { "Cancel" } else { "Stop" }).size(13.5).font(theme::bold())].spacing(6).align_y(iced::Center)).center_x(Fill)).width(Fill).padding([11, 0]).style(theme::btn_danger).on_press(Msg::Stop(i.id.clone())).into()
        } else {
            button(container(row![ic_s("play", theme::on_accent()), text("Launch").size(13.5).font(theme::bold())].spacing(6).align_y(iced::Center)).center_x(Fill)).width(Fill).padding([11, 0]).style(theme::btn_primary).on_press(Msg::Play(i.id.clone())).into()
        };
        let mut col = column![art, head, launch].spacing(11);
        if let Some(p) = run.progress.as_ref().filter(|_| busy) {
            let frac = if p.total > 0 { p.current as f32 / p.total as f32 } else { 0.0 };
            col = col.push(container(column![text(format!("{}  {}", p.task, p.stage)).size(12), progress_bar(0.0..=1.0, frac).girth(4)].spacing(6)).padding([8, 10]).width(Fill).style(theme::box2));
        } else if let Some(s) = state.filter(|s| !s.detail.is_empty() && !matches!(s.state.as_str(), "running")) {
            col = col.push(container(text(&s.detail).size(12)).padding([8, 10]).width(Fill).style(theme::box2));
        }
        let tab_btn = |lbl: &'static str, t: DetailTab| {
            let on = self.detail_tab == t;
            button(text(lbl).size(11.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None))
                .padding([5, 9])
                .style(theme::gchip(on))
                .on_press(Msg::DetailTabMsg(t))
        };
        let ext_btn = |lbl: &'static str, g: GoTo| {
            button(text(lbl).size(11.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None))
                .padding([5, 9])
                .style(theme::gchip(false))
                .on_press(Msg::Go(g))
        };
        col = col.push(
            iced::widget::Row::with_children(vec![
                tab_btn("Overview", DetailTab::Overview).into(),
                ext_btn("Mods", GoTo::Mods).into(),
                ext_btn("Worlds", GoTo::Worlds).into(),
                tab_btn("Options", DetailTab::Options).into(),
                tab_btn("Logs", DetailTab::LogsBisect).into(),
                tab_btn("Settings", DetailTab::Settings).into(),
            ])
            .spacing(5)
            .wrap()
            .vertical_spacing(5.0),
        );

        let mgr = |ic: &'static str, label: &'static str, m: Msg| -> Element<'a, Msg> {
            button(container(row![ic_s(ic, theme::BONE), text(label).size(12.5).font(theme::bold())].spacing(6).align_y(iced::Center)).center_x(Fill)).width(Fill).padding([8, 8]).style(theme::plain_btn).on_press(m).into()
        };
        let sect = |t: &'static str| -> Element<'a, Msg> { text(t).size(10.5).font(theme::bold()).color(theme::DIM).into() };
        let line = || container(Space::new()).width(Fill).height(1).style(theme::vline);
        let kv = |k: &'static str, v: String| row![text(k).size(12).color(theme::MUTED), Space::new().width(Fill), text(v).size(12).font(iced::Font::MONOSPACE)];

        match self.detail_tab {
            DetailTab::Overview => {
                col = col.push(
                    container(
                        column![
                            kv("Playtime", play_text(i.play_time_secs)),
                            kv("Launches", i.launch_count.to_string()),
                            kv("Account", acc),
                            kv("RAM", format!("{}-{} MB", i.min_ram_mb, i.max_ram_mb)),
                        ]
                        .spacing(5),
                    )
                    .padding([9, 11])
                    .width(Fill)
                    .style(theme::box2),
                );
                if let Some(s) = state.filter(|s| matches!(s.state.as_str(), "stopped" | "crashed") && !s.detail.is_empty()) {
                    let crashed = s.state == "crashed";
                    let mut sc = column![
                        text(if crashed { "LAST SESSION CRASHED" } else { "LAST SESSION SUMMARY" })
                            .size(10.5)
                            .font(theme::bold())
                            .color(if crashed { theme::DANGER } else { theme::CYAN }),
                        text(&s.detail).size(12).color(theme::BONE),
                        text(format!("RAM: {}-{} MB · GPU: {}", i.min_ram_mb, i.max_ram_mb, if i.use_nvidia_gpu { "Discrete" } else { "Auto" })).size(11).color(theme::MUTED),
                    ]
                    .spacing(5);
                    if crashed {
                        sc = sc.push(
                            row![
                                button(text("Upload mclogs").size(11.5).font(theme::bold())).padding([6, 10]).style(theme::plain_btn).on_press(Msg::UploadLatestLog),
                                button(text("Bisect Mods").size(11.5).font(theme::bold())).padding([6, 10]).style(theme::btn_danger).on_press_maybe((!act && !self.bisect_busy).then_some(Msg::BisectStart)),
                            ]
                            .spacing(6),
                        );
                    }
                    col = col.push(container(sc).padding([9, 11]).width(Fill).style(if crashed { theme::diag_bad } else { theme::box2 }));
                }
                col = col.push(row![mgr("edit", "Edit", Msg::Edit), mgr("folder", "Folder", Msg::OpenFolder(i.id.clone(), "game"))].spacing(6));

                // 1-Click Safe Snapshot & Rollback
                let mut snap_col = column![
                    row![
                        sect("SNAPSHOTS"),
                        Space::new().width(Fill),
                        button(text("+ Snapshot").size(11).font(theme::bold())).padding([4, 9]).style(theme::plain_btn).on_press(Msg::CreateSnapshot),
                    ]
                    .align_y(iced::Center),
                ]
                .spacing(6);
                if let Some(latest) = self.snapshots.first() {
                    snap_col = snap_col.push(
                        row![
                            column![text(&latest.label).size(12).font(theme::bold()), text(format!("{} config file(s)", latest.files)).size(11).color(theme::MUTED)].spacing(2).width(Fill),
                            button(text("Restore").size(11.5).font(theme::bold())).padding([5, 10]).style(theme::sec_btn).on_press_maybe((!act).then_some(Msg::RestoreSnapshot(latest.id.clone()))),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    );
                } else {
                    snap_col = snap_col.push(text("No snapshots yet. Auto-saved before FPS Booster or options edits.").size(11).color(theme::MUTED));
                }
                col = col.push(container(snap_col).padding([9, 11]).width(Fill).style(theme::box2));
            }
            DetailTab::Options => {
                if act {
                    col = col.push(container(text("Stop the game before editing options.txt").size(12).color(theme::WARN)).padding([9, 11]).width(Fill).style(theme::diag_info));
                }
                let cats = ["All", "Video & Display", "Quality & Particles", "Audio", "Controls & Camera"];
                col = col.push(text_input("Search options.txt…", &self.opt_query).style(theme::search_input).padding([7, 10]).on_input(Msg::OptQuery));
                col = col.push(
                    iced::widget::Row::with_children(
                        cats.iter().map(|&c| button(text(c).size(10.5).font(theme::bold())).padding([4, 8]).style(theme::gchip(self.opt_cat == c)).on_press(Msg::OptCat(c.to_string())).into()).collect::<Vec<_>>(),
                    )
                    .spacing(4)
                    .wrap()
                    .vertical_spacing(4.0),
                );
                let q = self.opt_query.trim().to_ascii_lowercase();
                let mut olist = column![].spacing(5);
                let mut shown = 0usize;
                for opt in &self.options_cache {
                    if self.opt_cat != "All" && opt.category != self.opt_cat {
                        continue;
                    }
                    if !q.is_empty() && !opt.key.to_ascii_lowercase().contains(&q) {
                        continue;
                    }
                    shown += 1;
                    let k = opt.key.clone();
                    let ctrl: Element<Msg> = match opt.kind {
                        smcraft_core::booster::OptionKind::Bool => {
                            let on = opt.value == "true";
                            button(text(if on { "ON" } else { "OFF" }).size(11).font(theme::bold())).padding([4, 10]).style(theme::gchip(on)).on_press_maybe((!act).then(|| Msg::OptSet(k, if on { "false" } else { "true" }.into()))).into()
                        }
                        _ => {
                            if act {
                                text(&opt.value).size(11.5).color(theme::MUTED).into()
                            } else {
                                text_input("", &opt.value).style(theme::input).padding([4, 7]).size(11.5).width(90).on_input(move |v| Msg::OptSet(k.clone(), v)).into()
                            }
                        }
                    };
                    olist = olist.push(row![text(&opt.key).size(11.5).width(Fill), ctrl].spacing(6).align_y(iced::Center));
                    if shown >= 40 {
                        break;
                    }
                }
                if shown == 0 {
                    olist = olist.push(text("No options found (launch once to generate options.txt).").size(11.5).color(theme::MUTED));
                }
                col = col.push(container(scrollable(olist).height(220)).padding(8).width(Fill).style(theme::box2));
                col = col.push(
                    button(container(text(if self.options_dirty { "Save options.txt *" } else { "Save options.txt" }).size(12.5).font(theme::bold())).center_x(Fill))
                        .width(Fill)
                        .padding([8, 0])
                        .style(if self.options_dirty { theme::btn_primary } else { theme::plain_btn })
                        .on_press_maybe((!act && !self.options_cache.is_empty()).then_some(Msg::OptSave)),
                );
            }
            DetailTab::LogsBisect => {
                col = col.push(row![mgr("terminal", "Console", Msg::ToggleConsole), mgr("file", "Logs", Msg::Go(GoTo::Logs))].spacing(6));
                col = col.push(mgr("refresh", "Upload Latest Log to mclogs", Msg::UploadLatestLog));
                if let Some(b) = &self.bisect {
                    if b.active {
                        let b_idle = !self.bisect_busy;
                        col = col.push(
                            container(
                                column![
                                    text(format!("MOD BISECT · ROUND {}", b.round)).size(10.5).font(theme::bold()).color(theme::CYAN),
                                    text(format!("{} suspects · {} disabled", b.suspects.len(), b.disabled_half.len())).size(11.5).color(theme::MUTED),
                                    row![
                                        button(container(text("Works").size(12).font(theme::bold())).center_x(Fill)).width(Fill).padding([6, 0]).style(theme::btn_primary).on_press_maybe(b_idle.then_some(Msg::BisectStep(smcraft_core::bisect::Outcome::Works))),
                                        button(container(text("Broken").size(12).font(theme::bold())).center_x(Fill)).width(Fill).padding([6, 0]).style(theme::btn_danger).on_press_maybe(b_idle.then_some(Msg::BisectStep(smcraft_core::bisect::Outcome::Broken))),
                                    ]
                                    .spacing(6),
                                    row![
                                        button(container(text("Unsure").size(12).font(theme::bold())).center_x(Fill)).width(Fill).padding([6, 0]).style(theme::plain_btn).on_press_maybe(b_idle.then_some(Msg::BisectStep(smcraft_core::bisect::Outcome::Unsure))),
                                        button(container(text("Restore All").size(12).font(theme::bold())).center_x(Fill)).width(Fill).padding([6, 0]).style(theme::plain_btn).on_press_maybe(b_idle.then_some(Msg::BisectRestore)),
                                    ]
                                    .spacing(6),
                                ]
                                .spacing(6),
                            )
                            .padding([9, 11])
                            .width(Fill)
                            .style(theme::box2),
                        );
                    }
                } else if !act && !self.bisect_busy {
                    col = col.push(mgr("bolt", "Bisect Crashing Mods", Msg::BisectStart));
                }
            }
            DetailTab::Settings => {
                let ovr_row = |label: &'static str, key: &'static str, on: bool| {
                    row![
                        checkbox(on).label(format!("Override Global {label}")).on_toggle(move |v| Msg::ToggleOverride(key, v)).width(Fill),
                        button(text("Reset").size(11)).padding([4, 8]).style(theme::ghost_btn).on_press(Msg::ResetOverride(key)),
                    ]
                    .spacing(6)
                    .align_y(iced::Center)
                };
                col = col.push(
                    container(
                        column![
                            sect("OVERRIDE GLOBAL"),
                            ovr_row("Java Runtime", "java", i.override_global_java),
                            ovr_row("RAM (Min/Max)", "ram", i.override_global_ram),
                            ovr_row("GC Preset", "gc", i.override_global_gc),
                            ovr_row("Launch Hooks", "hooks", i.override_global_hooks),
                        ]
                        .spacing(6),
                    )
                    .padding([9, 11])
                    .width(Fill)
                    .style(theme::box2),
                );
                col = col.push(mgr("edit", "Edit Full Instance Settings", Msg::Edit));
                if self.confirm {
                    col = col.push(
                        container(
                            column![
                                text(format!("Delete \"{}\"?", i.name)).size(13).font(theme::bold()),
                                text("This removes its worlds, mods and settings. It cannot be undone.").size(12).color(theme::MUTED),
                                row![
                                    button(container(text("Delete").size(13).font(theme::bold())).center_x(Fill)).width(Fill).padding([8, 0]).style(theme::btn_danger).on_press(Msg::ConfirmDelete),
                                    button(container(text("Cancel").size(13).font(theme::bold())).center_x(Fill)).width(Fill).padding([8, 0]).style(theme::plain_btn).on_press(Msg::CancelDelete),
                                ]
                                .spacing(6),
                            ]
                            .spacing(8),
                        )
                        .padding(10)
                        .width(Fill)
                        .style(theme::confirm_box),
                    );
                } else {
                    col = col.push(button(container(row![ic_s("trash", Color::WHITE), text("Delete").size(13).font(theme::bold())].spacing(6).align_y(iced::Center)).center_x(Fill)).width(Fill).padding([9, 0]).style(theme::btn_danger).on_press(Msg::AskDelete));
                }
            }
        }
        // SERVER HOSTING
        col = col.push(line());
        let port = self.server_port.unwrap_or(25565);
        let supported = i.loader != "quilt";
        col = col.push(sect("SERVER HOSTING"));
        col = col.push(
            container(
                column![
                    row![
                        text("Ready to host").size(12.5).font(theme::bold()).width(Fill),
                        container(text(if supported { "READY" } else { "N/A" }).size(10.5).font(theme::bold()).color(theme::MUTED)).padding([2, 8]).style(theme::srv_badge(false)),
                    ]
                    .align_y(iced::Center),
                    text(format!("Port {port}")).size(11.5).color(theme::MUTED),
                    button(container(text("Open Server Manager").size(12.5).font(theme::bold())).center_x(Fill)).width(Fill).padding([7, 0]).style(theme::plain_btn).on_press(Msg::Go(GoTo::Servers)),
                ]
                .spacing(7),
            )
            .padding([10, 12])
            .width(Fill)
            .style(theme::box2),
        );
        container(theme::glass_frame_fill(scrollable(container(col).padding(iced::Padding { right: 12.0, ..Default::default() })), 16, 14.0)).width(320).height(Fill).into()
    }

    /// "Add instance" with the Modpacks / Import file tabs.
    fn add_shell<'a>(&'a self, f: &'a Form, run: &'a crate::Run) -> Element<'a, Msg> {
        let busy_add = self.add_or_edit_busy();
        let tab = |label: &'a str, t: AddTab| button(text(label).size(13).wrapping(iced::widget::text::Wrapping::None)).padding([7, 14]).style(theme::row_btn(self.add_tab == t)).on_press(Msg::AddTab(t));
        let mut gopts: Vec<String> = vec!["No group".into()];
        gopts.extend(self.groups.iter().cloned());
        let gsel = if f.group.is_empty() { "No group".to_string() } else { f.group.clone() };
        let group = pick_list(gopts, Some(gsel), |g| Msg::Group(if g == "No group" { String::new() } else { g })).padding(6).text_size(12).width(180).style(theme::pick);
        let body: Element<Msg> = match self.add_tab {
            AddTab::Packs => self.packs.view(run).map(Msg::Packs),
            _ => self.imp.view().map(Msg::Imp),
        };
        let head = row![text("Add instance").size(18).font(theme::bold()), Space::new().width(Fill), button(icons::icon("x", 14.0, theme::MUTED)).padding(8).style(theme::pill_btn).on_press(Msg::Cancel)].align_y(iced::Center);
        let foot = row![text("Install into group").size(12).color(theme::MUTED), group, Space::new().width(Fill), button(if busy_add { "Hide" } else { "Close" }).style(theme::pill_btn).padding([8, 18]).on_press(Msg::Cancel)].spacing(10).align_y(iced::Center);
        container(column![head, row![tab("Custom", AddTab::Custom), tab("Modpacks", AddTab::Packs), tab("Import file", AddTab::Import)].spacing(6), container(body).height(Fill), foot].spacing(14))
            .padding(22)
            .width(Fill)
            .height(Fill)
            .max_width(780)
            .max_height(560)
            .style(theme::panel)
            .into()
    }

    fn form_modal<'a>(&'a self, f: &'a Form, creating: bool) -> Element<'a, Msg> {
        let field = |label: &'a str, w: Element<'a, Msg>| column![text(label).size(11).font(theme::bold()).color(theme::MUTED), w].spacing(5);
        let input = |ph: &'a str, v: &'a str, m: fn(String) -> Msg| -> Element<'a, Msg> { text_input(ph, v).style(theme::input).padding(10).on_input(m).into() };
        let name_input: Element<'a, Msg> = text_input("My instance", &f.name).style(theme::input).padding(10).on_input(Msg::Name).on_submit(Msg::Save).into();

        // pinned header
        let head = container(
            row![
                column![
                    text(if creating { "Add instance" } else { "Edit instance" }).size(17).font(theme::bold()),
                    if !creating {
                        text(format!("Minecraft {}", f.mc.clone().unwrap_or_default())).size(11.5).color(theme::MUTED)
                    } else {
                        text("Pick a version, loader, and memory settings").size(11.5).color(theme::MUTED)
                    },
                ]
                .spacing(2)
                .width(Fill),
                button(icons::icon("x", 14.0, theme::MUTED))
                    .padding(8)
                    .style(theme::pill_btn)
                    .on_press(Msg::Cancel),
            ]
            .align_y(iced::Center),
        )
        .padding([14, 20])
        .width(Fill)
        .style(theme::console_head);

        let mut col = column![].spacing(14);
        if let Some(Err(err_msg)) = &self.note {
            col = col.push(
                container(text(err_msg).size(12.5).color(theme::BONE))
                    .padding([9, 12])
                    .width(Fill)
                    .style(theme::diag_bad),
            );
        }
        if creating {
            let tab = |label: &'a str, on: bool, m: Option<Msg>| {
                button(text(label).size(13).wrapping(iced::widget::text::Wrapping::None)).padding([7, 14]).style(theme::row_btn(on)).on_press_maybe(m)
            };
            col = col.push(row![
                tab("Custom", true, None),
                tab("Modpacks", false, Some(Msg::AddTab(AddTab::Packs))),
                tab("Import file", false, Some(Msg::AddTab(AddTab::Import))),
            ].spacing(6));
        }

        if creating && f.step == 2 {
            // Step 2: Hardware-Adaptive Customizer
            col = col.push(
                container(
                    row![
                        column![
                            row![
                                text("DETECTED HARDWARE").size(10.5).font(theme::bold()).color(theme::CYAN),
                                container(text("Recommended for your PC").size(10).font(theme::bold()).color(theme::CYAN)).padding([2, 7]).style(theme::chip_accent),
                            ]
                            .spacing(8)
                            .align_y(iced::Center),
                            text(&f.hw_summary).size(12.5).color(theme::BONE),
                            text(&f.rec_note).size(11).color(theme::MUTED),
                        ]
                        .spacing(3)
                        .width(Fill),
                        button(text("Reset Recommended").size(11.5).font(theme::bold())).padding([6, 11]).style(theme::plain_btn).on_press(Msg::ResetRec),
                    ]
                    .spacing(12)
                    .align_y(iced::Center),
                )
                .padding([10, 14])
                .width(Fill)
                .style(theme::diag_info),
            );

            let opt_row = |checked: bool, title: &'a str, what: &'a str, impact: &'a str, msg: Msg| -> Element<'a, Msg> {
                let on_toggle = move |_| msg.clone();
                container(
                    column![
                        checkbox(checked).label(title).on_toggle(on_toggle),
                        text(format!("What it does: {what}")).size(11).color(theme::MUTED),
                        text(format!("Before -> After: {impact}")).size(11).color(theme::CYAN),
                    ]
                    .spacing(3),
                )
                .padding([7, 10])
                .width(Fill)
                .style(theme::box2)
                .into()
            };

            let sec_hdr = |num: u8, title: &'a str, open: bool| {
                button(
                    row![
                        text(format!("{num}. {title}")).size(12.5).font(theme::bold()).width(Fill),
                        text(if open { "Hide" } else { "Expand" }).size(11).color(theme::CYAN),
                    ]
                    .align_y(iced::Center),
                )
                .padding([8, 12])
                .width(Fill)
                .style(theme::plain_btn)
                .on_press(Msg::GuideSection(num))
            };

            if f.loader != "vanilla" {
                let mut s1 = column![sec_hdr(1, "Core FPS Engine", f.guide_section == 1)].spacing(6);
                if f.guide_section == 1 {
                    s1 = s1.push(opt_row(
                        f.mod_fps_base,
                        "Universal FPS Base (Sodium/Embeddium, Lithium, FerriteCore, ImmediatelyFast, EntityCulling, BetterBlockEntities, Dynamic FPS)",
                        "Rewrites chunk rendering, game physics, memory allocation, and hidden-entity culling.",
                        "Vanilla frame pacing & high RAM -> 2-4x higher FPS and up to 40% lower RAM.",
                        Msg::ModToggle("fps_base", !f.mod_fps_base),
                    ));
                }
                col = col.push(container(s1).padding([6, 10]).width(Fill).style(theme::tile));

                let mut s2 = column![sec_hdr(2, "Terrain & Chunk Gen", f.guide_section == 2)].spacing(6);
                if f.guide_section == 2 {
                    s2 = s2.push(opt_row(
                        f.mod_chunk_gen,
                        "C2ME + Noisium + ScalableLux",
                        "Parallelizes chunk generation, worldgen noise math, and skylight/blocklight updates across CPU threads.",
                        "Sprint/elytra stutter during new chunk loads -> smooth 1% lows while traveling.",
                        Msg::ModToggle("chunk_gen", !f.mod_chunk_gen),
                    ));
                    s2 = s2.push(opt_row(
                        f.mod_chunky,
                        "Chunky (Pre-Terrain Generation)",
                        "Lets you pre-generate chunks around spawn before exploring.",
                        "Live terrain gen spikes -> zero new-chunk CPU load in pre-generated areas.",
                        Msg::ModToggle("chunky", !f.mod_chunky),
                    ));
                }
                col = col.push(container(s2).padding([6, 10]).width(Fill).style(theme::tile));

                let mut s3 = column![sec_hdr(3, "GPU-Specific", f.guide_section == 3)].spacing(6);
                if f.guide_section == 3 {
                    s3 = s3.push(opt_row(
                        f.mod_nvidium,
                        "Nvidium (NVIDIA RTX — shaders off)",
                        "Uses NVIDIA mesh shaders to cache millions of distant chunks in VRAM.",
                        "Standard 16-chunk view -> 32+ chunk horizon at high FPS (auto-disabled if Iris shaders are on).",
                        Msg::ModToggle("nvidium", !f.mod_nvidium),
                    ));
                    s3 = s3.push(opt_row(
                        f.mod_vulkanmod,
                        "VulkanMod (Alternative Vulkan Renderer)",
                        "Replaces OpenGL with a Vulkan rendering backend (disables Sodium/Iris/Nvidium).",
                        "OpenGL driver overhead on AMD/Intel/Linux -> lower CPU draw-call overhead.",
                        Msg::ModToggle("vulkanmod", !f.mod_vulkanmod),
                    ));
                }
                col = col.push(container(s3).padding([6, 10]).width(Fill).style(theme::tile));

                let mut s4 = column![sec_hdr(4, "Visuals & HUD", f.guide_section == 4)].spacing(6);
                if f.guide_section == 4 {
                    s4 = s4.push(opt_row(f.mod_iris, "Iris Shaders", "Adds shader pack support compatible with Sodium.", "Vanilla lighting -> custom shaders on demand.", Msg::ModToggle("iris", !f.mod_iris)));
                    s4 = s4.push(opt_row(f.mod_zoom, "Zoomify", "Smooth keybound zoom without needing a spyglass.", "Fixed FOV -> instant smooth zoom.", Msg::ModToggle("zoom", !f.mod_zoom)));
                    s4 = s4.push(opt_row(f.mod_motion_blur, "Motion Blur", "Subtle camera motion blur.", "Sharp frames -> cinematic camera motion.", Msg::ModToggle("motion_blur", !f.mod_motion_blur)));
                    if f.loader == "fabric" {
                        s4 = s4.push(opt_row(f.mod_smcraft_hud, "SM Craft Client HUD", "Obsidian Glass in-game menu, HUD widgets, custom title/pause screens & 1%-Low Optimizer.", "Plain vanilla menus -> unified SM Craft in-game experience.", Msg::ModToggle("smcraft_hud", !f.mod_smcraft_hud)));
                    }
                }
                col = col.push(container(s4).padding([6, 10]).width(Fill).style(theme::tile));
            } else {
                col = col.push(
                    container(text("Vanilla loader selected — switch to Fabric/Quilt/Forge/NeoForge in Step 1 to add optimization mods.").size(12).color(theme::MUTED))
                        .padding([10, 14])
                        .width(Fill)
                        .style(theme::tile),
                );
            }

            let rd = f.render_distance;
            let sd = f.simulation_distance;
            let mut s5 = column![sec_hdr(5, "Starting Game Preferences (options.txt)", f.guide_section == 5)].spacing(8);
            if f.guide_section == 5 {
                let gui_lbl = if f.pref_gui_scale == 0 { "Auto".into() } else { format!("{}x", f.pref_gui_scale) };
                let part_lbl = match f.pref_particles { 0 => "All", 1 => "Decreased", _ => "Minimal" };
                let gamma_lbl = if f.pref_gamma <= 0.1 { "Moody" } else if f.pref_gamma <= 0.6 { "Balanced" } else { "Bright" };
                s5 = s5.push(row![text(format!("Render Distance: {rd} chunks")).size(12).width(200), slider(4..=32, rd, Msg::RenderDist).width(Fill)].spacing(10).align_y(iced::Center));
                s5 = s5.push(row![text(format!("Simulation Distance: {sd} chunks")).size(12).width(200), slider(4..=24, sd, Msg::SimDist).width(Fill)].spacing(10).align_y(iced::Center));
                s5 = s5.push(row![text(format!("FOV: {}°", f.pref_fov)).size(12).width(200), slider(70..=110, f.pref_fov, Msg::PrefFov).width(Fill)].spacing(10).align_y(iced::Center));
                s5 = s5.push(row![
                    button(text(format!("GUI Scale: {gui_lbl}")).size(11.5)).padding([6, 10]).style(theme::plain_btn).on_press(Msg::PrefGuiScale((f.pref_gui_scale + 1) % 5)),
                    button(text(format!("Brightness: {gamma_lbl}")).size(11.5)).padding([6, 10]).style(theme::plain_btn).on_press(Msg::PrefGamma(if f.pref_gamma > 0.8 { 0.0 } else if f.pref_gamma < 0.2 { 0.5 } else { 1.0 })),
                    button(text(format!("Particles: {part_lbl}")).size(11.5)).padding([6, 10]).style(theme::plain_btn).on_press(Msg::PrefParticles((f.pref_particles + 1) % 3)),
                ].spacing(8).wrap());
                s5 = s5.push(row![
                    checkbox(f.pref_vsync).label("VSync").on_toggle(Msg::PrefVsync),
                    checkbox(f.pref_ao).label("Smooth Lighting").on_toggle(Msg::PrefAo),
                    checkbox(f.pref_bob).label("View Bobbing").on_toggle(Msg::PrefBob),
                ].spacing(14));
            }
            col = col.push(container(s5).padding([6, 10]).width(Fill).style(theme::tile));

            let mut s6 = column![sec_hdr(6, "Memory & Java", f.guide_section == 6)].spacing(8);
            if f.guide_section == 6 {
                s6 = s6.push(row![
                    field("MIN RAM (MB)", input("1024", &f.min_ram, Msg::MinRam)).width(Fill),
                    field("MAX RAM (MB)", input("4096", &f.max_ram, Msg::MaxRam)).width(Fill),
                    field("GC PRESET", pick_list(vec!["Generational ZGC".to_string(), "G1GC".to_string()], Some(f.gc_preset.clone()), Msg::GcPreset).width(Fill).padding(9).style(theme::pick).into()).width(Fill),
                ].spacing(12));
            }
            col = col.push(container(s6).padding([6, 10]).width(Fill).style(theme::tile));
        } else {
        // name + group
        let mut gopts: Vec<String> = vec!["No group".into()];
        gopts.extend(self.groups.iter().cloned());
        if !f.group.is_empty() && !gopts.contains(&f.group) {
            gopts.push(f.group.clone());
        }
        let gsel = if f.group.is_empty() { "No group".to_string() } else { f.group.clone() };
        let group = pick_list(gopts, Some(gsel), |g| Msg::Group(if g == "No group" { String::new() } else { g })).width(Fill).padding(10).style(theme::pick);
        col = col.push(row![field("NAME", name_input).width(Fill), field("GROUP", group.into()).width(230)].spacing(14));

        // loader chips + wrapped loader version dropdown
        let lchips = iced::widget::Row::with_children(
            LOADERS
                .iter()
                .map(|l| {
                    let on = f.loader == *l;
                    button(text(cap(l)).size(12.5).wrapping(iced::widget::text::Wrapping::None))
                        .padding([7, 13])
                        .style(theme::gchip(on))
                        .on_press_maybe((!f.busy).then(|| Msg::Loader((*l).to_string())))
                        .into()
                })
                .collect::<Vec<_>>(),
        )
        .spacing(6)
        .wrap()
        .vertical_spacing(6.0);
        let mut loader_block = column![text("MOD LOADER").size(11).font(theme::bold()).color(theme::MUTED), lchips].spacing(6);
        if f.loader != "vanilla" {
            let lv_ctrl: Element<Msg> = if f.loader_versions.is_empty() {
                text("Loading loader versions…").size(12).color(theme::MUTED).into()
            } else {
                row![
                    text(format!("{} version", cap(&f.loader))).size(12).color(theme::MUTED),
                    pick_list(f.loader_versions.clone(), f.lv.clone(), Msg::Lv).width(220).padding(8).style(theme::pick),
                ]
                .spacing(10)
                .align_y(iced::Center)
                .into()
            };
            loader_block = loader_block.push(lv_ctrl);
        }
        col = col.push(loader_block);

        if creating {
            if f.loader == "fabric" || f.loader == "quilt" {
                col = col.push(
                    container(
                        column![
                            checkbox(f.fps).label("Add the FPS boost pack (recommended)").on_toggle(Msg::Fps),
                            text("Installs Sodium, Sodium Extra, Lithium, FerriteCore, ModernFix, ImmediatelyFast, Entity Culling, More Culling, BetterBlockEntities, and Dynamic FPS where available.").size(11.5).color(theme::MUTED),
                        ]
                        .spacing(4),
                    )
                    .padding([10, 12])
                    .width(Fill)
                    .style(theme::tile),
                );
            } else if f.loader == "forge" || f.loader == "neoforge" {
                col = col.push(
                    container(
                        text("First launch downloads and runs the official installer (1–3 minutes, once). FPS Booster & Mods support Embeddium and Radium equivalents automatically.").size(11.5).color(theme::MUTED),
                    )
                    .padding([10, 12])
                    .width(Fill)
                    .style(theme::tile),
                );
            }
            // version kind chips + filter + full scrollable list
            let cur = f.vkind.unwrap_or(Kind::Release);
            let kchip = |label: &'a str, k: Kind| button(text(label).size(12).wrapping(iced::widget::text::Wrapping::None)).padding([6, 13]).style(theme::gchip(cur == k)).on_press(Msg::VKind(k));
            col = col.push(
                iced::widget::Row::with_children(vec![
                    kchip("Releases", Kind::Release).into(),
                    kchip("Snapshots", Kind::Snapshot).into(),
                    kchip("Betas", Kind::Beta).into(),
                    kchip("Alphas", Kind::Alpha).into(),
                    text_input("Filter versions…", &f.vfilter).style(theme::search_input).padding(7).on_input(Msg::VFilter).width(220).into(),
                ])
                .spacing(6)
                .align_y(iced::Center)
                .wrap()
                .vertical_spacing(6.0),
            );
            let rows = self.version_rows(f);
            let mut list = column![].spacing(2);
            if self.versions_loading || self.versions.is_empty() {
                list = list.push(text("Loading versions…").size(13).color(theme::MUTED));
            } else if rows.is_empty() {
                list = list.push(text("No matching versions.").size(12.5).color(theme::MUTED));
            }
            for v in rows {
                let on = f.mc.as_deref() == Some(v.id.as_str());
                list = list.push(
                    button(row![text(&v.id).size(13).font(theme::bold()).width(Fill), text(cap(match v.kind.as_str() { "release" => "release", "snapshot" => "snapshot", "old_beta" => "beta", _ => "alpha" })).size(11.5).color(theme::MUTED).width(90), text(v.release_time.get(..10).unwrap_or("")).size(11.5).color(theme::DIM)].spacing(10))
                        .width(Fill)
                        .padding([7, 12])
                        .style(theme::row_btn(on))
                        .on_press(Msg::Mc(v.id.clone())),
                );
            }
            col = col.push(container(scrollable(list).height(200)).padding(6).width(Fill).style(theme::tile));
        } else {
            // Account override
            let mut acc_opts: Vec<String> = vec!["Default account".into()];
            acc_opts.extend(self.accounts.iter().map(|(_, u)| u.clone()));
            let acc_sel = f
                .account_id
                .as_ref()
                .and_then(|id| self.accounts.iter().find(|(aid, _)| aid == id).map(|(_, u)| u.clone()))
                .unwrap_or_else(|| "Default account".into());
            let acc_pick = pick_list(acc_opts, Some(acc_sel), Msg::Account).width(Fill).padding(9).style(theme::pick);

            // Minecraft version switcher
            let mc_opts: Vec<String> = if self.versions.is_empty() {
                f.mc.clone().into_iter().collect()
            } else {
                let mut opts: Vec<String> = self.versions.iter().filter(|v| v.kind == "release").map(|v| v.id.clone()).collect();
                if let Some(cur) = &f.mc {
                    if !opts.contains(cur) {
                        opts.insert(0, cur.clone());
                    }
                }
                opts
            };
            let mc_pick = pick_list(mc_opts, f.mc.clone(), Msg::Mc).width(Fill).padding(9).style(theme::pick);

            col = col.push(row![field("MINECRAFT VERSION", mc_pick.into()).width(Fill), field("ACCOUNT", acc_pick.into()).width(Fill)].spacing(14));
            col = col.push(row![field("MIN RAM (MB)", input("1024", &f.min_ram, Msg::MinRam)).width(Fill), field("MAX RAM (MB)", input("4096", &f.max_ram, Msg::MaxRam)).width(Fill)].spacing(14));

            // Custom Java executable override
            let java_row = row![
                text_input("Auto (recommended Java for version)", &f.java_path).style(theme::input).padding(9).on_input(Msg::JavaPath).width(Fill),
                button(text("Browse…").size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None))
                    .padding([9, 12])
                    .style(theme::plain_btn)
                    .on_press_maybe((!f.busy).then_some(Msg::BrowseJava)),
                button(text("Auto").size(12.5).wrapping(iced::widget::text::Wrapping::None))
                    .padding([9, 12])
                    .style(theme::ghost_btn)
                    .on_press_maybe((!f.busy && !f.java_path.is_empty()).then_some(Msg::ClearJava)),
            ]
            .spacing(8)
            .align_y(iced::Center);
            col = col.push(field("JAVA EXECUTABLE OVERRIDE", java_row.into()));
            col = col.push(field("EXTRA JVM ARGUMENTS", input("-XX:+UseG1GC", &f.jvm, Msg::Jvm)));
            col = col.push(row![field("WINDOW WIDTH (0 = default)", input("854", &f.width, Msg::Width)).width(Fill), field("WINDOW HEIGHT (0 = default)", input("480", &f.height, Msg::Height)).width(Fill)].spacing(14));
            col = col.push(checkbox(f.nvidia).label("Use the NVIDIA GPU (laptops with hybrid graphics)").on_toggle(Msg::Nvidia));
            col = col.push(field("NOTES", input("Optional notes…", &f.notes, Msg::Notes)));
        }
        }

        // pinned footer
        let busy_any = f.busy || self.add_or_edit_busy();
        let primary_btn: Element<Msg> = if creating && f.step == 1 {
            button(text("Next: Customize ->").size(13.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None))
                .style(theme::btn_primary)
                .padding([9, 22])
                .on_press_maybe((!busy_any).then_some(Msg::NextStep))
                .into()
        } else {
            button(text(if f.busy { "Creating…" } else if creating { "Create instance" } else { "Save changes" }).size(13.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None))
                .style(theme::btn_primary)
                .padding([9, 22])
                .on_press_maybe((!busy_any).then_some(Msg::Save))
                .into()
        };
        let back_btn: Element<Msg> = if creating && f.step == 2 && !busy_any {
            button(text("<- Back").size(13).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None))
                .style(theme::plain_btn)
                .padding([9, 16])
                .on_press(Msg::PrevStep)
                .into()
        } else {
            Space::new().into()
        };
        let foot = container(
            row![
                back_btn,
                Space::new().width(Fill),
                button(text(if busy_any { "Hide" } else { "Cancel" }).size(13).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None))
                    .style(theme::plain_btn)
                    .padding([9, 18])
                    .on_press(Msg::Cancel),
                primary_btn,
            ]
            .spacing(10)
            .align_y(iced::Center),
        )
        .padding([12, 20])
        .width(Fill)
        .style(theme::console_head);

        container(column![head, container(scrollable(container(col).padding([14, 20]))).height(Fill), foot])
            .width(Fill)
            .height(Fill)
            .max_width(780)
            .max_height(600)
            .clip(true)
            .style(theme::panel)
            .into()
    }
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn initials(name: &str) -> String {
    let parts: Vec<&str> = name.split_whitespace().collect();
    match parts.len() {
        0 => "?".into(),
        1 => parts[0].chars().take(2).collect::<String>().to_uppercase(),
        _ => format!("{}{}", parts[0].chars().next().unwrap_or('?'), parts[1].chars().next().unwrap_or('?')).to_uppercase(),
    }
}

fn ic_s<'a>(n: &'static str, c: Color) -> Element<'a, Msg> {
    icons::icon(n, 14.0, c).into()
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn loader_name(i: &Instance) -> String {
    if i.loader == "vanilla" { "Vanilla".into() } else { cap(&i.loader) }
}

fn play_text(secs: u64) -> String {
    if secs == 0 {
        return "never played".into();
    }
    if secs < 60 {
        return "<1 min".into();
    }
    let m = secs / 60;
    if m < 60 { format!("{m} min") } else { format!("{} h {} min", m / 60, m % 60) }
}

fn sorted(mut v: Vec<Instance>) -> Vec<Instance> {
    v.sort_by(|a, b| a.group.to_lowercase().cmp(&b.group.to_lowercase()).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    v
}
