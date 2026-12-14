//! Tools page: maps and worlds, log files, FPS Booster and the SM Client in-game mod, per instance.
use crate::ops::{self, items, Item, Res};
use crate::theme;
use crate::Run;
use iced::widget::{button, column, container, pick_list, progress_bar, row, scrollable, text, text_input, Space};
use iced::{Element, Fill, Task};
use solocraft_core::booster::{self, BoostReport, Plan};
use solocraft_core::clientmod;
use solocraft_core::logs::{self, LogFile};
use solocraft_core::maps::{self, MapEntry};
use solocraft_core::models::Instance;
use solocraft_core::Engine;
use std::path::PathBuf;
use std::sync::Arc;

const TIERS: [(&str, &str, &str); 4] = [
    ("potato", "Potato", "Weak or old PC: short distances, minimal particles, lowest memory use."),
    ("balanced", "Balanced", "Mid-range PC: smooth with good looks."),
    ("performance", "Performance+", "Strong PC: high FPS with crisp quality and longer view distance."),
    ("maxfps", "Max FPS", "Competitive unlocked FPS: VSync off, AO and shadows off, minimal particles."),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Boost,
    Client,
    Maps,
    Logs,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Instance(Item),
    Tab(Tab),
    // maps
    MapsOnline(Vec<MapEntry>),
    MapInstall(MapEntry),
    MapPath(String),
    MapPathGo,
    MapDone(Res<String>),
    MapRemove(String),
    FileDropped(PathBuf),
    // logs
    OpenLog(LogFile),
    LogText(Res<String>),
    OpenLogsFolder,
    // booster
    Tier(String),
    Plan(Plan),
    Apply,
    Applied(Res<BoostReport>),
    Undo,
    // client mod
    ClientInstall,
    ClientRemove,
    ClientDone(Res<()>),
}

pub struct State {
    items: Vec<Item>,
    instance: Option<Item>,
    tab: Tab,
    // maps
    online: Option<Vec<MapEntry>>,
    map_path: String,
    // logs
    open_log: Option<(LogFile, String)>,
    // booster
    tier: Option<String>,
    plan: Option<Plan>,
    busy: Option<String>,
    note: Option<Result<String, String>>,
}

impl State {
    pub fn take_note(&mut self) -> Option<Result<String, String>> {
        self.note.take()
    }

    pub fn new(engine: &Arc<Engine>, preselect: Option<&str>) -> (Self, Task<Msg>) {
        let items = items(engine);
        let instance = preselect.and_then(|p| items.iter().find(|i| i.id == p)).or(items.first()).cloned();
        let mut s = State { items, instance, tab: Tab::Boost, online: None, map_path: String::new(), open_log: None, tier: None, plan: None, busy: None, note: None };
        let t = Task::batch([s.load_plan(engine), Task::perform(maps::list_online(), Msg::MapsOnline)]);
        (s, t)
    }

    pub fn refresh_items(&mut self, engine: &Arc<Engine>) {
        self.items = items(engine);
        let keep = self.instance.as_ref().and_then(|c| self.items.iter().find(|i| i.id == c.id)).cloned();
        self.instance = keep.or(self.items.first().cloned());
    }

    pub fn select(&mut self, engine: &Arc<Engine>, id: &str) -> Task<Msg> {
        if let Some(it) = self.items.iter().find(|i| i.id == id).cloned() {
            if self.instance.as_ref().map(|i| &i.id) != Some(&it.id) {
                self.instance = Some(it);
                self.open_log = None;
                return self.load_plan(engine);
            }
        }
        Task::none()
    }

    fn inst(&self, engine: &Engine) -> Option<Instance> {
        self.instance.as_ref().and_then(|i| engine.store.get_instance(&i.id).ok())
    }

    fn load_plan(&mut self, engine: &Arc<Engine>) -> Task<Msg> {
        self.plan = None;
        let Some(inst) = self.inst(engine) else { return Task::none() };
        let paths = engine.paths().clone();
        let tier = self.tier.clone();
        // hardware detection runs system commands, keep it off the UI thread
        Task::perform(async move { tokio::task::spawn_blocking(move || booster::plan_for(&paths, &inst, tier.as_deref())).await.ok() }, |p| match p {
            Some(p) => Msg::Plan(p),
            None => Msg::Tab(Tab::Boost),
        })
    }

    fn running(&mut self, engine: &Engine) -> bool {
        if let Some(i) = &self.instance {
            if engine.is_running(&i.id) {
                self.note = Some(Err("Stop the game first".into()));
                return true;
            }
        }
        false
    }

    pub fn update(&mut self, engine: &Arc<Engine>, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Instance(it) => {
                self.instance = Some(it);
                self.open_log = None;
                self.note = None;
                return self.load_plan(engine);
            }
            Msg::Tab(t) => self.tab = t,
            // ---- maps
            Msg::MapsOnline(v) => self.online = Some(v),
            Msg::MapInstall(m) => {
                let Some(it) = self.instance.clone() else { return Task::none() };
                self.busy = Some(format!("Downloading {}…", m.name));
                let paths = engine.paths().clone();
                let sink = crate::sink();
                return Task::perform(
                    async move { maps::install_url(&paths, &it.id, &m.url, &m.name, &m.sha256, sink, "maps").await.map_err(ops::err) },
                    Msg::MapDone,
                );
            }
            Msg::MapPath(p) => self.map_path = p,
            Msg::MapPathGo => {
                let p = PathBuf::from(self.map_path.trim().trim_matches('"'));
                return self.install_path(engine, p);
            }
            Msg::FileDropped(p) => {
                if self.tab == Tab::Maps {
                    return self.install_path(engine, p);
                }
            }
            Msg::MapDone(r) => {
                self.busy = None;
                self.note = Some(r.map(|n| format!("Map installed: {n}")));
            }
            Msg::MapRemove(name) => {
                if let Some(i) = &self.instance {
                    self.note = Some(match maps::remove(engine.paths(), &i.id, &name) {
                        Ok(()) => Ok(format!("Removed {name}")),
                        Err(e) => Err(ops::err(e)),
                    });
                }
            }
            // ---- logs
            Msg::OpenLog(f) => {
                let Some(i) = &self.instance else { return Task::none() };
                let (paths, id, kind, name) = (engine.paths().clone(), i.id.clone(), f.kind.clone(), f.name.clone());
                self.open_log = Some((f, "Loading…".into()));
                return Task::perform(
                    async move { tokio::task::spawn_blocking(move || logs::read_log(&paths, &id, &kind, &name).map_err(ops::err)).await.unwrap_or_else(|e| Err(ops::err(e))) },
                    Msg::LogText,
                );
            }
            Msg::LogText(r) => {
                if let Some((_, t)) = &mut self.open_log {
                    *t = r.unwrap_or_else(|e| format!("Could not read the log: {e}"));
                }
            }
            Msg::OpenLogsFolder => {
                if let Some(i) = &self.instance {
                    if let Err(e) = ops::open_instance_sub(engine, &i.id, "logs") {
                        self.note = Some(Err(e));
                    }
                }
            }
            // ---- booster
            Msg::Tier(t) => {
                self.tier = Some(t);
                return self.load_plan(engine);
            }
            Msg::Plan(p) => {
                if self.tier.is_none() {
                    self.tier = Some(p.recommended.clone());
                }
                self.plan = Some(p);
            }
            Msg::Apply => {
                if self.running(engine) {
                    return Task::none();
                }
                let Some(inst) = self.inst(engine) else { return Task::none() };
                self.busy = Some("Applying the FPS Booster…".into());
                let eng = engine.clone();
                let tier = self.tier.clone();
                let sink = crate::sink();
                return Task::perform(
                    async move { booster::apply(eng.paths(), &eng.store, &inst, tier.as_deref(), &*sink).await.map_err(ops::err) },
                    Msg::Applied,
                );
            }
            Msg::Applied(r) => {
                self.busy = None;
                self.note = Some(r.map(|rep| {
                    let n = rep.mods.as_ref().map(|m| m.installed.len()).unwrap_or(0);
                    let mut s = format!("FPS Booster applied ({}).", rep.plan.tier);
                    if n > 0 {
                        s.push_str(&format!(" {n} mod(s) installed."));
                    }
                    if !rep.notes.is_empty() {
                        s.push(' ');
                        s.push_str(&rep.notes.join(" "));
                    }
                    s
                }));
                return self.load_plan(engine);
            }
            Msg::Undo => {
                if self.running(engine) {
                    return Task::none();
                }
                if let Some(inst) = self.inst(engine) {
                    self.note = Some(match booster::undo(engine.paths(), &engine.store, &inst) {
                        Ok(()) => Ok("Booster settings restored to what they were before".into()),
                        Err(e) => Err(ops::err(e)),
                    });
                }
                return self.load_plan(engine);
            }
            // ---- client mod
            Msg::ClientInstall => {
                let Some(inst) = self.inst(engine) else { return Task::none() };
                self.busy = Some("Installing SM Client…".into());
                let paths = engine.paths().clone();
                let sink = crate::sink();
                return Task::perform(async move { clientmod::install(&paths, &inst, &*sink).await.map_err(ops::err) }, Msg::ClientDone);
            }
            Msg::ClientRemove => {
                if let Some(i) = &self.instance {
                    self.note = Some(match clientmod::remove(engine.paths(), &i.id) {
                        Ok(()) => Ok("SM Client removed from this instance".into()),
                        Err(e) => Err(ops::err(e)),
                    });
                }
            }
            Msg::ClientDone(r) => {
                self.busy = None;
                self.note = Some(r.map(|_| "SM Client installed. Press Right Shift in game to open its menu.".to_string()));
            }
        }
        Task::none()
    }

    fn install_path(&mut self, engine: &Arc<Engine>, p: PathBuf) -> Task<Msg> {
        let Some(it) = self.instance.clone() else { return Task::none() };
        if !p.exists() {
            self.note = Some(Err("That path does not exist".into()));
            return Task::none();
        }
        self.busy = Some("Installing the map…".into());
        let paths = engine.paths().clone();
        let path = p.display().to_string();
        Task::perform(
            async move { tokio::task::spawn_blocking(move || maps::install_path(&paths, &it.id, &path).map_err(ops::err)).await.unwrap_or_else(|e| Err(ops::err(e))) },
            Msg::MapDone,
        )
    }

    pub fn view<'a>(&'a self, engine: &'a Engine, run: &'a Run) -> Element<'a, Msg> {
        let tab_btn = |t: Tab, label: &'a str| button(text(label).size(14)).style(theme::row_btn(self.tab == t)).padding([7, 14]).on_press(Msg::Tab(t));
        let picker: Element<Msg> = if self.items.is_empty() {
            text("No instances yet").size(13).color(theme::MUTED).into()
        } else {
            pick_list(self.items.clone(), self.instance.clone(), Msg::Instance).width(320).into()
        };
        let head = row![
            text("Tools").size(24),
            Space::new().width(16),
            tab_btn(Tab::Boost, "FPS Booster"),
            tab_btn(Tab::Client, "SM Client"),
            tab_btn(Tab::Maps, "Maps"),
            tab_btn(Tab::Logs, "Logs"),
            Space::new().width(Fill),
            text("Instance").size(12).color(theme::MUTED),
            picker,
        ]
        .spacing(8)
        .align_y(iced::Center);

        let mut page = column![head].spacing(12);
        if let Some(n) = &self.note {
            let (m, st): (&str, fn(&iced::Theme) -> container::Style) = match n {
                Ok(m) => (m, theme::info),
                Err(m) => (m, theme::banner),
            };
            page = page.push(container(text(m).size(13)).padding(10).width(Fill).style(st));
        }
        if let Some(b) = &self.busy {
            let mut c = column![text(b).size(13)].spacing(6);
            if let Some(p) = &run.progress {
                let frac = if p.total > 0 { p.current as f32 / p.total as f32 } else { 0.0 };
                c = c.push(text(format!("{}  {}", p.task, p.stage)).size(12).color(theme::MUTED));
                c = c.push(progress_bar(0.0..=1.0, frac).girth(6));
            }
            page = page.push(container(c).padding(10).width(Fill).style(theme::info));
        }
        let body: Element<Msg> = if self.instance.is_none() {
            text("Create an instance first.").size(14).color(theme::MUTED).into()
        } else {
            match self.tab {
                Tab::Boost => self.boost_view(),
                Tab::Client => self.client_view(engine),
                Tab::Maps => self.maps_view(engine),
                Tab::Logs => self.logs_view(engine),
            }
        };
        page = page.push(container(scrollable(container(body).padding(iced::Padding { right: 12.0, ..Default::default() }))).padding(16).width(Fill).height(Fill).style(theme::panel));
        page.into()
    }

    fn boost_view(&self) -> Element<'_, Msg> {
        let mut tiers = row![].spacing(8);
        for (id, name, _) in TIERS {
            let on = self.tier.as_deref() == Some(id);
            tiers = tiers.push(button(text(name).size(14)).style(theme::row_btn(on)).padding([8, 16]).on_press(Msg::Tier(id.to_string())));
        }
        let mut col = column![
            text("FPS Booster").size(20),
            text("Pre-tuned settings for your PC: RAM, JVM flags, video options and the FPS mods. Nothing to configure. You can undo it.").size(13).color(theme::MUTED),
            tiers,
        ]
        .spacing(12);
        if let Some((_, _, d)) = TIERS.iter().find(|t| Some(t.0) == self.tier.as_deref()) {
            col = col.push(text(*d).size(13).color(theme::MUTED));
        }
        match &self.plan {
            None => col = col.push(text("Looking at your PC…").size(13).color(theme::MUTED)),
            Some(p) => {
                let rec = TIERS.iter().find(|t| t.0 == p.recommended).map(|t| t.1).unwrap_or("");
                col = col.push(
                    container(
                        column![
                            text(format!("Your PC: {} GB RAM · {} threads · {}", p.hardware.ram_mb / 1024, p.hardware.threads, if p.hardware.gpu.is_empty() { "GPU unknown" } else { p.hardware.gpu.as_str() })).size(13),
                            text(format!("Recommended tier: {rec}")).size(13).color(theme::CYAN),
                            text(format!("RAM {}–{} MB · render distance {} · simulation distance {}", p.min_ram_mb, p.max_ram_mb, p.render_distance, p.simulation_distance)).size(13),
                            text(format!("{} video options will be written to options.txt", p.options.len())).size(13),
                            text(format!("JVM: {}", p.jvm_args)).size(11).color(theme::MUTED),
                            text(if p.already_boosted { "Already boosted once: applying again re-tunes it." } else { "Not boosted yet." }).size(12).color(theme::MUTED),
                        ]
                        .spacing(6),
                    )
                    .padding(14)
                    .width(Fill)
                    .style(|_| container::Style { background: Some(theme::SURFACE_HI.into()), border: iced::Border { color: theme::HAIRLINE, width: 1.0, radius: 8.0.into() }, ..Default::default() }),
                );
                col = col.push(
                    row![
                        button("Apply").style(theme::primary).padding([8, 26]).on_press(Msg::Apply),
                        button("Undo").style(theme::secondary).on_press(Msg::Undo),
                    ]
                    .spacing(8),
                );
            }
        }
        col.into()
    }

    fn client_view(&self, engine: &Engine) -> Element<'_, Msg> {
        let Some(inst) = self.inst(engine) else { return text("").into() };
        let st = clientmod::status(engine.paths(), &inst);
        let mut col = column![
            text("SM Client").size(20),
            text("The in-game menu and HUD mod (Right Shift): FPS, coordinates, CPS, keystrokes, armor, zoom and more. It is installed per instance and updates with the launcher.").size(13).color(theme::MUTED),
            text(format!("Instance: {} · Minecraft {} · {}", inst.name, inst.mc_version, inst.loader)).size(13),
        ]
        .spacing(10);
        let status = if st.installed { "Installed".to_string() } else if !st.reason.is_empty() { format!("Cannot install: {}", st.reason) } else if !st.jar_found { "Not installed (no client jar for this version yet)".to_string() } else { "Not installed".to_string() };
        col = col.push(text(status).size(14).color(if st.installed { theme::OK } else { theme::MUTED }));
        let install = button(text(if st.installed { "Reinstall" } else { "Install" })).style(theme::primary);
        let install = if st.supported || st.installed { install.on_press(Msg::ClientInstall) } else { install };
        col = col.push(row![install, button("Remove").style(theme::danger).on_press(Msg::ClientRemove)].spacing(8));
        col.into()
    }

    fn maps_view<'a>(&'a self, engine: &'a Engine) -> Element<'a, Msg> {
        let id = self.instance.as_ref().map(|i| i.id.clone()).unwrap_or_default();
        let mut col = column![text("Maps and worlds").size(20)].spacing(10);
        let installed = maps::installed(engine.paths(), &id);
        col = col.push(text("In this instance").size(13).color(theme::MUTED));
        if installed.is_empty() {
            col = col.push(text("No worlds yet").size(13).color(theme::MUTED));
        }
        for n in installed {
            col = col.push(row![text(n.clone()).size(14).width(Fill), button(text("Remove").size(12)).style(theme::danger).on_press(Msg::MapRemove(n))].spacing(8).align_y(iced::Center));
        }
        col = col.push(text("Add your own").size(13).color(theme::MUTED));
        col = col.push(text("Drop a map .zip or a world folder onto this window, or paste its path.").size(12).color(theme::MUTED));
        col = col.push(
            row![
                text_input("C:\\Users\\you\\Downloads\\map.zip", &self.map_path).style(theme::input).padding(8).on_input(Msg::MapPath).on_submit(Msg::MapPathGo).width(Fill),
                button("Install").style(theme::primary).on_press(Msg::MapPathGo),
            ]
            .spacing(8),
        );
        col = col.push(text("Online list").size(13).color(theme::MUTED));
        match &self.online {
            None => col = col.push(text("Loading…").size(13).color(theme::MUTED)),
            Some(v) if v.is_empty() => col = col.push(text("No maps listed (offline, or the list is empty).").size(13).color(theme::MUTED)),
            Some(v) => {
                for m in v {
                    col = col.push(
                        row![
                            column![text(&m.name).size(14), text(format!("{} · Minecraft {} · {} MB", m.description, m.mc_version, m.size_mb)).size(12).color(theme::MUTED)].spacing(2).width(Fill),
                            button(text("Install").size(13)).style(theme::primary).on_press(Msg::MapInstall(m.clone())),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    );
                }
            }
        }
        col.into()
    }

    fn logs_view<'a>(&'a self, engine: &'a Engine) -> Element<'a, Msg> {
        let id = self.instance.as_ref().map(|i| i.id.clone()).unwrap_or_default();
        let files = logs::list_logs(engine.paths(), &id);
        let mut list = column![row![text("Log files").size(20), Space::new().width(Fill), button(text("Open folder").size(13)).style(theme::secondary).on_press(Msg::OpenLogsFolder)].align_y(iced::Center)].spacing(8);
        if files.is_empty() {
            list = list.push(text("No logs yet. Launch the game once.").size(13).color(theme::MUTED));
        }
        let mut names = column![].spacing(4);
        for f in files {
            let on = self.open_log.as_ref().is_some_and(|(o, _)| o.name == f.name && o.kind == f.kind);
            names = names.push(
                button(row![text(f.name.clone()).size(13).width(Fill), text(format!("{} · {} KB", f.kind, f.size / 1024)).size(11).color(theme::MUTED)].spacing(8))
                    .width(Fill)
                    .padding([6, 10])
                    .style(theme::row_btn(on))
                    .on_press(Msg::OpenLog(f)),
            );
        }
        list = list.push(scrollable(names).height(190));
        if let Some((f, t)) = &self.open_log {
            list = list.push(text(&f.name).size(13).color(theme::MUTED));
            list = list.push(
                container(scrollable(text(t).size(12).font(iced::Font::MONOSPACE)).height(340).width(Fill))
                    .padding(10)
                    .style(|_| container::Style { background: Some(theme::OBSIDIAN.into()), border: iced::Border { color: theme::HAIRLINE, width: 1.0, radius: 8.0.into() }, ..Default::default() }),
            );
        }
        list.into()
    }
}
