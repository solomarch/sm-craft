//! First-run 4-step Onboarding Wizard (Storage, Visuals & Motion, External Import, Hardware Ready Check).
use crate::{icons, ops, theme};
use iced::widget::{button, checkbox, column, container, row, scrollable, text, Space};
use iced::{Element, Fill, Task};
use smcraft_core::booster;
use smcraft_core::scan::{self, Found, ImportOpts};
use smcraft_core::storage::{self, DriveInfo};
use smcraft_core::Engine;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub enum Msg {
    Next,
    Back,
    Skip,
    Finish,
    PickFolder,
    FolderPicked(Option<PathBuf>),
    MoveDone(Result<String, String>),
    SmoothAnim(bool),
    GlassPreset(&'static str),
    GlassOpacity(f32),
    ScanExternal,
    Scanned(Vec<Found>),
    ToggleFound(String, bool),
    ImportDedicated(bool),
    ImportSelected,
    Imported(Result<usize, String>),
}

pub enum Out {
    None,
    Done(Option<String>),
}

pub struct State {
    pub step: u8,
    pub drives: Vec<DriveInfo>,
    pub data_root: String,
    pub picked_root: Option<PathBuf>,
    pub smooth_animations: bool,
    pub glass_preset: &'static str,
    pub glass_opacity: f32,
    pub found: Vec<Found>,
    pub selected: HashSet<String>,
    pub scanning: bool,
    pub dedicated: bool,
    pub busy: Option<String>,
    pub note: Option<Result<String, String>>,
    pub hw_summary: String,
    pub hw_rec: String,
}

impl State {
    pub fn open(engine: &Arc<Engine>) -> (Self, Task<Msg>) {
        let s = engine.store.load_settings();
        let drives = storage::list_drives();
        let hw = booster::detect();
        let rec = booster::recommend_for_hardware(&hw, Some(21));
        let ram_gb = (hw.ram_mb as f32 / 1024.0).max(1.0);
        let hw_summary = format!(
            "{}  ·  {} threads  ·  {:.0} GB RAM",
            if hw.gpu.is_empty() { "Standard GPU" } else { &hw.gpu },
            hw.threads,
            ram_gb
        );
        let hw_rec = format!(
            "Recommended: {} · Render {} chunks · Sim {} chunks · RAM {}-{} MB",
            rec.gc_preset, rec.render_distance, rec.simulation_distance, rec.min_ram_mb, rec.max_ram_mb
        );
        let st = State {
            step: 1,
            drives,
            data_root: engine.paths().root.display().to_string(),
            picked_root: None,
            smooth_animations: s.launch_animations,
            glass_preset: "Obsidian",
            glass_opacity: 0.86,
            found: Vec::new(),
            selected: HashSet::new(),
            scanning: false,
            dedicated: true,
            busy: None,
            note: None,
            hw_summary,
            hw_rec,
        };
        (st, Task::none())
    }

    pub fn update(&mut self, engine: &Arc<Engine>, msg: Msg) -> (Task<Msg>, Out) {
        match msg {
            Msg::Back => {
                if self.step > 1 && self.busy.is_none() {
                    self.step -= 1;
                    self.note = None;
                }
            }
            Msg::Next => {
                if self.busy.is_some() {
                    return (Task::none(), Out::None);
                }
                if self.step == 2 {
                    let mut s = engine.store.load_settings();
                    s.launch_animations = self.smooth_animations;
                    s.optical_preset = self.glass_preset.to_string();
                    s.perf_mode = if self.smooth_animations { "Eco Smart".into() } else { "Low Spec".into() };
                    s.clamp_optics();
                    theme::apply_settings(&s);
                    let _ = engine.store.save_settings(&s);
                }
                if self.step < 4 {
                    self.step += 1;
                    self.note = None;
                    if self.step == 3 && self.found.is_empty() && !self.scanning {
                        return self.start_scan(engine);
                    }
                }
            }
            Msg::Skip | Msg::Finish => {
                let mut s = engine.store.load_settings();
                s.onboarding_done = true;
                s.launch_animations = self.smooth_animations;
                s.optical_preset = self.glass_preset.to_string();
                let _ = engine.store.save_settings(&s);
                return (Task::none(), Out::Done(Some("Setup complete — welcome to SM Craft!".into())));
            }
            Msg::PickFolder => {
                return (
                    Task::perform(
                        tokio::task::spawn_blocking(|| rfd::FileDialog::new().set_title("Choose SM Craft Data Folder").pick_folder()),
                        |r| Msg::FolderPicked(r.ok().flatten()),
                    ),
                    Out::None,
                );
            }
            Msg::FolderPicked(Some(p)) => {
                let old = engine.paths().root.clone();
                let norm = storage::normalize_target(&p);
                if norm == old {
                    self.note = Some(Ok("Already using that folder.".into()));
                    return (Task::none(), Out::None);
                }
                self.picked_root = Some(norm.clone());
                self.busy = Some(format!("Moving data to {}…", norm.display()));
                return (
                    Task::perform(
                        tokio::task::spawn_blocking(move || {
                            storage::move_data(&old, &norm, &|_, _| {}).map(|()| norm.display().to_string()).map_err(ops::err)
                        }),
                        |r| Msg::MoveDone(r.unwrap_or_else(|e| Err(e.to_string()))),
                    ),
                    Out::None,
                );
            }
            Msg::FolderPicked(None) => {}
            Msg::MoveDone(res) => {
                self.busy = None;
                match res {
                    Ok(path) => {
                        self.data_root = path.clone();
                        self.note = Some(Ok(format!("Storage location updated to {path} (restart launcher to apply everywhere).")));
                    }
                    Err(e) => self.note = Some(Err(e)),
                }
            }
            Msg::SmoothAnim(on) => self.smooth_animations = on,
            Msg::GlassPreset(p) => self.glass_preset = p,
            Msg::GlassOpacity(v) => self.glass_opacity = v.clamp(0.65, 0.96),
            Msg::ScanExternal => return self.start_scan(engine),
            Msg::Scanned(list) => {
                self.scanning = false;
                self.found = list;
                self.selected.clear();
            }
            Msg::ToggleFound(key, on) => {
                if on {
                    self.selected.insert(key);
                } else {
                    self.selected.remove(&key);
                }
            }
            Msg::ImportDedicated(on) => self.dedicated = on,
            Msg::ImportSelected => {
                if self.selected.is_empty() || self.busy.is_some() {
                    return (Task::none(), Out::None);
                }
                let chosen: Vec<Found> = self.found.iter().filter(|f| self.selected.contains(&f.key)).cloned().collect();
                let eng = engine.clone();
                let dedicated = self.dedicated;
                self.busy = Some(format!("Importing {} instance(s)…", chosen.len()));
                return (
                    Task::perform(
                        tokio::task::spawn_blocking(move || {
                            let sink = crate::sink();
                            let mut count = 0usize;
                            for f in chosen {
                                let opts = ImportOpts {
                                    mods: true,
                                    settings: true,
                                    servers: true,
                                    packs: true,
                                    worlds: true,
                                    screenshots: false,
                                };
                                if scan::import_found(&eng.store, &f, &opts, &*sink, &f.key).is_ok() {
                                    count += 1;
                                }
                            }
                            Ok(count)
                        }),
                        |r| Msg::Imported(r.unwrap_or_else(|e| Err(e.to_string()))),
                    ),
                    Out::None,
                );
            }
            Msg::Imported(res) => {
                self.busy = None;
                match res {
                    Ok(n) => self.note = Some(Ok(format!("Imported {n} instance(s)."))),
                    Err(e) => self.note = Some(Err(e)),
                }
            }
        }
        (Task::none(), Out::None)
    }

    fn start_scan(&mut self, engine: &Arc<Engine>) -> (Task<Msg>, Out) {
        self.scanning = true;
        let eng = engine.clone();
        (
            Task::perform(
                tokio::task::spawn_blocking(move || scan::scan(&eng.store)),
                |r| Msg::Scanned(r.unwrap_or_default()),
            ),
            Out::None,
        )
    }

    pub fn view<'a>(&'a self) -> Element<'a, Msg> {
        let step_lbl = format!("Step {} of 4", self.step);
        let head = container(
            row![
                text("Welcome to SM Craft").size(16).font(theme::bold()).width(Fill),
                container(text(step_lbl).size(11).font(theme::bold()).color(theme::CYAN)).padding([3, 9]).style(theme::chip_accent),
            ]
            .spacing(10)
            .align_y(iced::Center),
        )
        .padding([14, 20])
        .width(Fill)
        .style(theme::console_head);

        let body: Element<Msg> = match self.step {
            1 => {
                let mut drv_col = column![].spacing(4);
                for d in &self.drives {
                    let gb = d.free as f64 / (1024.0 * 1024.0 * 1024.0);
                    drv_col = drv_col.push(
                        row![
                            text(&d.path).size(12.5).font(theme::bold()).width(Fill),
                            text(format!("{gb:.1} GB free")).size(12).font(iced::Font::MONOSPACE).color(theme::MUTED),
                        ]
                        .align_y(iced::Center),
                    );
                }
                column![
                    text("1. Storage Location").size(14.5).font(theme::bold()),
                    text("Choose where SM Craft stores instances, worlds, Java runtimes, and mods.").size(12.5).color(theme::MUTED),
                    container(
                        row![
                            column![text("ACTIVE DATA FOLDER").size(10.5).font(theme::bold()).color(theme::MUTED), text(&self.data_root).size(12.5)].spacing(3).width(Fill),
                            button(text("Change Folder…").size(12).font(theme::bold())).padding([8, 14]).style(theme::plain_btn).on_press_maybe(self.busy.is_none().then_some(Msg::PickFolder)),
                        ]
                        .spacing(10)
                        .align_y(iced::Center),
                    )
                    .padding([12, 14])
                    .width(Fill)
                    .style(theme::tile),
                    container(column![text("DETECTED DRIVES").size(10.5).font(theme::bold()).color(theme::MUTED), drv_col].spacing(6))
                        .padding([12, 14])
                        .width(Fill)
                        .style(theme::tile),
                ]
                .spacing(12)
                .into()
            }
            2 => {
                let preset_btn = |lbl: &'static str| {
                    let on = self.glass_preset == lbl;
                    button(text(lbl).size(12.5).font(theme::bold())).padding([8, 14]).style(theme::gchip(on)).on_press(Msg::GlassPreset(lbl))
                };
                column![
                    text("2. Visuals & Motion").size(14.5).font(theme::bold()),
                    text("Choose your preferred motion comfort and calm Obsidian glass clarity.").size(12.5).color(theme::MUTED),
                    container(
                        column![
                            checkbox(self.smooth_animations).label("Smooth Animations (disable for Reduced Motion / Low Spec)").on_toggle(Msg::SmoothAnim),
                            row![preset_btn("Obsidian"), preset_btn("Frosted"), preset_btn("Crystal")].spacing(8),
                        ]
                        .spacing(12),
                    )
                    .padding([14, 16])
                    .width(Fill)
                    .style(theme::tile),
                ]
                .spacing(12)
                .into()
            }
            3 => {
                let mut list = column![].spacing(4);
                if self.scanning {
                    list = list.push(text("Scanning Prism, PolyMC, Modrinth, CurseForge & .minecraft…").size(12.5).color(theme::MUTED));
                } else if self.found.is_empty() {
                    list = list.push(text("No unimported external launcher instances found.").size(12.5).color(theme::MUTED));
                } else {
                    for f in &self.found {
                        let on = self.selected.contains(&f.key);
                        let key = f.key.clone();
                        list = list.push(
                            checkbox(on)
                                .label(format!("{}  ({} · {} · {})", f.name, f.launcher, f.mc_version, f.loader))
                                .on_toggle(move |v| Msg::ToggleFound(key.clone(), v)),
                        );
                    }
                }
                column![
                    text("3. External Launcher Import (Optional)").size(14.5).font(theme::bold()),
                    text("Import existing worlds and mods from Prism, PolyMC, Modrinth, CurseForge, or .minecraft.").size(12.5).color(theme::MUTED),
                    row![
                        checkbox(self.dedicated).label("Dedicated copy (recommended — keeps original launcher untouched)").on_toggle(Msg::ImportDedicated),
                        Space::new().width(Fill),
                        button(text("Rescan").size(12)).padding([6, 12]).style(theme::plain_btn).on_press_maybe((!self.scanning).then_some(Msg::ScanExternal)),
                    ]
                    .align_y(iced::Center),
                    container(scrollable(list).height(170)).padding(10).width(Fill).style(theme::tile),
                    row![
                        Space::new().width(Fill),
                        button(text(format!("Import Selected ({})", self.selected.len())).size(12.5).font(theme::bold()))
                            .padding([8, 14])
                            .style(theme::sec_btn)
                            .on_press_maybe((!self.selected.is_empty() && self.busy.is_none()).then_some(Msg::ImportSelected)),
                    ],
                ]
                .spacing(10)
                .into()
            }
            _ => {
                column![
                    text("4. Hardware-Recommended Ready Check").size(14.5).font(theme::bold()),
                    text("SM Craft detected your PC hardware and will pre-select optimal settings when creating instances.").size(12.5).color(theme::MUTED),
                    container(
                        column![
                            text("DETECTED HARDWARE").size(10.5).font(theme::bold()).color(theme::CYAN),
                            text(&self.hw_summary).size(13.5).font(theme::bold()),
                            text(&self.hw_rec).size(12).color(theme::MUTED),
                        ]
                        .spacing(6),
                    )
                    .padding([14, 16])
                    .width(Fill)
                    .style(theme::diag_info),
                ]
                .spacing(12)
                .into()
            }
        };

        let mut content = column![body].spacing(10);
        if let Some(b) = &self.busy {
            content = content.push(text(b).size(12).color(theme::CYAN));
        }
        if let Some(n) = &self.note {
            let (msg, ok) = match n {
                Ok(m) => (m, true),
                Err(e) => (e, false),
            };
            content = content.push(text(msg).size(12).color(if ok { theme::OK } else { theme::DANGER }));
        }

        let primary = if self.step < 4 {
            button(text("Next ->").size(13).font(theme::bold())).padding([9, 20]).style(theme::btn_primary).on_press_maybe(self.busy.is_none().then_some(Msg::Next))
        } else {
            button(text("Finish & Open SM Craft").size(13).font(theme::bold())).padding([9, 20]).style(theme::btn_primary).on_press_maybe(self.busy.is_none().then_some(Msg::Finish))
        };

        let foot = container(
            row![
                button(text("Skip").size(12.5).color(theme::MUTED)).padding([8, 12]).style(theme::ghost_btn).on_press_maybe(self.busy.is_none().then_some(Msg::Skip)),
                Space::new().width(Fill),
                button(text("<- Back").size(12.5).font(theme::bold())).padding([8, 14]).style(theme::plain_btn).on_press_maybe((self.step > 1 && self.busy.is_none()).then_some(Msg::Back)),
                primary,
            ]
            .spacing(10)
            .align_y(iced::Center),
        )
        .padding([12, 20])
        .width(Fill)
        .style(theme::console_head);

        let _ = icons::icon("check", 12.0, theme::OK);
        container(column![head, container(content).padding([18, 22]).height(Fill), foot])
            .width(Fill)
            .height(Fill)
            .max_width(680)
            .max_height(500)
            .clip(true)
            .style(theme::panel)
            .into()
    }
}
