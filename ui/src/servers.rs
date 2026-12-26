//! Servers page: standalone & per-instance Minecraft servers (Paper, Purpur, Fabric, Vanilla).
use crate::ops::{self, Res};
use crate::{icons, theme, Run};
use iced::widget::{
    button, checkbox, column, container, pick_list, row, scrollable, text, text_input, Space, Stack,
};
use iced::{Color, Element, Fill, Length, Task};
use solocraft_core::modrinth::{self, SearchHit, SearchQuery};
use solocraft_core::server::{
    self, InternetInfo, ServerAddon, ServerConfig, ServerEntry, ServerHost,
};
use solocraft_core::Engine;
use std::sync::Arc;

const SOFTWARE: [&str; 4] = ["paper", "purpur", "fabric", "vanilla"];
const DIFFICULTIES: [&str; 4] = ["peaceful", "easy", "normal", "hard"];
const GAMEMODES: [&str; 4] = ["survival", "creative", "adventure", "spectator"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubTab {
    Console,
    Settings,
    Properties,
    Addons,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Refresh,
    ListLoaded(Res<Vec<ServerEntry>>),
    Select(String),
    Sub(SubTab),
    // Network info
    NetLoaded(Res<InternetInfo>),
    CopyText(String, &'static str),
    // Create modal
    OpenCreate,
    CloseCreate,
    NewName(String),
    NewSoftware(String),
    NewVersion(String),
    VersionsLoaded(String, Res<Vec<String>>),
    CreateSubmit,
    Created(Res<ServerEntry>),
    // Lifecycle
    Start,
    StartDone(Res<()>),
    Stop,
    StopDone(Res<bool>),
    CmdInput(String),
    CmdSend,
    OpenFolder,
    AskDelete,
    CancelDelete,
    ConfirmDelete,
    Deleted(Res<String>),
    // Config
    CfgOnline(bool),
    CfgPort(String),
    CfgMaxPlayers(String),
    CfgEula(bool),
    CfgMotd(String),
    CfgDifficulty(String),
    CfgGamemode(String),
    CfgPvp(bool),
    CfgWhitelist(bool),
    CfgViewDist(String),
    CfgMinRam(String),
    CfgMaxRam(String),
    SaveConfig,
    ConfigSaved(Res<()>),
    // server.properties
    PropsLoaded(Res<String>),
    PropsEdit(String),
    SaveProps,
    PropsSaved(Res<()>),
    // Addons
    AddonsLoaded(Res<(String, Vec<ServerAddon>)>),
    AddonToggle(String, bool),
    AddonDelete(String),
    AddonQuery(String),
    AddonSearch,
    AddonHits(Res<Vec<SearchHit>>),
    AddonInstall(String),
    AddonDone(Res<String>),
}

#[derive(Default)]
struct CreateForm {
    open: bool,
    name: String,
    software: String,
    versions: Vec<String>,
    version: Option<String>,
    loading_versions: bool,
    busy: bool,
}

pub struct State {
    host: Arc<ServerHost>,
    servers: Vec<ServerEntry>,
    selected: Option<String>,
    tab: SubTab,
    net: Option<InternetInfo>,
    create: CreateForm,
    busy: Option<String>,
    confirm_delete: bool,
    cmd: String,
    // Config draft
    cfg_online: bool,
    cfg_port: String,
    cfg_max_players: String,
    cfg_eula: bool,
    cfg_motd: String,
    cfg_difficulty: String,
    cfg_gamemode: String,
    cfg_pvp: bool,
    cfg_whitelist: bool,
    cfg_view_dist: String,
    cfg_min_ram: String,
    cfg_max_ram: String,
    // Raw server.properties
    props: String,
    props_loaded: bool,
    // Addons
    addon_folder: String,
    addons: Vec<ServerAddon>,
    addon_query: String,
    addon_hits: Vec<SearchHit>,
    addon_searching: bool,
    note: Option<Result<String, String>>,
    clip_pending: Option<String>,
}

impl State {
    pub fn take_note(&mut self) -> Option<Result<String, String>> {
        self.note.take()
    }

    pub fn is_busy_any(&self) -> bool {
        self.servers.iter().any(|s| s.running || self.host.is_busy(&s.id))
    }

    pub fn has_modal(&self) -> bool {
        self.create.open
    }

    pub fn close_modal(&mut self) {
        if !self.create.busy {
            self.create.open = false;
        }
    }

    pub fn new(engine: &Arc<Engine>, host: Arc<ServerHost>, preselect: Option<&str>) -> (Self, Task<Msg>) {
        let mut s = State {
            host,
            servers: vec![],
            selected: preselect.map(str::to_string),
            tab: SubTab::Console,
            net: None,
            create: CreateForm {
                software: "paper".into(),
                ..Default::default()
            },
            busy: None,
            confirm_delete: false,
            cmd: String::new(),
            cfg_online: true,
            cfg_port: "25565".into(),
            cfg_max_players: "20".into(),
            cfg_eula: false,
            cfg_motd: String::new(),
            cfg_difficulty: "normal".into(),
            cfg_gamemode: "survival".into(),
            cfg_pvp: true,
            cfg_whitelist: false,
            cfg_view_dist: "10".into(),
            cfg_min_ram: "1024".into(),
            cfg_max_ram: "2048".into(),
            props: String::new(),
            props_loaded: false,
            addon_folder: "mods".into(),
            addons: vec![],
            addon_query: String::new(),
            addon_hits: vec![],
            addon_searching: false,
            note: None,
            clip_pending: None,
        };
        let t1 = s.reload_list(engine);
        let t2 = Task::perform(async { server::internet_info().await.map_err(ops::err) }, Msg::NetLoaded);
        (s, Task::batch([t1, t2]))
    }

    pub fn refresh(&mut self, engine: &Arc<Engine>) -> Task<Msg> {
        self.reload_list(engine)
    }

    pub fn refresh_status(&mut self, engine: &Engine) {
        if let Ok(list) = server::list_servers(engine.paths(), &engine.store, &self.host) {
            self.servers = list;
        }
    }

    fn reload_list(&mut self, engine: &Arc<Engine>) -> Task<Msg> {
        let e = engine.clone();
        let h = self.host.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || server::list_servers(e.paths(), &e.store, &h).map_err(ops::err))
                    .await
                    .unwrap_or_else(|e| Err(ops::err(e)))
            },
            Msg::ListLoaded,
        )
    }

    fn load_config_for(&mut self, engine: &Engine, id: &str) {
        let cfg = server::config(engine.paths(), id);
        self.cfg_online = cfg.online_mode;
        self.cfg_port = cfg.port.to_string();
        self.cfg_max_players = cfg.max_players.to_string();
        self.cfg_eula = cfg.eula_accepted;
        self.cfg_motd = cfg.motd;
        self.cfg_difficulty = cfg.difficulty;
        self.cfg_gamemode = cfg.gamemode;
        self.cfg_pvp = cfg.pvp;
        self.cfg_whitelist = cfg.whitelist;
        self.cfg_view_dist = cfg.view_distance.to_string();
        self.cfg_min_ram = cfg.min_ram_mb.to_string();
        self.cfg_max_ram = cfg.max_ram_mb.to_string();
    }

    fn load_details(&mut self, engine: &Arc<Engine>, id: &str) -> Task<Msg> {
        self.load_config_for(engine, id);
        self.confirm_delete = false;
        self.props_loaded = false;
        self.addon_hits.clear();
        let paths = engine.paths().clone();
        let store = engine.store.clone();
        let id_p = id.to_string();
        let id_a = id.to_string();
        let paths_a = paths.clone();
        let t_props = Task::perform(
            async move {
                tokio::task::spawn_blocking(move || server::read_properties(&paths, &id_p).map_err(ops::err))
                    .await
                    .unwrap_or_else(|e| Err(ops::err(e)))
            },
            Msg::PropsLoaded,
        );
        let t_addons = Task::perform(
            async move {
                tokio::task::spawn_blocking(move || server::list_addons(&paths_a, &store, &id_a).map_err(ops::err))
                    .await
                    .unwrap_or_else(|e| Err(ops::err(e)))
            },
            Msg::AddonsLoaded,
        );
        Task::batch([t_props, t_addons])
    }

    fn selected_entry(&self) -> Option<&ServerEntry> {
        let id = self.selected.as_deref()?;
        self.servers.iter().find(|s| s.id == id)
    }

    fn build_config(&self) -> Res<ServerConfig> {
        let port: u16 = self
            .cfg_port
            .trim()
            .parse()
            .map_err(|_| "Port must be a number between 1024 and 65535".to_string())?;
        if port < 1024 {
            return Err("Port must be between 1024 and 65535".into());
        }
        let max_players: u8 = self
            .cfg_max_players
            .trim()
            .parse()
            .map_err(|_| "Max players must be a number between 1 and 255".to_string())?;
        if max_players == 0 {
            return Err("Max players must be at least 1".into());
        }
        let view_distance: u8 = self
            .cfg_view_dist
            .trim()
            .parse()
            .map_err(|_| "View distance must be between 2 and 32".to_string())?;
        if !(2..=32).contains(&view_distance) {
            return Err("View distance must be between 2 and 32".into());
        }
        let min_ram_mb: u32 = self
            .cfg_min_ram
            .trim()
            .parse()
            .map_err(|_| "Min RAM must be a number in MB (e.g. 1024)".to_string())?;
        let max_ram_mb: u32 = self
            .cfg_max_ram
            .trim()
            .parse()
            .map_err(|_| "Max RAM must be a number in MB (e.g. 2048)".to_string())?;
        if min_ram_mb < 256 || max_ram_mb < min_ram_mb {
            return Err("RAM must be at least 256 MB and max must be >= min".into());
        }
        Ok(ServerConfig {
            online_mode: self.cfg_online,
            port,
            max_players,
            eula_accepted: self.cfg_eula,
            motd: self.cfg_motd.trim().to_string(),
            difficulty: self.cfg_difficulty.clone(),
            gamemode: self.cfg_gamemode.clone(),
            pvp: self.cfg_pvp,
            whitelist: self.cfg_whitelist,
            view_distance,
            min_ram_mb,
            max_ram_mb,
        })
    }

    pub fn update(&mut self, engine: &Arc<Engine>, msg: Msg) -> Task<Msg> {
        let _ = &self.clip_pending;
        match msg {
            Msg::Refresh => return self.reload_list(engine),
            Msg::ListLoaded(Ok(list)) => {
                let prev = self.selected.clone();
                self.servers = list;
                let keep = prev.clone().filter(|id| self.servers.iter().any(|s| &s.id == id));
                self.selected = keep.or_else(|| self.servers.first().map(|s| s.id.clone()));
                if let Some(id) = self.selected.clone() {
                    if !self.props_loaded || prev.as_deref() != Some(id.as_str()) {
                        return self.load_details(engine, &id);
                    }
                }
            }
            Msg::ListLoaded(Err(e)) => self.note = Some(Err(format!("Could not list servers: {e}"))),
            Msg::Select(id) => {
                if self.selected.as_deref() != Some(id.as_str()) {
                    self.selected = Some(id.clone());
                    return self.load_details(engine, &id);
                }
            }
            Msg::Sub(t) => self.tab = t,
            Msg::NetLoaded(Ok(info)) => self.net = Some(info),
            Msg::NetLoaded(Err(_)) => {}
            Msg::CopyText(val, label) => {
                self.note = Some(Ok(format!("{label} copied")));
                return iced::clipboard::write(val);
            }
            Msg::OpenCreate => {
                self.create.open = true;
                self.create.busy = false;
                if self.create.software.is_empty() {
                    self.create.software = "paper".into();
                }
                if self.create.versions.is_empty() {
                    self.create.loading_versions = true;
                    let sw = self.create.software.clone();
                    return Task::perform(
                        async move {
                            let r = server::software_versions(&sw).await.map_err(ops::err);
                            (sw, r)
                        },
                        |(sw, r)| Msg::VersionsLoaded(sw, r),
                    );
                }
            }
            Msg::CloseCreate => {
                if !self.create.busy {
                    self.create.open = false;
                }
            }
            Msg::NewName(v) => self.create.name = v,
            Msg::NewSoftware(sw) => {
                self.create.software = sw.clone();
                self.create.versions.clear();
                self.create.version = None;
                self.create.loading_versions = true;
                return Task::perform(
                    async move {
                        let r = server::software_versions(&sw).await.map_err(ops::err);
                        (sw, r)
                    },
                    |(sw, r)| Msg::VersionsLoaded(sw, r),
                );
            }
            Msg::NewVersion(v) => self.create.version = Some(v),
            Msg::VersionsLoaded(sw, res) => {
                if sw != self.create.software {
                    return Task::none();
                }
                self.create.loading_versions = false;
                match res {
                    Ok(v) => {
                        self.create.version = v.first().cloned();
                        self.create.versions = v;
                    }
                    Err(e) => self.note = Some(Err(format!("Could not load {sw} versions: {e}"))),
                }
            }
            Msg::CreateSubmit => {
                let name = self.create.name.trim().to_string();
                let Some(ver) = self.create.version.clone() else {
                    self.note = Some(Err("Pick a Minecraft version first".into()));
                    return Task::none();
                };
                if name.is_empty() {
                    self.note = Some(Err("Enter a server name".into()));
                    return Task::none();
                }
                self.create.busy = true;
                let sw = self.create.software.clone();
                let paths = engine.paths().clone();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            server::create_server(&paths, &name, &sw, &ver).map_err(ops::err)
                        })
                        .await
                        .unwrap_or_else(|e| Err(ops::err(e)))
                    },
                    Msg::Created,
                );
            }
            Msg::Created(Ok(entry)) => {
                self.create.busy = false;
                self.create.open = false;
                self.create.name.clear();
                let id = entry.id.clone();
                self.note = Some(Ok(format!("Created server \"{}\"", entry.name)));
                self.servers.insert(0, entry);
                self.selected = Some(id.clone());
                self.tab = SubTab::Settings;
                return self.load_details(engine, &id);
            }
            Msg::Created(Err(e)) => {
                self.create.busy = false;
                self.note = Some(Err(e));
            }
            Msg::Start => {
                let Some(id) = self.selected.clone() else { return Task::none() };
                if !self.cfg_eula {
                    self.tab = SubTab::Settings;
                    self.note = Some(Err("Accept the Minecraft EULA in Server Settings before starting.".into()));
                    return Task::none();
                }
                self.busy = Some("Starting server…".into());
                let h = self.host.clone();
                let store = engine.store.clone();
                let sink = crate::sink();
                return Task::perform(
                    async move { server::start(&h, &store, &id, sink).await.map_err(ops::err) },
                    Msg::StartDone,
                );
            }
            Msg::StartDone(r) => {
                self.busy = None;
                match r {
                    Ok(()) => {
                        self.note = Some(Ok("Server started".into()));
                        self.tab = SubTab::Console;
                    }
                    Err(e) => self.note = Some(Err(e)),
                }
                self.refresh_status(engine);
            }
            Msg::Stop => {
                let Some(id) = self.selected.clone() else { return Task::none() };
                self.busy = Some("Stopping server…".into());
                let h = self.host.clone();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || h.stop(&id).map_err(ops::err))
                            .await
                            .unwrap_or_else(|e| Err(ops::err(e)))
                    },
                    Msg::StopDone,
                );
            }
            Msg::StopDone(r) => {
                self.busy = None;
                match r {
                    Ok(_) => self.note = Some(Ok("Server stopped".into())),
                    Err(e) => self.note = Some(Err(e)),
                }
                self.refresh_status(engine);
            }
            Msg::CmdInput(v) => self.cmd = v,
            Msg::CmdSend => {
                let Some(id) = self.selected.clone() else { return Task::none() };
                let cmd = self.cmd.trim().to_string();
                if cmd.is_empty() {
                    return Task::none();
                }
                let sink = crate::sink();
                match self.host.send_command(&id, &cmd, &*sink) {
                    Ok(()) => self.cmd.clear(),
                    Err(e) => self.note = Some(Err(ops::err(e))),
                }
            }
            Msg::OpenFolder => {
                if let Some(id) = &self.selected {
                    let dir = server::server_dir(engine.paths(), id);
                    if let Err(e) = ops::open_dir(dir) {
                        self.note = Some(Err(e));
                    }
                }
            }
            Msg::AskDelete => self.confirm_delete = true,
            Msg::CancelDelete => self.confirm_delete = false,
            Msg::ConfirmDelete => {
                let Some(id) = self.selected.clone() else { return Task::none() };
                self.confirm_delete = false;
                self.busy = Some("Deleting server…".into());
                let paths = engine.paths().clone();
                let h = self.host.clone();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            server::delete_server(&paths, &h, &id).map_err(ops::err)?;
                            Ok(id)
                        })
                        .await
                        .unwrap_or_else(|e| Err(ops::err(e)))
                    },
                    Msg::Deleted,
                );
            }
            Msg::Deleted(Ok(id)) => {
                self.busy = None;
                self.servers.retain(|s| s.id != id);
                self.selected = self.servers.first().map(|s| s.id.clone());
                self.note = Some(Ok("Server deleted".into()));
                if let Some(next) = self.selected.clone() {
                    return self.load_details(engine, &next);
                }
            }
            Msg::Deleted(Err(e)) => {
                self.busy = None;
                self.note = Some(Err(e));
            }
            Msg::CfgOnline(v) => self.cfg_online = v,
            Msg::CfgPort(v) => self.cfg_port = v,
            Msg::CfgMaxPlayers(v) => self.cfg_max_players = v,
            Msg::CfgEula(v) => self.cfg_eula = v,
            Msg::CfgMotd(v) => self.cfg_motd = v,
            Msg::CfgDifficulty(v) => self.cfg_difficulty = v,
            Msg::CfgGamemode(v) => self.cfg_gamemode = v,
            Msg::CfgPvp(v) => self.cfg_pvp = v,
            Msg::CfgWhitelist(v) => self.cfg_whitelist = v,
            Msg::CfgViewDist(v) => self.cfg_view_dist = v,
            Msg::CfgMinRam(v) => self.cfg_min_ram = v,
            Msg::CfgMaxRam(v) => self.cfg_max_ram = v,
            Msg::SaveConfig => {
                let Some(id) = self.selected.clone() else { return Task::none() };
                if self.host.is_busy(&id) {
                    self.note = Some(Err("Stop the server before changing its settings.".into()));
                    return Task::none();
                }
                let cfg = match self.build_config() {
                    Ok(c) => c,
                    Err(e) => {
                        self.note = Some(Err(e));
                        return Task::none();
                    }
                };
                let paths = engine.paths().clone();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            server::save_config(&paths, &id, &cfg).map_err(ops::err)
                        })
                        .await
                        .unwrap_or_else(|e| Err(ops::err(e)))
                    },
                    Msg::ConfigSaved,
                );
            }
            Msg::ConfigSaved(r) => {
                self.note = Some(r.map(|()| "Server settings saved".to_string()));
                if let Some(id) = self.selected.clone() {
                    return self.load_details(engine, &id);
                }
            }
            Msg::PropsLoaded(Ok(text)) => {
                self.props = text;
                self.props_loaded = true;
            }
            Msg::PropsLoaded(Err(_)) => {
                self.props.clear();
                self.props_loaded = true;
            }
            Msg::PropsEdit(v) => self.props = v,
            Msg::SaveProps => {
                let Some(id) = self.selected.clone() else { return Task::none() };
                let paths = engine.paths().clone();
                let h = self.host.clone();
                let text = self.props.clone();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            server::save_properties(&paths, &h, &id, &text).map_err(ops::err)
                        })
                        .await
                        .unwrap_or_else(|e| Err(ops::err(e)))
                    },
                    Msg::PropsSaved,
                );
            }
            Msg::PropsSaved(r) => {
                self.note = Some(r.map(|()| "server.properties saved".to_string()));
                if let Some(id) = self.selected.clone() {
                    self.load_config_for(engine, &id);
                }
            }
            Msg::AddonsLoaded(Ok((folder, list))) => {
                self.addon_folder = folder;
                self.addons = list;
            }
            Msg::AddonsLoaded(Err(_)) => self.addons.clear(),
            Msg::AddonToggle(filename, enabled) => {
                let Some(id) = self.selected.clone() else { return Task::none() };
                if self.host.is_busy(&id) {
                    self.note = Some(Err("Stop the server before changing addons.".into()));
                    return Task::none();
                }
                match server::toggle_addon(engine.paths(), &engine.store, &id, &filename, enabled) {
                    Ok(()) => return self.load_details(engine, &id),
                    Err(e) => self.note = Some(Err(ops::err(e))),
                }
            }
            Msg::AddonDelete(filename) => {
                let Some(id) = self.selected.clone() else { return Task::none() };
                if self.host.is_busy(&id) {
                    self.note = Some(Err("Stop the server before removing addons.".into()));
                    return Task::none();
                }
                match server::delete_addon(engine.paths(), &engine.store, &id, &filename) {
                    Ok(()) => {
                        self.note = Some(Ok(format!("Removed {filename}")));
                        return self.load_details(engine, &id);
                    }
                    Err(e) => self.note = Some(Err(ops::err(e))),
                }
            }
            Msg::AddonQuery(q) => self.addon_query = q,
            Msg::AddonSearch => {
                let Some(entry) = self.selected_entry() else { return Task::none() };
                let sw = entry.software.clone();
                let mc = entry.mc_version.clone();
                let project_type = if matches!(sw.as_str(), "paper" | "purpur") {
                    "plugin".to_string()
                } else {
                    "mod".to_string()
                };
                let query = self.addon_query.trim().to_string();
                self.addon_searching = true;
                let loaders = modrinth::loader_filter(&sw);
                return Task::perform(
                    async move {
                        let q = SearchQuery {
                            query,
                            mc_version: Some(mc),
                            loader: loaders.first().map(|s| s.to_string()),
                            project_type,
                            categories: vec![],
                            sort: "relevance".into(),
                            limit: 20,
                            offset: 0,
                        };
                        modrinth::search(&q).await.map(|r| r.hits).map_err(ops::err)
                    },
                    Msg::AddonHits,
                );
            }
            Msg::AddonHits(r) => {
                self.addon_searching = false;
                match r {
                    Ok(hits) => self.addon_hits = hits,
                    Err(e) => self.note = Some(Err(format!("Addon search failed: {e}"))),
                }
            }
            Msg::AddonInstall(project_id) => {
                let Some(id) = self.selected.clone() else { return Task::none() };
                if self.host.is_busy(&id) {
                    self.note = Some(Err("Stop the server before installing addons.".into()));
                    return Task::none();
                }
                self.busy = Some("Installing addon…".into());
                let paths = engine.paths().clone();
                let store = engine.store.clone();
                return Task::perform(
                    async move {
                        server::install_addon_modrinth(&paths, &store, &id, &project_id)
                            .await
                            .map_err(ops::err)
                    },
                    Msg::AddonDone,
                );
            }
            Msg::AddonDone(r) => {
                self.busy = None;
                self.note = Some(r.map(|f| format!("Installed {f}")));
                if let Some(id) = self.selected.clone() {
                    return self.load_details(engine, &id);
                }
            }
        }
        Task::none()
    }

    pub fn view<'a>(&'a self, run: &'a Run) -> Element<'a, Msg> {
        // ---- Left column: server list
        let header = row![
            column![
                text("Servers").size(20).font(theme::bold()),
                text("Host Paper, Purpur, Fabric, or Vanilla locally").size(12).color(theme::MUTED),
            ]
            .spacing(2)
            .width(Fill),
            button(icons::icon("refresh", 14.0, theme::MUTED))
                .padding([8, 10])
                .style(theme::plain_btn)
                .on_press(Msg::Refresh),
            button(
                row![icons::icon("plus", 14.0, theme::on_accent()), text("New Server").size(12.5).font(theme::bold())]
                    .spacing(6)
                    .align_y(iced::Center),
            )
            .padding([8, 14])
            .style(theme::btn_primary)
            .on_press(Msg::OpenCreate),
        ]
        .spacing(8)
        .align_y(iced::Center);

        let mut list_col = column![].spacing(6);
        if self.servers.is_empty() {
            list_col = list_col.push(
                container(
                    column![
                        text("No servers yet").size(14).font(theme::bold()),
                        text("Create a standalone server or pick a Fabric/Vanilla instance.")
                            .size(12)
                            .color(theme::MUTED),
                    ]
                    .spacing(4),
                )
                .padding(16)
                .width(Fill)
                .style(theme::tile),
            );
        } else {
            for s in &self.servers {
                let on = self.selected.as_deref() == Some(s.id.as_str());
                let dot_c = if s.running {
                    theme::OK
                } else if !s.supported {
                    theme::WARN
                } else {
                    theme::DIM
                };
                let badge = if s.standalone { "Standalone" } else { "Instance" };
                let card = button(
                    row![
                        container(Space::new()).width(9).height(9).style(theme::dot(dot_c)),
                        column![
                            text(&s.name).size(13.5).font(theme::bold()).color(theme::BONE),
                            text(format!("{} {} · {badge}", s.software, s.mc_version))
                                .size(11.5)
                                .color(theme::MUTED),
                        ]
                        .spacing(2)
                        .width(Fill),
                        if s.running {
                            container(text("LIVE").size(10).font(theme::bold()).color(theme::OK))
                                .padding([2, 6])
                                .style(theme::chip)
                        } else {
                            container(Space::new())
                        },
                    ]
                    .spacing(10)
                    .align_y(iced::Center),
                )
                .width(Fill)
                .padding([10, 12])
                .style(theme::row_btn(on))
                .on_press(Msg::Select(s.id.clone()));
                list_col = list_col.push(card);
            }
        }

        // Network address strip
        let net_box = if let Some(n) = &self.net {
            let mut nc = column![text("Connection addresses").size(11.5).font(theme::bold()).color(theme::MUTED)].spacing(6);
            if let Some(ip) = &n.lan_ip {
                let addr = format!("{ip}:{}", self.cfg_port.trim());
                nc = nc.push(
                    row![
                        text("LAN").size(11).color(theme::DIM).width(44),
                        text(addr.clone()).size(12).font(iced::Font::MONOSPACE).width(Fill),
                        button(text("Copy").size(11)).padding([3, 8]).style(theme::mini_btn).on_press(Msg::CopyText(addr, "LAN address")),
                    ]
                    .spacing(6)
                    .align_y(iced::Center),
                );
            }
            if let Some(ip) = &n.public_ip {
                let addr = format!("{ip}:{}", self.cfg_port.trim());
                nc = nc.push(
                    row![
                        text("Public").size(11).color(theme::DIM).width(44),
                        text(addr.clone()).size(12).font(iced::Font::MONOSPACE).width(Fill),
                        button(text("Copy").size(11)).padding([3, 8]).style(theme::mini_btn).on_press(Msg::CopyText(addr, "Public address")),
                    ]
                    .spacing(6)
                    .align_y(iced::Center),
                );
            }
            container(nc).padding(12).width(Fill).style(theme::tile)
        } else {
            container(text("Detecting LAN & public address…").size(11.5).color(theme::DIM))
                .padding(10)
                .width(Fill)
                .style(theme::tile)
        };

        let left = container(
            column![
                scrollable(list_col).height(Fill),
                net_box,
            ]
            .spacing(10),
        )
        .width(290)
        .height(Fill)
        .padding(12)
        .style(theme::panel);

        // ---- Right column: selected server detail
        let right: Element<Msg> = match self.selected_entry() {
            None => container(
                column![
                    icons::icon("server", 32.0, theme::DIM),
                    text("Select or create a server").size(15).font(theme::bold()),
                    text("Run Paper, Purpur, Fabric, or Vanilla right inside SM Craft.")
                        .size(12.5)
                        .color(theme::MUTED),
                ]
                .spacing(8)
                .align_x(iced::Center),
            )
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .center_y(Fill)
            .style(theme::panel)
            .into(),
            Some(entry) => self.view_detail(entry, run),
        };

        let base = column![header, row![left, right].spacing(12).height(Fill)].spacing(12).width(Fill).height(Fill);

        if self.create.open {
            Stack::new()
                .push(base)
                .push(
                    iced::widget::opaque(
                        container(self.view_create_modal())
                            .width(Fill)
                            .height(Fill)
                            .center_x(Fill)
                            .center_y(Fill)
                            .style(theme::scrim),
                    ),
                )
                .into()
        } else {
            base.into()
        }
    }

    fn view_detail<'a>(&'a self, entry: &'a ServerEntry, run: &'a Run) -> Element<'a, Msg> {
        let is_running = entry.running;
        let busy = self.busy.is_some();

        let action_btn: Element<Msg> = if is_running {
            let b = button(
                row![icons::icon("stop", 13.0, Color::WHITE), text("Stop").size(12.5).font(theme::bold())]
                    .spacing(6)
                    .align_y(iced::Center),
            )
            .padding([8, 16])
            .style(theme::btn_danger);
            if busy { b.into() } else { b.on_press(Msg::Stop).into() }
        } else {
            let b = button(
                row![icons::icon("play", 13.0, theme::on_accent()), text("Start").size(12.5).font(theme::bold())]
                    .spacing(6)
                    .align_y(iced::Center),
            )
            .padding([8, 16])
            .style(theme::btn_primary);
            if busy || !entry.supported { b.into() } else { b.on_press(Msg::Start).into() }
        };

        let mut head = row![
            container(icons::icon("server", 18.0, if is_running { theme::OK } else { theme::CYAN }))
                .padding(10)
                .style(theme::srv_badge(is_running)),
            column![
                text(&entry.name).size(16).font(theme::bold()),
                text(format!(
                    "{} {} · {} · Port {}",
                    entry.software,
                    entry.mc_version,
                    if is_running { "Running" } else { "Stopped" },
                    self.cfg_port
                ))
                .size(12)
                .color(theme::MUTED),
            ]
            .spacing(2)
            .width(Fill),
            action_btn,
            button(icons::icon("folder", 14.0, theme::MUTED))
                .padding([8, 10])
                .style(theme::plain_btn)
                .on_press(Msg::OpenFolder),
        ]
        .spacing(10)
        .align_y(iced::Center);

        if entry.standalone {
            let trash_ic: Element<'static, Msg> = icons::icon("trash", 14.0, theme::DANGER).into();
            head = head.push(
                button(trash_ic)
                    .padding([8, 10])
                    .style(theme::danger)
                    .on_press(Msg::AskDelete),
            );
        }

        let mut col = column![head].spacing(10);

        if self.confirm_delete {
            col = col.push(
                container(
                    row![
                        text(format!("Delete \"{}\" and all of its world files?", entry.name))
                            .size(12.5)
                            .width(Fill),
                        button(text("Cancel").size(12)).padding([6, 12]).style(theme::plain_btn).on_press(Msg::CancelDelete),
                        button(text("Delete").size(12).font(theme::bold())).padding([6, 12]).style(theme::btn_danger).on_press(Msg::ConfirmDelete),
                    ]
                    .spacing(8)
                    .align_y(iced::Center),
                )
                .padding([10, 14])
                .width(Fill)
                .style(theme::confirm_box),
            );
        }

        if let Some(b) = &self.busy {
            col = col.push(container(text(b).size(12).color(theme::CYAN)).padding([7, 12]).width(Fill).style(theme::diag_info));
        }

        // Sub-tabs
        let tabs = row![
            tab_btn("Console", SubTab::Console, self.tab),
            tab_btn("Settings", SubTab::Settings, self.tab),
            tab_btn("server.properties", SubTab::Properties, self.tab),
            tab_btn(if matches!(entry.software.as_str(), "paper" | "purpur") { "Plugins" } else { "Mods" }, SubTab::Addons, self.tab),
        ]
        .spacing(6);
        col = col.push(tabs);

        let content: Element<Msg> = match self.tab {
            SubTab::Console => self.view_console(entry, run),
            SubTab::Settings => self.view_settings(),
            SubTab::Properties => self.view_properties(),
            SubTab::Addons => self.view_addons(entry),
        };
        col = col.push(container(content).width(Fill).height(Fill));

        theme::glass_frame_fill(container(col).width(Fill).height(Fill), 16, 14.0)
    }

    fn view_console<'a>(&'a self, entry: &'a ServerEntry, run: &'a Run) -> Element<'a, Msg> {
        let mut lines = column![].spacing(2);
        let logs = run.logs.get(&entry.id);
        match logs {
            Some(v) if !v.is_empty() => {
                for l in v.iter().rev().take(300).rev() {
                    let c = match l.level.as_str() {
                        "error" => theme::DANGER,
                        "warn" => theme::WARN,
                        _ => theme::BONE,
                    };
                    lines = lines.push(text(&l.text).size(12).font(iced::Font::MONOSPACE).color(c));
                }
            }
            _ => {
                lines = lines.push(
                    text(if entry.running {
                        "Waiting for server output…"
                    } else {
                        "Start the server to stream live console output here."
                    })
                    .size(12.5)
                    .color(theme::DIM),
                );
            }
        }
        let log_box = container(scrollable(lines).height(Fill))
            .padding(12)
            .width(Fill)
            .height(Fill)
            .style(theme::console_box);

        let cmd_row = row![
            text_input("Type a console command (e.g. list, op Steve, say hello)…", &self.cmd)
                .style(theme::input)
                .padding(9)
                .on_input(Msg::CmdInput)
                .on_submit(Msg::CmdSend)
                .width(Fill),
            button(text("Send").size(12.5).font(theme::bold()))
                .padding([9, 16])
                .style(theme::btn_primary)
                .on_press_maybe(if entry.running { Some(Msg::CmdSend) } else { None }),
        ]
        .spacing(8);

        column![log_box, cmd_row].spacing(8).height(Fill).into()
    }

    fn view_settings(&self) -> Element<'_, Msg> {
        let form = column![
            checkbox(self.cfg_eula)
                .label("I accept the Minecraft EULA (https://aka.ms/MinecraftEULA)")
                .on_toggle(Msg::CfgEula),
            row![
                field("Server MOTD", text_input("MOTD", &self.cfg_motd).style(theme::input).padding(8).on_input(Msg::CfgMotd)),
            ],
            row![
                field("Port (1024-65535)", text_input("25565", &self.cfg_port).style(theme::input).padding(8).on_input(Msg::CfgPort)),
                field("Max players", text_input("20", &self.cfg_max_players).style(theme::input).padding(8).on_input(Msg::CfgMaxPlayers)),
                field("View distance", text_input("10", &self.cfg_view_dist).style(theme::input).padding(8).on_input(Msg::CfgViewDist)),
            ]
            .spacing(10),
            row![
                field(
                    "Difficulty",
                    pick_list(DIFFICULTIES.iter().map(|s| s.to_string()).collect::<Vec<_>>(), Some(self.cfg_difficulty.clone()), Msg::CfgDifficulty)
                        .style(theme::pick)
                        .width(Fill),
                ),
                field(
                    "Gamemode",
                    pick_list(GAMEMODES.iter().map(|s| s.to_string()).collect::<Vec<_>>(), Some(self.cfg_gamemode.clone()), Msg::CfgGamemode)
                        .style(theme::pick)
                        .width(Fill),
                ),
            ]
            .spacing(10),
            row![
                field("Min RAM (MB)", text_input("1024", &self.cfg_min_ram).style(theme::input).padding(8).on_input(Msg::CfgMinRam)),
                field("Max RAM (MB)", text_input("2048", &self.cfg_max_ram).style(theme::input).padding(8).on_input(Msg::CfgMaxRam)),
            ]
            .spacing(10),
            row![
                checkbox(self.cfg_online).label("Online mode (Mojang auth)").on_toggle(Msg::CfgOnline),
                checkbox(self.cfg_pvp).label("Allow PvP").on_toggle(Msg::CfgPvp),
                checkbox(self.cfg_whitelist).label("Whitelist").on_toggle(Msg::CfgWhitelist),
            ]
            .spacing(18),
            row![
                Space::new().width(Fill),
                button(text("Save settings").size(12.5).font(theme::bold()))
                    .padding([8, 18])
                    .style(theme::btn_primary)
                    .on_press(Msg::SaveConfig),
            ],
        ]
        .spacing(12);

        scrollable(container(form).padding(14).width(Fill).style(theme::tile))
            .height(Fill)
            .into()
    }

    fn view_properties(&self) -> Element<'_, Msg> {
        let mut lines = column![].spacing(4);
        let items: Vec<&str> = if self.props.is_empty() {
            vec!["No server.properties file yet. Save settings or start the server once."]
        } else {
            self.props.lines().collect()
        };
        for l in items {
            lines = lines.push(text(l).size(12).font(iced::Font::MONOSPACE).color(theme::MUTED));
        }
        column![
            text("Raw server.properties (use Settings tab for guided edits, or edit a single line below):")
                .size(12)
                .color(theme::MUTED),
            container(scrollable(lines).height(Fill))
                .padding(12)
                .width(Fill)
                .height(Fill)
                .style(theme::console_box),
            row![
                text_input("Paste/edit properties text", &self.props)
                    .style(theme::input)
                    .padding(8)
                    .on_input(Msg::PropsEdit)
                    .width(Fill),
                button(text("Save").size(12.5).font(theme::bold()))
                    .padding([8, 16])
                    .style(theme::btn_primary)
                    .on_press(Msg::SaveProps),
            ]
            .spacing(8),
        ]
        .spacing(8)
        .height(Fill)
        .into()
    }

    fn view_addons<'a>(&'a self, entry: &'a ServerEntry) -> Element<'a, Msg> {
        let search_row = row![
            text_input("Search Modrinth addons…", &self.addon_query)
                .style(theme::search_input)
                .padding(8)
                .on_input(Msg::AddonQuery)
                .on_submit(Msg::AddonSearch)
                .width(Fill),
            button(text(if self.addon_searching { "Searching…" } else { "Search" }).size(12.5).font(theme::bold()))
                .padding([8, 16])
                .style(theme::btn_primary)
                .on_press_maybe(if self.addon_searching || !entry.supported { None } else { Some(Msg::AddonSearch) }),
        ]
        .spacing(8);

        let mut list = column![].spacing(6);
        list = list.push(text(format!("Installed ({}/)", self.addon_folder)).size(12).font(theme::bold()).color(theme::MUTED));
        if self.addons.is_empty() {
            list = list.push(text("No addons installed yet.").size(12).color(theme::DIM));
        } else {
            for a in &self.addons {
                let kb = a.size_bytes / 1024;
                list = list.push(
                    container(
                        row![
                            column![
                                text(&a.name).size(13).font(theme::bold()),
                                text(format!("{} · {} KB", a.filename, kb)).size(11).color(theme::MUTED),
                            ]
                            .spacing(2)
                            .width(Fill),
                            button(text(if a.enabled { "Disable" } else { "Enable" }).size(11.5))
                                .padding([5, 10])
                                .style(theme::plain_btn)
                                .on_press(Msg::AddonToggle(a.filename.clone(), !a.enabled)),
                            button(icons::icon("trash", 13.0, theme::DANGER))
                                .padding([5, 8])
                                .style(theme::danger)
                                .on_press(Msg::AddonDelete(a.filename.clone())),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .padding([8, 12])
                    .width(Fill)
                    .style(theme::tile),
                );
            }
        }

        if !self.addon_hits.is_empty() {
            list = list.push(Space::new().height(8));
            list = list.push(text("Modrinth Results").size(12).font(theme::bold()).color(theme::CYAN));
            for h in &self.addon_hits {
                list = list.push(
                    container(
                        row![
                            column![
                                text(&h.title).size(13).font(theme::bold()),
                                text(&h.description).size(11.5).color(theme::MUTED),
                            ]
                            .spacing(2)
                            .width(Fill),
                            button(text("Install").size(12).font(theme::bold()))
                                .padding([6, 12])
                                .style(theme::btn_primary)
                                .on_press(Msg::AddonInstall(h.project_id.clone())),
                        ]
                        .spacing(10)
                        .align_y(iced::Center),
                    )
                    .padding([8, 12])
                    .width(Fill)
                    .style(theme::tile),
                );
            }
        }

        column![search_row, scrollable(list).height(Fill)].spacing(10).height(Fill).into()
    }

    fn view_create_modal(&self) -> Element<'_, Msg> {
        let body = column![
            field("Server name", text_input("My Survival Server", &self.create.name).style(theme::input).padding(9).on_input(Msg::NewName)),
            row![
                field(
                    "Software",
                    pick_list(
                        SOFTWARE.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                        Some(self.create.software.clone()),
                        Msg::NewSoftware,
                    )
                    .style(theme::pick)
                    .width(Fill),
                ),
                field(
                    if self.create.loading_versions { "Minecraft version (loading…)" } else { "Minecraft version" },
                    pick_list(
                        self.create.versions.clone(),
                        self.create.version.clone(),
                        Msg::NewVersion,
                    )
                    .style(theme::pick)
                    .width(Fill),
                ),
            ]
            .spacing(10),
        ]
        .spacing(12);

        let footer = row![
            Space::new().width(Fill),
            button(text("Cancel").size(12.5)).padding([7, 14]).style(theme::plain_btn).on_press(Msg::CloseCreate),
            button(text(if self.create.busy { "Creating…" } else { "Create server" }).size(12.5).font(theme::bold()))
                .padding([7, 16])
                .style(theme::btn_primary)
                .on_press_maybe(if self.create.busy { None } else { Some(Msg::CreateSubmit) }),
        ]
        .spacing(8);

        crate::dialogs::frame("New Server", Msg::CloseCreate, body.into(), footer.into(), 520.0, 260.0)
    }
}

fn tab_btn<'a>(label: &'a str, target: SubTab, active: SubTab) -> Element<'a, Msg> {
    button(text(label).size(12.5).font(theme::bold()))
        .padding([6, 14])
        .style(theme::gchip(target == active))
        .on_press(Msg::Sub(target))
        .into()
}

fn field<'a>(label: &'a str, control: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    column![text(label).size(11.5).color(theme::MUTED), control.into()]
        .spacing(4)
        .width(Length::Fill)
        .into()
}
