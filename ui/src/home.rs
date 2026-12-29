//! Streamlined Liquid Glass Home page + Borderless 3D Companion Stage + 3D Flip-Card Deck Carousel.
use crate::companion::{self, CompanionState, TargetKind};
use crate::ops::{self, Item, Res};
use crate::{icons, theme, Run};
use iced::widget::image::Handle;
use iced::widget::{button, column, container, image, mouse_area, pick_list, responsive, row, scrollable, slider, text, Space, Stack};
use iced::{Color, ContentFit, Element, Fill, Length, Rectangle, Task};
use solocraft_core::home::{self, SkinInfo};
use solocraft_core::models::{Account, Instance};
use solocraft_core::Engine;
use std::sync::{Arc, LazyLock};
use std::time::Instant;

/// FEATURED_WORLDS backdrops.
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
    EditSelected,
    Fps,
    Mods,
    Import,
    Settings,
    NewInstance,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Skin(Res<SkinInfo>),
    Pick(Item),
    SelectCard(String),
    PrevDeck,
    NextDeck,
    ToggleFlip,
    RamGb(f32),
    Scene,
    SetLive(bool),
    LaunchHover(bool),
    /// Handled by the app shell
    Play(String),
    Stop(String),
    Go(Nav),
    OpenFolder(String),
    OpenSub(String, &'static str),
    OpenConsole(String),
    PickSkin,
    SkinFile(Option<Vec<u8>>),
    ResetSkin,
}

pub struct State {
    account: Option<Account>,
    custom_skin: bool,
    skin_note: Option<String>,
    folder_note: Option<String>,
    pub instances: Vec<Instance>,
    selected: Option<String>,
    scene: usize,
    flipped: bool,
    switch_cooldown_until: Option<Instant>,
    root: std::path::PathBuf,
    logo_handle: Handle,
}

impl State {
    pub fn selected_id(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub fn active_idx(&self) -> usize {
        self.selected
            .as_ref()
            .and_then(|id| self.instances.iter().position(|i| &i.id == id))
            .unwrap_or(0)
    }

    pub fn new(engine: &Engine, companion: &mut CompanionState, logo_handle: Handle) -> (Self, Task<Msg>) {
        let mut s = State {
            account: None,
            custom_skin: false,
            skin_note: None,
            folder_note: None,
            instances: vec![],
            selected: None,
            scene: 0,
            flipped: false,
            switch_cooldown_until: None,
            root: engine.paths().root.clone(),
            logo_handle,
        };
        let skin_task = s.reload_local_task(engine, companion);
        (s, skin_task)
    }

    fn skin_path(&self, account_id: &str) -> std::path::PathBuf {
        self.root.join("skins").join(format!("{account_id}.png"))
    }

    fn skin_task(&mut self, companion: &mut CompanionState) -> Task<Msg> {
        let Some(a) = self.account.clone() else {
            self.custom_skin = false;
            companion.reset_default_skin();
            return Task::none();
        };
        if let Ok(bytes) = std::fs::read(self.skin_path(&a.id)) {
            if companion.set_skin_png(&bytes) {
                self.custom_skin = true;
                return Task::none();
            }
        }
        self.custom_skin = false;
        companion.reset_default_skin();
        Task::perform(async move { home::skin(&a.uuid, &a.kind).await.map_err(ops::err) }, Msg::Skin)
    }

    pub fn reload_local(&mut self, engine: &Engine, companion: &mut CompanionState) {
        let _ = self.reload_local_task(engine, companion);
    }

    pub fn reload_local_task(&mut self, engine: &Engine, companion: &mut CompanionState) -> Task<Msg> {
        let acc = engine.store.load_accounts();
        let new_account = acc
            .active
            .as_ref()
            .and_then(|id| acc.accounts.iter().find(|a| &a.id == id))
            .or(acc.accounts.first())
            .cloned();
        let changed = new_account.as_ref().map(|a| &a.id) != self.account.as_ref().map(|a| &a.id);
        self.account = new_account;
        let skin_task = if changed { self.skin_task(companion) } else { Task::none() };
        let mut list = engine.store.list_instances();
        list.sort_by(|a, b| b.last_played.unwrap_or(0).cmp(&a.last_played.unwrap_or(0)).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        if self.selected.as_ref().is_none_or(|id| !list.iter().any(|i| &i.id == id)) {
            self.selected = list.first().map(|i| i.id.clone());
        }
        self.instances = list;
        skin_task
    }

    fn select_idx(&mut self, idx: usize, companion: &mut CompanionState) {
        if self.instances.is_empty() {
            return;
        }
        let wrapped = idx % self.instances.len();
        let inst_id = self.instances[wrapped].id.clone();
        let changed = self.selected.as_deref() != Some(inst_id.as_str());
        self.selected = Some(inst_id);
        self.folder_note = None;
        if changed {
            self.flipped = false;
            self.scene = wrapped % FEATURED.len();
            self.switch_cooldown_until = Some(Instant::now() + std::time::Duration::from_millis(520));
        }
        companion.on_card_selected(wrapped);
    }

    pub fn update(&mut self, engine: &Arc<Engine>, companion: &mut CompanionState, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Play(_) | Msg::Stop(_) | Msg::Go(_) | Msg::OpenConsole(_) => {}
            Msg::Pick(it) => {
                if let Some(idx) = self.instances.iter().position(|x| x.id == it.id) {
                    self.select_idx(idx, companion);
                }
            }
            Msg::SelectCard(id) => {
                if let Some(idx) = self.instances.iter().position(|x| x.id == id) {
                    if self.selected.as_deref() == Some(id.as_str()) {
                        let cooldown_ok = self.switch_cooldown_until.is_none_or(|u| Instant::now() >= u);
                        if cooldown_ok {
                            self.flipped = !self.flipped;
                        }
                        companion.on_card_selected(idx);
                    } else {
                        self.select_idx(idx, companion);
                    }
                }
            }
            Msg::PrevDeck => {
                if !self.instances.is_empty() {
                    let n = self.instances.len();
                    let cur = self.active_idx();
                    self.select_idx((cur + n - 1) % n, companion);
                }
            }
            Msg::NextDeck => {
                if !self.instances.is_empty() {
                    let n = self.instances.len();
                    let cur = self.active_idx();
                    self.select_idx((cur + 1) % n, companion);
                }
            }
            Msg::ToggleFlip => {
                if self.selected.is_some() && self.switch_cooldown_until.is_none_or(|u| Instant::now() >= u) {
                    self.flipped = !self.flipped;
                }
            }
            Msg::RamGb(gb) => {
                if let Some(id) = self.selected.clone() {
                    let mb = ((gb * 1024.0).round() as u32).clamp(1024, 16384);
                    if let Some(i) = self.instances.iter_mut().find(|x| x.id == id) {
                        i.max_ram_mb = mb;
                        let clone = i.clone();
                        let _ = engine.store.save_instance(&clone);
                    }
                }
            }
            Msg::Scene => self.scene = (self.scene + 1) % FEATURED.len(),
            Msg::SetLive(on) => companion.set_live(on),
            Msg::LaunchHover(h) => companion.launch_hovered = h,
            Msg::OpenFolder(id) => {
                self.folder_note = ops::open_instance_sub(engine, &id, "game").err();
            }
            Msg::OpenSub(id, kind) => {
                self.folder_note = ops::open_instance_sub(engine, &id, kind).err();
            }
            Msg::PickSkin => {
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
                if bytes.len() > 400_000 {
                    self.skin_note = Some("That skin file is too large".into());
                    return Task::none();
                }
                let dims = image_dims(&bytes);
                if !matches!(dims, Some((64, 64)) | Some((64, 32))) {
                    self.skin_note = Some("Skin PNG must be 64x64 or 64x32 pixels".into());
                    return Task::none();
                }
                if companion.set_skin_png(&bytes) {
                    if let Some(a) = &self.account {
                        let p = self.skin_path(&a.id);
                        if let Some(d) = p.parent() {
                            let _ = std::fs::create_dir_all(d);
                        }
                        let _ = std::fs::write(&p, &bytes);
                    }
                    self.custom_skin = true;
                    self.skin_note = None;
                    companion.trigger_cheer(2.2);
                } else {
                    self.skin_note = Some("Could not read that skin PNG image".into());
                }
            }
            Msg::ResetSkin => {
                if let Some(a) = &self.account {
                    let _ = std::fs::remove_file(self.skin_path(&a.id));
                }
                self.skin_note = None;
                return self.skin_task(companion);
            }
            Msg::Skin(Ok(info)) => {
                if self.custom_skin {
                    return Task::none();
                }
                self.skin_note = None;
                if let Some(bytes) = info.data_url.split_once(',').and_then(|(_, b)| home::b64_decode(b)) {
                    let _ = companion.set_skin_png(&bytes);
                }
            }
            Msg::Skin(Err(_)) => {}
        }
        Task::none()
    }

    pub fn view<'a>(&'a self, engine: Option<&'a Engine>, run: &'a Run, comp: &'a CompanionState) -> Element<'a, Msg> {
        let sel = self.selected.as_ref().and_then(|id| self.instances.iter().find(|i| &i.id == id));
        let active = move |id: &str| {
            engine.is_some_and(|e| e.is_running(id))
                || matches!(run.states.get(id).map(|s| s.state.as_str()), Some("preparing" | "downloading" | "launching" | "running"))
        };
        let backdrop = &FEATURED[self.scene % FEATURED.len()];

        // ---------------- Hero Command Column (left)
        let running = sel.is_some_and(|i| active(&i.id));
        let badge: Element<Msg> = {
            let label = if running { "IN GAME" } else if sel.is_some() { "CLIENT READY" } else { "WELCOME" };
            if running {
                container(
                    row![
                        container(Space::new()).width(6).height(6).style(theme::dot(Color::from_rgb(0.016, 0.125, 0.055))),
                        text(label).size(10.5).font(theme::bold()).color(Color::from_rgb(0.016, 0.125, 0.055)),
                    ]
                    .spacing(6)
                    .align_y(iced::Center),
                )
                .padding([0, 10])
                .height(24)
                .center_y(24)
                .style(theme::pill_live)
                .into()
            } else {
                container(
                    row![
                        container(Space::new()).width(6).height(6).style(theme::dot(theme::accent())),
                        text(label).size(10.5).font(theme::bold()).color(theme::accent()),
                    ]
                    .spacing(6)
                    .align_y(iced::Center),
                )
                .padding([0, 10])
                .height(24)
                .center_y(24)
                .style(theme::chip_accent)
                .into()
            }
        };
        let shield_mini = container(
            image(self.logo_handle.clone()).width(18).height(18).content_fit(ContentFit::Contain),
        )
        .width(24)
        .height(24)
        .center_x(24)
        .center_y(24)
        .style(theme::chip_accent);

        let mut badge_els: Vec<Element<Msg>> = vec![shield_mini.into(), badge];
        if let Some(i) = sel {
            badge_els.push(stage_chip(loader_label(i)));
            badge_els.push(stage_chip(format!("{} RAM", fmt_ram_gb(i.max_ram_mb))));
        }
        badge_els.push(stage_chip("Right Shift HUD".into()));
        let badges = iced::widget::Row::with_children(badge_els).spacing(7).wrap().vertical_spacing(6.0);

        let hero_name = sel.map(|i| truncate_label(&i.name, 26)).unwrap_or_else(|| "SM Craft Client".into());
        let hero_size = if hero_name.chars().count() > 18 { 30 } else { 36 };
        let title = text(hero_name).size(hero_size).font(theme::bold());

        let cta = |ic: &'static str, label: &'static str, stop: bool, m: Msg| -> Element<Msg> {
            let ic_col = if stop { Color::WHITE } else { theme::on_accent() };
            let btn = button(
                row![
                    icons::icon(ic, 15.0, ic_col),
                    text(label).size(13.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None),
                ]
                .spacing(9)
                .align_y(iced::Center),
            )
            .padding([12, 20])
            .style(theme::launch_cta(stop))
            .on_press(m);
            mouse_area(btn)
                .on_enter(Msg::LaunchHover(true))
                .on_exit(Msg::LaunchHover(false))
                .into()
        };
        let mut cluster_els: Vec<Element<Msg>> = Vec::new();
        match sel {
            Some(i) if running => cluster_els.push(cta("stop", "STOP GAME", true, Msg::Stop(i.id.clone()))),
            Some(i) => cluster_els.push(cta("play", "LAUNCH GAME", false, Msg::Play(i.id.clone()))),
            None => cluster_els.push(cta("plus", "CREATE PROFILE", false, Msg::Go(Nav::NewInstance))),
        }
        if let Some(i) = sel {
            let items: Vec<Item> = self
                .instances
                .iter()
                .map(|x| Item {
                    id: x.id.clone(),
                    label: format!("{} · {}", truncate_label(&x.name, 20), x.mc_version),
                })
                .collect();
            let cur = items.iter().find(|x| x.id == i.id).cloned();
            cluster_els.push(pick_list(items, cur, Msg::Pick).padding([12, 14]).width(230).style(theme::pick).into());
        }
        let cluster = iced::widget::Row::with_children(cluster_els).spacing(8).wrap().vertical_spacing(8.0);

        let sub = text(match sel {
            Some(i) => format!(
                "Minecraft {} · Last played {} · Pure client HUD & external root FPS tuning.",
                i.mc_version,
                ago(i.last_played)
            ),
            None => "Pick any version, fetch Java automatically, allocate custom RAM, and launch in one click.".into(),
        })
        .size(13)
        .color(theme::MUTED);

        // Live Allocated RAM bar right in Hero
        let ram_gb = sel.map(|i| (i.max_ram_mb as f32 / 1024.0).clamp(2.0, 16.0)).unwrap_or(6.0);
        let ram_row = container(
            row![
                text("Allocated RAM").size(11).font(theme::bold()).color(theme::MUTED),
                container(slider(2.0..=16.0, ram_gb, Msg::RamGb).step(0.5_f32).style(theme::slider)).width(190),
                text(format!("{ram_gb:.1} GB")).size(11.5).font(theme::bold()).color(theme::accent()),
            ]
            .spacing(10)
            .align_y(iced::Center),
        )
        .padding([6, 12])
        .style(theme::tag_chip);

        let dp = |ic: &'static str, label: &'static str, m: Option<Msg>| -> Element<Msg> {
            let b = button(
                row![
                    icons::icon(ic, 12.5, theme::MUTED),
                    text(label).size(11.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None),
                ]
                .spacing(6)
                .align_y(iced::Center),
            )
            .padding([7, 12])
            .style(theme::dock_pill);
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

        let mut cmd = column![badges, title, cluster, sub, ram_row, actions].spacing(10);
        if let Some(err) = &self.folder_note {
            cmd = cmd.push(text(err.clone()).size(11.5).color(theme::DANGER));
        }

        // ---------------- Borderless 3D Companion Stage (right)
        let acc_badge_txt = match &self.account {
            Some(a) if a.kind == "microsoft" => format!("MSA · {}", truncate_label(&a.username, 12)),
            Some(a) => format!("Offline · {}", truncate_label(&a.username, 12)),
            None => format!("Haka · {}", if self.custom_skin { "Custom" } else { "Default" }),
        };
        let acc_dot_col = if self.account.as_ref().is_some_and(|a| a.kind == "microsoft") {
            theme::OK
        } else {
            theme::MUTED
        };
        let acc_pill = button(
            row![
                container(Space::new()).width(6).height(6).style(theme::dot(acc_dot_col)),
                text(acc_badge_txt).size(10).font(theme::bold()),
            ]
            .spacing(5)
            .align_y(iced::Center),
        )
        .padding([4, 9])
        .style(theme::mini_btn)
        .on_press(Msg::Go(Nav::Settings));

        let skin_btn = button(text("Skin").size(10).font(theme::bold()))
            .padding([4, 9])
            .style(theme::mini_btn)
            .on_press(Msg::PickSkin);

        let live_switch = container(
            row![
                text("Live").size(9.5).font(theme::bold()).color(theme::MUTED),
                button(text("Off").size(9.5).font(theme::bold()))
                    .padding([3, 7])
                    .style(theme::switch_btn(!comp.live))
                    .on_press(Msg::SetLive(false)),
                button(text("On").size(9.5).font(theme::bold()))
                    .padding([3, 7])
                    .style(theme::switch_btn(comp.live))
                    .on_press(Msg::SetLive(true)),
            ]
            .spacing(3)
            .align_y(iced::Center),
        )
        .padding([2, 6])
        .style(theme::tag_chip);

        let mut row_top = row![acc_pill, skin_btn].spacing(6).align_y(iced::Center);
        if self.custom_skin {
            row_top = row_top.push(
                button(text("Reset").size(9.5).font(theme::bold()))
                    .padding([3, 7])
                    .style(theme::mini_btn)
                    .on_press(Msg::ResetSkin),
            );
        }
        let mini_bar = column![row_top, live_switch].spacing(5).align_x(iced::Center);

        let mut stage_col = column![
            companion::hero_widget(comp, 218.0, 194.0),
            mini_bar,
        ]
        .spacing(6)
        .align_x(iced::Center);
        if let Some(n) = &self.skin_note {
            stage_col = stage_col.push(text(n.clone()).size(10).color(theme::DANGER));
        }
        let right = companion::track_box(
            comp.layout.clone(),
            TargetKind::HeroStage,
            container(stage_col).width(236).height(Fill).center_x(236).center_y(Fill),
        );

        let content = row![
            container(cmd).width(Fill).height(Fill).center_y(Fill),
            right,
        ]
        .spacing(20)
        .height(Fill)
        .align_y(iced::Center);
        let scene_btn = container(
            button(
                row![icons::icon("cube", 11.0, theme::BONE), text(backdrop.1).size(11).font(theme::bold())]
                    .spacing(6)
                    .align_y(iced::Center),
            )
            .padding([5, 11])
            .style(theme::pill_btn)
            .on_press(Msg::Scene),
        )
        .padding(14)
        .width(Fill)
        .height(Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Top);

        let hero_stack = Stack::new()
            .push(cover_rounded(backdrop.0.clone(), backdrop.2, 16.0))
            .push(container(Space::new()).width(Fill).height(Fill).style(theme::dim_rounded(0.42, 16.0)))
            .push(container(Space::new()).width(Fill).height(Fill).style(theme::scrim_h))
            .push(container(Space::new()).width(Fill).height(Fill).style(theme::scrim_v))
            .push(container(content).padding([20, 26]).width(Fill).height(Fill))
            .push(scene_btn);
        let hero_bump = if comp.is_card_bumped("__hero__") { 0.0 } else { 4.0 };
        let hero = companion::track_box(
            comp.layout.clone(),
            TargetKind::Hero,
            container(theme::glass_frame(container(hero_stack).width(Fill).height(326), 0, 18.0))
                .padding(iced::Padding { top: hero_bump, ..Default::default() }),
        );

        // ---------------- 3D Flip-Card Deck Carousel (PROFILES)
        let active_idx = self.active_idx();
        let n_inst = self.instances.len();

        let mut dots = row![].spacing(5).align_y(iced::Center);
        for (i, inst) in self.instances.iter().enumerate() {
            let on = i == active_idx;
            dots = dots.push(
                button(Space::new())
                    .width(if on { 18 } else { 6 })
                    .height(6)
                    .padding(0)
                    .style(theme::deck_dot_btn(on))
                    .on_press(Msg::SelectCard(inst.id.clone())),
            );
        }
        let deck_controls = row![
            button(text("<").size(12).font(theme::bold()))
                .padding([4, 10])
                .style(theme::sec_btn)
                .on_press(Msg::PrevDeck),
            dots,
            button(text(">").size(12).font(theme::bold()))
                .padding([4, 10])
                .style(theme::sec_btn)
                .on_press(Msg::NextDeck),
            button(text(if self.flipped { "Front (F)" } else { "Flip (F)" }).size(11).font(theme::bold()))
                .padding([4, 10])
                .style(theme::sec_btn)
                .on_press(Msg::ToggleFlip),
            button(text("Manage All").size(11.5).font(theme::bold()))
                .padding([5, 11])
                .style(theme::sec_btn)
                .on_press(Msg::Go(Nav::Instances)),
        ]
        .spacing(8)
        .align_y(iced::Center);

        let deck_head = row![
            text("PROFILES").size(12).font(theme::bold()).color(theme::MUTED),
            container(text("← → Navigate · F Flip").size(10).color(theme::DIM)).padding([2, 8]).style(theme::chip),
            Space::new().width(Fill),
            deck_controls,
        ]
        .spacing(10)
        .align_y(iced::Center);

        // Compute centered carousel slots around active_idx (shows neighbors + active + New Instance)
        let deck_row: Element<'a, Msg> = responsive(move |size| {
            let max_visible = if size.width >= 1040.0 {
                4
            } else if size.width >= 780.0 {
                3
            } else if size.width >= 540.0 {
                2
            } else {
                1
            };
            let mut visible: Vec<usize> = Vec::new();
            if n_inst > 0 {
                let start = if n_inst <= max_visible {
                    0
                } else {
                    let half = max_visible / 2;
                    active_idx.saturating_sub(half).min(n_inst - max_visible)
                };
                for idx in start..(start + max_visible).min(n_inst) {
                    visible.push(idx);
                }
            }

            let mut cards_row = row![].spacing(16).align_y(iced::Center);
            for idx in visible {
                let i = &self.instances[idx];
                let on = idx == active_idx;
                let act = active(&i.id);
                let bumped = comp.is_card_bumped(&i.id);
                let (card_w, card_h) = if on { (204.0, 286.0) } else { (176.0, 246.0) };
                let art = {
                    let f = &FEATURED[idx % FEATURED.len()];
                    (f.0.clone(), f.2)
                };

                let card_inner: Element<'a, Msg> = if on && self.flipped {
                    // FLIPPED BACK FACE (Quick Actions Hub)
                    let head = row![
                        text(truncate_label(&i.name, 14)).size(13.5).font(theme::bold()).width(Fill),
                        if act {
                            Element::from(container(text("LIVE").size(9).font(theme::bold()).color(Color::BLACK)).padding([2, 6]).style(theme::live_badge))
                        } else {
                            Element::from(container(text(loader_label(i)).size(9).font(theme::bold()).color(theme::MUTED)).padding([2, 6]).style(theme::tag_chip))
                        },
                    ]
                    .spacing(4)
                    .align_y(iced::Center);

                    let meta = text(format!("Java · {} · {}", fmt_ram_gb(i.max_ram_mb), i.mc_version))
                        .size(11)
                        .color(theme::MUTED);

                    let play_cta = button(
                        row![
                            icons::icon(if act { "stop" } else { "play" }, 13.0, if act { Color::WHITE } else { theme::on_accent() }),
                            text(if act { "Stop" } else { "Play Now" }).size(12).font(theme::bold()),
                        ]
                        .spacing(6)
                        .align_y(iced::Center),
                    )
                    .width(Fill)
                    .padding([6, 9])
                    .style(theme::launch_cta(act))
                    .on_press(if act { Msg::Stop(i.id.clone()) } else { Msg::Play(i.id.clone()) });

                    let tile_btn = |lbl: &'static str, sub_lbl: &'static str, m: Msg| -> Element<'a, Msg> {
                        button(
                            column![
                                text(lbl).size(11).font(theme::bold()),
                                text(sub_lbl).size(9).color(theme::MUTED),
                            ]
                            .spacing(1)
                            .align_x(iced::Center)
                            .width(Fill),
                        )
                        .width(Fill)
                        .padding([6, 4])
                        .style(theme::mini_btn)
                        .on_press(m)
                        .into()
                    };

                    let grid = column![
                        play_cta,
                        row![
                            tile_btn("Mods", "Manage", Msg::Go(Nav::Mods)),
                            tile_btn("Worlds", "Saves", Msg::OpenSub(i.id.clone(), "worlds")),
                        ]
                        .spacing(5),
                        row![
                            tile_btn("Logs", "Latest", Msg::OpenSub(i.id.clone(), "logs")),
                            tile_btn("Edit", "Settings", Msg::Go(Nav::EditSelected)),
                        ]
                        .spacing(5),
                        row![
                            tile_btn("Console", "Live", Msg::OpenConsole(i.id.clone())),
                            tile_btn("Folder", "Open", Msg::OpenFolder(i.id.clone())),
                        ]
                        .spacing(5),
                    ]
                    .spacing(4);

                    let foot = row![
                        button(text("Flip to Front").size(10).color(theme::MUTED)).padding([1, 6]).style(theme::ghost_btn).on_press(Msg::ToggleFlip),
                        Space::new().width(Fill),
                        text(truncate_label(&i.id, 14)).size(10).color(theme::DIM),
                    ]
                    .align_y(iced::Center);

                    container(column![head, meta, grid, Space::new().height(Fill), foot].spacing(5))
                        .padding(11)
                        .width(card_w)
                        .height(card_h)
                        .style(theme::deck_back_face(true))
                        .into()
                } else {
                    // FRONT FACE (World Art + Status + Live Rail)
                    let top = row![
                        if act {
                            Element::from(
                                container(
                                    row![
                                        container(Space::new()).width(6).height(6).style(theme::dot(Color::BLACK)),
                                        text("RUNNING").size(10).font(theme::bold()).color(Color::BLACK),
                                    ]
                                    .spacing(5)
                                    .align_y(iced::Center),
                                )
                                .padding([3, 8])
                                .style(theme::live_badge),
                            )
                        } else {
                            Element::from(container(text(loader_label(i)).size(10.5).font(theme::bold()).color(theme::MUTED)).padding([3, 8]).style(theme::tag_chip))
                        },
                        Space::new().width(Fill),
                        if on {
                            Element::from(container(text("click / F").size(9.5).color(theme::MUTED)).padding([2, 7]).style(theme::chip))
                        } else {
                            Space::new().into()
                        },
                    ]
                    .align_y(iced::Center);

                    let live_rail: Element<'a, Msg> = if act {
                        container(Space::new())
                            .width(Fill)
                            .height(3)
                            .style(|_| container::Style {
                                background: Some(theme::OK.into()),
                                border: iced::Border { radius: 999.0.into(), ..Default::default() },
                                ..Default::default()
                            })
                            .into()
                    } else {
                        Space::new().into()
                    };

                    let foot = column![
                        text(truncate_label(&i.name, if on { 16 } else { 14 })).size(if on { 15.5 } else { 14.0 }).font(theme::bold()),
                        text(format!("{} · {} · {}", fmt_ram_gb(i.max_ram_mb), ago(i.last_played), i.mc_version))
                            .size(10.5)
                            .color(theme::MUTED),
                        live_rail,
                    ]
                    .spacing(4);

                    let body = Stack::new()
                        .push(cover_rounded(art.0, art.1, 16.0))
                        .push(container(Space::new()).width(Fill).height(Fill).style(theme::dim_rounded(if on { 0.28 } else { 0.46 }, 16.0)))
                        .push(container(Space::new()).width(Fill).height(Fill).style(theme::scrim_v))
                        .push(container(column![top, Space::new().height(Fill), foot].height(Fill)).padding(14).width(Fill).height(Fill));

                    let bg = container(body).width(card_w).height(card_h);
                    let click = button(Space::new().width(card_w).height(card_h))
                        .padding(0)
                        .style(theme::card_border(on))
                        .on_press(Msg::SelectCard(i.id.clone()));

                    Stack::new().push(bg).push(click).width(card_w).height(card_h).into()
                };

                let bump_pad = iced::Padding {
                    top: if bumped { 0.0 } else { 6.0 },
                    bottom: if bumped { 6.0 } else { 0.0 },
                    ..Default::default()
                };
                let wrapped = companion::track_box(
                    comp.layout.clone(),
                    TargetKind::DeckCard {
                        idx,
                        id: i.id.clone(),
                        active: on,
                    },
                    container(card_inner).padding(bump_pad),
                );
                cards_row = cards_row.push(wrapped);
            }

            let add_card = button(
                container(
                    column![
                        icons::icon("plus", 20.0, theme::MUTED),
                        text("New Instance").size(13).font(theme::bold()),
                        text("Fabric · NeoForge · Forge").size(10.5).color(theme::DIM),
                    ]
                    .spacing(6)
                    .align_x(iced::Center),
                )
                .center_x(Fill)
                .center_y(Fill),
            )
            .width(168)
            .height(246)
            .style(theme::add_card)
            .on_press(Msg::Go(Nav::NewInstance));

            cards_row = cards_row.push(add_card);
            container(scrollable(cards_row).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::hidden())))
                .center_x(Fill)
                .width(Fill)
                .into()
        })
        .height(Length::Shrink)
        .into();

        let profiles = column![deck_head, deck_row].spacing(10);

        scrollable(
            container(column![hero, profiles, Space::new().height(8)].spacing(16).max_width(1260))
                .center_x(Fill)
                .padding(iced::Padding { right: 14.0, ..Default::default() }),
        )
        .into()
    }
}

/// CSS `object-fit: cover` with hardware-accelerated SDF rounded corners.
fn cover_rounded<'a>(h: Handle, dims: (u32, u32), radius: f32) -> Element<'a, Msg> {
    responsive(move |size| {
        let (iw, ih) = (dims.0 as f32, dims.1 as f32);
        let scale = (size.width / iw).max(size.height / ih).max(0.0001);
        let (vw, vh) = ((size.width / scale).min(iw), (size.height / scale).min(ih));
        let rect = Rectangle {
            x: ((iw - vw) / 2.0).max(0.0) as u32,
            y: ((ih - vh) / 2.0).max(0.0) as u32,
            width: vw.max(1.0) as u32,
            height: vh.max(1.0) as u32,
        };
        image(h.clone())
            .crop(rect)
            .width(size.width)
            .height(size.height)
            .content_fit(ContentFit::Fill)
            .border_radius(radius)
            .into()
    })
    .into()
}

fn image_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    Some((
        u32::from_be_bytes(bytes[16..20].try_into().ok()?),
        u32::from_be_bytes(bytes[20..24].try_into().ok()?),
    ))
}

fn stage_chip<'a>(t: String) -> Element<'a, Msg> {
    container(
        text(t)
            .size(11)
            .font(theme::bold())
            .color(theme::MUTED)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding([0, 10])
    .height(24)
    .center_y(24)
    .style(theme::chip)
    .into()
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

fn loader_label(i: &Instance) -> String {
    let l = if i.loader == "vanilla" {
        "Vanilla".to_string()
    } else {
        let mut c = i.loader.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    };
    format!("{} · {}", i.mc_version, l)
}

fn fmt_ram_gb(mb: u32) -> String {
    format!("{:.1} GB", mb as f64 / 1024.0)
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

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
