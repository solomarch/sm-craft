//! Instances page: list, details, new / edit form, delete.
use crate::ops::{self, Res};
use crate::{dialogs, icons, pixscene, theme, Run};
use iced::widget::{button, checkbox, column, container, opaque, pick_list, progress_bar, responsive, row, scrollable, text, text_input, Space, Stack};
use iced::{Color, Element, Fill, Length, Task};
use std::time::{Duration, Instant};
use solocraft_core::models::{Instance, VersionEntry};
use solocraft_core::Engine;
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
    Nvidia(bool),
    Fps(bool),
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
    nvidia: bool,
    fps: bool,
    notes: String,
    busy: bool,
}

enum Mode {
    View,
    New(Form),
    Edit(Form),
    #[allow(dead_code)]
    Delete,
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
    add_tab: AddTab,
    packs: dialogs::Packs,
    imp: dialogs::ImportTab,
    found: Option<dialogs::FoundState>,
    pub note: Option<Result<String, String>>,
}

impl State {
    pub fn new(engine: &Engine) -> Self {
        let list = sorted(engine.store.list_instances());
        State {
            selected: ops::default_instance_id(engine).or_else(|| list.first().map(|i| i.id.clone())),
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
            server_port: None,
            groups: engine.store.load_settings().groups,
            note: None,
        }
    }

    pub fn refresh(&mut self, engine: &Engine) {
        self.groups = engine.store.load_settings().groups;
        self.list = sorted(engine.store.list_instances());
        if self.selected.as_ref().is_none_or(|id| !self.list.iter().any(|i| &i.id == id)) {
            self.selected = self.list.first().map(|i| i.id.clone());
        }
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
                self.server_port = Some(solocraft_core::server::config(engine.paths(), &id).port);
                self.selected = Some(id.clone());
                self.mode = Mode::View;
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
                let s = engine.store.load_settings();
                self.mode = Mode::New(Form {
                    loader: "vanilla".into(),
                    fps: true,
                    min_ram: s.default_min_ram_mb.to_string(),
                    max_ram: s.default_max_ram_mb.to_string(),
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
                if let Some(i) = self.current().cloned() {
                    self.mode = Mode::Edit(Form {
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
                        nvidia: i.use_nvidia_gpu,
                        notes: i.notes.clone(),
                        ..Form::default()
                    });
                    self.note = None;
                    return Self::fetch_loader_versions(&i.loader, &Some(i.mc_version));
                }
            }
            Msg::Cancel => {
                self.mode = Mode::View;
            }
            Msg::Name(v) => self.with_form(|f| f.name = v),
            Msg::Group(v) => self.with_form(|f| f.group = v),
            Msg::MinRam(v) => self.with_form(|f| f.min_ram = v),
            Msg::MaxRam(v) => self.with_form(|f| f.max_ram = v),
            Msg::Jvm(v) => self.with_form(|f| f.jvm = v),
            Msg::Width(v) => self.with_form(|f| f.width = v),
            Msg::Height(v) => self.with_form(|f| f.height = v),
            Msg::Nvidia(v) => self.with_form(|f| f.nvidia = v),
            Msg::Fps(v) => self.with_form(|f| f.fps = v),
            Msg::AddTab(t) => {
                self.add_tab = t;
                if t == AddTab::Packs {
                    return self.packs.start(engine).map(Msg::Packs);
                }
            }
            Msg::Packs(m) => {
                let g = self.add_group();
                let (t, out) = self.packs.update(engine, &g, m);
                if let dialogs::POut::Installed(id) = out {
                    self.after_add(engine, id, "Modpack installed");
                }
                return t.map(Msg::Packs);
            }
            Msg::Imp(m) => {
                let g = self.add_group();
                let (t, out) = self.imp.update(engine, &g, m);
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
                let (st, t) = dialogs::FoundState::open(engine);
                self.found = Some(st);
                return t.map(Msg::Found);
            }
            Msg::Found(m) => {
                if let Some(f) = &mut self.found {
                    let (t, out) = f.update(engine, m);
                    match out {
                        dialogs::FOut::Close => self.found = None,
                        dialogs::FOut::Reload(msg) => {
                            self.refresh(engine);
                            self.note = Some(Ok(msg));
                            if matches!(t_is_none(&t), true) {
                                self.found = None;
                            }
                        }
                        dialogs::FOut::None => {}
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
                self.with_form(|f| {
                    if f.name.trim().is_empty() || Some(&f.name) == f.mc.as_ref() {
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
                let cur_mc = self.current().map(|i| i.mc_version.clone());
                let editing = matches!(self.mode, Mode::Edit(_));
                self.with_form(|f| {
                    f.loader = v.clone();
                    f.lv = None;
                    f.loader_versions.clear();
                    mc = if editing { cur_mc.clone() } else { f.mc.clone() };
                });
                return Self::fetch_loader_versions(&v, &mc);
            }
            Msg::LoaderVersions(r) => match r {
                Ok(list) => self.with_form(|f| {
                    if f.lv.is_none() || !list.contains(f.lv.as_ref().unwrap()) {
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
                        self.mode = Mode::View;
                        self.note = Some(Ok(format!("Saved {}", inst.name)));
                    }
                    Err(e) => {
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
                    self.selected = Some(id);
                }
                self.console = true;
            }
            Msg::VFilter(v) => self.with_form(|f| f.vfilter = v),
            Msg::VKind(k) => self.with_form(|f| f.vkind = Some(k)),
            Msg::Go(_) => {}
            Msg::AskDelete => self.confirm = true,
            Msg::ConfirmDelete => {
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
        if form.busy {
            return Task::none();
        }
        let name = form.name.trim().to_string();
        if name.is_empty() {
            self.note = Some(Err("Give the instance a name".into()));
            return Task::none();
        }
        let num = |s: &str, what: &str| s.trim().parse::<u32>().map_err(|_| format!("{what} must be a whole number"));
        let (min, max, w, h) = match (num(&form.min_ram, "Min RAM"), num(&form.max_ram, "Max RAM"), num(&form.width, "Width"), num(&form.height, "Height")) {
            (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
            (Err(e), _, _, _) | (_, Err(e), _, _) | (_, _, Err(e), _) | (_, _, _, Err(e)) => {
                // new-instance form has no window size fields: fall through with defaults below
                if creating && (e.starts_with("Width") || e.starts_with("Height")) {
                    (0, 0, 0, 0)
                } else {
                    self.note = Some(Err(e));
                    return Task::none();
                }
            }
        };
        if !creating && (min < 256 || max < min) {
            self.note = Some(Err("RAM must be at least 256 MB and Max must be >= Min".into()));
            return Task::none();
        }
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
            let fps = form.fps;
            let (rmin, rmax) = (form.min_ram.trim().parse::<u32>().unwrap_or(0), form.max_ram.trim().parse::<u32>().unwrap_or(0));
            Task::perform(
                async move {
                    let mut inst = ops::create_instance(eng.clone(), name, mc, group, loader, lv).await?;
                    if rmin >= 256 && rmax >= rmin {
                        inst.min_ram_mb = rmin;
                        inst.max_ram_mb = rmax;
                        eng.store.save_instance(&inst).map_err(ops::err)?;
                    }
                    if fps && (inst.loader == "fabric" || inst.loader == "quilt") {
                        let sink = crate::sink();
                        let _ = solocraft_core::modrinth::install_fps_stack(eng.paths(), &inst, &*sink).await;
                    }
                    Ok(inst)
                },
                Msg::Saved,
            )
        } else {
            let Some(id) = self.selected.clone() else { return Task::none() };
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
                    inst.use_nvidia_gpu = form.nvidia;
                    inst.notes = form.notes.clone();
                    eng.store.save_instance(&inst).map_err(ops::err)?;
                    let lv = form.lv.clone().unwrap_or_default();
                    if form.loader != inst.loader || (form.loader != "vanilla" && !lv.is_empty() && lv != inst.loader_version) {
                        ops::change_loader(eng, id, form.loader.clone(), lv).await
                    } else {
                        Ok(inst)
                    }
                },
                Msg::Saved,
            )
        }
    }

    pub fn update_console_open(&mut self, id: String) {
        if self.list.iter().any(|i| i.id == id) {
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

        let top: Element<'a, Msg> = responsive(move |size| self.top_bar(size.width >= 880.0)).height(Length::Shrink).into();

        // ---- group chips
        let mut names: Vec<String> = self.groups.clone();
        for i in &self.list {
            if !i.group.is_empty() && !names.contains(&i.group) {
                names.push(i.group.clone());
            }
        }
        let chip = |label: String, n: usize, on: bool, m: Msg| -> Element<'a, Msg> {
            button(row![text(label).size(12).font(theme::bold()), text(n.to_string()).size(10.5)].spacing(6).align_y(iced::Center)).padding([5, 10]).style(theme::gchip(on)).on_press(m).into()
        };
        let mut chips = row![chip("All".into(), self.list.len(), self.filter.is_none(), Msg::Filter(None))].spacing(6);
        for g in names {
            let n = self.list.iter().filter(|i| i.group == g).count();
            chips = chips.push(chip(g.clone(), n, self.filter.as_deref() == Some(g.as_str()), Msg::Filter(Some(g))));
        }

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
        let modal: Option<Element<Msg>> = match &self.mode {
            Mode::New(f) => Some(match self.add_tab {
                AddTab::Custom => self.form_modal(f, true),
                _ => self.add_shell(f),
            }),
            Mode::Edit(f) => Some(self.form_modal(f, false)),
            Mode::Delete | Mode::View => None,
        };
        let modal = if let Some(f) = &self.found { Some(f.view().map(Msg::Found)) } else { modal };
        match modal {
            None => base,
            Some(m) => Stack::new().push(base).push(opaque(container(m).width(Fill).height(Fill).center_x(Fill).center_y(Fill).style(theme::scrim))).into(),
        }
    }

    fn top_bar<'a>(&'a self, wide: bool) -> Element<'a, Msg> {
        // ---- heading + toolbar (InstancesPage.tsx)
        let title = self.filter.clone().unwrap_or_else(|| "Instances".into());
        let heading = column![
            text("LIBRARY").size(10.5).font(theme::bold()).color(theme::CYAN),
            text(title).size(19).font(theme::bold()),
            text(format!("{} instance{} · double-click to launch", self.list.len(), if self.list.len() == 1 { "" } else { "s" })).size(11.5).color(theme::MUTED),
        ]
        .spacing(2);
        let ic = |n: &'static str, c: Color| -> Element<'a, Msg> { icons::icon(n, 14.0, c).into() };
        let view_switch = row![
            button(row![ic("grid", theme::MUTED), text("Grid").size(12.5).font(theme::bold())].spacing(5).align_y(iced::Center)).padding([8, 11]).style(theme::view_btn(self.grid, true)).on_press(Msg::SetGrid(true)),
            button(row![ic("file", theme::MUTED), text("List").size(12.5).font(theme::bold())].spacing(5).align_y(iced::Center)).padding([8, 11]).style(theme::view_btn(!self.grid, false)).on_press(Msg::SetGrid(false)),
        ];
        let toolbar = row![
            text_input("Search instances…", &self.search).style(theme::search_input).padding([8, 11]).on_input(Msg::Search).width(Fill),
            view_switch,
            button(row![ic("refresh", theme::BONE), text("Scan this PC").size(13).font(theme::bold())].spacing(6).align_y(iced::Center)).padding([9, 14]).style(theme::plain_btn).on_press(Msg::OpenScan),
            button(row![ic("plus", Color::WHITE), text("New instance").size(13).font(theme::bold())].spacing(6).align_y(iced::Center)).padding([9, 14]).style(theme::btn_primary).on_press(Msg::New),
        ]
        .spacing(8)
        .align_y(iced::Center);
        // .toolbar is flex-wrap: it drops under the heading when the page gets narrow
        if wide {
            row![heading, toolbar.width(Fill)].align_y(iced::Center).spacing(16).into()
        } else {
            column![heading, toolbar.width(Fill)].spacing(10).into()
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
            .push(pixscene::cover(sc, dims, true))
            .push(container(tag).width(Fill).height(Fill).padding(8).align_x(iced::alignment::Horizontal::Right).align_y(iced::alignment::Vertical::Top))
            .push(container(self.ico(i, 34.0)).width(Fill).height(Fill).padding(iced::Padding { left: 10.0, bottom: 8.0, ..Default::default() }).align_y(iced::alignment::Vertical::Bottom));
        let content = row![
            column![text(&i.name).size(13.5).font(theme::bold()), text(format!("{} · {}", i.mc_version, loader_name(i))).size(11.5).color(theme::MUTED)].spacing(2).width(Fill)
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
            button(row![ic_s("play", Color::WHITE), text("Play").size(12.5).font(theme::bold())].spacing(5).align_y(iced::Center)).padding([5, 11]).style(theme::btn_primary).on_press(Msg::Play(i.id.clone()))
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
            button(text("Stop").size(12.5).font(theme::bold())).padding([5, 11]).style(theme::btn_danger).on_press(Msg::Stop(i.id.clone())).into()
        } else {
            button(row![ic_s("play", Color::WHITE), text("Launch").size(12.5).font(theme::bold())].spacing(5).align_y(iced::Center)).padding([5, 11]).style(theme::btn_primary).on_press(Msg::Play(i.id.clone())).into()
        };
        let mut r = row![self.ico(i, 34.0), column![text(&i.name).size(13.5).font(theme::bold()), text(format!("{} · {}", i.mc_version, loader_name(i))).size(11.5).color(theme::MUTED)].spacing(2).width(Fill)].spacing(10).align_y(iced::Center);
        if !i.group.is_empty() {
            r = r.push(container(text(&i.group).size(10.5).font(theme::bold()).color(theme::MUTED)).padding([2, 8]).style(theme::chip));
        }
        r = r.push(text(play_text(i.play_time_secs)).size(11.5).color(theme::MUTED)).push(btn);
        button(r.padding([9, 12]))
            .padding(0)
            .width(Fill)
            .style(move |_, _| button::Style {
                background: Some(if on { Color::from_rgba(0.22 * 0.1 + 0.075 * 0.9, 0.74 * 0.1 + 0.094 * 0.9, 0.97 * 0.1 + 0.149 * 0.9, 1.0).into() } else { Color::from_rgba(0.075, 0.094, 0.149, 0.94).into() }),
                text_color: theme::BONE,
                border: iced::Border { color: if on { theme::CYAN } else { theme::EDGE }, width: 1.0, radius: 10.0.into() },
                ..Default::default()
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
            row![
                ic_s("terminal", theme::MUTED),
                text("Console").size(12.5).font(theme::bold()),
                pill("Info", "info", 0),
                pill("Warn", "warn", 1),
                pill("Error", "error", 2),
                text_input("Search log…", &self.cquery).style(theme::search_input).padding([4, 9]).size(12).on_input(Msg::ConsoleQuery).width(180),
                button(text("Follow").size(11.5).font(theme::bold())).padding([4, 11]).style(theme::pill("info", self.follow)).on_press(Msg::Follow),
                Space::new().width(Fill),
                button(text("Copy").size(12).font(theme::bold())).padding([4, 10]).style(theme::ghost_btn).on_press(Msg::CopyLog(i.id.clone())),
                button(text("Clear").size(12).font(theme::bold())).padding([4, 10]).style(theme::ghost_btn).on_press(Msg::ClearLog(i.id.clone())),
                button(ic_s("x", theme::MUTED)).padding([4, 8]).style(theme::ghost_btn).on_press(Msg::ToggleConsole),
            ]
            .spacing(6)
            .align_y(iced::Center),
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
        let art = container(pixscene::cover(sc, dims, true)).width(Fill).height(76).clip(true).style(|_| container::Style { border: iced::Border { color: theme::EDGE, width: 1.0, radius: 10.0.into() }, ..Default::default() });
        let head = row![
            self.ico(i, 34.0),
            column![
                text("SELECTED INSTANCE").size(10.5).font(theme::bold()).color(theme::CYAN),
                text(&i.name).size(15).font(theme::bold()),
                text(format!("{} · Minecraft {}", loader_name(i), i.mc_version)).size(11.5).color(theme::MUTED),
            ]
            .spacing(2)
        ]
        .spacing(10)
        .align_y(iced::Center);

        let launch: Element<Msg> = if act {
            button(container(row![ic_s("stop", Color::WHITE), text(if busy { "Cancel" } else { "Stop" }).size(13.5).font(theme::bold())].spacing(6).align_y(iced::Center)).center_x(Fill)).width(Fill).padding([11, 0]).style(theme::btn_danger).on_press(Msg::Stop(i.id.clone())).into()
        } else {
            button(container(row![ic_s("play", Color::WHITE), text("Launch").size(13.5).font(theme::bold())].spacing(6).align_y(iced::Center)).center_x(Fill)).width(Fill).padding([11, 0]).style(theme::btn_primary).on_press(Msg::Play(i.id.clone())).into()
        };
        let mut col = column![art, head, launch].spacing(11);
        if let Some(p) = run.progress.as_ref().filter(|_| busy) {
            let frac = if p.total > 0 { p.current as f32 / p.total as f32 } else { 0.0 };
            col = col.push(container(column![text(format!("{}  {}", p.task, p.stage)).size(12), progress_bar(0.0..=1.0, frac).girth(4)].spacing(6)).padding([8, 10]).width(Fill).style(theme::box2));
        } else if let Some(s) = state.filter(|s| !s.detail.is_empty() && !matches!(s.state.as_str(), "running")) {
            col = col.push(container(text(&s.detail).size(12)).padding([8, 10]).width(Fill).style(theme::box2));
        }
        let kv = |k: &'static str, v: String| row![text(k).size(12).color(theme::MUTED), Space::new().width(Fill), text(v).size(12)];
        col = col.push(container(column![kv("Playtime", play_text(i.play_time_secs)), kv("Account", acc), kv("RAM", format!("{}-{} MB", i.min_ram_mb, i.max_ram_mb))].spacing(5)).padding([9, 11]).width(Fill).style(theme::box2));

        let mgr = |ic: &'static str, label: &'static str, m: Msg| -> Element<'a, Msg> {
            button(container(row![ic_s(ic, theme::BONE), text(label).size(13).font(theme::bold())].spacing(6).align_y(iced::Center)).center_x(Fill)).width(Fill).padding([9, 8]).style(theme::plain_btn).on_press(m).into()
        };
        let sect = |t: &'static str| -> Element<'a, Msg> { text(t).size(11).font(theme::bold()).color(theme::DIM).into() };
        let line = || container(Space::new()).width(Fill).height(1).style(theme::vline);
        col = col.push(line());
        col = col.push(sect("MANAGE"));
        col = col.push(row![mgr("edit", "Edit", Msg::Edit), mgr("puzzle", "Mods", Msg::Go(GoTo::Mods))].spacing(6));
        col = col.push(row![mgr("folder", "Worlds", Msg::Go(GoTo::Worlds)), mgr("terminal", "Console", Msg::ToggleConsole)].spacing(6));
        col = col.push(row![mgr("file", "Logs", Msg::Go(GoTo::Logs)), mgr("folder", "Folder", Msg::OpenFolder(i.id.clone(), "game"))].spacing(6));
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
        container(scrollable(container(col).padding(iced::Padding { right: 12.0, ..Default::default() }))).padding(16).width(320).height(Fill).style(theme::panel).into()
    }

    /// "Add instance" with the Modpacks / Import file tabs.
    fn add_shell<'a>(&'a self, f: &'a Form) -> Element<'a, Msg> {
        let tab = |label: &'a str, t: AddTab| button(text(label).size(13)).padding([7, 14]).style(theme::row_btn(self.add_tab == t)).on_press(Msg::AddTab(t));
        let mut gopts: Vec<String> = vec!["No group".into()];
        gopts.extend(self.groups.iter().cloned());
        let gsel = if f.group.is_empty() { "No group".to_string() } else { f.group.clone() };
        let group = pick_list(gopts, Some(gsel), |g| Msg::Group(if g == "No group" { String::new() } else { g })).padding(6).text_size(12).width(180);
        let body: Element<Msg> = match self.add_tab {
            AddTab::Packs => self.packs.view().map(Msg::Packs),
            _ => self.imp.view().map(Msg::Imp),
        };
        let head = row![text("Add instance").size(18).font(theme::bold()), Space::new().width(Fill), button(icons::icon("x", 14.0, theme::MUTED)).padding(8).style(theme::pill_btn).on_press(Msg::Cancel)].align_y(iced::Center);
        let foot = row![text("Install into group").size(12).color(theme::MUTED), group, Space::new().width(Fill), button("Close").style(theme::pill_btn).padding([8, 18]).on_press(Msg::Cancel)].spacing(10).align_y(iced::Center);
        container(column![head, row![tab("Custom", AddTab::Custom), tab("Modpacks", AddTab::Packs), tab("Import file", AddTab::Import)].spacing(6), container(body).height(Fill), foot].spacing(14)).padding(22).width(780).height(560).style(theme::panel).into()
    }

    fn form_modal<'a>(&'a self, f: &'a Form, creating: bool) -> Element<'a, Msg> {
        let field = |label: &'a str, w: Element<'a, Msg>| column![text(label).size(11).font(theme::bold()).color(theme::MUTED), w].spacing(5);
        let input = |ph: &'a str, v: &'a str, m: fn(String) -> Msg| -> Element<'a, Msg> { text_input(ph, v).style(theme::input).padding(10).on_input(m).into() };

        // header + tabs
        let mut head = row![text(if creating { "Add instance" } else { "Edit instance" }).size(18).font(theme::bold()), Space::new().width(Fill), button(icons::icon("x", 14.0, theme::MUTED)).padding(8).style(theme::pill_btn).on_press(Msg::Cancel)].align_y(iced::Center);
        if creating {
            head = head.push(Space::new().width(0));
        }
        let mut col = column![head].spacing(14);
        if creating {
            let tab = |label: &'a str, on: bool, m: Option<Msg>| {
                let b = button(text(label).size(13)).padding([7, 14]).style(theme::row_btn(on));
                match m {
                    Some(m) => b.on_press(m),
                    None => b,
                }
            };
            col = col.push(row![tab("Custom", true, None), tab("Modpacks", false, Some(Msg::AddTab(AddTab::Packs))), tab("Import file", false, Some(Msg::AddTab(AddTab::Import)))].spacing(6));
        }

        // name + group
        let mut gopts: Vec<String> = vec!["No group".into()];
        gopts.extend(self.groups.iter().cloned());
        if !f.group.is_empty() && !gopts.contains(&f.group) {
            gopts.push(f.group.clone());
        }
        let gsel = if f.group.is_empty() { "No group".to_string() } else { f.group.clone() };
        let group = pick_list(gopts, Some(gsel), |g| Msg::Group(if g == "No group" { String::new() } else { g })).width(Fill).padding(10);
        col = col.push(row![field("NAME", input("My instance", &f.name, Msg::Name)).width(Fill), field("GROUP", group.into()).width(250)].spacing(14));

        // loader chips
        let mut lchips = row![].spacing(8);
        for l in LOADERS {
            let on = f.loader == l;
            lchips = lchips.push(button(text(cap(l)).size(13)).padding([7, 16]).style(theme::row_btn(on)).on_press(Msg::Loader(l.to_string())));
        }
        let lv: Element<Msg> = if f.loader == "vanilla" {
            Space::new().into()
        } else if f.loader_versions.is_empty() {
            text("Loading loader versions…").size(12).color(theme::MUTED).into()
        } else {
            pick_list(f.loader_versions.clone(), f.lv.clone(), Msg::Lv).width(220).padding(8).into()
        };
        col = col.push(row![field("MOD LOADER", lchips.into()), Space::new().width(Fill), lv].align_y(iced::alignment::Vertical::Bottom));

        if creating {
            if f.loader == "fabric" || f.loader == "quilt" {
                col = col.push(
                    column![
                        checkbox(f.fps).label("Add the FPS boost pack (recommended)").on_toggle(Msg::Fps),
                        text("Installs Sodium, Sodium Extra, Lithium, FerriteCore, ModernFix, ImmediatelyFast, Entity Culling and More Culling (the ones that exist for this version).").size(11).color(theme::MUTED),
                    ]
                    .spacing(4),
                );
            } else if f.loader == "forge" || f.loader == "neoforge" {
                col = col.push(text("The first launch downloads and runs the official Forge installer (1–3 minutes, one time only). Sodium is Fabric-only; for Forge use Embeddium from the Mods window.").size(11).color(theme::MUTED));
            }
        }
        if creating {
            // version kind chips + filter + list
            let cur = f.vkind.unwrap_or(Kind::Release);
            let kchip = |label: &'a str, k: Kind| button(text(label).size(12)).padding([6, 14]).style(theme::row_btn(cur == k)).on_press(Msg::VKind(k));
            col = col.push(
                row![
                    kchip("Releases", Kind::Release),
                    kchip("Snapshots", Kind::Snapshot),
                    kchip("Betas", Kind::Beta),
                    kchip("Alphas", Kind::Alpha),
                    Space::new().width(Fill),
                    text_input("Filter versions", &f.vfilter).style(theme::input).padding(8).on_input(Msg::VFilter).width(220),
                ]
                .spacing(8)
                .align_y(iced::Center),
            );
            let rows = self.version_rows(f);
            let mut list = column![].spacing(2);
            if self.versions_loading || self.versions.is_empty() {
                list = list.push(text("Loading versions…").size(13).color(theme::MUTED));
            }
            for v in rows.into_iter().take(80) {
                let on = f.mc.as_deref() == Some(v.id.as_str());
                list = list.push(
                    button(row![text(&v.id).size(13).width(Fill), text(cap(match v.kind.as_str() { "release" => "release", "snapshot" => "snapshot", "old_beta" => "beta", _ => "alpha" })).size(12).color(theme::MUTED).width(90), text(v.release_time.get(..10).unwrap_or("")).size(12).color(theme::MUTED)].spacing(10))
                        .width(Fill)
                        .padding([7, 12])
                        .style(theme::row_btn(on))
                        .on_press(Msg::Mc(v.id.clone())),
                );
            }
            col = col.push(container(scrollable(list).height(220)).padding(6).style(theme::tile));
            col = col.push(row![field("MIN RAM (MB)", input("1024", &f.min_ram, Msg::MinRam)).width(Fill), field("MAX RAM (MB)", input("4096", &f.max_ram, Msg::MaxRam)).width(Fill)].spacing(14));
        } else {
            col = col.push(text(format!("Minecraft {} (fixed after creation)", f.mc.clone().unwrap_or_default())).size(12).color(theme::MUTED));
            col = col.push(row![field("MIN RAM (MB)", input("1024", &f.min_ram, Msg::MinRam)).width(Fill), field("MAX RAM (MB)", input("4096", &f.max_ram, Msg::MaxRam)).width(Fill)].spacing(14));
            col = col.push(field("EXTRA JVM ARGUMENTS", input("", &f.jvm, Msg::Jvm)));
            col = col.push(row![field("WINDOW WIDTH", input("854", &f.width, Msg::Width)).width(Fill), field("WINDOW HEIGHT", input("480", &f.height, Msg::Height)).width(Fill)].spacing(14));
            col = col.push(checkbox(f.nvidia).label("Use the NVIDIA GPU (laptops with hybrid graphics)").on_toggle(Msg::Nvidia));
            col = col.push(field("NOTES", input("", &f.notes, Msg::Notes)));
        }

        let go = button(text(if creating { "Create instance" } else { "Save" }).size(14)).style(theme::primary).padding([10, 24]);
        let go = if f.busy { go } else { go.on_press(Msg::Save) };
        col = col.push(row![Space::new().width(Fill), text(if f.busy { "Working…" } else { "" }).size(12).color(theme::MUTED), button("Cancel").style(theme::pill_btn).padding([10, 20]).on_press(Msg::Cancel), go].spacing(10).align_y(iced::Center));

        container(scrollable(col)).padding(22).width(780).max_height(560).style(theme::panel).into()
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

fn t_is_none<T>(_t: &Task<T>) -> bool {
    false
}
