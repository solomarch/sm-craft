//! Play page. Ported 1:1 from src/components/Home.tsx and the "Home Client Hub" block of app.css.
use crate::ops::{self, Item, Res};
use crate::{icons, skin, theme, Run};
use iced::widget::image::{FilterMethod, Handle};
use iced::widget::responsive;
use iced::widget::{button, column, container, image, pick_list, row, scrollable, text, Space, Stack};
use iced::{Color, ContentFit, Element, Fill, Length, Rectangle, Task};
use solocraft_core::home::{self, DayPlay, NewsItem, Shot, SkinInfo};
use solocraft_core::models::{Account, Instance};
use solocraft_core::modrinth::{self, SearchHit, SearchQuery, SearchResult};
use solocraft_core::Engine;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

/// FEATURED_WORLDS from Home.tsx (public/screenshots/shot-01/03/05/06).
static FEATURED: LazyLock<[(Handle, &'static str, (u32, u32)); 4]> = LazyLock::new(|| {
    [
        (Handle::from_bytes(&include_bytes!("../assets/world-01.jpg")[..]), "Alpine Ridge", (1280, 661)),
        (Handle::from_bytes(&include_bytes!("../assets/world-03.jpg")[..]), "Lantern Harbor", (1280, 720)),
        (Handle::from_bytes(&include_bytes!("../assets/world-05.jpg")[..]), "Obsidian Valley", (1280, 720)),
        (Handle::from_bytes(&include_bytes!("../assets/world-06.jpg")[..]), "Mossy Citadel", (1280, 720)),
    ]
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Instances,
    /// FPS & RAM Lab
    Fps,
    /// Mods (for the selected instance)
    Mods,
    /// Import Launchers (Instances page, scan dialog)
    Import,
    Settings,
    NewInstance,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Skin(Res<SkinInfo>),
    News(Res<Vec<NewsItem>>),
    Popular(Res<SearchResult>),
    Icon(String, Option<Vec<u8>>),
    Pick(Item),
    SelectCard(String),
    Scene,
    /// handled by the app shell
    Play(String),
    Stop(String),
    Go(Nav),
    InstallPack(String, String),
    OpenFolder(String),
    PickSkin,
    SkinFile(Option<Vec<u8>>),
    ResetSkin,
    PreviewFeatured(usize),
    PreviewShot(usize),
    ClosePreview,
}

pub struct State {
    account: Option<Account>,
    figure: Handle,
    custom_skin: bool,
    skin_note: Option<String>,
    news: Option<Vec<NewsItem>>,
    popular: Option<Vec<SearchHit>>,
    icons: HashMap<String, Handle>,
    week: Vec<DayPlay>,
    shots: Vec<(Shot, Handle, (u32, u32))>,
    instances: Vec<Instance>,
    selected: Option<String>,
    scene: usize,
    preview: Option<(Handle, String)>,
    root: std::path::PathBuf,
}

impl State {
    pub fn selected_id(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub fn new(engine: &Engine) -> (Self, Task<Msg>) {
        let mut s = State {
            account: None,
            figure: skin::default_figure(),
            custom_skin: false,
            skin_note: None,
            news: None,
            popular: None,
            icons: HashMap::new(),
            week: vec![],
            shots: vec![],
            instances: vec![],
            selected: None,
            scene: 0,
            preview: None,
            root: engine.paths().root.clone(),
        };
        s.reload_local(engine);
        let q = SearchQuery { query: String::new(), project_type: "modpack".into(), mc_version: None, loader: None, categories: vec![], sort: "downloads".into(), offset: 0, limit: 4 };
        let tasks = vec![
            Task::perform(async { home::news().await.map_err(ops::err) }, Msg::News),
            Task::perform(async move { modrinth::search(&q).await.map_err(ops::err) }, Msg::Popular),
            s.skin_task(),
        ];
        (s, Task::batch(tasks))
    }

    fn skin_path(&self, account_id: &str) -> std::path::PathBuf {
        self.root.join("skins").join(format!("{account_id}.png"))
    }

    /// Custom skin first (like readCustomSkin), otherwise the account's live skin.
    fn skin_task(&mut self) -> Task<Msg> {
        let Some(a) = self.account.clone() else { return Task::none() };
        if let Some(h) = std::fs::read(self.skin_path(&a.id)).ok().and_then(|b| skin::from_png(&b, false)) {
            self.figure = h;
            self.custom_skin = true;
            return Task::none();
        }
        self.custom_skin = false;
        self.figure = skin::default_figure();
        Task::perform(async move { home::skin(&a.uuid, &a.kind).await.map_err(ops::err) }, Msg::Skin)
    }

    /// Cheap local data, re-read every time the page is shown.
    pub fn reload_local(&mut self, engine: &Engine) {
        let acc = engine.store.load_accounts();
        let new_account = acc.active.as_ref().and_then(|id| acc.accounts.iter().find(|a| &a.id == id)).or(acc.accounts.first()).cloned();
        let changed = new_account.as_ref().map(|a| &a.id) != self.account.as_ref().map(|a| &a.id);
        self.account = new_account;
        if changed {
            let _ = self.skin_task();
        }
        self.week = home::playtime_week(engine.paths());
        self.shots = home::list_screenshots(engine.paths(), 12).into_iter().map(|s| (s.clone(), Handle::from_path(&s.path), ::image::image_dimensions(&s.path).unwrap_or((1920, 1080)))).collect();
        let mut list = engine.store.list_instances();
        list.sort_by(|a, b| b.last_played.unwrap_or(0).cmp(&a.last_played.unwrap_or(0)).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        if self.selected.as_ref().is_none_or(|id| !list.iter().any(|i| &i.id == id)) {
            self.selected = list.first().map(|i| i.id.clone());
        }
        self.instances = list;
    }

    pub fn update(&mut self, engine: &Arc<Engine>, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Play(_) | Msg::Stop(_) | Msg::Go(_) | Msg::InstallPack(..) => {}
            Msg::Pick(it) => self.selected = Some(it.id),
            Msg::SelectCard(id) => self.selected = Some(id),
            Msg::Scene => self.scene = (self.scene + 1) % FEATURED.len(),
            Msg::OpenFolder(id) => {
                let _ = ops::open_instance_sub(engine, &id, "game");
            }
            Msg::PickSkin => {
                if self.account.is_none() {
                    return Task::done(Msg::Go(Nav::Settings));
                }
                return Task::perform(
                    async {
                        let f = rfd::AsyncFileDialog::new().add_filter("PNG skin", &["png"]).pick_file().await?;
                        Some(f.read().await)
                    },
                    Msg::SkinFile,
                );
            }
            Msg::SkinFile(None) => {}
            Msg::SkinFile(Some(bytes)) => {
                let Some(a) = self.account.clone() else { return Task::none() };
                if bytes.len() > 400_000 {
                    self.skin_note = Some("That skin file is too large".into());
                    return Task::none();
                }
                let dims = image_dims(&bytes);
                if !matches!(dims, Some((64, 64)) | Some((64, 32))) {
                    self.skin_note = Some("A skin image must be 64x64 (or 64x32) pixels".into());
                    return Task::none();
                }
                if let Some(h) = skin::from_png(&bytes, false) {
                    let p = self.skin_path(&a.id);
                    if let Some(d) = p.parent() {
                        let _ = std::fs::create_dir_all(d);
                    }
                    let _ = std::fs::write(&p, &bytes);
                    self.figure = h;
                    self.custom_skin = true;
                    self.skin_note = None;
                }
            }
            Msg::ResetSkin => {
                if let Some(a) = &self.account {
                    let _ = std::fs::remove_file(self.skin_path(&a.id));
                }
                self.skin_note = None;
                return self.skin_task();
            }
            Msg::Skin(r) => match r {
                Ok(info) => {
                    if self.custom_skin {
                        return Task::none();
                    }
                    self.skin_note = None;
                    if let Some(bytes) = info.data_url.split_once(',').and_then(|(_, b)| home::b64_decode(b)) {
                        if let Some(h) = skin::from_png(&bytes, info.slim) {
                            self.figure = h;
                        }
                    }
                }
                Err(_) => {}
            },
            Msg::News(r) => self.news = Some(r.unwrap_or_default()),
            Msg::Popular(r) => {
                let hits = r.map(|x| x.hits).unwrap_or_default();
                let tasks: Vec<Task<Msg>> = hits
                    .iter()
                    .filter_map(|h| h.icon_url.clone().filter(|u| !u.is_empty()).map(|u| (h.project_id.clone(), u)))
                    .map(|(pid, url)| {
                        Task::perform(
                            async move {
                                let r = solocraft_core::download::client().get(&url).send().await.ok()?;
                                r.bytes().await.ok().map(|b| b.to_vec())
                            },
                            move |b| Msg::Icon(pid.clone(), b),
                        )
                    })
                    .collect();
                self.popular = Some(hits);
                return Task::batch(tasks);
            }
            Msg::Icon(pid, Some(bytes)) => {
                self.icons.insert(pid, Handle::from_bytes(bytes));
            }
            Msg::Icon(_, None) => {}
            Msg::PreviewFeatured(i) => {
                let (h, t, _) = &FEATURED[i % FEATURED.len()];
                self.preview = Some((h.clone(), (*t).to_string()));
            }
            Msg::PreviewShot(i) => {
                if let Some((s, h, _)) = self.shots.get(i) {
                    self.preview = Some((h.clone(), s.name.clone()));
                }
            }
            Msg::ClosePreview => self.preview = None,
        }
        Task::none()
    }

    pub fn close_preview(&mut self) -> bool {
        self.preview.take().is_some()
    }

    pub fn view<'a>(&'a self, engine: Option<&'a Engine>, run: &'a Run) -> Element<'a, Msg> {
        let sel = self.selected.as_ref().and_then(|id| self.instances.iter().find(|i| &i.id == id));
        let active = move |id: &str| {
            engine.is_some_and(|e| e.is_running(id)) || matches!(run.states.get(id).map(|s| s.state.as_str()), Some("preparing" | "downloading" | "launching" | "running"))
        };
        let total_week: u64 = self.week.iter().map(|d| d.secs).sum();
        let backdrop = &FEATURED[self.scene % FEATURED.len()];

        // ---------------- hero-cmd (left)
        let running = sel.is_some_and(|i| active(&i.id));
        let badge: Element<Msg> = {
            let label = if running { "IN GAME" } else if sel.is_some() { "CLIENT READY" } else { "WELCOME" };
            if running {
                container(row![container(Space::new()).width(6).height(6).style(theme::dot(Color::from_rgb(0.016, 0.125, 0.055))), text(label).size(10.5).font(theme::bold()).color(Color::from_rgb(0.016, 0.125, 0.055))].spacing(6).align_y(iced::Center))
                    .padding([0, 10])
                    .height(24)
                    .center_y(24)
                    .style(theme::pill_live)
                    .into()
            } else {
                container(row![container(Space::new()).width(6).height(6).style(theme::dot(theme::CYAN)), text(label).size(10.5).font(theme::bold()).color(theme::CYAN)].spacing(6).align_y(iced::Center))
                    .padding([0, 10])
                    .height(24)
                    .center_y(24)
                    .style(theme::chip_accent)
                    .into()
            }
        };
        let mut badge_els: Vec<Element<Msg>> = vec![badge];
        if let Some(i) = sel {
            badge_els.push(stage_chip(loader_label(i)));
            badge_els.push(stage_chip(format!("{} RAM", fmt_ram_gb(i.max_ram_mb))));
        }
        badge_els.push(stage_chip("Right Shift HUD".into()));
        let badges = iced::widget::Row::with_children(badge_els).spacing(7).wrap().vertical_spacing(6.0);

        let title = text(sel.map(|i| i.name.as_str()).unwrap_or("SM Craft Client")).size(38).font(theme::bold());
        let sub = text(match sel {
            Some(i) => format!("Minecraft {} · Last played {} · Pure client HUD & external root FPS tuning.", i.mc_version, ago(i.last_played)),
            None => "Pick any version, fetch Java automatically, allocate custom RAM, and launch in one click.".into(),
        })
        .size(13.5)
        .color(theme::MUTED);

        let cta = |ic: &'static str, label: &'static str, stop: bool, m: Msg| -> Element<Msg> {
            button(row![icons::icon(ic, 16.0, Color::WHITE), text(label).size(14).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)].spacing(9).align_y(iced::Center))
                .padding([13, 22])
                .style(theme::launch_cta(stop))
                .on_press(m)
                .into()
        };
        let mut cluster_els: Vec<Element<Msg>> = Vec::new();
        match sel {
            Some(i) if running => cluster_els.push(cta("stop", "STOP GAME", true, Msg::Stop(i.id.clone()))),
            Some(i) => cluster_els.push(cta("play", "LAUNCH GAME", false, Msg::Play(i.id.clone()))),
            None => cluster_els.push(cta("plus", "CREATE PROFILE", false, Msg::Go(Nav::NewInstance))),
        }
        if let Some(i) = sel {
            let items: Vec<Item> = self.instances.iter().map(|x| Item { id: x.id.clone(), label: format!("{} · {}", truncate_label(&x.name, 20), x.mc_version) }).collect();
            let cur = items.iter().find(|x| x.id == i.id).cloned();
            cluster_els.push(pick_list(items, cur, Msg::Pick).padding([13, 14]).width(240).style(theme::pick).into());
        }
        let cluster = iced::widget::Row::with_children(cluster_els).spacing(8).wrap().vertical_spacing(8.0);

        let dp = |ic: &'static str, label: &'static str, m: Option<Msg>| -> Element<Msg> {
            let b = button(row![icons::icon(ic, 13.0, theme::MUTED), text(label).size(12).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)].spacing(6).align_y(iced::Center)).padding([7, 12]).style(theme::dock_pill);
            match m {
                Some(m) => b.on_press(m).into(),
                None => b.into(),
            }
        };
        let actions = iced::widget::Row::with_children(vec![
            dp("bolt", "FPS & RAM Lab", Some(Msg::Go(Nav::Fps))),
            dp("puzzle", "Mods", sel.map(|_| Msg::Go(Nav::Mods))),
            dp("refresh", "Import Launchers", Some(Msg::Go(Nav::Import))),
            dp("folder", "Folder", sel.map(|i| Msg::OpenFolder(i.id.clone()))),
        ])
        .spacing(7)
        .wrap()
        .vertical_spacing(7.0);

        let cmd = column![badges, title, sub, container(cluster).padding(iced::Padding { top: 4.0, ..Default::default() }), actions].spacing(12);

        // ---------------- hero-avatar-card (right)
        let acc_name = self.account.as_ref().map(|a| a.username.clone()).unwrap_or_else(|| "Offline".into());
        let kind: Element<Msg> = match &self.account {
            Some(a) => container(text(if a.kind == "microsoft" { "MSA" } else { "LOCAL" }).size(9.5).font(theme::bold()).color(theme::CYAN)).padding([2, 6]).style(theme::kind_badge).into(),
            None => container(text("LOCAL").size(9.5).font(theme::bold()).color(theme::CYAN)).padding([2, 6]).style(theme::kind_badge).into(),
        };
        let mut ctl = row![button(text(if self.account.is_some() { "Change Skin" } else { "Sign In" }).size(11).font(theme::bold())).padding([4, 9]).style(theme::mini_btn).on_press(Msg::PickSkin)].spacing(6);
        if self.account.is_some() && self.custom_skin {
            ctl = ctl.push(button(text("Reset").size(11).font(theme::bold())).padding([4, 9]).style(theme::mini_btn).on_press(Msg::ResetSkin));
        }
        let mut card = column![
            row![text(acc_name).size(12).font(theme::bold()).width(Fill), kind].align_y(iced::Center).spacing(8),
            container(image(self.figure.clone()).height(152).content_fit(ContentFit::Contain).filter_method(FilterMethod::Nearest)).width(Fill).height(152).center_x(Fill).center_y(152),
            container(ctl).center_x(Fill),
            row![stat_tile(dur(total_week), "This Week"), stat_tile(sel.map(|i| dur(i.play_time_secs)).unwrap_or_else(|| "0 min".into()), "Profile")].spacing(7),
        ]
        .spacing(8)
        .align_x(iced::Center);
        if let Some(n) = &self.skin_note {
            card = card.push(text(n).size(10).color(theme::DANGER));
        }
        let card = container(card).padding([13, 14]).width(Fill).style(theme::avatar_card);
        let right = container(card).width(240).padding(iced::Padding { top: 24.0, ..Default::default() });

        let content = row![container(cmd).width(Fill).center_y(Fill), right].spacing(18).height(Fill);
        let scene_btn = container(
            button(text(backdrop.1).size(11).font(theme::bold())).padding([5, 10]).style(theme::pill_btn).on_press(Msg::Scene),
        )
        .padding(14)
        .width(Fill)
        .height(Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Top);

        let hero = Stack::new()
            .push(cover(backdrop.0.clone(), backdrop.2))
            .push(container(Space::new()).width(Fill).height(Fill).style(theme::dim(0.64)))
            .push(container(Space::new()).width(Fill).height(Fill).style(theme::scrim_h))
            .push(container(Space::new()).width(Fill).height(Fill).style(theme::scrim_v))
            .push(container(content).padding([26, 28]).width(Fill).height(Fill))
            .push(scene_btn);
        let hero = container(hero).width(Fill).height(392).clip(true).style(theme::hero_frame);

        // ---------------- Profiles
        let prof_count = self.instances.len().min(4);
        let prof_indices: Vec<Option<usize>> = (0..prof_count).map(Some).chain(std::iter::once(None)).collect();
        let prow: Element<'a, Msg> = responsive(move |size| {
            let cols = (((size.width + 14.0) / 215.0).floor() as usize).clamp(1, 5);
            let mut g = column![].spacing(14);
            for chunk in prof_indices.chunks(cols) {
                let mut r = row![].spacing(14);
                for slot in chunk {
                    let cell: Element<'a, Msg> = match *slot {
                        Some(idx) => {
                            let i = &self.instances[idx];
                            let on = self.selected.as_deref() == Some(i.id.as_str());
                            let act = active(&i.id);
                            let art = { let f = &FEATURED[idx % FEATURED.len()]; (f.0.clone(), f.2) };
                            let top = row![
                                container(text(loader_label(i)).size(10.5).font(theme::bold()).color(theme::MUTED)).padding([2, 7]).style(theme::tag_chip),
                                Space::new().width(Fill),
                                if act { Element::from(container(text("RUNNING").size(10).font(theme::bold()).color(Color::from_rgb(0.02, 0.18, 0.086))).padding([2, 7]).style(theme::live_badge)) } else { Space::new().into() },
                            ]
                            .align_y(iced::Center);
                            let foot = row![
                                column![
                                    text(truncate_label(&i.name, 26)).size(13.5).font(theme::bold()),
                                    text(format!("{} · {} · {}", i.mc_version, fmt_ram_gb(i.max_ram_mb), ago(i.last_played))).size(11).color(theme::MUTED),
                                ]
                                .spacing(2)
                                .width(Fill),
                                Space::new().width(40).height(34),
                            ]
                            .align_y(iced::alignment::Vertical::Bottom)
                            .spacing(8);
                            let body = Stack::new()
                                .push(cover(art.0, art.1))
                                .push(container(Space::new()).width(Fill).height(Fill).style(theme::dim(0.65)))
                                .push(container(Space::new()).width(Fill).height(Fill).style(|_| container::Style {
                                    background: Some(iced::Gradient::Linear(iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI)).add_stop(0.0, Color::from_rgba(0.0, 0.0, 0.0, 0.15)).add_stop(1.0, Color::from_rgba(0.055, 0.075, 0.125, 0.94))).into()),
                                    ..Default::default()
                                }))
                                .push(container(column![top, Space::new().height(Fill), foot].height(Fill)).padding([11, 13]).width(Fill).height(Fill));
                            let bg = container(body).width(Fill).height(132).clip(true).style(|_| container::Style {
                                background: Some(iced::Background::Color(Color::from_rgb(0.055, 0.075, 0.125))),
                                border: iced::Border { radius: 14.0.into(), ..Default::default() },
                                ..Default::default()
                            });
                            let click = button(Space::new().width(Fill).height(132)).width(Fill).height(132).padding(0).style(theme::card_border(on)).on_press(Msg::SelectCard(i.id.clone()));
                            let pic: Element<'static, Msg> = icons::icon(if act { "stop" } else { "play" }, 15.0, Color::WHITE).into();
                            let play = container(
                                button(container(pic).center_x(Fill).center_y(Fill))
                                    .width(34)
                                    .height(34)
                                    .style(theme::prof_play)
                                    .on_press(if act { Msg::Stop(i.id.clone()) } else { Msg::Play(i.id.clone()) }),
                            )
                            .width(Fill)
                            .height(132)
                            .padding(iced::Padding { right: 13.0, bottom: 11.0, top: 0.0, left: 0.0 })
                            .align_x(iced::alignment::Horizontal::Right)
                            .align_y(iced::alignment::Vertical::Bottom);
                            Stack::new().push(bg).push(click).push(play).width(Fill).height(132).into()
                        }
                        None => button(container(column![icons::icon("plus", 18.0, theme::MUTED), text("New Profile").size(13).font(theme::bold())].spacing(7).align_x(iced::Center)).center_x(Fill).center_y(Fill))
                            .width(Fill)
                            .height(132)
                            .style(theme::add_card)
                            .on_press(Msg::Go(Nav::NewInstance))
                            .into(),
                    };
                    r = r.push(container(cell).width(Fill));
                }
                for _ in chunk.len()..cols {
                    r = r.push(Space::new().width(Fill));
                }
                g = g.push(r);
            }
            g.into()
        })
        .height(Length::Shrink)
        .into();
        let profiles = column![
            row![section("PROFILES"), Space::new().width(Fill), button(text("Manage All").size(11.5).font(theme::bold())).padding([5, 11]).style(theme::sec_btn).on_press(Msg::Go(Nav::Instances))].align_y(iced::Center),
            prow,
        ]
        .spacing(10);

        // ---------------- PLAYTIME + NEWS
        let make_playtime = move || -> Element<'a, Msg> {
            let max = self.week.iter().map(|d| d.secs).max().unwrap_or(0).max(1);
            let n = self.week.len();
            let mut bars = row![].spacing(8).align_y(iced::alignment::Vertical::Bottom).height(112);
            let mut labels = row![].spacing(8);
            for (k, d) in self.week.iter().enumerate() {
                let pct = (d.secs as f32 / max as f32 * 100.0).max(4.0);
                let h = (pct / 100.0 * 104.0).max(6.0);
                let c = if k + 1 == n { theme::CYAN } else { Color::from_rgba(0.22 * 0.4 + 0.07 * 0.6, 0.74 * 0.4 + 0.08 * 0.6, 0.97 * 0.4 + 0.12 * 0.6, 1.0) };
                bars = bars.push(
                    column![Space::new().height(Fill), container(Space::new()).width(Fill).height(h).style(move |_| container::Style {
                        background: Some(c.into()),
                        border: iced::Border { radius: iced::border::Radius { top_left: 4.0, top_right: 4.0, bottom_right: 0.0, bottom_left: 0.0 }, ..Default::default() },
                        ..Default::default()
                    })]
                    .width(Fill)
                    .height(112),
                );
                labels = labels.push(container(text(weekday(&d.date)).size(10.5).color(theme::MUTED)).width(Fill).center_x(Fill));
            }
            let playtime = column![
                row![text("PLAYTIME").size(11).font(theme::bold()).color(theme::DIM), Space::new().width(Fill), text(format!("7 days · {}", dur(total_week))).size(11).font(theme::bold()).color(theme::MUTED)],
                container(bars).padding(iced::Padding { top: 8.0, ..Default::default() }),
                labels,
            ]
            .spacing(10);
            container(playtime).padding(15).width(Fill).style(theme::panel).into()
        };

        let make_news = move || -> Element<'a, Msg> {
            let mut news_col = column![text("MINECRAFT NEWS").size(11).font(theme::bold()).color(theme::DIM)].spacing(10);
            match &self.news {
                None => news_col = news_col.push(text("Loading…").size(12).color(theme::MUTED)),
                Some(v) if v.is_empty() => news_col = news_col.push(text("Can't load the news right now.").size(12).color(theme::MUTED)),
                Some(v) => {
                    let mut list = column![];
                    for (k, nw) in v.iter().enumerate() {
                        let ver = if !nw.version.is_empty() && !nw.title.contains(&nw.version) { nw.version.clone() } else { String::new() };
                        let meta = [ver, dmy(&nw.date)].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
                        let r = column![
                            row![
                                container(text(if nw.kind.is_empty() { "Patch notes".to_string() } else { nw.kind.clone() }).size(10.5).font(theme::bold()).color(theme::MUTED)).padding([2, 7]).style(theme::tag_chip),
                                Space::new().width(Fill),
                                text(meta).size(11.5).color(theme::MUTED),
                            ]
                            .spacing(8)
                            .align_y(iced::Center),
                            text(&nw.title).size(14).font(theme::bold()),
                        ]
                        .spacing(5);
                        list = list.push(container(r).padding([8, 0]).width(Fill));
                        if k + 1 < v.len() {
                            list = list.push(container(Space::new()).width(Fill).height(1).style(theme::hairline));
                        }
                    }
                    news_col = news_col.push(list);
                }
            }
            container(news_col).padding(15).width(Fill).style(theme::panel).into()
        };

        let two: Element<'a, Msg> = responsive(move |size| {
            if size.width >= 760.0 {
                row![container(make_playtime()).width(Fill), container(make_news()).width(Fill)].spacing(14).align_y(iced::alignment::Vertical::Top).into()
            } else {
                column![make_playtime(), make_news()].spacing(14).into()
            }
        })
        .height(Length::Shrink)
        .into();

        // ---------------- Popular Modpacks
        let pop_head = row![section("POPULAR MODPACKS"), Space::new().width(Fill), text("One-click Modrinth install").size(11.5).color(theme::DIM)].align_y(iced::Center);
        let pop_body: Element<Msg> = match &self.popular {
            None => text("Loading…").size(12).color(theme::MUTED).into(),
            Some(v) if v.is_empty() => text("Can't reach Modrinth right now.").size(12).color(theme::MUTED).into(),
            Some(v) => {
                let mut c = column![];
                for (k, h) in v.iter().enumerate() {
                    let ico: Element<Msg> = match self.icons.get(&h.project_id) {
                        Some(hd) => container(image(hd.clone()).width(40).height(40).content_fit(ContentFit::Cover)).width(40).height(40).clip(true).style(theme::tile).into(),
                        None => container(text("MP").size(11).font(theme::bold()).color(theme::MUTED)).width(40).height(40).center_x(40).center_y(40).style(theme::tile).into(),
                    };
                    let r = row![
                        ico,
                        column![text(&h.title).size(13.5).font(theme::bold()), text(format!("Modrinth · {} downloads", compact(h.downloads))).size(11.5).color(theme::MUTED)].spacing(2).width(Fill),
                        button(text("INSTALL").size(11).font(theme::bold())).padding([6, 12]).style(theme::pill_btn).on_press(Msg::InstallPack(h.project_id.clone(), h.title.clone())),
                    ]
                    .spacing(12)
                    .align_y(iced::Center);
                    c = c.push(container(r).padding([8, 0]).width(Fill));
                    if k + 1 < v.len() {
                        c = c.push(container(Space::new()).width(Fill).height(1).style(theme::hairline));
                    }
                }
                c.into()
            }
        };
        let pop = container(pop_body).padding(15).width(Fill).style(theme::panel);

        // ---------------- Screenshots / Featured Worlds
        let (shots_title, shots_sub) = if self.shots.is_empty() { ("FEATURED WORLDS", Some("In-game F2 screenshots also appear here")) } else { ("SCREENSHOTS", None) };
        let shots_head = row![section(shots_title), Space::new().width(Fill), match shots_sub { Some(s) => Element::from(text(s).size(11.5).color(theme::DIM)), None => Space::new().into() }].align_y(iced::Center);
        let shot_card = |h: Handle, dims: (u32, u32), name: String, sub: Option<&'static str>, m: Msg| -> Element<Msg> {
            let cap = container(
                row![text(name).size(12).font(theme::bold()).color(Color::WHITE).width(Fill), match sub { Some(s) => Element::from(text(s).size(11).color(Color { a: 0.8, ..Color::WHITE })), None => Space::new().into() }].align_y(iced::Center),
            )
            .padding([7, 10])
            .width(Fill)
            .style(|_| container::Style {
                background: Some(iced::Gradient::Linear(iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI)).add_stop(0.0, Color::TRANSPARENT).add_stop(1.0, Color::from_rgba(0.0, 0.0, 0.0, 0.82))).into()),
                ..Default::default()
            });
            let body = Stack::new()
                .push(cover(h, dims))
                .push(container(cap).width(Fill).height(Fill).align_y(iced::alignment::Vertical::Bottom));
            let frame = container(body).width(Fill).height(Length::Fixed(138.0)).clip(true).style(|_| container::Style { border: iced::Border { color: theme::EDGE, width: 1.0, radius: 14.0.into() }, ..Default::default() });
            button(frame).padding(0).width(Fill).style(|_, _| button::Style::default()).on_press(m).into()
        };
        let shot_count = if self.shots.is_empty() { FEATURED.len() } else { self.shots.len() };
        let shot_indices: Vec<usize> = (0..shot_count).collect();
        let grid: Element<'a, Msg> = responsive(move |size| {
            let cols = (((size.width + 14.0) / 220.0).floor() as usize).clamp(1, 4);
            let mut g = column![].spacing(14);
            for chunk in shot_indices.chunks(cols) {
                let mut r = row![].spacing(14);
                for &idx in chunk {
                    let cell = if self.shots.is_empty() {
                        let (h, t, d) = &FEATURED[idx];
                        shot_card(h.clone(), *d, (*t).to_string(), Some("Preview"), Msg::PreviewFeatured(idx))
                    } else {
                        let (s, h, d) = &self.shots[idx];
                        shot_card(h.clone(), *d, s.name.clone(), None, Msg::PreviewShot(idx))
                    };
                    r = r.push(container(cell).width(Fill));
                }
                for _ in chunk.len()..cols {
                    r = r.push(Space::new().width(Fill));
                }
                g = g.push(r);
            }
            g.into()
        })
        .height(Length::Shrink)
        .into();
        let shots_block = column![shots_head, grid].spacing(10);

        let page = scrollable(
            container(column![hero, profiles, two, column![pop_head, pop].spacing(10), shots_block, Space::new().height(8)].spacing(14).max_width(1360))
                .center_x(Fill)
                .padding(iced::Padding { right: 14.0, ..Default::default() }),
        );

        match &self.preview {
            None => page.into(),
            Some((h, title)) => {
                let modal = container(
                    column![
                        row![text(title).size(15).font(theme::bold()).width(Fill), button(icons::icon("x", 14.0, theme::MUTED)).padding(8).style(theme::pill_btn).on_press(Msg::ClosePreview)].align_y(iced::Center),
                        container(image(h.clone()).width(Fill).height(Fill).content_fit(ContentFit::Contain)).width(Fill).height(Fill),
                    ]
                    .spacing(12),
                )
                .padding(16)
                .width(Length::FillPortion(1))
                .height(Length::FillPortion(1))
                .max_width(1100)
                .max_height(680)
                .style(theme::panel);
                let scrim = button(container(Space::new()).width(Fill).height(Fill).style(theme::scrim)).padding(0).width(Fill).height(Fill).style(|_, _| button::Style::default()).on_press(Msg::ClosePreview);
                Stack::new().push(page).push(scrim).push(container(modal).center_x(Fill).center_y(Fill).padding(40)).into()
            }
        }
    }
}

/// CSS `object-fit: cover` without relying on clipping: crop the source to the box's aspect.
fn cover<'a>(h: Handle, dims: (u32, u32)) -> Element<'a, Msg> {
    responsive(move |size| {
        let (iw, ih) = (dims.0 as f32, dims.1 as f32);
        let scale = (size.width / iw).max(size.height / ih).max(0.0001);
        let (vw, vh) = ((size.width / scale).min(iw), (size.height / scale).min(ih));
        let rect = Rectangle { x: ((iw - vw) / 2.0).max(0.0) as u32, y: ((ih - vh) / 2.0).max(0.0) as u32, width: vw.max(1.0) as u32, height: vh.max(1.0) as u32 };
        image(h.clone()).crop(rect).width(size.width).height(size.height).content_fit(ContentFit::Fill).into()
    })
    .into()
}

fn image_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    // PNG: 8-byte signature, then IHDR with width/height big-endian at 16..24
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    Some((u32::from_be_bytes(bytes[16..20].try_into().ok()?), u32::from_be_bytes(bytes[20..24].try_into().ok()?)))
}

fn section<'a>(t: &'a str) -> Element<'a, Msg> {
    text(t).size(12).font(theme::bold()).color(theme::MUTED).into()
}

fn stage_chip<'a>(t: String) -> Element<'a, Msg> {
    container(text(t).size(11).font(theme::bold()).color(theme::MUTED).wrapping(iced::widget::text::Wrapping::None)).padding([0, 10]).height(24).center_y(24).style(theme::chip).into()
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

fn stat_tile<'a>(v: String, l: &'a str) -> Element<'a, Msg> {
    container(column![text(v).size(12.5).font(theme::bold()), text(l).size(10).color(theme::MUTED)].align_x(iced::Center)).padding([6, 8]).width(Fill).center_x(Fill).style(theme::stat_tile).into()
}

/// loaderLabel(): "1.21.11 · Fabric"
fn loader_label(i: &Instance) -> String {
    let l = if i.loader == "vanilla" { "Vanilla".to_string() } else { cap(&i.loader) };
    format!("{} · {}", i.mc_version, l)
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// fmtRamGb()
fn fmt_ram_gb(mb: u32) -> String {
    format!("{} GB", ((mb as f64 / 1024.0) * 100.0).round() / 100.0)
}

/// dur()
fn dur(secs: u64) -> String {
    let m = secs / 60;
    if m < 1 {
        return if secs > 0 { "<1 min".into() } else { "0 min".into() };
    }
    let h = m / 60;
    if h > 0 { format!("{} h {:02} m", h, m % 60) } else { format!("{m} min") }
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// ago()
fn ago(ts: Option<i64>) -> String {
    match ts {
        None | Some(0) => "never played".into(),
        Some(t) => {
            let d = (now() - t).max(0) / 60;
            if d < 2 {
                "just now".into()
            } else if d < 60 {
                format!("{d} min ago")
            } else if d < 60 * 24 {
                format!("{} h ago", d / 60)
            } else {
                format!("{} d ago", d / 1440)
            }
        }
    }
}

/// Intl.NumberFormat("en", { notation: "compact" })
fn compact(n: u64) -> String {
    let f = |v: f64, s: &str| {
        let r = if v < 10.0 { (v * 10.0).round() / 10.0 } else { v.round() };
        format!("{r}{s}")
    };
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => f(n as f64 / 1e3, "K"),
        1_000_000..=999_999_999 => f(n as f64 / 1e6, "M"),
        _ => f(n as f64 / 1e9, "B"),
    }
}

/// "2026-12-10" -> "10/12/2026" (toLocaleDateString)
fn dmy(d: &str) -> String {
    let p: Vec<&str> = d.get(..10).unwrap_or(d).split('-').collect();
    if p.len() == 3 { format!("{}/{}/{}", p[2].trim_start_matches('0'), p[1].trim_start_matches('0'), p[0]) } else { d.to_string() }
}

/// DAYS[new Date(date).getDay()] by Zeller's congruence.
fn weekday(d: &str) -> &'static str {
    let p: Vec<i32> = d.split('-').filter_map(|x| x.parse().ok()).collect();
    if p.len() != 3 {
        return "";
    }
    let (mut y, mut m, day) = (p[0], p[1], p[2]);
    if m < 3 {
        m += 12;
        y -= 1;
    }
    let (k, j) = (y % 100, y / 100);
    let h = (day + 13 * (m + 1) / 5 + k + k / 4 + j / 4 + 5 * j) % 7; // 0 = Saturday
    ["SAT", "SUN", "MON", "TUE", "WED", "THU", "FRI"][h as usize]
}
