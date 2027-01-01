//! FPS & Performance Lab, ported 1:1 from FpsPage.tsx + Booster.tsx + RamControl.tsx (see the video / screenshot).
use crate::ops::{self, items, Item, TIERS};
use crate::{icons, liquid, theme, Run};
use iced::widget::{button, column, container, pick_list, progress_bar, responsive, row, scrollable, slider, text, text_input, Space};
use iced::{Color, Element, Fill, Length, Task};
use solocraft_core::booster::{self, BoostReport, Plan, SystemReport};
use solocraft_core::events::EventSink;
use solocraft_core::Engine;
use std::sync::Arc;

const PRESETS_GB: [f64; 8] = [2.0, 2.5, 4.0, 6.0, 8.0, 10.0, 12.0, 16.0];
const MODS: [&str; 10] = ["Sodium", "Sodium Extra", "Lithium", "FerriteCore", "ModernFix", "ImmediatelyFast", "Entity Culling", "More Culling", "BetterBlockEntities", "Dynamic FPS"];

#[derive(Debug, Clone)]
pub enum Msg {
    Rescan,
    Report(Option<SystemReport>),
    Pick(Item),
    MinMb(u32),
    MaxMb(u32),
    MinGb(String),
    MaxGb(String),
    SaveDefault,
    Tier(String),
    Plan(Option<Plan>),
    Apply,
    Applied(ops::Res<BoostReport>),
    Undo,
    Undone(ops::Res<String>),
    /// handled by the app shell
    ManageMods,
    JavaRuntimes,
    Create,
}

pub struct State {
    items: Vec<Item>,
    sel: Option<String>,
    report: Option<SystemReport>,
    scan_error: Option<String>,
    scanning: bool,
    min_gb: String,
    max_gb: String,
    tier: Option<String>,
    plan: Option<Plan>,
    plan_error: Option<String>,
    busy: bool,
    status: Option<Result<String, String>>,
    note: Option<Result<String, String>>,
}

fn gb_str(mb: u32) -> String {
    format!("{}", ((mb as f64 / 1024.0) * 100.0).round() / 100.0)
}

impl State {
    pub fn take_note(&mut self) -> Option<Result<String, String>> {
        self.note.take()
    }

    pub fn new(engine: &Arc<Engine>, preselect: Option<&str>) -> (Self, Task<Msg>) {
        let items = items(engine);
        let fallback = ops::default_instance_id(engine);
        let sel = preselect
            .filter(|p| items.iter().any(|i| i.id == *p))
            .map(|s| s.to_string())
            .or_else(|| fallback.filter(|p| items.iter().any(|i| i.id == *p)))
            .or_else(|| items.first().map(|i| i.id.clone()));
        let mut s = State { items, sel, report: None, scan_error: None, scanning: false, min_gb: String::new(), max_gb: String::new(), tier: None, plan: None, plan_error: None, busy: false, status: None, note: None };
        s.sync_drafts(engine);
        let t = Task::batch([s.scan(engine), s.load_plan(engine)]);
        (s, t)
    }

    pub fn refresh(&mut self, engine: &Arc<Engine>, preselect: Option<&str>) -> Task<Msg> {
        self.items = items(engine);
        let fallback = ops::default_instance_id(engine);
        if let Some(p) = preselect.filter(|p| self.items.iter().any(|i| i.id == *p)) {
            if self.sel.as_deref() != Some(p) {
                self.status = None;
            }
            self.sel = Some(p.to_string());
        } else if !self.sel.as_ref().is_some_and(|s| self.items.iter().any(|i| i.id == *s)) {
            self.sel = fallback
                .filter(|p| self.items.iter().any(|i| i.id == *p))
                .or_else(|| self.items.first().map(|i| i.id.clone()));
            self.status = None;
        }
        self.sync_drafts(engine);
        self.load_plan(engine)
    }

    pub fn apply_with(&mut self, engine: &Arc<Engine>, sink: Arc<dyn EventSink>) -> Task<Msg> {
        let Some(inst) = self.inst(engine) else { return Task::none() };
        if engine.is_running(&inst.id) || self.busy {
            return Task::none();
        }
        self.busy = true;
        self.status = None;
        let eng = engine.clone();
        let tier = self.tier.clone();
        Task::perform(
            async move { booster::apply(eng.paths(), &eng.store, &inst, tier.as_deref(), &*sink).await.map_err(ops::err) },
            Msg::Applied,
        )
    }

    fn inst(&self, engine: &Engine) -> Option<solocraft_core::models::Instance> {
        self.sel.as_ref().and_then(|id| engine.store.get_instance(id).ok())
    }

    fn sync_drafts(&mut self, engine: &Engine) {
        if let Some(i) = self.inst(engine) {
            self.min_gb = gb_str(i.min_ram_mb);
            self.max_gb = gb_str(i.max_ram_mb);
        }
    }

    fn scan(&mut self, engine: &Arc<Engine>) -> Task<Msg> {
        self.scanning = true;
        self.scan_error = None;
        let root = engine.paths().root.clone();
        Task::perform(async move { tokio::task::spawn_blocking(move || booster::system_scan(&root)).await.ok() }, Msg::Report)
    }

    fn load_plan(&mut self, engine: &Arc<Engine>) -> Task<Msg> {
        self.plan = None;
        self.plan_error = None;
        let Some(inst) = self.inst(engine) else { return Task::none() };
        let paths = engine.paths().clone();
        let tier = self.tier.clone();
        Task::perform(async move { tokio::task::spawn_blocking(move || booster::plan_for(&paths, &inst, tier.as_deref())).await.ok() }, Msg::Plan)
    }

    fn set_ram(&mut self, engine: &Engine, min: Option<u32>, max: Option<u32>) {
        let Some(mut i) = self.inst(engine) else { return };
        if let Some(m) = min {
            i.min_ram_mb = m;
        }
        if let Some(m) = max {
            i.max_ram_mb = m;
        }
        if let Err(e) = engine.store.save_instance(&i) {
            self.note = Some(Err(ops::err(e)));
        }
    }

    pub fn update(&mut self, engine: &Arc<Engine>, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Rescan => return self.scan(engine),
            Msg::Report(r) => {
                self.scanning = false;
                if r.is_none() {
                    self.scan_error = Some("Hardware scan failed. Click Rescan Hardware to try again.".into());
                } else {
                    self.scan_error = None;
                    self.report = r;
                }
            }
            Msg::Pick(it) => {
                if self.busy {
                    return Task::none();
                }
                self.sel = Some(it.id);
                self.status = None;
                self.sync_drafts(engine);
                return self.load_plan(engine);
            }
            Msg::MinMb(v) => {
                if self.busy {
                    return Task::none();
                }
                self.set_ram(engine, Some(v), None);
                self.min_gb = gb_str(v);
            }
            Msg::MaxMb(v) => {
                if self.busy {
                    return Task::none();
                }
                self.set_ram(engine, None, Some(v));
                self.max_gb = gb_str(v);
            }
            Msg::MinGb(s) => {
                if self.busy {
                    return Task::none();
                }
                if let Ok(n) = s.trim().parse::<f64>() {
                    if n > 0.0 {
                        self.set_ram(engine, Some(((n * 1024.0).round() as u32).max(128)), None);
                    }
                }
                self.min_gb = s;
            }
            Msg::MaxGb(s) => {
                if self.busy {
                    return Task::none();
                }
                if let Ok(n) = s.trim().parse::<f64>() {
                    if n > 0.0 {
                        self.set_ram(engine, None, Some(((n * 1024.0).round() as u32).max(128)));
                    }
                }
                self.max_gb = s;
            }
            Msg::SaveDefault => {
                if let Some(i) = self.inst(engine) {
                    if i.max_ram_mb < i.min_ram_mb {
                        self.note = Some(Err("Max RAM must be at least Min RAM before saving as default.".into()));
                        return Task::none();
                    }
                    let mut s = engine.store.load_settings();
                    s.default_min_ram_mb = i.min_ram_mb;
                    s.default_max_ram_mb = i.max_ram_mb;
                    self.note = Some(engine.store.save_settings(&s).map(|_| "Saved current Min/Max RAM as default for new profiles".to_string()).map_err(ops::err));
                }
            }
            Msg::Tier(t) => {
                if self.busy {
                    return Task::none();
                }
                self.tier = Some(t);
                return self.load_plan(engine);
            }
            Msg::Plan(p) => match p {
                Some(p) => {
                    self.plan_error = None;
                    if self.tier.is_none() {
                        self.tier = Some(p.recommended.clone());
                    }
                    self.plan = Some(p);
                }
                None => {
                    self.plan_error = Some("Could not build an FPS Booster plan for this instance. Try selecting the instance again.".into());
                }
            },
            Msg::Apply => return self.apply_with(engine, crate::sink()),
            Msg::Applied(r) => {
                self.busy = false;
                let res = r.map(|rep| ops::format_boost_summary(&rep));
                self.status = Some(res.clone());
                self.note = Some(res);
                self.sync_drafts(engine);
                return self.load_plan(engine);
            }
            Msg::Undo => {
                if let Some(inst) = self.inst(engine) {
                    if engine.is_running(&inst.id) || self.busy {
                        return Task::none();
                    }
                    self.busy = true;
                    let e = engine.clone();
                    return Task::perform(
                        tokio::task::spawn_blocking(move || {
                            let fresh = e.store.get_instance(&inst.id).unwrap_or(inst);
                            booster::undo(e.paths(), &e.store, &fresh)
                                .map(|()| "FPS Booster undone: your old settings are back and its mods were removed.".to_string())
                                .map_err(ops::err)
                        }),
                        |res| match res {
                            Ok(r) => Msg::Undone(r),
                            Err(e) => Msg::Undone(Err(e.to_string())),
                        },
                    );
                }
                return Task::none();
            }
            Msg::Undone(res) => {
                self.busy = false;
                self.status = Some(res.clone());
                self.note = Some(res);
                self.sync_drafts(engine);
                return self.load_plan(engine);
            }
            Msg::ManageMods | Msg::JavaRuntimes | Msg::Create => {}
        }
        Task::none()
    }

    pub fn selected(&self) -> Option<&str> {
        self.sel.as_deref()
    }

    // ───────────── view ─────────────

    fn card<'a>(&self, body: Element<'a, Msg>) -> Element<'a, Msg> {
        theme::glass_frame(body, 16, 14.0)
    }

    fn h3<'a>(&self, ic: &'static str, t: &'a str) -> Element<'a, Msg> {
        let i: Element<'static, Msg> = icons::icon(ic, 14.0, theme::BONE).into();
        row![i, text(t).size(14).font(theme::bold())].spacing(7).align_y(iced::Center).into()
    }

    fn btn<'a>(&self, label: &'a str, ic: &'static str, m: Option<Msg>) -> Element<'a, Msg> {
        let i: Element<'static, Msg> = icons::icon(ic, 13.0, theme::BONE).into();
        button(row![i, text(label).size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)].spacing(6).align_y(iced::Center))
            .padding([8, 14])
            .style(theme::plain_btn)
            .on_press_maybe(m)
            .into()
    }

    fn ram_row<'a>(&'a self, label: &'a str, mb: u32, draft: &'a str, on_mb: fn(u32) -> Msg, on_gb: fn(String) -> Msg, presets: bool) -> Element<'a, Msg> {
        let max = 32768u32.max(mb) as f32;
        let sl = slider(256.0..=max, (mb as f32).clamp(256.0, max), move |v| on_mb(v.round() as u32)).step(128.0_f32).style(theme::slider).width(Fill);
        let gb = container(
            row![
                text_input("", draft).on_input(on_gb).size(13).padding([5, 4]).width(66).style(|t, s| {
                    let mut st = theme::input(t, s);
                    st.background = iced::Background::Color(Color::TRANSPARENT);
                    st.border.width = 0.0;
                    st
                }),
                text("GB").size(11).font(theme::bold()).color(theme::CYAN)
            ]
            .spacing(5)
            .align_y(iced::Center),
        )
        .padding([0, 8])
        .style(theme::gb_box);
        let mut c = column![row![
            text(label).size(13).font(theme::bold()).color(theme::MUTED).width(118),
            sl,
            gb,
            text(format!("{mb} MB")).size(11.5).color(theme::MUTED).width(72).align_x(iced::alignment::Horizontal::Right),
        ]
        .spacing(10)
        .align_y(iced::Center)]
        .spacing(7);
        if presets {
            let mut chips: Vec<Element<'a, Msg>> = Vec::with_capacity(PRESETS_GB.len());
            for g in PRESETS_GB {
                let v = (g * 1024.0).round() as u32;
                let on = (mb as i64 - v as i64).abs() <= 8;
                chips.push(button(text(format!("{g} GB")).size(11.5).font(theme::bold())).padding([4, 11]).style(theme::gchip(on)).on_press(on_mb(v)).into());
            }
            c = c.push(row![Space::new().width(128), iced::widget::Row::with_children(chips).spacing(6).wrap().vertical_spacing(6.0)]);
        }
        c.into()
    }

    pub fn view<'a>(
        &'a self,
        engine: &'a Engine,
        run: &'a Run,
        telemetry: &'a liquid::Telemetry,
        perf_mode: &'a str,
        animating: bool,
    ) -> Element<'a, Msg> {
        let head = iced::widget::Row::with_children(vec![
            column![text("FPS & Performance Lab").size(24).font(theme::bold()), text("All FPS tuning lives here at the launcher root — the in-game client stays pure HUD & PvP visuals with zero frame-time overhead.").size(13).color(theme::MUTED)].spacing(4).width(Fill).into(),
            row![
                self.btn(if self.scanning { "Scanning…" } else { "Rescan Hardware" }, "refresh", (!self.scanning).then_some(Msg::Rescan)),
                self.btn("Java Runtimes", "coffee", Some(Msg::JavaRuntimes)),
            ]
            .spacing(10)
            .align_y(iced::Center)
            .into(),
        ])
        .spacing(10)
        .align_y(iced::Center)
        .wrap()
        .vertical_spacing(10.0);

        // ---- telemetry
        let tele_head = row![
            self.h3("server", "System & OpenGL Telemetry"),
            Space::new().width(Fill),
            match &self.report {
                Some(r) => Element::from(container(text(if r.hardware.discrete_gpu { "Discrete GPU Detected" } else { "Integrated Graphics" }).size(11.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([5, 12]).style(theme::tag_chip)),
                None => Space::new().into(),
            }
        ]
        .align_y(iced::Center);
        let tele_body: Element<Msg> = match &self.report {
            None if self.scan_error.is_some() => container(text(self.scan_error.as_deref().unwrap_or_default()).size(13).color(theme::DANGER)).padding([6, 0]).into(),
            None => text("Inspecting CPU, RAM, GPU, and OpenGL driver…").size(13).color(theme::MUTED).into(),
            Some(r) => {
                let tile = move |k: &'a str, b: String, s: String| -> Element<'a, Msg> {
                    container(column![text(k.to_uppercase()).size(10.5).font(theme::bold()).color(theme::DIM), text(b).size(13).font(theme::bold()), text(s).size(11.5).color(theme::MUTED)].spacing(3))
                        .padding([11, 13])
                        .width(Fill)
                        .style(theme::box2)
                        .into()
                };
                let gpu = if r.hardware.gpu.is_empty() { "Not detected".to_string() } else { r.hardware.gpu.clone() };
                let proc = if r.processor.is_empty() { r.architecture.clone() } else { r.processor.clone() };
                let cores = format!("{} cores · {} threads ({})", if r.physical_cores == 0 { "?".to_string() } else { r.physical_cores.to_string() }, r.hardware.threads, r.architecture);
                let mem = if r.hardware.ram_mb > 0 { format!("{} GB Total", (r.hardware.ram_mb as f64 / 1024.0).round()) } else { "Unknown".into() };
                let free = if r.available_ram_mb > 0 { format!("{} GB free right now", (r.available_ram_mb as f64 / 1024.0).round()) } else { r.os.clone() };
                let disk = r.free_disk_mb.map(|m| format!("{} GB disk free", (m as f64 / 1024.0).round())).unwrap_or_else(|| "Disk info unavailable".into());
                let drivers = r.graphics_drivers.clone();
                let os = r.os.clone();
                let grid: Element<'a, Msg> = responsive(move |size| {
                    if size.width >= 640.0 {
                        column![
                            row![tile("GPU / Renderer", gpu.clone(), drivers.clone()), tile("Processor", proc.clone(), cores.clone())].spacing(10),
                            row![tile("Memory", mem.clone(), free.clone()), tile("Operating System & Disk", os.clone(), disk.clone())].spacing(10),
                        ]
                        .spacing(10)
                        .into()
                    } else {
                        column![
                            tile("GPU / Renderer", gpu.clone(), drivers.clone()),
                            tile("Processor", proc.clone(), cores.clone()),
                            tile("Memory", mem.clone(), free.clone()),
                            tile("Operating System & Disk", os.clone(), disk.clone()),
                        ]
                        .spacing(10)
                        .into()
                    }
                })
                .height(Length::Shrink)
                .into();
                let mut c = column![grid].spacing(10);
                for d in &r.diagnoses {
                    c = c.push(container(text(d).size(12)).padding([8, 11]).width(Fill).style(theme::diag_info));
                }
                c.into()
            }
        };
        let osc = liquid::oscilloscope_card(telemetry, perf_mode, animating, 128.0);
        let tele = self.card(column![tele_head, tele_body, osc].spacing(10).into());

        // ---- target profile
        let cur = self.sel.as_ref().and_then(|id| self.items.iter().find(|i| i.id == *id)).cloned();
        let inst = self.inst(engine);
        let target_head = iced::widget::Row::with_children(vec![
            column![self.h3("bolt", "Target Profile"), text("Select an instance to apply Max FPS options, Sodium threading, and G1GC tuning.").size(13).color(theme::MUTED)].spacing(4).width(Fill).into(),
            pick_list(self.items.clone(), cur, Msg::Pick).width(260).padding(8).text_size(13).style(theme::pick).into(),
            self.btn("Manage Mods", "puzzle", inst.is_some().then_some(Msg::ManageMods)),
        ])
        .spacing(10)
        .align_y(iced::Center)
        .wrap()
        .vertical_spacing(8.0);

        let body: Element<Msg> = match &inst {
            None => column![
                button(text("Create Instance").size(13).font(theme::bold())).padding([9, 16]).style(theme::btn_primary).on_press(Msg::Create),
                text("No Minecraft instance created yet. Create a Fabric or NeoForge instance to boost FPS.").size(13).color(theme::MUTED),
            ]
            .spacing(10)
            .into(),
            Some(i) => {
                let running = engine.is_running(&i.id) || run.states.get(&i.id).is_some_and(|s| matches!(s.state.as_str(), "starting" | "running" | "launching" | "downloading"));
                let mut ram_col = column![
                    row![self.h3("sliders", "Direct RAM Allocation"), Space::new().width(Fill), button(text("Save as New Profile Default").size(12).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([6, 12]).style(theme::plain_btn).on_press_maybe((!self.busy && i.max_ram_mb >= i.min_ram_mb).then_some(Msg::SaveDefault))].align_y(iced::Center),
                    self.ram_row("Minimum RAM", i.min_ram_mb, &self.min_gb, Msg::MinMb, Msg::MinGb, false),
                    self.ram_row("Maximum RAM", i.max_ram_mb, &self.max_gb, Msg::MaxMb, Msg::MaxGb, true),
                    text("Set any Min/Max RAM directly in GB (supports decimals like 2.1, 2.5, 10, 12, 100 GB) with zero automatic adaptation or capping.").size(13).color(theme::MUTED),
                ]
                .spacing(10);
                if i.max_ram_mb < i.min_ram_mb {
                    ram_col = ram_col.push(container(text("Warning: Minimum RAM is higher than Maximum RAM. Java will refuse to start until Max >= Min.").size(12)).padding([8, 11]).width(Fill).style(theme::banner));
                }
                let ram = container(ram_col)
                    .padding(16)
                    .width(Fill)
                    .style(theme::panel);
                column![ram, self.booster(running, run)].spacing(10).into()
            }
        };
        let target = self.card(column![target_head, body].spacing(12).into());

        scrollable(container(column![head, tele, target].spacing(14).width(Fill)).padding(iced::Padding { top: 4.0, right: 14.0, bottom: 14.0, left: 0.0 }).width(Fill)).height(Fill).into()
    }

    fn booster<'a>(&'a self, running: bool, run: &'a Run) -> Element<'a, Msg> {
        let Some(plan) = &self.plan else {
            let msg = match &self.plan_error {
                Some(e) => text(e).size(13).color(theme::DANGER),
                None => text("Looking at your PC…").size(13).color(theme::MUTED),
            };
            return container(msg).padding(16).width(Fill).style(theme::panel).into();
        };
        let hw = &plan.hardware;
        let gpu = if hw.gpu.is_empty() { "graphics card not detected".to_string() } else { hw.gpu.clone() };
        let ram = if hw.ram_mb > 0 { format!("{} GB RAM", (hw.ram_mb as f64 / 1024.0).round()) } else { "RAM not detected".into() };
        let cur = self.tier.clone().unwrap_or_default();
        let rec = plan.recommended.clone();
        let busy = self.busy;
        let tier_btn = move |(id, name, tx): (&'a str, &'a str, &'a str)| -> Element<'a, Msg> {
            let mut c = column![text(name).size(14).font(theme::bold())].spacing(3);
            if rec == id {
                c = c.push(text("RECOMMENDED FOR THIS PC").size(10.5).font(theme::bold()).color(theme::CYAN));
            }
            c = c.push(text(tx).size(12).color(theme::MUTED));
            button(container(c).width(Fill)).width(Fill).padding([12, 13]).style(theme::tier(cur == id)).on_press_maybe((!busy).then(|| Msg::Tier(id.to_string()))).into()
        };
        let tiers: Element<'a, Msg> = responsive(move |size| {
            if size.width >= 640.0 {
                column![
                    row![tier_btn(TIERS[0]), tier_btn(TIERS[1])].spacing(10),
                    row![tier_btn(TIERS[2]), tier_btn(TIERS[3])].spacing(10),
                ]
                .spacing(10)
                .into()
            } else {
                column![tier_btn(TIERS[0]), tier_btn(TIERS[1]), tier_btn(TIERS[2]), tier_btn(TIERS[3])]
                    .spacing(10)
                    .into()
            }
        })
        .height(Length::Shrink)
        .into();
        let opt = |k: &str| plan.options.iter().find(|o| o.0 == k).map(|o| o.1.clone()).unwrap_or_default();
        let fps = if opt("maxFps") == "260" { "unlimited".to_string() } else { opt("maxFps") };
        let summary = format!(
            "Allocated RAM: {} GB (kept as you set) · view distance {}, simulation {} · particles {} · clouds off · VSync off · max FPS {}\nMods: {} (Fabric / Quilt / Forge / NeoForge where supported). Sodium / Embeddium is also tuned for your CPU.",
            ((plan.max_ram_mb as f64 / 1024.0) * 100.0).round() / 100.0,
            plan.render_distance,
            plan.simulation_distance,
            if opt("particles") == "2" { "minimal" } else { "reduced" },
            fps,
            MODS.join(", ")
        );
        let apply = button(row![{ let i: Element<'static, Msg> = icons::icon("bolt", 13.0, theme::on_accent()).into(); i }, text(if self.busy { "Working…" } else if plan.already_boosted { "Apply again" } else { "Apply FPS Boost" }).size(13).font(theme::bold())].spacing(6).align_y(iced::Center)).padding([9, 16]).style(theme::btn_primary);
        let apply = if self.busy || running { apply } else { apply.on_press(Msg::Apply) };
        let mut act = row![apply].spacing(10).align_y(iced::Center);
        if plan.already_boosted {
            let u = button(text("Undo").size(13).font(theme::bold())).padding([9, 16]).style(theme::plain_btn);
            act = act.push(if self.busy || running { u } else { u.on_press(Msg::Undo) });
        }
        if running {
            act = act.push(text("Stop the game first.").size(12).color(theme::MUTED));
        }
        let mut col = column![
            self.h3("bolt", "FPS Booster"),
            tiers,
            act,
            text("One click: installs the FPS mods and writes the right settings for this PC. You never touch a config file, and Undo puts everything back.").size(13).color(theme::MUTED),
            text(format!("Detected: {gpu} · {ram} · {} CPU threads", hw.threads)).size(13).color(theme::MUTED),
            text(summary).size(13).color(theme::MUTED),
        ]
        .spacing(9);
        if self.busy {
            let mut prog = column![text("Applying FPS settings & checking Modrinth FPS mods…").size(12.5).color(theme::CYAN)].spacing(5);
            if let Some(p) = &run.progress {
                let frac = if p.total > 0 { (p.current as f32 / p.total as f32).clamp(0.0, 1.0) } else { 0.0 };
                prog = prog.push(text(format!("{} ({}/{})", p.stage, p.current, p.total)).size(11.5).color(theme::MUTED));
                prog = prog.push(progress_bar(0.0..=1.0, frac).girth(5));
            }
            col = col.push(container(prog).padding([10, 12]).width(Fill).style(theme::diag_info));
        } else if let Some(res) = &self.status {
            let (msg, st): (&str, fn(&iced::Theme) -> container::Style) = match res {
                Ok(m) => (m, theme::diag_info),
                Err(m) => (m, theme::banner),
            };
            col = col.push(container(text(msg).size(12.5)).padding([10, 12]).width(Fill).style(st));
        }
        container(col)
        .padding(16)
        .width(Fill)
        .style(theme::panel)
        .into()
    }
}
