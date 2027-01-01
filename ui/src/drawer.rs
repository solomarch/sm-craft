//! Right-side notch arrow toggle + smooth sliding crystal-glass drawer:
//! Renewed Activity (Running Sessions, Playtime, Screenshots, News),
//! Worlds (direct QuickPlay + live-instance import),
//! Servers (servers.dat direct join + live-instance add/remove),
//! Resource Packs & Shader Packs.
use crate::ops::{self, Item, Res};
use crate::{icons, theme, Run};
use iced::widget::image::Handle;
use iced::widget::{button, column, container, image, pick_list, row, scrollable, text, text_input, Space};
use iced::{Color, Element, Fill};
use iced::Task;
use smcraft_core::home::{self, DayPlay, NewsItem, Shot};
use smcraft_core::launch::QuickPlay;
use smcraft_core::modrinth::{self, LocalModFile};
use smcraft_core::packs::{self, PackItem, ServerEntry};
use smcraft_core::{maps, Engine};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

const DRAWER_W: f32 = 486.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerTab {
    Activity,
    Worlds,
    Servers,
    Packs,
    Mods,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackKind {
    Resource,
    Shader,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Toggle,
    Close,
    Tab(DrawerTab),
    PickInstance(Item),
    PackKind(PackKind),
    News(Vec<NewsItem>),
    #[allow(dead_code)]
    RefreshLocal,
    AddWorldZip,
    AddWorldFolder,
    PickedWorld(Option<PathBuf>),
    WorldAdded(Res<String>),
    PlayWorld(String),
    RemoveWorld(String),
    OpenWorldDir,
    SrvName(String),
    SrvIp(String),
    AddServer,
    JoinServer(String),
    RemoveServer(usize),
    AddPackZip,
    AddPackFolder,
    PickedPack(Option<PathBuf>),
    PackAdded(Res<String>),
    RemovePack(String),
    OpenPackDir,
    OpenShot(String),
    OpenShotsDir,
    OpenConsole(String),
    StopInst(String),
    ModMutated(Res<String>),
    AddModJars,
    PickedModJars(Vec<PathBuf>),
    ModJarsAdded(Res<Vec<String>>),
    ToggleMod(String, bool),
    RemoveMod(String),
    OpenModsBrowser,
    OpenModsDir,
    ShareLog(String),
    LogShared(Res<String>),
}

pub enum Out {
    None,
    LaunchQuickPlay(String, QuickPlay),
    OpenConsole(String),
    OpenMods(String),
    StopInst(String),
}

pub struct State {
    pub open: bool,
    edge_opened: bool,
    pub tab: DrawerTab,
    pub pack_kind: PackKind,
    anim_t: f32,
    anim_at: Instant,
    instances: Vec<Item>,
    selected: Option<Item>,
    playtime: Vec<DayPlay>,
    shots: Vec<Shot>,
    shot_thumbs: HashMap<String, Handle>,
    news: Vec<NewsItem>,
    worlds: Vec<String>,
    servers: Vec<ServerEntry>,
    srv_name: String,
    srv_ip: String,
    resourcepacks: Vec<PackItem>,
    shaderpacks: Vec<PackItem>,
    mod_files: Vec<LocalModFile>,
    busy: bool,
    note: Option<Result<String, String>>,
}

impl State {
    pub fn selected_id(&self) -> Option<&str> {
        self.selected.as_ref().map(|s| s.id.as_str())
    }

    pub fn apply_pack_mod_snapshot(
        &mut self,
        inst_id: &str,
        rp: Vec<PackItem>,
        sp: Vec<PackItem>,
        mods: Vec<LocalModFile>,
    ) {
        if self.selected.as_ref().is_some_and(|s| s.id == inst_id) {
            self.resourcepacks = rp;
            self.shaderpacks = sp;
            self.mod_files = mods;
        }
    }

    pub fn new(engine: &Arc<Engine>, selected_id: Option<&str>) -> (Self, Task<Msg>) {
        let mut st = State {
            open: false,
            edge_opened: false,
            tab: DrawerTab::Activity,
            pack_kind: PackKind::Resource,
            anim_t: 0.0,
            anim_at: Instant::now(),
            instances: vec![],
            selected: None,
            playtime: vec![],
            shots: vec![],
            shot_thumbs: HashMap::new(),
            news: vec![],
            worlds: vec![],
            servers: vec![],
            srv_name: String::new(),
            srv_ip: String::new(),
            resourcepacks: vec![],
            shaderpacks: vec![],
            mod_files: vec![],
            busy: false,
            note: None,
        };
        st.reload_sync(engine, selected_id);
        let t = Task::perform(async { home::news().await.unwrap_or_default() }, Msg::News);
        (st, t)
    }

    pub fn take_note(&mut self) -> Option<Result<String, String>> {
        self.note.take()
    }

    pub fn animating(&self) -> bool {
        let target = if self.open { 1.0 } else { 0.0 };
        (self.anim_t - target).abs() > 0.002
    }

    pub fn step_anim(&mut self, immediate: bool) {
        let target = if self.open { 1.0 } else { 0.0 };
        let now = Instant::now();
        let dt = now.duration_since(self.anim_at).as_secs_f32().clamp(0.001, 0.05);
        self.anim_at = now;
        if immediate {
            self.anim_t = target;
            return;
        }
        let k = (1.0 - (-8.5 * dt).exp()).clamp(0.0, 1.0);
        self.anim_t += (target - self.anim_t) * k;
        if (self.anim_t - target).abs() <= 0.002 {
            self.anim_t = target;
        }
    }

    /// Shoving cursor onto the right-side OLED notch band glides the drawer smoothly open;
    /// moving cleanly left onto the launcher main stage retracts edge-opened drawers naturally.
    pub fn handle_cursor_edge(
        &mut self,
        cursor: Option<iced::Point>,
        win: iced::Size,
        engine: Option<&Engine>,
    ) {
        let Some(p) = cursor else { return };
        let w = if win.width > 120.0 { win.width } else { 1440.0 };
        let h = if win.height > 120.0 { win.height } else { 900.0 };
        let in_y = p.y >= (h * 0.5 - 175.0) && p.y <= (h * 0.5 + 175.0);
        if !self.open {
            if p.x >= w - 18.0 && in_y {
                self.open = true;
                self.edge_opened = true;
                self.anim_at = Instant::now();
                if let Some(e) = engine {
                    self.reload_sync(e, None);
                }
            }
        } else if self.edge_opened
            && self.anim_t > 0.45
            && p.x < (w - DRAWER_W - 56.0)
            && !self.busy
            && self.srv_name.is_empty()
            && self.srv_ip.is_empty()
        {
            self.open = false;
            self.edge_opened = false;
            self.anim_at = Instant::now();
        }
    }

    pub fn set_selected_instance(&mut self, engine: &Engine, id: Option<&str>) {
        self.reload_sync(engine, id);
    }

    pub fn reload_sync(&mut self, engine: &Engine, preferred_id: Option<&str>) {
        let paths = engine.paths();
        self.instances = ops::items(engine);
        let pick_id = preferred_id
            .map(str::to_string)
            .or_else(|| self.selected.as_ref().map(|x| x.id.clone()))
            .or_else(|| ops::default_instance_id(engine));
        self.selected = pick_id
            .as_deref()
            .and_then(|id| self.instances.iter().find(|it| it.id == id).cloned())
            .or_else(|| self.instances.first().cloned());

        self.playtime = home::playtime_week(paths);
        self.shots = home::list_screenshots(paths, 8);
        let valid_paths: std::collections::HashSet<&str> = self.shots.iter().map(|s| s.path.as_str()).collect();
        self.shot_thumbs.retain(|k, _| valid_paths.contains(k.as_str()));
        for s in &self.shots {
            if !self.shot_thumbs.contains_key(&s.path) {
                self.shot_thumbs.insert(s.path.clone(), Handle::from_path(&s.path));
            }
        }

        if let Some(sel) = &self.selected {
            self.worlds = maps::installed(paths, &sel.id);
            self.servers = packs::list_servers(paths, &sel.id);
            self.resourcepacks = packs::list_resourcepacks(paths, &sel.id);
            self.shaderpacks = packs::list_shaderpacks(paths, &sel.id);
            self.mod_files = modrinth::list_mod_files_sync(paths, &sel.id);
        } else {
            self.worlds.clear();
            self.servers.clear();
            self.resourcepacks.clear();
            self.shaderpacks.clear();
            self.mod_files.clear();
        }
    }

    pub fn update(&mut self, engine: &Arc<Engine>, m: Msg) -> (Task<Msg>, Out) {
        match m {
            Msg::Toggle => {
                self.open = !self.open;
                self.edge_opened = false;
                self.anim_at = Instant::now();
                if self.open {
                    self.reload_sync(engine, None);
                }
            }
            Msg::Close => {
                self.open = false;
                self.edge_opened = false;
                self.anim_at = Instant::now();
            }
            Msg::Tab(t) => {
                self.tab = t;
                self.reload_sync(engine, None);
            }
            Msg::PickInstance(item) => {
                self.selected = Some(item.clone());
                self.reload_sync(engine, Some(&item.id));
            }
            Msg::PackKind(k) => self.pack_kind = k,
            Msg::News(items) => {
                if !items.is_empty() {
                    self.news = items;
                }
            }
            Msg::RefreshLocal => self.reload_sync(engine, None),
            Msg::AddWorldZip => {
                if self.busy || self.selected.is_none() {
                    return (Task::none(), Out::None);
                }
                return (
                    Task::perform(
                        async { rfd::AsyncFileDialog::new().add_filter("World archive", &["zip"]).pick_file().await.map(|f| f.path().to_path_buf()) },
                        Msg::PickedWorld,
                    ),
                    Out::None,
                );
            }
            Msg::AddWorldFolder => {
                if self.busy || self.selected.is_none() {
                    return (Task::none(), Out::None);
                }
                return (
                    Task::perform(
                        async { rfd::AsyncFileDialog::new().pick_folder().await.map(|f| f.path().to_path_buf()) },
                        Msg::PickedWorld,
                    ),
                    Out::None,
                );
            }
            Msg::PickedWorld(Some(path)) => {
                let Some(sel) = &self.selected else { return (Task::none(), Out::None) };
                self.busy = true;
                let paths = engine.paths().clone();
                let id = sel.id.clone();
                let pstr = path.display().to_string();
                return (
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || maps::install_path(&paths, &id, &pstr))
                                .await
                                .map_err(|e| ops::err(e))?
                                .map_err(ops::err)
                        },
                        Msg::WorldAdded,
                    ),
                    Out::None,
                );
            }
            Msg::PickedWorld(None) => {}
            Msg::WorldAdded(res) => {
                self.busy = false;
                match res {
                    Ok(name) => {
                        self.reload_sync(engine, None);
                        self.note = Some(Ok(format!("World '{name}' added")));
                    }
                    Err(e) => self.note = Some(Err(e)),
                }
            }
            Msg::PlayWorld(world) => {
                if let Some(sel) = &self.selected {
                    return (Task::none(), Out::LaunchQuickPlay(sel.id.clone(), QuickPlay::Singleplayer(world)));
                }
            }
            Msg::RemoveWorld(world) => {
                if let Some(sel) = &self.selected {
                    match maps::remove(engine.paths(), &sel.id, &world) {
                        Ok(()) => {
                            self.reload_sync(engine, None);
                            self.note = Some(Ok(format!("Removed world '{world}'")));
                        }
                        Err(e) => self.note = Some(Err(ops::err(e))),
                    }
                }
            }
            Msg::OpenWorldDir => {
                if let Some(sel) = &self.selected {
                    if let Err(e) = ops::open_instance_sub(engine, &sel.id, "worlds") {
                        self.note = Some(Err(e));
                    }
                }
            }
            Msg::SrvName(v) => self.srv_name = v,
            Msg::SrvIp(v) => self.srv_ip = v,
            Msg::AddServer => {
                if let Some(sel) = &self.selected {
                    match packs::add_server(engine.paths(), &sel.id, &self.srv_name, &self.srv_ip) {
                        Ok(()) => {
                            self.srv_name.clear();
                            self.srv_ip.clear();
                            self.reload_sync(engine, None);
                            self.note = Some(Ok("Added server to servers.dat".into()));
                        }
                        Err(e) => self.note = Some(Err(ops::err(e))),
                    }
                }
            }
            Msg::JoinServer(ip) => {
                if let Some(sel) = &self.selected {
                    return (Task::none(), Out::LaunchQuickPlay(sel.id.clone(), QuickPlay::Multiplayer(ip)));
                }
            }
            Msg::RemoveServer(idx) => {
                if let Some(sel) = &self.selected {
                    match packs::remove_server(engine.paths(), &sel.id, idx) {
                        Ok(()) => {
                            self.reload_sync(engine, None);
                            self.note = Some(Ok("Removed server".into()));
                        }
                        Err(e) => self.note = Some(Err(ops::err(e))),
                    }
                }
            }
            Msg::AddPackZip => {
                if self.busy || self.selected.is_none() {
                    return (Task::none(), Out::None);
                }
                let title = if self.pack_kind == PackKind::Resource { "Resource Pack" } else { "Shader Pack" };
                return (
                    Task::perform(
                        async move { rfd::AsyncFileDialog::new().add_filter(title, &["zip"]).pick_file().await.map(|f| f.path().to_path_buf()) },
                        Msg::PickedPack,
                    ),
                    Out::None,
                );
            }
            Msg::AddPackFolder => {
                if self.busy || self.selected.is_none() {
                    return (Task::none(), Out::None);
                }
                return (
                    Task::perform(
                        async { rfd::AsyncFileDialog::new().pick_folder().await.map(|f| f.path().to_path_buf()) },
                        Msg::PickedPack,
                    ),
                    Out::None,
                );
            }
            Msg::PickedPack(Some(path)) => {
                let Some(sel) = &self.selected else { return (Task::none(), Out::None) };
                self.busy = true;
                let paths = engine.paths().clone();
                let id = sel.id.clone();
                let kind = self.pack_kind;
                return (
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || match kind {
                                PackKind::Resource => packs::install_resourcepack(&paths, &id, &path),
                                PackKind::Shader => packs::install_shaderpack(&paths, &id, &path),
                            })
                            .await
                            .map_err(|e| ops::err(e))?
                            .map_err(ops::err)
                        },
                        Msg::PackAdded,
                    ),
                    Out::None,
                );
            }
            Msg::PickedPack(None) => {}
            Msg::PackAdded(res) => {
                self.busy = false;
                match res {
                    Ok(name) => {
                        self.reload_sync(engine, None);
                        self.note = Some(Ok(format!("Installed '{name}'")));
                    }
                    Err(e) => self.note = Some(Err(e)),
                }
            }
            Msg::RemovePack(name) => {
                if let Some(sel) = &self.selected {
                    let res = match self.pack_kind {
                        PackKind::Resource => packs::remove_resourcepack(engine.paths(), &sel.id, &name),
                        PackKind::Shader => packs::remove_shaderpack(engine.paths(), &sel.id, &name),
                    };
                    match res {
                        Ok(()) => {
                            self.reload_sync(engine, None);
                            self.note = Some(Ok(format!("Removed '{name}'")));
                        }
                        Err(e) => self.note = Some(Err(ops::err(e))),
                    }
                }
            }
            Msg::OpenPackDir => {
                if let Some(sel) = &self.selected {
                    let key = if self.pack_kind == PackKind::Resource { "resourcepacks" } else { "shaderpacks" };
                    if let Err(e) = ops::open_instance_sub(engine, &sel.id, key) {
                        self.note = Some(Err(e));
                    }
                }
            }
            Msg::OpenShot(p) => {
                if let Err(e) = open::that(&p) {
                    self.note = Some(Err(ops::err(e)));
                }
            }
            Msg::OpenShotsDir => {
                if let Some(sel) = &self.selected {
                    if let Err(e) = ops::open_instance_sub(engine, &sel.id, "screenshots") {
                        self.note = Some(Err(e));
                    }
                }
            }
            Msg::OpenConsole(id) => return (Task::none(), Out::OpenConsole(id)),
            Msg::StopInst(id) => return (Task::none(), Out::StopInst(id)),
            Msg::AddModJars => {
                if self.busy || self.selected.is_none() {
                    return (Task::none(), Out::None);
                }
                return (
                    Task::perform(
                        async {
                            rfd::AsyncFileDialog::new()
                                .add_filter("Mod JAR", &["jar"])
                                .pick_files()
                                .await
                                .unwrap_or_default()
                                .into_iter()
                                .map(|f| f.path().to_path_buf())
                                .collect()
                        },
                        Msg::PickedModJars,
                    ),
                    Out::None,
                );
            }
            Msg::PickedModJars(paths_list) => {
                if paths_list.is_empty() {
                    return (Task::none(), Out::None);
                }
                let Some(sel) = &self.selected else {
                    return (Task::none(), Out::None);
                };
                self.busy = true;
                let paths = engine.paths().clone();
                let id = sel.id.clone();
                return (
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || modrinth::install_jar_files(&paths, &id, &paths_list))
                                .await
                                .map_err(|e| ops::err(e))?
                                .map_err(ops::err)
                        },
                        Msg::ModJarsAdded,
                    ),
                    Out::None,
                );
            }
            Msg::ModJarsAdded(res) => {
                self.busy = false;
                match res {
                    Ok(added) => {
                        let running = self.selected.as_ref().is_some_and(|s| engine.is_running(&s.id));
                        let suffix = if running { " (relaunch game to load)" } else { "" };
                        self.reload_sync(engine, None);
                        self.note = Some(Ok(format!("Added {} mod(s){suffix}", added.len())));
                    }
                    Err(e) => self.note = Some(Err(e)),
                }
            }
            Msg::ToggleMod(file, on) => {
                if self.busy {
                    return (Task::none(), Out::None);
                }
                if let Some((id, running)) = self.selected.as_ref().map(|s| (s.id.clone(), engine.is_running(&s.id))) {
                    self.busy = true;
                    let paths = engine.paths().clone();
                    return (
                        Task::perform(
                            tokio::task::spawn_blocking(move || {
                                modrinth::set_mod_enabled(&paths, &id, &file, on)
                                    .map(|()| {
                                        let suffix = if running { " (relaunch game to apply)" } else { "" };
                                        format!("{} {file}{suffix}", if on { "Enabled" } else { "Disabled" })
                                    })
                                    .map_err(ops::err)
                            }),
                            |res| match res {
                                Ok(r) => Msg::ModMutated(r),
                                Err(e) => Msg::ModMutated(Err(e.to_string())),
                            },
                        ),
                        Out::None,
                    );
                }
            }
            Msg::RemoveMod(file) => {
                if self.busy {
                    return (Task::none(), Out::None);
                }
                if let Some((id, running)) = self.selected.as_ref().map(|s| (s.id.clone(), engine.is_running(&s.id))) {
                    self.busy = true;
                    let paths = engine.paths().clone();
                    return (
                        Task::perform(
                            tokio::task::spawn_blocking(move || {
                                modrinth::remove_mod(&paths, &id, &file)
                                    .map(|()| {
                                        let suffix = if running { " (takes effect on relaunch)" } else { "" };
                                        format!("Removed {file}{suffix}")
                                    })
                                    .map_err(ops::err)
                            }),
                            |res| match res {
                                Ok(r) => Msg::ModMutated(r),
                                Err(e) => Msg::ModMutated(Err(e.to_string())),
                            },
                        ),
                        Out::None,
                    );
                }
            }
            Msg::ModMutated(res) => {
                self.busy = false;
                match res {
                    Ok(msg) => {
                        self.reload_sync(engine, None);
                        self.note = Some(Ok(msg));
                    }
                    Err(e) => self.note = Some(Err(e)),
                }
            }
            Msg::OpenModsBrowser => {
                if let Some(sel) = &self.selected {
                    return (Task::none(), Out::OpenMods(sel.id.clone()));
                }
            }
            Msg::OpenModsDir => {
                if let Some(sel) = &self.selected {
                    if let Err(e) = ops::open_instance_sub(engine, &sel.id, "mods") {
                        self.note = Some(Err(e));
                    }
                }
            }
            Msg::ShareLog(id) => {
                if self.busy {
                    return (Task::none(), Out::None);
                }
                self.busy = true;
                let paths = engine.paths().clone();
                return (
                    Task::perform(
                        async move {
                            let content = tokio::task::spawn_blocking(move || {
                                let logs = smcraft_core::logs::list_logs(&paths, &id);
                                let target = logs
                                    .iter()
                                    .find(|l| l.kind == "game" && l.name == "latest.log")
                                    .or_else(|| logs.iter().find(|l| l.kind == "crash"))
                                    .or_else(|| logs.first())
                                    .ok_or_else(|| "No logs found for this instance".to_string())?;
                                smcraft_core::logs::read_log(&paths, &id, &target.kind, &target.name)
                                    .map_err(ops::err)
                            })
                            .await
                            .map_err(ops::err)??;
                            smcraft_core::logs::upload_mclogs(&content).await.map_err(ops::err)
                        },
                        Msg::LogShared,
                    ),
                    Out::None,
                );
            }
            Msg::LogShared(res) => {
                self.busy = false;
                match res {
                    Ok(url) => {
                        self.note = Some(Ok(format!("Uploaded & copied: {url}")));
                        return (iced::clipboard::write(url), Out::None);
                    }
                    Err(e) => self.note = Some(Err(e)),
                }
            }
        }
        (Task::none(), Out::None)
    }

    pub fn view<'a>(
        &'a self,
        engine: Option<&'a Engine>,
        run: &'a Run,
        started: &'a HashMap<String, Instant>,
        running_ids: &[String],
    ) -> Element<'a, Msg> {
        let ease_t = 1.0 - (1.0 - self.anim_t.clamp(0.0, 1.0)).powi(3);
        let any_live = !running_ids.is_empty();

        // Prominent centered OLED edge notch (widens cleanly on hover/open)
        let grip_bar = container(Space::new())
            .width(4)
            .height(128)
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(1.0, 1.0, 1.0, if self.open { 1.0 } else { 0.90 }))),
                border: iced::Border {
                    radius: 999.0.into(),
                    ..Default::default()
                },
                shadow: iced::Shadow {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.65),
                    offset: iced::Vector::ZERO,
                    blur_radius: 12.0,
                },
                ..Default::default()
            });

        let notch_handle = button(
            container(
                column![
                    if any_live {
                        Element::from(container(Space::new()).width(6).height(6).style(theme::dot(Color::WHITE)))
                    } else {
                        Element::from(Space::new().height(0))
                    },
                    grip_bar,
                ]
                .spacing(12)
                .align_x(iced::Center),
            )
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .center_y(Fill),
        )
        .width(if self.open { 18 } else { 16 })
        .height(340)
        .padding(0)
        .style(move |_, s| {
            let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(iced::Background::Color(Color::from_rgba(0.03, 0.03, 0.04, 0.98))),
                text_color: Color::WHITE,
                border: iced::Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, if hover || self.open { 1.0 } else { 0.85 }),
                    width: 1.75,
                    radius: iced::border::Radius {
                        top_left: 14.0,
                        bottom_left: 14.0,
                        top_right: 0.0,
                        bottom_right: 0.0,
                    },
                },
                shadow: iced::Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.92),
                    offset: iced::Vector::new(-6.0, 0.0),
                    blur_radius: 22.0,
                },
                ..Default::default()
            }
        })
        .on_press(Msg::Toggle);

        let arrow_holder = container(notch_handle)
            .height(Fill)
            .center_y(Fill);

        if ease_t <= 0.01 && !self.open {
            return row![Space::new().width(Fill), arrow_holder]
                .width(Fill)
                .height(Fill)
                .into();
        }

        let panel_w = (DRAWER_W * ease_t).max(32.0);
        let tab_btn = |lbl: &'a str, t: DrawerTab| -> Element<'a, Msg> {
            button(text(lbl).size(11.0).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None))
                .padding([5, 9])
                .style(theme::gchip(self.tab == t))
                .on_press(Msg::Tab(t))
                .into()
        };

        let header = column![
            row![
                text("LAUNCHER HUB").size(12).font(theme::bold()).color(Color::WHITE).width(Fill),
                button(icons::icon("x", 13.0, Color::WHITE)).padding([4, 7]).style(theme::ghost_btn).on_press(Msg::Close),
            ]
            .align_y(iced::Center),
            row![
                tab_btn("Activity", DrawerTab::Activity),
                tab_btn("Worlds", DrawerTab::Worlds),
                tab_btn("Servers", DrawerTab::Servers),
                tab_btn("Packs", DrawerTab::Packs),
                tab_btn("Mods", DrawerTab::Mods),
            ]
            .spacing(5),
        ]
        .spacing(10);

        let mut inst_bar: Element<'a, Msg> = Space::new().height(0).into();
        if self.tab != DrawerTab::Activity && !self.instances.is_empty() {
            let live_lbl = self
                .selected
                .as_ref()
                .filter(|s| engine.is_some_and(|e| e.is_running(&s.id)));
            let mut r = row![
                text("Profile").size(11).color(theme::MUTED),
                pick_list(self.instances.as_slice(), self.selected.as_ref(), Msg::PickInstance)
                    .padding([5, 9])
                    .text_size(11.5)
                    .width(Fill)
                    .style(theme::pick),
            ]
            .spacing(8)
            .align_y(iced::Center);
            if live_lbl.is_some() {
                r = r.push(
                    container(text("LIVE").size(9.5).font(theme::bold()).color(Color::BLACK))
                        .padding([2, 7])
                        .style(theme::live_badge),
                );
            }
            inst_bar = r.into();
        }

        let body: Element<'a, Msg> = match self.tab {
            DrawerTab::Activity => self.view_activity(engine, run, started, running_ids),
            DrawerTab::Worlds => self.view_worlds(engine),
            DrawerTab::Servers => self.view_servers(engine),
            DrawerTab::Packs => self.view_packs(),
            DrawerTab::Mods => self.view_mods(),
        };

        let panel_content = column![
            header,
            inst_bar,
            container(Space::new()).width(Fill).height(1).style(theme::hairline),
            scrollable(container(body).padding(iced::Padding { right: 6.0, ..Default::default() }).width(Fill)).height(Fill),
        ]
        .spacing(12)
        .width(Fill)
        .height(Fill);

        let panel_shell = container(panel_content)
            .padding(16)
            .width(Fill)
            .height(Fill)
            .style(|_| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.97))),
                border: iced::Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.36),
                    width: 1.5,
                    radius: 18.0.into(),
                },
                shadow: iced::Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.92),
                    offset: iced::Vector::new(-14.0, 18.0),
                    blur_radius: 48.0,
                },
                ..Default::default()
            });

        let panel = container(panel_shell)
            .width(panel_w)
            .height(Fill)
            .padding(iced::Padding { top: 14.0, right: 14.0, bottom: 14.0, left: 0.0 })
            .clip(true);

        let click_scrim: Element<'a, Msg> = if self.open {
            button(Space::new().width(Fill).height(Fill))
                .padding(0)
                .style(move |_, _| button::Style {
                    background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.68 * ease_t))),
                    border: iced::Border::default(),
                    ..Default::default()
                })
                .on_press(Msg::Close)
                .into()
        } else {
            Space::new().width(Fill).height(Fill).into()
        };

        row![click_scrim, arrow_holder, panel]
            .width(Fill)
            .height(Fill)
            .into()
    }

    fn view_activity<'a>(
        &'a self,
        engine: Option<&'a Engine>,
        run: &'a Run,
        started: &'a HashMap<String, Instant>,
        running_ids: &[String],
    ) -> Element<'a, Msg> {
        let mut col = column![].spacing(14).width(Fill);

        // 1) Active sessions card (replaces top launch #notch cleanly)
        if !running_ids.is_empty() {
            let mut s_list = column![text("ACTIVE SESSIONS").size(10.5).font(theme::bold()).color(theme::MUTED)].spacing(6);
            for id in running_ids {
                let name = engine.and_then(|e| e.store.get_instance(id).ok()).map(|i| i.name).unwrap_or_else(|| id.clone());
                let ram_gb = engine.and_then(|e| e.store.get_instance(id).ok()).map(|i| i.max_ram_mb as f32 / 1024.0).unwrap_or(4.0);
                let secs = started.get(id).map(|t| t.elapsed().as_secs()).unwrap_or(0);
                let detail = run.states.get(id).map(|s| s.detail.as_str()).unwrap_or("Running");
                s_list = s_list.push(
                    container(
                        row![
                            container(Space::new()).width(8).height(8).style(theme::dot(Color::WHITE)),
                            column![
                                text(name).size(13).font(theme::bold()),
                                text(format!("{detail} · {ram_gb:.1} GB · {}:{:02}", secs / 60, secs % 60)).size(11).color(theme::MUTED),
                            ]
                            .spacing(2)
                            .width(Fill),
                            button(text("Console").size(10.5).font(theme::bold())).padding([4, 9]).style(theme::mini_btn).on_press(Msg::OpenConsole(id.clone())),
                            button(text("Share").size(10.5).font(theme::bold())).padding([4, 9]).style(theme::mini_btn).on_press_maybe((!self.busy).then(|| Msg::ShareLog(id.clone()))),
                            button(text("Stop").size(10.5).font(theme::bold())).padding([4, 9]).style(theme::notch_stop_btn).on_press(Msg::StopInst(id.clone())),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .padding([8, 10])
                    .style(theme::tile),
                );
            }
            col = col.push(container(s_list).padding(12).width(Fill).style(theme::box2));
        }

        if let Some(sel) = &self.selected {
            let log_card = container(
                row![
                    column![
                        text("SHARE LOG (MCLO.GS)").size(10.5).font(theme::bold()).color(theme::MUTED),
                        text(format!("Redacts usernames & tokens · {}", sel.label)).size(11).color(theme::DIM),
                    ]
                    .spacing(2)
                    .width(Fill),
                    button(text(if self.busy { "Uploading…" } else { "Upload & Copy" }).size(10.5).font(theme::bold()))
                        .padding([5, 10])
                        .style(theme::mini_btn)
                        .on_press_maybe((!self.busy).then(|| Msg::ShareLog(sel.id.clone()))),
                ]
                .spacing(8)
                .align_y(iced::Center),
            )
            .padding([10, 12])
            .width(Fill)
            .style(theme::box2);
            col = col.push(log_card);
        }

        // 2) Playtime (Last 7 Days)
        let total_secs: u64 = self.playtime.iter().map(|d| d.secs).sum();
        let max_secs = self.playtime.iter().map(|d| d.secs).max().unwrap_or(0).max(1);
        let mut bars = row![].spacing(6).align_y(iced::alignment::Vertical::Bottom).height(72);
        for d in &self.playtime {
            let frac = (d.secs as f32 / max_secs as f32).clamp(0.06, 1.0);
            let h = (frac * 46.0).round();
            let day_short = d.date.get(5..10).unwrap_or(&d.date);
            bars = bars.push(
                column![
                    container(Space::new()).width(18).height(h).style(move |_| container::Style {
                        background: Some(iced::Background::Color(Color::from_rgba(1.0, 1.0, 1.0, if d.secs > 0 { 0.85 } else { 0.16 }))),
                        border: iced::Border { radius: 4.0.into(), ..Default::default() },
                        ..Default::default()
                    }),
                    text(day_short.to_string()).size(9).color(theme::DIM),
                ]
                .spacing(4)
                .align_x(iced::Center)
                .width(Fill),
            );
        }
        let pt_head = row![
            text("PLAYTIME (7 DAYS)").size(10.5).font(theme::bold()).color(theme::MUTED).width(Fill),
            text(fmt_dur(total_secs)).size(11.5).font(theme::bold()).color(Color::WHITE),
        ];
        col = col.push(container(column![pt_head, bars].spacing(10)).padding(12).width(Fill).style(theme::box2));

        // 3) Screenshots Gallery
        let mut shot_col = column![
            row![
                text("SCREENSHOTS").size(10.5).font(theme::bold()).color(theme::MUTED).width(Fill),
                button(text("Open Folder").size(10.5).font(theme::bold())).padding([3, 9]).style(theme::mini_btn).on_press(Msg::OpenShotsDir),
            ]
            .align_y(iced::Center)
        ]
        .spacing(8);
        if self.shots.is_empty() {
            shot_col = shot_col.push(text("No screenshots taken yet (press F2 in-game).").size(11.5).color(theme::DIM));
        } else {
            for s in self.shots.iter().take(6) {
                let thumb: Element<'a, Msg> = match self.shot_thumbs.get(&s.path) {
                    Some(h) => image(h.clone()).width(78).height(44).content_fit(iced::ContentFit::Cover).border_radius(6.0).into(),
                    None => container(Space::new()).width(78).height(44).style(theme::tile).into(),
                };
                shot_col = shot_col.push(
                    button(
                        row![
                            thumb,
                            column![
                                text(&s.name).size(11.5).font(theme::bold()).color(Color::WHITE),
                                text(&s.instance).size(10).color(theme::DIM),
                            ]
                            .spacing(2)
                            .width(Fill),
                            icons::icon("arrow-right", 12.0, theme::MUTED),
                        ]
                        .spacing(10)
                        .align_y(iced::Center),
                    )
                    .width(Fill)
                    .padding([6, 8])
                    .style(theme::row_btn(false))
                    .on_press(Msg::OpenShot(s.path.clone())),
                );
            }
        }
        col = col.push(container(shot_col).padding(12).width(Fill).style(theme::box2));

        // 4) Minecraft Activities / News
        let mut news_col = column![text("MINECRAFT ACTIVITY").size(10.5).font(theme::bold()).color(theme::MUTED)].spacing(6);
        if self.news.is_empty() {
            news_col = news_col.push(text("Connect online to view latest Java Edition patch notes.").size(11.5).color(theme::DIM));
        } else {
            for n in &self.news {
                news_col = news_col.push(
                    container(
                        column![
                            text(&n.title).size(12).font(theme::bold()).color(Color::WHITE),
                            text(format!("{} · {}", n.version, n.kind)).size(10.5).color(theme::MUTED),
                        ]
                        .spacing(2),
                    )
                    .padding([7, 9])
                    .width(Fill)
                    .style(theme::tile),
                );
            }
        }
        col = col.push(container(news_col).padding(12).width(Fill).style(theme::box2));

        col.into()
    }

    fn view_worlds<'a>(&'a self, engine: Option<&'a Engine>) -> Element<'a, Msg> {
        let mut col = column![].spacing(12).width(Fill);
        let actions = row![
            button(text(if self.busy { "Installing…" } else { "+ Add World (.zip)" }).size(11.5).font(theme::bold()))
                .padding([7, 11])
                .style(theme::btn_primary)
                .on_press_maybe((!self.busy && self.selected.is_some()).then_some(Msg::AddWorldZip)),
            button(text("+ Add Folder").size(11.5).font(theme::bold()))
                .padding([7, 11])
                .style(theme::sec_btn)
                .on_press_maybe((!self.busy && self.selected.is_some()).then_some(Msg::AddWorldFolder)),
            button(text("Folder").size(11.5).font(theme::bold()))
                .padding([7, 10])
                .style(theme::mini_btn)
                .on_press(Msg::OpenWorldDir),
        ]
        .spacing(8);
        col = col.push(actions);
        col = col.push(
            text("Works even while the game is running. Click Play to launch straight into a world.")
                .size(11)
                .color(theme::DIM),
        );

        let running_selected = self
            .selected
            .as_ref()
            .is_some_and(|s| engine.is_some_and(|e| e.is_running(&s.id)));

        if self.worlds.is_empty() {
            col = col.push(
                container(text("No worlds in saves/ yet for this profile.").size(12).color(theme::MUTED))
                    .padding(16)
                    .width(Fill)
                    .style(theme::box2),
            );
        } else {
            for w in &self.worlds {
                let join_lbl = if running_selected { "Relaunch & Play" } else { "Play World" };
                col = col.push(
                    container(
                        row![
                            column![
                                text(w).size(13).font(theme::bold()).color(Color::WHITE),
                                text("Singleplayer save").size(10.5).color(theme::DIM),
                            ]
                            .spacing(2)
                            .width(Fill),
                            button(text(join_lbl).size(11).font(theme::bold()))
                                .padding([5, 10])
                                .style(theme::btn_primary)
                                .on_press(Msg::PlayWorld(w.clone())),
                            button(icons::icon("trash", 12.0, theme::DANGER))
                                .padding([6, 8])
                                .style(theme::ghost_btn)
                                .on_press(Msg::RemoveWorld(w.clone())),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .padding([9, 11])
                    .width(Fill)
                    .style(theme::box2),
                );
            }
        }
        col.into()
    }

    fn view_servers<'a>(&'a self, engine: Option<&'a Engine>) -> Element<'a, Msg> {
        let mut col = column![].spacing(12).width(Fill);
        let add_box = container(
            column![
                text("ADD SERVER TO SERVERS.DAT").size(10.5).font(theme::bold()).color(theme::MUTED),
                text_input("Server name (e.g. Survival SMP)", &self.srv_name)
                    .style(theme::input)
                    .padding([7, 10])
                    .size(12.5)
                    .on_input(Msg::SrvName),
                row![
                    text_input("Address (e.g. mc.hypixel.net)", &self.srv_ip)
                        .style(theme::input)
                        .padding([7, 10])
                        .size(12.5)
                        .on_input(Msg::SrvIp)
                        .on_submit(Msg::AddServer)
                        .width(Fill),
                    button(text("Add").size(12).font(theme::bold()))
                        .padding([7, 14])
                        .style(theme::btn_primary)
                        .on_press_maybe((self.selected.is_some() && !self.srv_ip.trim().is_empty()).then_some(Msg::AddServer)),
                ]
                .spacing(8)
                .align_y(iced::Center),
                text("Editable anytime, even while the game is running. Join launches straight in.")
                    .size(10.5)
                    .color(theme::DIM),
            ]
            .spacing(8),
        )
        .padding(12)
        .width(Fill)
        .style(theme::box2);
        col = col.push(add_box);

        let running_selected = self
            .selected
            .as_ref()
            .is_some_and(|s| engine.is_some_and(|e| e.is_running(&s.id)));

        if self.servers.is_empty() {
            col = col.push(
                container(text("No servers in servers.dat for this profile yet.").size(12).color(theme::MUTED))
                    .padding(16)
                    .width(Fill)
                    .style(theme::box2),
            );
        } else {
            for (idx, srv) in self.servers.iter().enumerate() {
                let join_lbl = if running_selected { "Relaunch & Join" } else { "Join Server" };
                col = col.push(
                    container(
                        row![
                            column![
                                text(&srv.name).size(13).font(theme::bold()).color(Color::WHITE),
                                text(&srv.ip).size(11).color(theme::MUTED),
                            ]
                            .spacing(2)
                            .width(Fill),
                            button(text(join_lbl).size(11).font(theme::bold()))
                                .padding([5, 10])
                                .style(theme::btn_primary)
                                .on_press(Msg::JoinServer(srv.ip.clone())),
                            button(icons::icon("trash", 12.0, theme::DANGER))
                                .padding([6, 8])
                                .style(theme::ghost_btn)
                                .on_press(Msg::RemoveServer(idx)),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .padding([9, 11])
                    .width(Fill)
                    .style(theme::box2),
                );
            }
        }
        col.into()
    }

    fn view_packs<'a>(&'a self) -> Element<'a, Msg> {
        let mut col = column![].spacing(12).width(Fill);
        let toggle = row![
            button(text("Resource Packs").size(11.5).font(theme::bold()))
                .padding([6, 12])
                .style(theme::gchip(self.pack_kind == PackKind::Resource))
                .on_press(Msg::PackKind(PackKind::Resource)),
            button(text("Shader Packs").size(11.5).font(theme::bold()))
                .padding([6, 12])
                .style(theme::gchip(self.pack_kind == PackKind::Shader))
                .on_press(Msg::PackKind(PackKind::Shader)),
        ]
        .spacing(8);
        col = col.push(toggle);

        let actions = row![
            button(text(if self.busy { "Installing…" } else { "+ Add .zip" }).size(11.5).font(theme::bold()))
                .padding([7, 11])
                .style(theme::btn_primary)
                .on_press_maybe((!self.busy && self.selected.is_some()).then_some(Msg::AddPackZip)),
            button(text("+ Add Folder").size(11.5).font(theme::bold()))
                .padding([7, 11])
                .style(theme::sec_btn)
                .on_press_maybe((!self.busy && self.selected.is_some()).then_some(Msg::AddPackFolder)),
            button(text("Folder").size(11.5).font(theme::bold()))
                .padding([7, 10])
                .style(theme::mini_btn)
                .on_press(Msg::OpenPackDir),
        ]
        .spacing(8);
        col = col.push(actions);
        col = col.push(text("Add or remove packs freely even while Minecraft is open.").size(11).color(theme::DIM));

        let items = if self.pack_kind == PackKind::Resource { &self.resourcepacks } else { &self.shaderpacks };
        if items.is_empty() {
            let what = if self.pack_kind == PackKind::Resource { "resourcepacks" } else { "shaderpacks" };
            col = col.push(
                container(text(format!("No files in {what}/ yet for this profile.")).size(12).color(theme::MUTED))
                    .padding(16)
                    .width(Fill)
                    .style(theme::box2),
            );
        } else {
            for p in items {
                let sz = if p.size_bytes >= (1 << 20) {
                    format!("{:.1} MB", p.size_bytes as f64 / (1u64 << 20) as f64)
                } else {
                    format!("{} KB", (p.size_bytes >> 10).max(1))
                };
                col = col.push(
                    container(
                        row![
                            column![
                                text(&p.name).size(12.5).font(theme::bold()).color(Color::WHITE),
                                text(format!("{sz} · {}", if p.is_dir { "Folder" } else { "Archive" })).size(10.5).color(theme::DIM),
                            ]
                            .spacing(2)
                            .width(Fill),
                            button(icons::icon("trash", 12.0, theme::DANGER))
                                .padding([6, 8])
                                .style(theme::ghost_btn)
                                .on_press(Msg::RemovePack(p.name.clone())),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .padding([8, 11])
                    .width(Fill)
                    .style(theme::box2),
                );
            }
        }
        col.into()
    }

    fn view_mods<'a>(&'a self) -> Element<'a, Msg> {
        let mut col = column![].spacing(12).width(Fill);
        let actions = row![
            button(text(if self.busy { "Adding…" } else { "+ Add .jar" }).size(11.5).font(theme::bold()))
                .padding([7, 11])
                .style(theme::btn_primary)
                .on_press_maybe((!self.busy && self.selected.is_some()).then_some(Msg::AddModJars)),
            button(text("Browse Mods").size(11.5).font(theme::bold()))
                .padding([7, 11])
                .style(theme::sec_btn)
                .on_press_maybe(self.selected.is_some().then_some(Msg::OpenModsBrowser)),
            button(text("Folder").size(11.5).font(theme::bold()))
                .padding([7, 10])
                .style(theme::mini_btn)
                .on_press_maybe(self.selected.is_some().then_some(Msg::OpenModsDir)),
        ]
        .spacing(8);
        col = col.push(actions);
        col = col.push(
            text("Add .jar files or browse Modrinth/CurseForge anytime (new mods apply on relaunch).")
                .size(11)
                .color(theme::DIM),
        );

        if self.mod_files.is_empty() {
            col = col.push(
                container(text("No mods in mods/ yet for this profile.").size(12).color(theme::MUTED))
                    .padding(16)
                    .width(Fill)
                    .style(theme::box2),
            );
        } else {
            for m in &self.mod_files {
                let sz = if m.size_bytes >= (1 << 20) {
                    format!("{:.1} MB", m.size_bytes as f64 / (1u64 << 20) as f64)
                } else {
                    format!("{} KB", (m.size_bytes >> 10).max(1))
                };
                let label = m.filename.strip_suffix(".disabled").unwrap_or(&m.filename);
                col = col.push(
                    container(
                        row![
                            column![
                                text(label).size(12).font(theme::bold()).color(if m.enabled { Color::WHITE } else { theme::DIM }),
                                text(format!("{sz} · {}", if m.enabled { "Enabled" } else { "Disabled" }))
                                    .size(10.5)
                                    .color(theme::DIM),
                            ]
                            .spacing(2)
                            .width(Fill),
                            button(text(if m.enabled { "On" } else { "Off" }).size(10.5).font(theme::bold()))
                                .padding([4, 10])
                                .style(theme::gchip(m.enabled))
                                .on_press_maybe((!self.busy).then_some(Msg::ToggleMod(m.filename.clone(), !m.enabled))),
                            button(icons::icon("trash", 12.0, theme::DANGER))
                                .padding([6, 8])
                                .style(theme::ghost_btn)
                                .on_press_maybe((!self.busy).then_some(Msg::RemoveMod(m.filename.clone()))),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .padding([8, 11])
                    .width(Fill)
                    .style(theme::box2),
                );
            }
        }
        col.into()
    }
}

fn fmt_dur(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}h {}m", secs / 3600, (secs % 3600) / 60)
    } else if secs >= 60 {
        format!("{}m", secs / 60)
    } else {
        format!("{secs}s")
    }
}
