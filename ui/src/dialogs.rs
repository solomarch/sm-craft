//! Pop-ups of the Instances page, ported from the old UI (see the video):
//! "Found on this PC" and the Modpacks / Import file tabs of "Add instance".
use crate::ops::{self, Res};
use crate::{icons, theme};
use iced::widget::image::Handle;
use iced::widget::{button, checkbox, column, container, image, pick_list, row, scrollable, text, text_input, Space};
use iced::{Element, Fill, Task};
use solocraft_core::modrinth::{self, SearchHit, SearchQuery, SearchResult};
use solocraft_core::scan::{self, Found, ImportOpts};
use solocraft_core::Engine;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

const MAX_ICONS: usize = 200;
const MAX_ICON_BYTES: usize = 2 * 1024 * 1024;

/// The common pop-up frame: title + close button, body, footer.
pub fn frame<'a, M: Clone + 'static>(title: &'a str, on_close: M, body: Element<'a, M>, footer: Element<'a, M>, width: f32, height: f32) -> Element<'a, M> {
    frame_closable(title, Some(on_close), body, footer, width, height)
}

/// Same as `frame`, but disables the close button when `on_close` is `None` (e.g. mid-install).
pub fn frame_closable<'a, M: Clone + 'static>(title: &'a str, on_close: Option<M>, body: Element<'a, M>, footer: Element<'a, M>, width: f32, height: f32) -> Element<'a, M> {
    let head = row![
        text(title).size(14).font(theme::bold()).width(Fill),
        button(Element::<'static, M>::from(icons::icon("x", 13.0, theme::MUTED))).padding([5, 8]).style(theme::ghost_btn).on_press_maybe(on_close)
    ]
    .align_y(iced::Center);
    container(column![container(head).padding([12, 16]).width(Fill).style(theme::console_head), container(body).padding([10, 16]).width(Fill).height(Fill), container(footer).padding([10, 16]).width(Fill)])
        .width(Fill)
        .height(Fill)
        .max_width(width)
        .max_height(height)
        .style(theme::panel)
        .into()
}

fn btn<'a, M: Clone + 'static>(label: &'a str, icon: Option<&'static str>, m: Option<M>, style: fn(&iced::Theme, button::Status) -> button::Style) -> Element<'a, M> {
    let c = if style as *const () as usize == theme::btn_primary as *const () as usize { theme::on_accent() } else { theme::BONE };
    let mut r = row![].spacing(6).align_y(iced::Center);
    if let Some(i) = icon {
        let ic: Element<'static, M> = icons::icon(i, 13.0, c).into();
        r = r.push(ic);
    }
    r = r.push(text(label).size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None));
    let b = button(r).padding([6, 12]).style(style);
    match m {
        Some(m) => b.on_press(m).into(),
        None => b.into(),
    }
}

// ───────────────────────── Found on this PC ─────────────────────────

pub struct FoundState {
    items: Vec<Found>,
    sel: Vec<bool>,
    scanning: bool,
    importing: bool,
    note: Option<Result<String, String>>,
}

#[derive(Debug, Clone)]
pub enum FMsg {
    Scan,
    Scanned(Vec<Found>),
    Toggle(usize),
    Import,
    Imported(Vec<Result<String, String>>),
    Close,
}

pub enum FOut {
    None,
    Close,
    /// Something was imported and errors remain: reload the list while keeping the dialog open.
    Reload(String),
    /// All chosen instances imported cleanly: reload the list and close the dialog.
    ReloadDone(String),
}

impl FoundState {
    pub fn is_busy(&self) -> bool {
        self.importing
    }

    pub fn has_error(&self) -> bool {
        matches!(&self.note, Some(Err(_)))
    }

    pub fn open(engine: &Arc<Engine>) -> (Self, Task<FMsg>) {
        let mut s = FoundState { items: vec![], sel: vec![], scanning: false, importing: false, note: None };
        let t = s.scan(engine);
        (s, t)
    }

    fn scan(&mut self, engine: &Arc<Engine>) -> Task<FMsg> {
        self.scanning = true;
        self.note = None;
        let e = engine.clone();
        Task::perform(async move { tokio::task::spawn_blocking(move || scan::scan(&e.store)).await.unwrap_or_default() }, FMsg::Scanned)
    }

    pub fn update(&mut self, engine: &Arc<Engine>, m: FMsg) -> (Task<FMsg>, FOut) {
        match m {
            FMsg::Scan => {
                if self.scanning || self.importing {
                    return (Task::none(), FOut::None);
                }
                return (self.scan(engine), FOut::None);
            }
            FMsg::Scanned(v) => {
                self.scanning = false;
                self.sel = v.iter().map(|f| !f.already && !f.mc_version.is_empty()).collect();
                self.items = v;
            }
            FMsg::Toggle(i) => {
                if let Some(s) = self.sel.get_mut(i) {
                    *s = !*s;
                }
            }
            FMsg::Import => {
                let chosen: Vec<Found> = self.items.iter().zip(&self.sel).filter(|(_, s)| **s).map(|(f, _)| f.clone()).collect();
                if chosen.is_empty() || self.importing {
                    return (Task::none(), FOut::None);
                }
                self.importing = true;
                let e = engine.clone();
                let sink = crate::sink();
                return (
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                chosen
                                    .iter()
                                    .map(|f| scan::import_found(&e.store, f, &ImportOpts::default(), &*sink, "import").map(|i| i.name).map_err(ops::err))
                                    .collect::<Vec<_>>()
                            })
                            .await
                            .unwrap_or_default()
                        },
                        FMsg::Imported,
                    ),
                    FOut::None,
                );
            }
            FMsg::Imported(rs) => {
                self.importing = false;
                let ok: Vec<String> = rs.iter().filter_map(|r| r.as_ref().ok().cloned()).collect();
                let bad: Vec<String> = rs.iter().filter_map(|r| r.as_ref().err().cloned()).collect();
                if bad.is_empty() {
                    if ok.is_empty() {
                        self.note = Some(Err("No instances were imported".into()));
                        return (Task::none(), FOut::None);
                    }
                    return (Task::none(), FOut::ReloadDone(format!("Imported {}", ok.join(", "))));
                }
                self.note = Some(Err(bad.join(" · ")));
                if !ok.is_empty() {
                    let t = self.scan(engine);
                    self.note = Some(Err(bad.join(" · ")));
                    return (t, FOut::Reload(format!("Imported {}", ok.join(", "))));
                }
            }
            FMsg::Close => {
                return (Task::none(), FOut::Close);
            }
        }
        (Task::none(), FOut::None)
    }

    pub fn view<'a>(&'a self) -> Element<'a, FMsg> {
        let mut body = column![].spacing(10);
        if self.scanning {
            body = body.push(container(text("Looking for other launchers…").size(12)).padding(12).width(Fill).style(theme::box2));
        } else if self.items.is_empty() {
            body = body.push(
                container(column![text("No instances from other launchers were found in the usual places.").size(12).font(theme::bold()), text("Checked: Minecraft Launcher, Prism / PolyMC / MultiMC, and Modrinth App.").size(11.5).color(theme::MUTED)].spacing(3))
                    .padding(12)
                    .width(Fill)
                    .style(theme::box2),
            );
        } else {
            let mut l = column![].spacing(6);
            for (i, f) in self.items.iter().enumerate() {
                let loader = if f.loader.is_empty() || f.loader == "vanilla" { "Vanilla".to_string() } else { format!("{} {}", f.loader, f.loader_version) };
                let sub = format!("{} · {} {} · {} mods · {} worlds", f.launcher, f.mc_version, loader, f.mods, f.worlds);
                let tag: Element<FMsg> = if f.already {
                    container(text("already imported").size(10.5).color(theme::MUTED)).padding([2, 7]).style(theme::tag_chip).into()
                } else if f.mc_version.is_empty() {
                    container(text(if f.note.is_empty() { "unknown version".to_string() } else { f.note.clone() }).size(10.5).color(theme::WARN)).padding([2, 7]).style(theme::tag_chip).into()
                } else {
                    Space::new().into()
                };
                let can = !f.mc_version.is_empty();
                let cb = checkbox(self.sel.get(i).copied().unwrap_or(false)).on_toggle_maybe(can.then_some(move |_| FMsg::Toggle(i)));
                l = l.push(container(row![cb, column![text(&f.name).size(13).font(theme::bold()), text(sub).size(11).color(theme::MUTED)].spacing(2).width(Fill), tag].spacing(10).align_y(iced::Center)).padding([8, 10]).width(Fill).style(theme::box2));
            }
            body = body.push(scrollable(l).height(Fill));
        }
        body = body.push(text("Pick what to bring into SM Craft. Your original launchers are never changed.").size(11.5).color(theme::MUTED));
        if self.importing {
            body = body.push(
                container(
                    column![
                        text("Importing selected instances in background — safe to hide").size(12).font(theme::bold()).color(theme::BONE),
                        iced::widget::progress_bar(0.0..=1.0, 0.5).girth(5),
                    ]
                    .spacing(6),
                )
                .padding([10, 12])
                .width(Fill)
                .style(theme::diag_info),
            );
        }
        if let Some(n) = &self.note {
            body = body.push(text(match n { Ok(s) | Err(s) => s.clone() }).size(12).color(if n.is_ok() { theme::OK } else { theme::DANGER }));
        }
        let any = self.sel.iter().any(|s| *s);
        let go = if self.importing { "Importing…" } else { "Import instances" };
        let footer = row![
            text("Files are copied. Accounts are not: sign in once in SM Craft.").size(11).color(theme::MUTED).width(Fill),
            btn("Scan again", Some("refresh"), (!self.scanning && !self.importing).then_some(FMsg::Scan), theme::plain_btn),
            btn(if self.importing { "Hide" } else { "Cancel" }, None, Some(FMsg::Close), theme::plain_btn),
            btn(go, None, (any && !self.importing).then_some(FMsg::Import), theme::btn_primary),
        ]
        .spacing(8)
        .align_y(iced::Center);
        frame_closable("Found on this PC", Some(FMsg::Close), body.into(), footer.into(), 660.0, 460.0)
    }
}

// ───────────────────────── Add instance → Modpacks ─────────────────────────

const LOADERS: [&str; 5] = ["fabric", "quilt", "forge", "neoforge", "any"];
const CATS: [&str; 10] = ["adventure", "challenging", "combat", "kitchen-sink", "lightweight", "magic", "multiplayer", "optimization", "quests", "technology"];
const SORTS: [&str; 5] = ["relevance", "downloads", "follows", "newest", "updated"];

pub struct Packs {
    pub curse: bool,
    query: String,
    mc: String,
    loader: String,
    cats: Vec<String>,
    sort: String,
    hits: Vec<SearchHit>,
    icons: HashMap<String, Handle>,
    icon_order: VecDeque<String>,
    loading: bool,
    searched: bool,
    installing: Option<String>,
    install_started: Option<Instant>,
    note: Option<Result<String, String>>,
    gen: u32,
}

impl Default for Packs {
    fn default() -> Self {
        Packs { curse: false, query: String::new(), mc: String::new(), loader: "fabric".into(), cats: vec![], sort: "relevance".into(), hits: vec![], icons: HashMap::new(), icon_order: VecDeque::new(), loading: false, searched: false, installing: None, install_started: None, note: None, gen: 0 }
    }
}

#[derive(Debug, Clone)]
pub enum PMsg {
    Provider(bool),
    Query(String),
    Mc(String),
    Loader(String),
    Cat(String),
    Sort(String),
    Search,
    Hits(u32, Res<SearchResult>),
    Icon(String, Option<Vec<u8>>),
    Install(String, String),
    Installed(Res<solocraft_core::models::Instance>),
}

pub enum POut {
    None,
    Installed(String),
}

impl Packs {
    pub fn is_busy(&self) -> bool {
        self.installing.is_some()
    }

    pub fn start(&mut self, engine: &Arc<Engine>) -> Task<PMsg> {
        if self.searched {
            Task::none()
        } else {
            self.search(engine)
        }
    }

    fn search(&mut self, engine: &Arc<Engine>) -> Task<PMsg> {
        self.loading = true;
        self.searched = true;
        self.note = None;
        self.gen += 1;
        let gen = self.gen;
        let q = SearchQuery {
            query: self.query.trim().to_string(),
            project_type: "modpack".into(),
            mc_version: Some(self.mc.trim().to_string()).filter(|s| !s.is_empty()),
            loader: Some(self.loader.clone()).filter(|l| l != "any"),
            categories: if self.curse { vec![] } else { self.cats.clone() },
            sort: self.sort.clone(),
            offset: 0,
            limit: 20,
        };
        let (curse, e) = (self.curse, engine.clone());
        Task::perform(
            async move {
                if curse { solocraft_core::curseforge::search(&e.store, &q).await.map_err(ops::err) } else { modrinth::search(&q).await.map_err(ops::err) }
            },
            move |r| PMsg::Hits(gen, r),
        )
    }

    pub fn update(&mut self, engine: &Arc<Engine>, group: &str, m: PMsg) -> (Task<PMsg>, POut) {
        match m {
            PMsg::Provider(c) => {
                self.curse = c;
                self.hits.clear();
                return (self.search(engine), POut::None);
            }
            PMsg::Query(q) => self.query = q,
            PMsg::Mc(v) => self.mc = v,
            PMsg::Loader(l) => {
                self.loader = l;
                return (self.search(engine), POut::None);
            }
            PMsg::Cat(c) => {
                if let Some(p) = self.cats.iter().position(|x| *x == c) {
                    self.cats.remove(p);
                } else {
                    self.cats.push(c);
                }
                return (self.search(engine), POut::None);
            }
            PMsg::Sort(s) => {
                self.sort = s;
                return (self.search(engine), POut::None);
            }
            PMsg::Search => return (self.search(engine), POut::None),
            PMsg::Hits(g, r) => {
                if g != self.gen {
                    return (Task::none(), POut::None);
                }
                self.loading = false;
                match r {
                    Ok(x) => {
                        let mut seen = HashSet::new();
                        let tasks: Vec<Task<PMsg>> = x
                            .hits
                            .iter()
                            .filter_map(|h| h.icon_url.clone().filter(|u| !u.is_empty()).map(|u| (h.project_id.clone(), u)))
                            .filter(|(pid, _)| !self.icons.contains_key(pid) && seen.insert(pid.clone()))
                            .map(|(pid, url)| {
                                Task::perform(
                                    async move {
                                        let r = solocraft_core::download::client().get(&url).send().await.ok()?;
                                        if r.content_length().is_some_and(|n| n > MAX_ICON_BYTES as u64) {
                                            return None;
                                        }
                                        let b = r.bytes().await.ok()?;
                                        (b.len() <= MAX_ICON_BYTES).then(|| b.to_vec())
                                    },
                                    move |b| PMsg::Icon(pid.clone(), b),
                                )
                            })
                            .collect();
                        self.hits = x.hits;
                        return (Task::batch(tasks), POut::None);
                    }
                    Err(e) => {
                        self.hits.clear();
                        self.note = Some(Err(e));
                    }
                }
            }
            PMsg::Icon(pid, Some(b)) => {
                if !b.is_empty() && b.len() <= MAX_ICON_BYTES && !self.icons.contains_key(&pid) {
                    while self.icons.len() >= MAX_ICONS {
                        if let Some(oldest) = self.icon_order.pop_front() {
                            self.icons.remove(&oldest);
                        } else {
                            break;
                        }
                    }
                    self.icon_order.push_back(pid.clone());
                    self.icons.insert(pid, Handle::from_bytes(b));
                }
            }
            PMsg::Icon(_, None) => {}
            PMsg::Install(pid, title) => {
                if self.installing.is_some() {
                    return (Task::none(), POut::None);
                }
                self.installing = Some(title);
                self.install_started = Some(Instant::now());
                self.note = None;
                let (e, g, curse) = (engine.clone(), group.to_string(), self.curse);
                let sink = crate::sink();
                return (
                    Task::perform(
                        async move {
                            if curse {
                                solocraft_core::curseforge::install_modpack(&e.store, &pid, None, None, &g, &*sink).await.map_err(ops::err)
                            } else {
                                modrinth::install_modpack(&e.store, &pid, None, None, &g, &*sink).await.map_err(ops::err)
                            }
                        },
                        PMsg::Installed,
                    ),
                    POut::None,
                );
            }
            PMsg::Installed(r) => {
                self.installing = None;
                self.install_started = None;
                match r {
                    Ok(i) => {
                        let out = if i.notes.contains("manual-downloads.txt") {
                            let _ = eprintln!("[SM Craft] {}", i.notes);
                            POut::Installed(i.id)
                        } else {
                            POut::Installed(i.id)
                        };
                        return (Task::none(), out);
                    }
                    Err(e) => self.note = Some(Err(e)),
                }
            }
        }
        (Task::none(), POut::None)
    }

    pub fn view<'a>(&'a self, run: &'a crate::Run) -> Element<'a, PMsg> {
        let pill = |label: &'a str, on: bool, m: PMsg| button(text(label).size(11.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([4, 11]).style(theme::gchip(on)).on_press(m);
        let sort = pick_list(SORTS.iter().map(|s| s.to_string()).collect::<Vec<_>>(), Some(self.sort.clone()), PMsg::Sort).text_size(12).padding([6, 9]).width(130).style(theme::pick);
        let top = iced::widget::Row::with_children(vec![
            pill("Modrinth", !self.curse, PMsg::Provider(false)).into(),
            pill("CurseForge", self.curse, PMsg::Provider(true)).into(),
            row![icons::icon("search", 13.0, theme::MUTED), text_input(if self.curse { "Search CurseForge modpacks" } else { "Search Modrinth modpacks" }, &self.query).style(theme::search_input).padding([6, 8]).size(12.5).on_input(PMsg::Query).on_submit(PMsg::Search).width(Fill)].spacing(6).align_y(iced::Center).width(Fill).into(),
            sort.into(),
            text_input("MC version", &self.mc).style(theme::search_input).padding([6, 8]).size(12.5).on_input(PMsg::Mc).on_submit(PMsg::Search).width(110).into(),
        ])
        .spacing(6)
        .align_y(iced::Center)
        .wrap()
        .vertical_spacing(6.0);
        let lrow = iced::widget::Row::with_children(
            LOADERS
                .iter()
                .map(|l| {
                    let label = match *l { "fabric" => "Fabric", "quilt" => "Quilt", "forge" => "Forge", "neoforge" => "NeoForge", _ => "Any loader" };
                    pill(label, self.loader == *l, PMsg::Loader((*l).to_string())).into()
                })
                .collect::<Vec<_>>(),
        )
        .spacing(6)
        .wrap()
        .vertical_spacing(6.0);
        let mut head = column![top, lrow].spacing(8);
        if !self.curse {
            let crows = iced::widget::Row::with_children(
                CATS.iter().map(|k| pill(k, self.cats.iter().any(|x| x == k), PMsg::Cat((*k).to_string())).into()).collect::<Vec<_>>(),
            )
            .spacing(6)
            .wrap()
            .vertical_spacing(6.0);
            head = head.push(crows);
        }

        let list: Element<PMsg> = if self.loading {
            container(text("Searching…").size(12.5).color(theme::MUTED)).center_x(Fill).padding(40).into()
        } else if self.hits.is_empty() {
            if let Some(Err(e)) = &self.note {
                container(text(e).size(12.5).color(theme::DANGER)).padding(14).into()
            } else {
                container(text("No modpacks found.").size(12.5).color(theme::MUTED)).center_x(Fill).padding(40).into()
            }
        } else {
            let mut l = column![].spacing(2);
            for h in &self.hits {
                let ico: Element<PMsg> = match self.icons.get(&h.project_id) {
                    Some(hd) => image(hd.clone()).width(36).height(36).into(),
                    None => container(Space::new()).width(36).height(36).style(theme::tile).into(),
                };
                let tags = iced::widget::Row::with_children(
                    h.categories.iter().take(6).map(|t| container(text(t.clone()).size(10).wrapping(iced::widget::text::Wrapping::None)).padding([1, 6]).style(theme::tag_chip).into()).collect::<Vec<_>>(),
                )
                .spacing(4)
                .wrap()
                .vertical_spacing(4.0);
                let busy = self.installing.is_some();
                let desc = if h.description.chars().count() > 110 {
                    let mut d: String = h.description.chars().take(109).collect();
                    d.push('…');
                    d
                } else {
                    h.description.clone()
                };
                let title_row = iced::widget::Row::with_children(vec![
                    text(&h.title).size(12.5).font(theme::bold()).into(),
                    text(format!("by {}", h.author)).size(11.5).color(theme::MUTED).into(),
                ])
                .spacing(5)
                .wrap()
                .vertical_spacing(2.0);
                let info = column![title_row, text(desc).size(11).color(theme::MUTED), tags].spacing(3).width(Fill);
                let b = button(row![ico, info, text(format!("⤓ {}", short(h.downloads))).size(11).color(theme::MUTED).wrapping(iced::widget::text::Wrapping::None)].spacing(10).align_y(iced::Center)).width(Fill).padding([7, 8]).style(theme::row_btn(false));
                l = l.push(b.on_press_maybe((!busy).then(|| PMsg::Install(h.project_id.clone(), h.title.clone()))));
            }
            scrollable(container(l).padding(iced::Padding { right: 8.0, ..Default::default() })).height(Fill).into()
        };
        let mut col = column![head, container(list).width(Fill).height(Fill).style(theme::console_box)].spacing(8);
        if let Some(t) = &self.installing {
            let elapsed_s = self.install_started.map(|s| s.elapsed().as_secs()).unwrap_or(0);
            let (step_lbl, bar_val, meta_right) = if let Some(p) = &run.progress {
                if p.total > 0 {
                    let frac = (p.current as f32 / p.total as f32).clamp(0.0, 1.0);
                    let pct = (frac * 100.0).round() as u32;
                    let eta = if p.current >= 2 && p.total > p.current && elapsed_s >= 2 {
                        let rem = elapsed_s.saturating_mul(p.total - p.current) / p.current;
                        format!(" · ~{}:{:02} left", rem / 60, rem % 60)
                    } else {
                        String::new()
                    };
                    (
                        format!("{} ({}/{})", p.stage, p.current, p.total),
                        frac,
                        format!("{pct}% · {}:{:02}{eta}", elapsed_s / 60, elapsed_s % 60),
                    )
                } else {
                    let pulse = 0.25 + 0.55 * (((elapsed_s as f32 * 0.7).sin()).abs());
                    (p.stage.clone(), pulse, format!("{}:{:02}", elapsed_s / 60, elapsed_s % 60))
                }
            } else {
                ("Preparing modpack download…".to_string(), 0.12, format!("{}:{:02}", elapsed_s / 60, elapsed_s % 60))
            };
            let prog_card = container(
                column![
                    row![
                        text(format!("Installing {t}")).size(12.5).font(theme::bold()).width(Fill),
                        text(meta_right).size(11.5).font(iced::Font::MONOSPACE).color(theme::MUTED),
                    ]
                    .align_y(iced::Center),
                    text(step_lbl).size(11.5).color(theme::MUTED),
                    iced::widget::progress_bar(0.0..=1.0, bar_val).girth(7),
                ]
                .spacing(6),
            )
            .padding([10, 12])
            .width(Fill)
            .style(theme::diag_info);
            col = col.push(prog_card);
        } else if !self.hits.is_empty() {
            if let Some(Err(e)) = &self.note {
                col = col.push(text(e).size(12).color(theme::DANGER));
            }
        }
        col.height(Fill).into()
    }
}

fn short(n: u64) -> String {
    if n >= 1_000_000 { format!("{:.1}M", n as f64 / 1e6) } else if n >= 1_000 { format!("{}k", n / 1000) } else { n.to_string() }
}

// ───────────────────────── Add instance → Import file ─────────────────────────

#[derive(Default)]
pub struct ImportTab {
    path: String,
    name: String,
    busy: bool,
    note: Option<Result<String, String>>,
}

#[derive(Debug, Clone)]
pub enum IMsg {
    Path(String),
    Name(String),
    Browse,
    Picked(Option<PathBuf>),
    Go,
    Done(Res<solocraft_core::models::Instance>),
}

impl ImportTab {
    pub fn is_busy(&self) -> bool {
        self.busy
    }

    pub fn dropped(&mut self, p: PathBuf) {
        if !self.busy {
            self.path = p.display().to_string();
        }
    }

    pub fn update(&mut self, engine: &Arc<Engine>, group: &str, m: IMsg) -> (Task<IMsg>, Option<String>) {
        match m {
            IMsg::Path(p) => {
                if !self.busy {
                    self.path = p;
                }
            }
            IMsg::Name(n) => {
                if !self.busy {
                    self.name = n;
                }
            }
            IMsg::Browse => {
                if self.busy {
                    return (Task::none(), None);
                }
                return (
                    Task::perform(
                        async {
                            rfd::AsyncFileDialog::new().add_filter("Modpack", &["mrpack", "zip"]).pick_file().await.map(|f| f.path().to_path_buf())
                        },
                        IMsg::Picked,
                    ),
                    None,
                )
            }
            IMsg::Picked(p) => {
                if !self.busy {
                    if let Some(p) = p {
                        self.path = p.display().to_string();
                    }
                }
            }
            IMsg::Go => {
                if self.busy {
                    return (Task::none(), None);
                }
                let p = PathBuf::from(self.path.trim().trim_matches('"'));
                if !p.is_file() {
                    self.note = Some(Err("That file does not exist".into()));
                    return (Task::none(), None);
                }
                self.busy = true;
                self.note = None;
                let (e, g, n) = (engine.clone(), group.to_string(), self.name.trim().to_string());
                let sink = crate::sink();
                return (
                    Task::perform(
                        async move { solocraft_core::import::import_file(&e.store, &p, Some(n.as_str()).filter(|s| !s.is_empty()), &g, &*sink, "import").await.map_err(ops::err) },
                        IMsg::Done,
                    ),
                    None,
                );
            }
            IMsg::Done(r) => {
                self.busy = false;
                match r {
                    Ok(i) => {
                        self.path.clear();
                        self.name.clear();
                        return (Task::none(), Some(i.id));
                    }
                    Err(e) => self.note = Some(Err(e)),
                }
            }
        }
        (Task::none(), None)
    }

    pub fn view<'a>(&'a self) -> Element<'a, IMsg> {
        let lab = |s: &'a str| text(s).size(12).font(theme::bold()).width(110);
        let ph = if cfg!(windows) { "C:\\Users\\you\\Downloads\\pack.mrpack" } else { "/home/you/Downloads/pack.mrpack" };
        let path_in = text_input(ph, &self.path).style(theme::search_input).padding([7, 10]).size(12.5).width(Fill);
        let path_in = if self.busy { path_in } else { path_in.on_input(IMsg::Path).on_submit(IMsg::Go) };
        let name_in = text_input("Leave empty to use the pack's own name", &self.name).style(theme::search_input).padding([7, 10]).size(12.5).width(Fill);
        let name_in = if self.busy { name_in } else { name_in.on_input(IMsg::Name) };
        let mut c = column![
            row![lab("Modpack file"), path_in, btn("Browse…", Some("folder"), (!self.busy).then_some(IMsg::Browse), theme::plain_btn)].spacing(10).align_y(iced::Center),
            row![lab("Name (optional)"), name_in].spacing(10).align_y(iced::Center),
            row![btn(if self.busy { "Importing…" } else { "Import" }, Some("download"), (!self.busy && !self.path.trim().is_empty()).then_some(IMsg::Go), theme::btn_primary)],
        ]
        .spacing(10);
        if self.busy {
            c = c.push(
                container(
                    column![
                        text("Importing modpack archive & verifying checksums…").size(12).font(theme::bold()).color(theme::BONE),
                        iced::widget::progress_bar(0.0..=1.0, 0.5).girth(5),
                    ]
                    .spacing(6),
                )
                .padding([10, 12])
                .width(Fill)
                .style(theme::diag_info),
            );
        } else if let Some(n) = &self.note {
            c = c.push(text(match n { Ok(s) | Err(s) => s.clone() }).size(12).color(if n.is_ok() { theme::OK } else { theme::DANGER }));
        }
        let li = |s: &'a str| text(format!("•  {s}")).size(12);
        c = c.push(column![
            text("Works with:").size(12),
            container(column![
                li("Modrinth modpacks (.mrpack, or a .zip with the same layout) — Fabric, Quilt, Forge, NeoForge"),
                li("CurseForge modpack exports (.zip with manifest.json) — uses CurseForge API key from Settings"),
                li("Prism / MultiMC / PolyMC instance exports (.zip)"),
            ].spacing(3)).padding([0, 14]),
            text("Every download is verified against its checksum, and a failed import removes the half-made instance.").size(12).color(theme::MUTED),
        ].spacing(6));
        c.into()
    }
}
