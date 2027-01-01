//! Mods window of one instance (pop-up, as in the old UI): SM Craft Client banner, Installed / Browse Mods.
use crate::ops::{self, Res};
use crate::{icons, theme};
use iced::widget::image::Handle;
use iced::widget::{button, column, container, image, pick_list, row, scrollable, text, text_input, toggler, Space};
use iced::{Color, Element, Fill, Task};
use smcraft_core::booster::{self, BoostReport};
use smcraft_core::clientmod;
use smcraft_core::models::Instance;
use smcraft_core::modrinth::{self, ModEntry, ModUpdate, PlannedMod, SearchHit, SearchQuery, SearchResult};
use smcraft_core::Engine;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

const SORTS: [&str; 5] = ["relevance", "downloads", "follows", "newest", "updated"];
const PAGE: u32 = 30;
const MAX_ICONS: usize = 200;
const MAX_ICON_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Installed,
    FpsChunk,
    VisualShaders,
    Browse,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Tab(Tab),
    ModsLoaded(String, Res<Vec<ModEntry>>),
    Filter(String),
    Toggle(String, bool),
    Remove(String),
    CheckUpdates,
    UpdatesApplied(Res<(usize, usize)>),
    UpdateOne(ModUpdate),
    Updated(Res<()>),
    OpenFolder,
    InstallFps,
    FpsDone(Res<BoostReport>),
    InstallSlug(&'static str, &'static str),
    SlugInstalled(&'static str, Res<modrinth::FpsReport>),
    AddJar,
    PickedJars(Vec<std::path::PathBuf>),
    JarsAdded(Res<Vec<String>>),
    Query(String),
    Sort(String),
    Provider(bool),
    Search,
    More,
    Hits(u32, bool, Res<SearchResult>),
    InstallMod(String),
    ModInstalled(Res<Vec<PlannedMod>>),
    Icon(String, Option<Vec<u8>>),
    ClientInstall,
    ClientRemove,
    ClientRemoved(Result<(), String>),
    ModMutated(Result<Option<String>, String>),
    ClientDone(Res<()>),
    Close,
}

#[derive(Default)]
struct Search {
    query: String,
    sort: String,
    curse: bool,
    hits: Vec<SearchHit>,
    total_hits: u32,
    loading: bool,
    searched: bool,
    gen: u32,
}

pub struct State {
    pub id: String,
    pub name: String,
    mc: String,
    loader: String,
    tab: Tab,
    mods: Option<Vec<ModEntry>>,
    filter: String,
    updates: Option<Vec<ModUpdate>>,
    search: Search,
    icons: HashMap<String, Handle>,
    icon_order: VecDeque<String>,
    client_installed: bool,
    client_ok: bool,
    client_reason: String,
    warnings: Vec<String>,
    busy: Option<String>,
    note: Option<Result<String, String>>,
}

fn size_text(b: u64) -> String {
    if b >= 1024 * 1024 { format!("{:.1} MB", b as f64 / 1048576.0) } else { format!("{} KB", (b as f64 / 1024.0).round() as u64) }
}

fn short(n: u64) -> String {
    if n >= 1_000_000 { format!("{}M", n / 1_000_000) } else if n >= 1_000 { format!("{}k", n / 1000) } else { n.to_string() }
}

impl State {
    pub fn install_fps_with(&mut self, engine: &Arc<Engine>, sink: Arc<dyn smcraft_core::events::EventSink>) -> Task<Msg> {
        if self.busy.is_some() {
            return Task::none();
        }
        let Some(inst) = self.inst(engine) else { return Task::none() };
        self.busy = Some("Applying FPS Booster…".into());
        let eng = engine.clone();
        Task::perform(
            async move { booster::apply(eng.paths(), &eng.store, &inst, None, &*sink).await.map_err(ops::err) },
            Msg::FpsDone,
        )
    }

    pub fn take_note(&mut self) -> Option<Result<String, String>> {
        self.note.take()
    }

    pub fn is_busy(&self) -> bool {
        self.busy.is_some()
    }

    pub fn new(engine: &Arc<Engine>, id: &str) -> Option<(Self, Task<Msg>)> {
        let inst = engine.store.get_instance(id).ok()?;
        let mut s = State {
            id: inst.id.clone(),
            name: inst.name.clone(),
            mc: inst.mc_version.clone(),
            loader: inst.loader.clone(),
            tab: Tab::Installed,
            mods: None,
            filter: String::new(),
            updates: None,
            search: Search { sort: "relevance".into(), ..Default::default() },
            icons: HashMap::new(),
            icon_order: VecDeque::new(),
            client_installed: false,
            client_ok: false,
            client_reason: String::new(),
            warnings: Vec::new(),
            busy: None,
            note: None,
        };
        s.client_status(engine, &inst);
        let t = s.load_mods(engine);
        Some((s, t))
    }

    fn client_status(&mut self, engine: &Engine, inst: &Instance) {
        let st = clientmod::status(engine.paths(), inst);
        self.client_installed = st.installed;
        self.client_ok = st.supported && st.jar_found;
        self.client_reason = if !st.supported { st.reason } else if !st.jar_found { "The SM Craft Client file was not found in this build.".into() } else { String::new() };
    }

    fn inst(&self, engine: &Engine) -> Option<Instance> {
        engine.store.get_instance(&self.id).ok()
    }

    fn load_mods(&mut self, engine: &Arc<Engine>) -> Task<Msg> {
        let paths = engine.paths().clone();
        let id = self.id.clone();
        let owner = id.clone();
        Task::perform(
            async move { (owner, modrinth::list_mods(&paths, &id).await.map_err(ops::err)) },
            |(owner, r)| Msg::ModsLoaded(owner, r),
        )
    }

    fn cache_icon(&mut self, key: String, bytes: Vec<u8>) {
        if bytes.is_empty() || bytes.len() > MAX_ICON_BYTES {
            return;
        }
        if self.icons.contains_key(&key) {
            return;
        }
        while self.icons.len() >= MAX_ICONS {
            if let Some(oldest) = self.icon_order.pop_front() {
                self.icons.remove(&oldest);
            } else {
                break;
            }
        }
        self.icon_order.push_back(key.clone());
        self.icons.insert(key, Handle::from_bytes(bytes));
    }

    fn fetch_icons(&self, list: Vec<(String, String)>) -> Task<Msg> {
        let mut seen = HashSet::new();
        let tasks: Vec<Task<Msg>> = list
            .into_iter()
            .filter(|(k, _)| !self.icons.contains_key(k) && seen.insert(k.clone()))
            .map(|(k, url)| {
                Task::perform(
                    async move {
                        let r = smcraft_core::download::client().get(&url).send().await.ok()?;
                        if r.content_length().is_some_and(|n| n > MAX_ICON_BYTES as u64) {
                            return None;
                        }
                        let b = r.bytes().await.ok()?;
                        (b.len() <= MAX_ICON_BYTES).then(|| b.to_vec())
                    },
                    move |b| Msg::Icon(k.clone(), b),
                )
            })
            .collect();
        Task::batch(tasks)
    }

    fn do_search(&mut self, engine: &Arc<Engine>, append: bool) -> Task<Msg> {
        let s = &mut self.search;
        s.loading = true;
        s.searched = true;
        s.gen += 1;
        let gen = s.gen;
        let q = SearchQuery {
            query: s.query.trim().to_string(),
            project_type: "mod".into(),
            mc_version: Some(self.mc.clone()),
            loader: Some(self.loader.clone()).filter(|l| l != "vanilla"),
            categories: vec![],
            sort: s.sort.clone(),
            offset: if append { s.hits.len() as u32 } else { 0 },
            limit: PAGE,
        };
        let (curse, e) = (s.curse, engine.clone());
        Task::perform(
            async move { if curse { smcraft_core::curseforge::search(&e.store, &q).await.map_err(ops::err) } else { modrinth::search(&q).await.map_err(ops::err) } },
            move |r| Msg::Hits(gen, append, r),
        )
    }

    pub fn update(&mut self, engine: &Arc<Engine>, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Tab(t) => {
                self.tab = t;
                if t == Tab::Browse && !self.search.searched {
                    return self.do_search(engine, false);
                }
            }
            Msg::ModsLoaded(owner, r) => {
                if owner != self.id {
                    return Task::none();
                }
                self.warnings = modrinth::screen_mods(engine.paths(), &self.id);
                match r {
                    Ok(m) => {
                        let ic: Vec<(String, String)> = m.iter().filter_map(|x| x.icon_url.clone().filter(|u| !u.is_empty()).map(|u| (x.filename.clone(), u))).collect();
                        self.mods = Some(m);
                        return self.fetch_icons(ic);
                    }
                    Err(e) => {
                        self.mods = Some(vec![]);
                        self.note = Some(Err(e));
                    }
                }
            }
            Msg::Filter(f) => self.filter = f,
            Msg::Toggle(file, on) => {
                if self.busy.is_some() {
                    return Task::none();
                }
                self.busy = Some("Updating mod…".into());
                let paths = engine.paths().clone();
                let id = self.id.clone();
                let running = engine.is_running(&self.id);
                return Task::perform(
                    tokio::task::spawn_blocking(move || {
                        modrinth::set_mod_enabled(&paths, &id, &file, on)
                            .map(|()| running.then(|| "Mod updated for next launch (relaunch game to apply)".to_string()))
                            .map_err(ops::err)
                    }),
                    |res| match res {
                        Ok(r) => Msg::ModMutated(r),
                        Err(e) => Msg::ModMutated(Err(e.to_string())),
                    },
                );
            }
            Msg::Remove(file) => {
                if self.busy.is_some() {
                    return Task::none();
                }
                self.busy = Some(format!("Removing {file}…"));
                let paths = engine.paths().clone();
                let id = self.id.clone();
                let running = engine.is_running(&self.id);
                return Task::perform(
                    tokio::task::spawn_blocking(move || {
                        modrinth::remove_mod(&paths, &id, &file)
                            .map(|()| {
                                let extra = if running { " (takes effect on relaunch)" } else { "" };
                                Some(format!("Removed {file}{extra}"))
                            })
                            .map_err(ops::err)
                    }),
                    |res| match res {
                        Ok(r) => Msg::ModMutated(r),
                        Err(e) => Msg::ModMutated(Err(e.to_string())),
                    },
                );
            }
            Msg::ModMutated(r) => {
                self.busy = None;
                match r {
                    Ok(Some(msg)) => self.note = Some(Ok(msg)),
                    Ok(None) => {}
                    Err(e) => self.note = Some(Err(e)),
                }
                return self.load_mods(engine);
            }
            Msg::CheckUpdates => {
                if self.busy.is_some() {
                    return Task::none();
                }
                let Some(inst) = self.inst(engine) else { return Task::none() };
                self.busy = Some("Checking & updating compatible mods…".into());
                let paths = engine.paths().clone();
                let sink = crate::sink();
                return Task::perform(
                    async move { modrinth::check_and_update_all(&paths, &inst, &*sink).await.map_err(ops::err) },
                    Msg::UpdatesApplied,
                );
            }
            Msg::UpdatesApplied(r) => {
                self.busy = None;
                let suffix = if engine.is_running(&self.id) { " (relaunch game to load)" } else { "" };
                self.note = Some(r.map(|(updated, skipped)| {
                    if updated == 0 && skipped == 0 {
                        "All mods are up to date".into()
                    } else if skipped == 0 {
                        format!("Updated {updated} compatible mod(s){suffix}")
                    } else {
                        format!("Updated {updated} mod(s), skipped {skipped} incompatible{suffix}")
                    }
                }));
                self.updates = None;
                return self.load_mods(engine);
            }
            Msg::UpdateOne(u) => {
                if self.busy.is_some() {
                    return Task::none();
                }
                let Some(inst) = self.inst(engine) else { return Task::none() };
                self.busy = Some(format!("Updating {}…", u.title));
                let paths = engine.paths().clone();
                let sink = crate::sink();
                return Task::perform(async move { modrinth::update_mod(&paths, &inst, &u.filename, &u.to_version_id, &*sink).await.map_err(ops::err) }, Msg::Updated);
            }
            Msg::Updated(r) => {
                self.busy = None;
                let suffix = if engine.is_running(&self.id) { " (relaunch game to load)" } else { "" };
                self.note = Some(r.map(|_| format!("Mod updated{suffix}")));
                self.updates = None;
                return self.load_mods(engine);
            }
            Msg::OpenFolder => {
                if let Err(e) = ops::open_instance_sub(engine, &self.id, "mods") {
                    self.note = Some(Err(e));
                }
            }
            Msg::InstallFps => {
                if self.busy.is_some() {
                    return Task::none();
                }
                let Some(inst) = self.inst(engine) else { return Task::none() };
                self.busy = Some("Applying FPS Booster…".into());
                let eng = engine.clone();
                let sink = crate::sink();
                return Task::perform(async move { booster::apply(eng.paths(), &eng.store, &inst, None, &*sink).await.map_err(ops::err) }, Msg::FpsDone);
            }
            Msg::FpsDone(r) => {
                self.busy = None;
                self.note = Some(r.map(|rep| ops::format_boost_summary(&rep)));
                return self.load_mods(engine);
            }
            Msg::InstallSlug(slug, label) => {
                if self.busy.is_some() {
                    return Task::none();
                }
                let Some(inst) = self.inst(engine) else { return Task::none() };
                self.busy = Some(format!("Installing {label}…"));
                let paths = engine.paths().clone();
                let sink = crate::sink();
                return Task::perform(
                    async move { (label, modrinth::install_mod_slugs(&paths, &inst, &[slug], &*sink).await.map_err(ops::err)) },
                    |(lbl, res)| Msg::SlugInstalled(lbl, res),
                );
            }
            Msg::SlugInstalled(label, r) => {
                self.busy = None;
                self.note = Some(r.map(|rep| {
                    if !rep.installed.is_empty() {
                        format!("Installed {label}")
                    } else if !rep.skipped.is_empty() {
                        format!("{label} has no compatible build for {} ({})", self.mc, self.loader)
                    } else {
                        format!("{label} is already installed")
                    }
                }));
                return self.load_mods(engine);
            }
            Msg::AddJar => {
                if self.busy.is_some() {
                    return Task::none();
                }
                return Task::perform(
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
                    Msg::PickedJars,
                );
            }
            Msg::PickedJars(paths_list) => {
                if paths_list.is_empty() {
                    return Task::none();
                }
                self.busy = Some("Adding .jar mod(s)…".into());
                let paths = engine.paths().clone();
                let id = self.id.clone();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || modrinth::install_jar_files(&paths, &id, &paths_list))
                            .await
                            .map_err(|e| ops::err(e))?
                            .map_err(ops::err)
                    },
                    Msg::JarsAdded,
                );
            }
            Msg::JarsAdded(res) => {
                self.busy = None;
                let suffix = if engine.is_running(&self.id) { " (relaunch game to load)" } else { "" };
                self.note = Some(res.map(|added| format!("Added {} mod(s){suffix}", added.len())));
                return self.load_mods(engine);
            }
            Msg::Query(q) => self.search.query = q,
            Msg::Sort(s) => {
                self.search.sort = s;
                return self.do_search(engine, false);
            }
            Msg::Provider(c) => {
                self.search.curse = c;
                self.search.hits.clear();
                self.search.total_hits = 0;
                return self.do_search(engine, false);
            }
            Msg::Search => return self.do_search(engine, false),
            Msg::More => {
                if self.search.loading {
                    return Task::none();
                }
                return self.do_search(engine, true);
            }
            Msg::Hits(g, append, r) => {
                if g != self.search.gen {
                    return Task::none();
                }
                self.search.loading = false;
                match r {
                    Ok(res) => {
                        let ic: Vec<(String, String)> = res.hits.iter().filter_map(|h| h.icon_url.clone().filter(|u| !u.is_empty()).map(|u| (h.project_id.clone(), u))).collect();
                        self.search.total_hits = res.total_hits;
                        if append { self.search.hits.extend(res.hits) } else { self.search.hits = res.hits }
                        return self.fetch_icons(ic);
                    }
                    Err(e) => self.note = Some(Err(format!("Search failed: {e}"))),
                }
            }
            Msg::InstallMod(pid) => {
                if self.busy.is_some() {
                    return Task::none();
                }
                let Some(inst) = self.inst(engine) else { return Task::none() };
                self.busy = Some("Installing…".into());
                let (e, curse) = (engine.clone(), self.search.curse);
                let sink = crate::sink();
                return Task::perform(
                    async move {
                        if curse { smcraft_core::curseforge::install_mod(&e.store, &inst, &pid, &*sink).await.map_err(ops::err) } else { modrinth::install_mod(e.paths(), &inst, &pid, &*sink).await.map_err(ops::err) }
                    },
                    Msg::ModInstalled,
                );
            }
            Msg::ModInstalled(r) => {
                self.busy = None;
                let suffix = if engine.is_running(&self.id) { " (relaunch game to load)" } else { "" };
                self.note = Some(r.map(|p| {
                    let names: Vec<&str> = p.iter().map(|m| m.title.as_str()).collect();
                    format!("Installed: {}{suffix}", names.join(", "))
                }));
                return self.load_mods(engine);
            }
            Msg::Icon(k, Some(b)) => {
                self.cache_icon(k, b);
            }
            Msg::Icon(_, None) => {}
            Msg::ClientInstall => {
                if self.busy.is_some() {
                    return Task::none();
                }
                let Some(inst) = self.inst(engine) else { return Task::none() };
                self.busy = Some("Installing SM Craft Client…".into());
                let paths = engine.paths().clone();
                let sink = crate::sink();
                return Task::perform(async move { clientmod::install(&paths, &inst, &*sink).await.map_err(ops::err) }, Msg::ClientDone);
            }
            Msg::ClientRemove => {
                if self.busy.is_some() {
                    return Task::none();
                }
                self.busy = Some("Removing SM Craft Client…".into());
                let paths = engine.paths().clone();
                let id = self.id.clone();
                return Task::perform(
                    tokio::task::spawn_blocking(move || clientmod::remove(&paths, &id).map_err(ops::err)),
                    |res| match res {
                        Ok(r) => Msg::ClientRemoved(r),
                        Err(e) => Msg::ClientRemoved(Err(e.to_string())),
                    },
                );
            }
            Msg::ClientRemoved(r) => {
                self.busy = None;
                self.note = Some(r.map(|_| "SM Craft Client removed from this instance".to_string()));
                if let Some(i) = self.inst(engine) {
                    self.client_status(engine, &i);
                }
                return self.load_mods(engine);
            }
            Msg::ClientDone(r) => {
                self.busy = None;
                self.note = Some(r.map(|_| "SM Craft Client installed. Press Right Shift in game to open its menu.".to_string()));
                if let Some(i) = self.inst(engine) {
                    self.client_status(engine, &i);
                }
                return self.load_mods(engine);
            }
            Msg::Close => {}
        }
        Task::none()
    }

    // ───────────── view ─────────────

    fn icon_box<'a>(&'a self, key: &str, name: &str, size: f32) -> Element<'a, Msg> {
        match self.icons.get(key) {
            Some(h) => container(image(h.clone()).width(size).height(size).filter_method(iced::widget::image::FilterMethod::Nearest)).width(size).height(size).into(),
            None => {
                let c = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
                container(text(c).size(size * 0.45).font(theme::bold()).color(theme::MUTED)).center_x(size).center_y(size).style(theme::tile).into()
            }
        }
    }

    pub fn view<'a>(&'a self) -> Element<'a, Msg> {
        let nmods = self.mods.as_ref().map(|m| m.len()).unwrap_or(0);
        let idle = self.busy.is_none();

        // header
        let head = container(
            row![
                text(format!("Mods · {}", self.name)).size(14).font(theme::bold()).width(Fill),
                button({ let i: Element<'static, Msg> = icons::icon("x", 13.0, theme::MUTED).into(); i }).padding([6, 9]).style(theme::ghost_btn).on_press(Msg::Close),
            ]
            .spacing(10)
            .align_y(iced::Center),
        )
        .padding([12, 16])
        .width(Fill)
        .style(theme::console_head);

        // SM Craft Client banner
        let banner_btn: Element<Msg> = if self.client_installed {
            button(text("Remove").size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([8, 18]).style(theme::plain_btn).on_press_maybe(idle.then_some(Msg::ClientRemove)).into()
        } else if self.client_ok {
            button(text("Install").size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([8, 18]).style(theme::btn_primary).on_press_maybe(idle.then_some(Msg::ClientInstall)).into()
        } else {
            Space::new().into()
        };
        let has_client_err = !self.client_installed && !self.client_ok && !self.client_reason.is_empty();
        let msg = if has_client_err { self.client_reason.clone() } else { "In-game menu (Right Shift): FPS, CPS, keystrokes, coordinates, armor, potion effects and more, movable on screen.".to_string() };
        let banner = container(
            row![
                text_span_client(&msg, !has_client_err),
                banner_btn,
            ]
            .spacing(14)
            .align_y(iced::Center),
        )
        .padding([12, 14])
        .width(Fill)
        .style(theme::diag_info);

        // tabs
        let tab = |label: String, t: Tab| {
            let on = self.tab == t;
            let b = button(text(label).size(13).font(theme::bold()).color(if on { theme::CYAN } else { theme::MUTED }).wrapping(iced::widget::text::Wrapping::None)).padding([9, 14]).style(theme::ghost_btn).on_press(Msg::Tab(t));
            column![b, container(Space::new()).width(Fill).height(2).style(move |_| container::Style { background: Some(iced::Background::Color(if on { theme::CYAN } else { Color::TRANSPARENT })), ..Default::default() })].width(iced::Length::Shrink)
        };
        let tabs = row![
            tab(format!("Installed ({nmods})"), Tab::Installed),
            tab("FPS & Chunk Gen".into(), Tab::FpsChunk),
            tab("Visual & Shaders".into(), Tab::VisualShaders),
            tab("Browse Modrinth/CurseForge".into(), Tab::Browse),
            Space::new().width(Fill),
            container(text(format!("{} · {}", self.mc, self.loader)).size(12.5).color(theme::MUTED).wrapping(iced::widget::text::Wrapping::None)).padding([0, 4]),
        ]
        .spacing(6)
        .align_y(iced::Center);

        let body: Element<Msg> = match self.tab {
            Tab::Installed => self.installed_view(),
            Tab::FpsChunk => self.curated_view(true),
            Tab::VisualShaders => self.curated_view(false),
            Tab::Browse => self.browse_view(),
        };

        let mut col_inner = column![banner, tabs].spacing(10);
        if let Some(b) = &self.busy {
            col_inner = col_inner.push(
                container(
                    column![
                        row![
                            text(b).size(12.5).font(theme::bold()).color(theme::BONE).width(Fill),
                            text("Running in background — safe to close").size(11).color(theme::MUTED),
                        ]
                        .align_y(iced::Center),
                        iced::widget::progress_bar(0.0..=1.0, 0.5).girth(5),
                    ]
                    .spacing(6),
                )
                .padding([10, 12])
                .width(Fill)
                .style(theme::diag_info),
            );
        }
        col_inner = col_inner.push(body);

        let mut status = column![].spacing(4);
        if let Some(b) = &self.busy {
            status = status.push(text(b).size(12).color(theme::WARN));
        }
        let foot = row![
            button(row![{ let i: Element<'static, Msg> = icons::icon("folder", 13.0, theme::BONE).into(); i }, text("Open mods folder").size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)].spacing(6).align_y(iced::Center)).padding([8, 14]).style(theme::plain_btn).on_press(Msg::OpenFolder),
            container(status).width(Fill).padding([0, 12]),
            button(text(if idle { "Close" } else { "Hide" }).size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([8, 18]).style(theme::plain_btn).on_press(Msg::Close),
        ]
        .align_y(iced::Center);

        container(column![head, container(col_inner).padding([12, 16]).height(Fill), container(foot).padding([10, 16])])
            .width(Fill)
            .height(Fill)
            .max_width(860)
            .max_height(640)
            .style(|_| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.97))),
                border: iced::Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.36),
                    width: 1.5,
                    radius: 16.0.into(),
                },
                shadow: iced::Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.92),
                    offset: iced::Vector::new(0.0, 18.0),
                    blur_radius: 44.0,
                },
                ..Default::default()
            })
            .into()
    }

    fn installed_view<'a>(&'a self) -> Element<'a, Msg> {
        let idle = self.busy.is_none();
        let tools = row![
            container(row![{ let i: Element<'static, Msg> = icons::icon("search", 13.0, theme::MUTED).into(); i }, text_input("Filter installed mods", &self.filter).on_input(Msg::Filter).padding([8, 4]).size(13).style(|t, s| { let mut st = theme::search_input(t, s); st.border.width = 0.0; st.background = iced::Background::Color(Color::TRANSPARENT); st })].spacing(8).align_y(iced::Center)).padding([0, 12]).width(Fill).style(theme::gb_box),
            button(text("+ Add .jar").size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([9, 12]).style(theme::sec_btn).on_press_maybe(idle.then_some(Msg::AddJar)),
            button(row![{ let i: Element<'static, Msg> = icons::icon("refresh", 13.0, theme::BONE).into(); i }, text("Check & Update").size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)].spacing(6).align_y(iced::Center)).padding([9, 12]).style(theme::plain_btn).on_press_maybe(idle.then_some(Msg::CheckUpdates)),
            button(row![{ let i: Element<'static, Msg> = icons::icon("bolt", 13.0, theme::on_accent()).into(); i }, text(if idle { "FPS Booster" } else { "Working…" }).size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)].spacing(6).align_y(iced::Center)).padding([9, 14]).style(theme::btn_primary).on_press_maybe(idle.then_some(Msg::InstallFps)),
        ]
        .spacing(8)
        .align_y(iced::Center);

        let list: Element<Msg> = match &self.mods {
            None => container(text("Reading the mods folder…").size(13).color(theme::MUTED)).padding(20).into(),
            Some(m) if m.is_empty() => container(text("No mods yet. Open Browse Mods to add some, or press FPS Booster.").size(13).color(theme::MUTED)).padding(20).into(),
            Some(m) => {
                let f = self.filter.trim().to_lowercase();
                let filtered: Vec<&ModEntry> = m.iter().filter(|e| f.is_empty() || e.title.to_lowercase().contains(&f) || e.filename.to_lowercase().contains(&f)).collect();
                if filtered.is_empty() {
                    container(text(format!("No installed mods match \"{}\".", self.filter.trim())).size(13).color(theme::MUTED)).padding(20).into()
                } else {
                    let mut col = column![].spacing(0);
                    if !self.warnings.is_empty() {
                        let mut wcol = column![text("MOD SCREENING ALERTS").size(10.5).font(theme::bold()).color(theme::WARN)].spacing(3);
                        for w in &self.warnings {
                            wcol = wcol.push(text(format!("• {w}")).size(11.5).color(theme::BONE));
                        }
                        col = col.push(container(wcol).padding([8, 12]).width(Fill).style(theme::diag_info));
                    }
                    for e in filtered {
                        let mut name_items: Vec<Element<'a, Msg>> = vec![text(&e.title).size(13.5).font(theme::bold()).into()];
                        if !e.explicit {
                            name_items.push(container(text("dependency").size(10.5).color(theme::CYAN).wrapping(iced::widget::text::Wrapping::None)).padding([1, 7]).style(theme::chip_accent).into());
                        }
                        let lower_fn = e.filename.to_ascii_lowercase();
                        let has_warn = self.warnings.iter().any(|w| w.to_ascii_lowercase().contains(&lower_fn));
                        if has_warn {
                            name_items.push(container(text("check / duplicate").size(10.5).color(theme::WARN).wrapping(iced::widget::text::Wrapping::None)).padding([1, 7]).style(theme::chip_accent).into());
                        }
                        let up = self.updates.as_ref().and_then(|u| u.iter().find(|u| u.filename == e.filename));
                        if let Some(u) = up {
                            name_items.push(button(text(format!("Update to {}", u.to_version)).size(10.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([1, 7]).style(theme::mini_btn).on_press_maybe(idle.then(|| Msg::UpdateOne(u.clone()))).into());
                        }
                        let name = iced::widget::Row::with_children(name_items).spacing(6).align_y(iced::Center).wrap().vertical_spacing(4.0);
                        let sub = match &e.version_number {
                            Some(v) => format!("{v} · {} · {}", e.filename, size_text(e.size)),
                            None => format!("{} · {}", e.filename, size_text(e.size)),
                        };
                        let file = e.filename.clone();
                        let file2 = e.filename.clone();
                        let tog = toggler(e.enabled).size(20).style(theme::toggler);
                        let tog = if idle { tog.on_toggle(move |on| Msg::Toggle(file.clone(), on)) } else { tog };
                        let r = row![
                            self.icon_box(&e.filename, &e.title, 40.0),
                            column![name, text(sub).size(12).color(theme::MUTED)].spacing(3).width(Fill),
                            tog,
                            button({ let i: Element<'static, Msg> = icons::icon("trash", 14.0, theme::MUTED).into(); i }).padding([7, 9]).style(theme::plain_btn).on_press_maybe(idle.then_some(Msg::Remove(file2))),
                        ]
                        .spacing(12)
                        .align_y(iced::Center);
                        col = col.push(container(r).padding([9, 8]).width(Fill));
                        col = col.push(container(Space::new()).width(Fill).height(1).style(theme::hairline));
                    }
                    scrollable(container(col).padding(iced::Padding { right: 12.0, ..Default::default() })).height(Fill).into()
                }
            }
        };
        column![tools, container(list).width(Fill).height(Fill).style(theme::console_box)].spacing(10).height(Fill).into()
    }

    fn curated_view<'a>(&'a self, fps_tab: bool) -> Element<'a, Msg> {
        let idle = self.busy.is_none();
        let installed_files: Vec<&str> = self
            .mods
            .as_ref()
            .map(|list| list.iter().map(|m| m.filename.as_str()).collect())
            .unwrap_or_default();
        let is_present = |slug: &str| {
            installed_files.iter().any(|f| modrinth::slug_matches_filename(slug, f))
        };

        let items: &[(&'static str, &'static str, &'static str)] = if fps_tab {
            &[
                ("sodium", "Sodium / Embeddium", "Core rendering engine overhaul for massive FPS gains."),
                ("lithium", "Lithium / Radium", "Game physics, AI, and tick optimization without changing mechanics."),
                ("ferrite-core", "FerriteCore", "Cuts memory usage significantly across modded & vanilla worlds."),
                ("immediatelyfast", "ImmediatelyFast", "Speeds up immediate-mode GUI, HUD, and entity rendering."),
                ("entityculling", "Entity Culling", "Skips rendering entities and block entities hidden behind walls."),
                ("better-block-entities", "BetterBlockEntities", "Optimizes chest, sign, and banner rendering."),
                ("dynamic-fps", "Dynamic FPS", "Reduces CPU/GPU load when Minecraft is unfocused or minimized."),
                ("c2me-fabric", "C2ME", "Parallel chunk generation & loading to eliminate sprint FPS drops."),
                ("noisium", "Noisium", "Optimizes worldgen noise calculations during fast exploration."),
                ("scalablelux", "ScalableLux", "Parallelized lighting engine for smooth chunk updates."),
                ("chunky", "Chunky (Pre-Gen)", "Pre-generates chunks cleanly to eliminate travel lag."),
                ("nvidium", "Nvidium (NVIDIA RTX)", "Mesh-shader terrain renderer for RTX GPUs (active when shaders are off)."),
                ("vulkanmod", "VulkanMod", "Alternative Vulkan renderer (replaces Sodium/Iris/Nvidium)."),
            ]
        } else {
            &[
                ("iris", "Iris Shaders", "Modern shader pack loader compatible with Sodium."),
                ("sodium-extra", "Sodium Extra", "Extra visual toggles, steady debug HUD, and particle/animation controls."),
                ("zoomify", "Zoomify", "Smooth, configurable cinematic spyglass-free zoom."),
                ("continuity", "Continuity", "Connected textures support for resource packs."),
                ("motionblur", "Motion Blur", "Optional subtle camera motion blur."),
            ]
        };

        let mut header = row![
            text(if fps_tab { "Recommended FPS, Chunk Gen & Engine Stack" } else { "Visual & Shader Enhancements" })
                .size(13)
                .font(theme::bold())
                .width(Fill),
        ]
        .align_y(iced::Center);
        if fps_tab {
            header = header.push(
                button(row![{ let i: Element<'static, Msg> = icons::icon("bolt", 13.0, theme::on_accent()).into(); i }, text(if idle { "Install Full Recommended Stack" } else { "Working…" }).size(12).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)].spacing(6).align_y(iced::Center))
                    .padding([8, 13])
                    .style(theme::btn_primary)
                    .on_press_maybe(idle.then_some(Msg::InstallFps)),
            );
        }

        let mut col = column![].spacing(0);
        for &(slug, title, desc) in items {
            let present = is_present(slug);
            let act: Element<Msg> = if present {
                container(text("Installed").size(11.5).font(theme::bold()).color(theme::CYAN)).padding([5, 11]).style(theme::chip_accent).into()
            } else {
                button(text("Install").size(12).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None))
                    .padding([7, 14])
                    .style(theme::btn_primary)
                    .on_press_maybe(idle.then_some(Msg::InstallSlug(slug, title)))
                    .into()
            };
            let card = row![
                column![text(title).size(13.5).font(theme::bold()), text(desc).size(12).color(theme::MUTED)].spacing(3).width(Fill),
                act,
            ]
            .spacing(12)
            .align_y(iced::Center);
            col = col.push(container(card).padding([10, 10]).width(Fill));
            col = col.push(container(Space::new()).width(Fill).height(1).style(theme::hairline));
        }

        column![
            header,
            container(scrollable(container(col).padding(iced::Padding { right: 12.0, ..Default::default() })).height(Fill))
                .width(Fill)
                .height(Fill)
                .style(theme::console_box),
        ]
        .spacing(10)
        .height(Fill)
        .into()
    }

    fn browse_view<'a>(&'a self) -> Element<'a, Msg> {
        let s = &self.search;
        let idle = self.busy.is_none();
        let pill = |label: &'a str, on: bool, m: Msg| button(text(label).size(11.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([5, 12]).style(theme::gchip(on)).on_press(m);
        let ph = format!("Search {} mods for {} ({})", if s.curse { "CurseForge" } else { "Modrinth" }, self.mc, self.loader);
        let tools = row![
            pill("Modrinth", !s.curse, Msg::Provider(false)),
            pill("CurseForge", s.curse, Msg::Provider(true)),
            container(row![{ let i: Element<'static, Msg> = icons::icon("search", 13.0, theme::MUTED).into(); i }, text_input(&ph, &s.query).on_input(Msg::Query).on_submit(Msg::Search).padding([8, 4]).size(13).style(|t, st| { let mut x = theme::search_input(t, st); x.border.width = 0.0; x.background = iced::Background::Color(Color::TRANSPARENT); x })].spacing(8).align_y(iced::Center)).padding([0, 12]).width(Fill).style(theme::gb_box),
            pick_list(SORTS.iter().map(|x| x.to_string()).collect::<Vec<_>>(), Some(s.sort.clone()), Msg::Sort).text_size(12).padding([8, 10]).width(130).style(theme::pick),
        ]
        .spacing(8)
        .align_y(iced::Center);

        let list: Element<Msg> = if s.loading && s.hits.is_empty() {
            container(text("Searching…").size(13).color(theme::MUTED)).padding(24).into()
        } else if s.hits.is_empty() {
            container(text(if s.searched { "No mods found for this version and loader." } else { "Search for a mod." }).size(13).color(theme::MUTED)).padding(24).into()
        } else {
            let have: Vec<&str> = self.mods.iter().flatten().filter_map(|m| m.project_id.as_deref()).collect();
            let mut col = column![].spacing(0);
            for h in &s.hits {
                let inst = have.contains(&h.project_id.as_str());
                let b = button(text(if inst { "Installed" } else { "Install" }).size(12).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None))
                    .padding([6, 14])
                    .width(86)
                    .style(if inst { theme::plain_btn } else { theme::btn_primary });
                let b = b.on_press_maybe((!inst && idle).then(|| Msg::InstallMod(h.project_id.clone())));
                let desc = truncate_desc(&h.description, 120);
                let title_row = iced::widget::Row::with_children(vec![
                    text(&h.title).size(13.5).font(theme::bold()).into(),
                    text(format!("by {}", h.author)).size(12.5).color(theme::MUTED).into(),
                ])
                .spacing(5)
                .wrap()
                .vertical_spacing(2.0);
                let r = row![
                    self.icon_box(&h.project_id, &h.title, 40.0),
                    column![title_row, text(desc).size(12).color(theme::MUTED)].spacing(3).width(Fill),
                    row![{ let i: Element<'static, Msg> = icons::icon("download", 12.0, theme::MUTED).into(); i }, text(short(h.downloads)).size(12).color(theme::MUTED).wrapping(iced::widget::text::Wrapping::None)].spacing(4).width(58).align_y(iced::Center),
                    b,
                ]
                .spacing(12)
                .align_y(iced::Center);
                col = col.push(container(r).padding([9, 8]).width(Fill));
                col = col.push(container(Space::new()).width(Fill).height(1).style(theme::hairline));
            }
            if s.hits.len() < s.total_hits as usize || s.loading {
                col = col.push(
                    container(
                        button(text(if s.loading { "Loading…" } else { "Load more" }).size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None))
                            .padding([8, 18])
                            .style(theme::plain_btn)
                            .on_press_maybe((!s.loading).then_some(Msg::More)),
                    )
                    .center_x(Fill)
                    .padding(10),
                );
            }
            scrollable(container(col).padding(iced::Padding { right: 12.0, ..Default::default() })).height(Fill).into()
        };
        column![tools, container(list).width(Fill).height(Fill).style(theme::console_box)].spacing(10).height(Fill).into()
    }
}

fn truncate_desc(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// "SM Craft Client" in bold above/beside its description.
fn text_span_client<'a>(msg: &str, with_name: bool) -> Element<'a, Msg> {
    if with_name {
        column![
            text("SM Craft Client").size(13).font(theme::bold()).color(theme::BONE),
            text(msg.to_string()).size(12.5).color(theme::MUTED),
        ]
        .spacing(2)
        .width(Fill)
        .into()
    } else {
        text(msg.to_string()).size(12.5).color(theme::WARN).width(Fill).into()
    }
}
