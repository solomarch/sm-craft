//! Pop-ups of the Instances page, ported from the old UI (see the video):
//! "Found on this PC" and the Modpacks / Import file tabs of "Add instance".
use crate::ops::{self, Res};
use crate::{icons, theme};
use iced::widget::image::Handle;
use iced::widget::{button, checkbox, column, container, image, pick_list, row, scrollable, text, text_input, Space};
use iced::{Color, Element, Fill, Length, Task};
use solocraft_core::modrinth::{self, SearchHit, SearchQuery, SearchResult};
use solocraft_core::scan::{self, Found, ImportOpts};
use solocraft_core::Engine;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// The common pop-up frame: title + close button, body, footer.
pub fn frame<'a, M: Clone + 'static>(title: &'a str, on_close: M, body: Element<'a, M>, footer: Element<'a, M>, width: f32, height: f32) -> Element<'a, M> {
    let head = row![
        text(title).size(14).font(theme::bold()),
        Space::new().width(Fill),
        button(Element::<'static, M>::from(icons::icon("x", 13.0, theme::MUTED))).padding([5, 8]).style(theme::ghost_btn).on_press(on_close)
    ]
    .align_y(iced::Center);
    container(column![container(head).padding([12, 16]).width(Fill).style(theme::console_head), container(body).padding([10, 16]).width(Fill).height(Fill), container(footer).padding([10, 16]).width(Fill)])
        .width(width)
        .height(height)
        .style(theme::panel)
        .into()
}

fn btn<'a, M: Clone + 'static>(label: &'a str, icon: Option<&'static str>, m: Option<M>, style: fn(&iced::Theme, button::Status) -> button::Style) -> Element<'a, M> {
    let c = if style as *const () as usize == theme::btn_primary as *const () as usize { Color::WHITE } else { theme::BONE };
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
    /// Something was imported: reload the list.
    Reload(String),
}

impl FoundState {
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
            FMsg::Scan => return (self.scan(engine), FOut::None),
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
                    return (Task::none(), FOut::Reload(format!("Imported {}", ok.join(", "))));
                }
                self.note = Some(Err(bad.join(" · ")));
                if !ok.is_empty() {
                    return (self.scan(engine), FOut::Reload(format!("Imported {}", ok.join(", "))));
                }
            }
            FMsg::Close => return (Task::none(), FOut::Close),
        }
        (Task::none(), FOut::None)
    }

    pub fn view<'a>(&'a self) -> Element<'a, FMsg> {
        let mut body = column![text("Pick what to bring into SM Craft. Your original launchers are never changed.").size(11.5).color(theme::MUTED)].spacing(10);
        if self.scanning {
            body = body.push(container(text("Looking for other launchers…").size(12)).padding(12).width(Fill).style(theme::box2));
        } else if self.items.is_empty() {
            body = body.push(
                container(column![text("No instances from other launchers were found in the usual places.").size(12).font(theme::bold()), text("Checked: Minecraft Launcher, Prism / PolyMC / MultiMC, and Modrinth App.").size(12).font(theme::bold())].spacing(3))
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
        if let Some(n) = &self.note {
            body = body.push(text(match n { Ok(s) | Err(s) => s.clone() }).size(12).color(if n.is_ok() { theme::OK } else { theme::DANGER }));
        }
        let any = self.sel.iter().any(|s| *s);
        let go = if self.importing { "Importing…" } else { "Import instances" };
        let footer = row![
            text("Files are copied. Accounts are not: sign in once in SM Craft.").size(11).color(theme::MUTED),
            Space::new().width(Fill),
            btn("Scan again", Some("refresh"), (!self.scanning && !self.importing).then_some(FMsg::Scan), theme::plain_btn),
            btn("Cancel", None, Some(FMsg::Close), theme::plain_btn),
            btn(go, None, (any && !self.importing).then_some(FMsg::Import), theme::btn_primary),
        ]
        .spacing(8)
        .align_y(iced::Center);
        frame("Found on this PC", FMsg::Close, body.into(), footer.into(), 660.0, 460.0)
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
    loading: bool,
    searched: bool,
    installing: Option<String>,
    note: Option<Result<String, String>>,
    gen: u32,
}

impl Default for Packs {
    fn default() -> Self {
        Packs { curse: false, query: String::new(), mc: String::new(), loader: "fabric".into(), cats: vec![], sort: "relevance".into(), hits: vec![], icons: HashMap::new(), loading: false, searched: false, installing: None, note: None, gen: 0 }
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
                        let tasks: Vec<Task<PMsg>> = x
                            .hits
                            .iter()
                            .filter_map(|h| h.icon_url.clone().filter(|u| !u.is_empty()).map(|u| (h.project_id.clone(), u)))
                            .map(|(pid, url)| {
                                Task::perform(
                                    async move {
                                        let r = solocraft_core::download::client().get(&url).send().await.ok()?;
                                        r.bytes().await.ok().map(|b| b.to_vec())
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
                self.icons.insert(pid, Handle::from_bytes(b));
            }
            PMsg::Icon(_, None) => {}
            PMsg::Install(pid, title) => {
                if self.installing.is_some() {
                    return (Task::none(), POut::None);
                }
                self.installing = Some(title);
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
                match r {
                    Ok(i) => return (Task::none(), POut::Installed(i.id)),
                    Err(e) => self.note = Some(Err(e)),
                }
            }
        }
        (Task::none(), POut::None)
    }

    pub fn view<'a>(&'a self) -> Element<'a, PMsg> {
        let pill = |label: &'a str, on: bool, m: PMsg| button(text(label).size(11.5).font(theme::bold())).padding([4, 11]).style(theme::gchip(on)).on_press(m);
        let sort = pick_list(SORTS.iter().map(|s| s.to_string()).collect::<Vec<_>>(), Some(self.sort.clone()), PMsg::Sort).text_size(12).padding([6, 9]).width(130);
        let top = row![
            pill("Modrinth", !self.curse, PMsg::Provider(false)),
            pill("CurseForge", self.curse, PMsg::Provider(true)),
            row![icons::icon("search", 13.0, theme::MUTED), text_input(if self.curse { "Search CurseForge modpacks" } else { "Search Modrinth modpacks" }, &self.query).style(theme::search_input).padding([6, 8]).size(12.5).on_input(PMsg::Query).on_submit(PMsg::Search).width(Fill)].spacing(6).align_y(iced::Center).width(Fill),
            sort,
            text_input("MC version", &self.mc).style(theme::search_input).padding([6, 8]).size(12.5).on_input(PMsg::Mc).on_submit(PMsg::Search).width(110),
        ]
        .spacing(6)
        .align_y(iced::Center);
        let mut lrow = row![].spacing(6);
        for l in LOADERS {
            let label = match l { "fabric" => "Fabric", "quilt" => "Quilt", "forge" => "Forge", "neoforge" => "NeoForge", _ => "Any loader" };
            lrow = lrow.push(pill(label, self.loader == l, PMsg::Loader(l.to_string())));
        }
        let mut head = column![top, lrow].spacing(8);
        if !self.curse {
            let mut c = row![].spacing(6);
            let mut c2 = row![].spacing(6);
            for (i, k) in CATS.iter().enumerate() {
                let b = pill(k, self.cats.iter().any(|x| x == k), PMsg::Cat(k.to_string()));
                if i < 5 { c = c.push(b) } else { c2 = c2.push(b) }
            }
            head = head.push(column![c, c2].spacing(6));
        }

        let list: Element<PMsg> = if self.loading {
            container(text("Searching…").size(12.5).color(theme::MUTED)).center_x(Fill).padding(40).into()
        } else if let Some(Err(e)) = &self.note {
            container(text(e).size(12.5).color(theme::DANGER)).padding(14).into()
        } else if self.hits.is_empty() {
            container(text("No modpacks found.").size(12.5).color(theme::MUTED)).center_x(Fill).padding(40).into()
        } else {
            let mut l = column![].spacing(2);
            for h in &self.hits {
                let ico: Element<PMsg> = match self.icons.get(&h.project_id) {
                    Some(hd) => image(hd.clone()).width(36).height(36).into(),
                    None => container(Space::new()).width(36).height(36).style(theme::tile).into(),
                };
                let mut tags = row![].spacing(4);
                for t in h.categories.iter().take(6) {
                    tags = tags.push(container(text(t.clone()).size(10)).padding([1, 6]).style(theme::tag_chip));
                }
                let busy = self.installing.is_some();
                let info = column![
                    row![text(&h.title).size(12.5).font(theme::bold()), text(format!("by {}", h.author)).size(11.5).color(theme::MUTED)].spacing(5),
                    text(h.description.chars().take(110).collect::<String>()).size(11).color(theme::MUTED),
                    tags
                ]
                .spacing(3)
                .width(Fill);
                let b = button(row![ico, info, text(format!("⤓ {}", short(h.downloads))).size(11).color(theme::MUTED)].spacing(10).align_y(iced::Center)).width(Fill).padding([7, 8]).style(theme::row_btn(false));
                l = l.push(if busy { b } else { b.on_press(PMsg::Install(h.project_id.clone(), h.title.clone())) });
            }
            scrollable(container(l).padding(iced::Padding { right: 8.0, ..Default::default() })).height(Fill).into()
        };
        let mut col = column![head, container(list).width(Fill).height(Fill).style(theme::console_box)].spacing(8);
        if let Some(t) = &self.installing {
            col = col.push(text(format!("Installing {t}…")).size(12).color(theme::WARN));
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
    pub fn dropped(&mut self, p: PathBuf) {
        self.path = p.display().to_string();
    }

    pub fn update(&mut self, engine: &Arc<Engine>, group: &str, m: IMsg) -> (Task<IMsg>, Option<String>) {
        match m {
            IMsg::Path(p) => self.path = p,
            IMsg::Name(n) => self.name = n,
            IMsg::Browse => {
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
                if let Some(p) = p {
                    self.path = p.display().to_string();
                }
            }
            IMsg::Go => {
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
        let mut c = column![
            row![lab("Modpack file"), text_input("/home/you/Downloads/pack.mrpack", &self.path).style(theme::search_input).padding([7, 10]).size(12.5).on_input(IMsg::Path).on_submit(IMsg::Go).width(Fill), btn("Browse…", Some("folder"), Some(IMsg::Browse), theme::plain_btn)].spacing(10).align_y(iced::Center),
            row![lab("Name (optional)"), text_input("Leave empty to use the pack's own name", &self.name).style(theme::search_input).padding([7, 10]).size(12.5).on_input(IMsg::Name).width(Fill)].spacing(10).align_y(iced::Center),
            row![btn(if self.busy { "Importing…" } else { "Import" }, Some("download"), (!self.busy && !self.path.trim().is_empty()).then_some(IMsg::Go), theme::btn_primary)],
        ]
        .spacing(10);
        if let Some(n) = &self.note {
            c = c.push(text(match n { Ok(s) | Err(s) => s.clone() }).size(12).color(if n.is_ok() { theme::OK } else { theme::DANGER }));
        }
        let li = |s: &'a str| text(format!("•  {s}")).size(12);
        c = c.push(column![
            text("Works with:").size(12),
            container(column![
                li("Modrinth modpacks (.mrpack, or a .zip with the same layout) — Fabric, Quilt, Forge, NeoForge"),
                li("CurseForge modpack exports (.zip with manifest.json) — uses CurseForge API key from Settings)"),
                li("Prism / MultiMC / PolyMC instance exports (.zip)"),
            ].spacing(3)).padding([0, 14]),
            text("Every download is verified against its checksum, and a failed import removes the half-made instance.").size(12),
        ].spacing(6));
        let _ = Length::Fill;
        c.into()
    }
}
