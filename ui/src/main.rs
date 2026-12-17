#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! SM Craft, pure-Rust UI. Talks to `solocraft-core` directly (no webview, no Tauri).
mod dialogs;
mod fps;
mod home;
mod icons;
mod pixscene;
mod instances;
mod mods;
mod ops;
mod settings;
mod skin;
mod theme;
mod tools;

use iced::futures::channel::mpsc;
use iced::widget::{button, column, container, row, text, Space};
use iced::{Color, Element, Fill, Task, Theme};
use solocraft_core::events::EventSink;
use solocraft_core::models::{GameState, LogLine, Progress};
use solocraft_core::{storage, Engine};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

/// Launcher self-update state, shown as a banner above every page.
#[derive(Debug, Clone)]
enum Upd {
    None,
    Available(solocraft_core::update::UpdateInfo),
    Installing(String),
    Ready { ver: String, installer: Option<std::path::PathBuf> },
    Failed(String),
}

/// Ease-out cubic, 0..1.
fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn main() -> iced::Result {
    if std::env::args().any(|a| a == "--uninstall-client") {
        let loc = storage::resolve();
        solocraft_core::clientmod::remove_all_client_files(&solocraft_core::paths::Paths::new(loc.root));
        return Ok(());
    }
    iced::application(App::boot, App::update, App::view)
        .title("SM Craft")
        .subscription(App::subscription)
        .theme(|_: &App| -> Theme { theme::penumbra() })
        .window_size((1180.0, 740.0))
        .exit_on_close_request(false)
        .run()
}

/// Engine events, forwarded from the core's sink into the UI.
#[derive(Debug, Clone)]
pub enum Event {
    Progress(Progress),
    Log(LogLine),
    State(GameState),
}

struct Sink(mpsc::UnboundedSender<Event>);

type Chan = (mpsc::UnboundedSender<Event>, std::sync::Mutex<Option<mpsc::UnboundedReceiver<Event>>>);
static CHANNEL: std::sync::LazyLock<Chan> = std::sync::LazyLock::new(|| {
    let (tx, rx) = mpsc::unbounded();
    (tx, std::sync::Mutex::new(Some(rx)))
});

/// One shared sink: any page can start an engine job that reports progress and logs into the app.
pub fn sink() -> Arc<dyn EventSink> {
    Arc::new(Sink(CHANNEL.0.clone()))
}

fn engine_events() -> impl iced::futures::Stream<Item = Event> {
    CHANNEL.1.lock().unwrap().take().expect("event stream is taken once")
}

impl EventSink for Sink {
    fn progress(&self, p: Progress) {
        let _ = self.0.unbounded_send(Event::Progress(p));
    }
    fn log(&self, l: LogLine) {
        let _ = self.0.unbounded_send(Event::Log(l));
    }
    fn state(&self, s: GameState) {
        let _ = self.0.unbounded_send(Event::State(s));
    }
}

/// Live state of the game launches, shared by every page.
#[derive(Debug, Clone)]
pub struct LogEntry {
    pub level: String,
    pub text: String,
}

#[derive(Default)]
pub struct Run {
    pub states: HashMap<String, GameState>,
    pub progress: Option<Progress>,
    pub logs: HashMap<String, Vec<LogEntry>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Home,
    Instances,
    Tools,
    Fps,
    Java,
    Settings,
}

impl Tab {
    /// Same order as the old Rail.tsx (Servers and Java are added when those pages are ported;
    /// Mods is a dialog in the old UI, so it is not in the dock).
    const ALL: [(Tab, &'static str, &'static str); 5] = [
        (Tab::Home, "Play", "play"),
        (Tab::Fps, "FPS Lab", "bolt"),
        (Tab::Instances, "Instances", "grid"),
        (Tab::Java, "Java", "coffee"),
        (Tab::Settings, "Settings", "sliders"),
    ];
}

struct Toast {
    ok: bool,
    text: String,
    ttl: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Go(Tab),
    PlayRecent,
    NewInstance,
}

struct App {
    engine: Option<Arc<Engine>>,
    fatal: Option<String>,
    warning: Option<String>,
    tab: Tab,
    home: Option<home::State>,
    inst: Option<instances::State>,
    mods: Option<mods::State>,
    tools: Option<tools::State>,
    fps: Option<fps::State>,
    set: Option<settings::State>,
    run: Run,
    toasts: Vec<Toast>,
    palette: Option<String>,
    last_state: HashMap<String, String>,
    upd: Upd,
    page_at: Instant,
    modal_at: Instant,
    boot_at: Instant,
    closing_at: Option<Instant>,
    launch_anim: Option<(String, Instant)>,
    t0: Instant,
    lite: bool,
}

#[derive(Debug, Clone)]
enum Msg {
    Tab(Tab),
    Home(home::Msg),
    Inst(instances::Msg),
    ViewConsole(String),
    Mods(mods::Msg),
    Tools(tools::Msg),
    Fps(fps::Msg),
    Set(settings::Msg),
    Engine(Event),
    LaunchDone,
    FileDropped(std::path::PathBuf),
    Tick,
    Frame,
    UpdChecked(ops::Res<solocraft_core::update::UpdateInfo>),
    UpdateNow,
    UpdDone(ops::Res<solocraft_core::update::UpdateInstallResult>),
    UpdRestart,
    UpdLater,
    Key(Key),
    Palette(String),
    PaletteRun(Cmd),
    OpenPalette,
    CloseReq,
    ForceExit,
}

#[derive(Debug, Clone, Copy)]
pub enum Key {
    CtrlK,
    Escape,
}

impl App {
    fn boot() -> (Self, Task<Msg>) {
        let loc = storage::resolve();
        let mut app = App {
            engine: None,
            fatal: None,
            warning: loc.warning.clone(),
            tab: if std::env::var("SMCRAFT_TAB").as_deref() == Ok("inst") { Tab::Instances } else { Tab::Home },
            home: None,
            inst: None,
            mods: None,
            tools: None,
            fps: None,
            set: None,
            run: Run::default(),
            toasts: vec![],
            palette: None,
            last_state: HashMap::new(),
            upd: Upd::None,
            page_at: Instant::now(),
            modal_at: Instant::now(),
            boot_at: Instant::now(),
            closing_at: None,
            launch_anim: None,
            t0: Instant::now(),
            lite: false,
        };
        match Engine::new(loc.root) {
            Ok(engine) => {
                app.inst = Some(instances::State::new(&engine));
                app.lite = engine.store.load_settings().lite_mode;
                app.engine = Some(engine);
            }
            Err(e) => app.fatal = Some(format!("{e:#}")),
        }
        let mut t = app.ensure_home();
        if app.engine.is_some() && std::env::var_os("SMCRAFT_NO_UPDATE").is_none() {
            t = Task::batch([t, Task::perform(async { solocraft_core::update::check(env!("CARGO_PKG_VERSION")).await.map_err(ops::err) }, Msg::UpdChecked)]);
        }
        // dev-only: open a pop-up at start for screenshots
        match std::env::var("SMCRAFT_OPEN").as_deref() {
            Ok("settings") => t = Task::batch([t, Task::done(Msg::Tab(Tab::Settings))]),
            Ok("java") => t = Task::batch([t, Task::done(Msg::Tab(Tab::Java))]),
            Ok("fps") => t = Task::batch([t, Task::done(Msg::Tab(Tab::Fps))]),
            Ok("mods") => t = Task::batch([t, Task::done(Msg::Tab(Tab::Instances)), Task::done(Msg::Inst(instances::Msg::Go(instances::GoTo::Mods)))]),
            Ok("scan") => t = Task::batch([t, Task::done(Msg::Inst(instances::Msg::OpenScan))]),
            Ok("add") => t = Task::batch([t, Task::done(Msg::Inst(instances::Msg::New))]),
            Ok("packs") => t = Task::batch([t, Task::done(Msg::Inst(instances::Msg::New)), Task::done(Msg::Inst(instances::Msg::AddTab(instances::AddTab::Packs)))]),
            Ok("import") => t = Task::batch([t, Task::done(Msg::Inst(instances::Msg::New)), Task::done(Msg::Inst(instances::Msg::AddTab(instances::AddTab::Import)))]),
            _ => {}
        }
        match std::env::var("SMCRAFT_UPD").as_deref() {
            Ok("avail") => app.upd = Upd::Available(solocraft_core::update::UpdateInfo { available: true, current: env!("CARGO_PKG_VERSION").into(), latest: "1.7.0".into(), ..Default::default() }),
            Ok("install") => app.upd = Upd::Installing("1.7.0".into()),
            Ok("ready") => app.upd = Upd::Ready { ver: "Updated to v1.7.0! Restart SM Craft to run the new version.".into(), installer: None },
            _ => {}
        }
        (app, t)
    }

    /// Pages that need a one-time async start (Java scan) are created lazily.
    fn ensure_settings(&mut self) -> Task<Msg> {
        if self.set.is_none() {
            if let Some(e) = &self.engine {
                let (s, t) = settings::State::new(e);
                self.set = Some(s);
                return t.map(Msg::Set);
            }
        }
        Task::none()
    }

    fn subscription(&self) -> iced::Subscription<Msg> {
        iced::Subscription::batch([
            iced::Subscription::run(engine_events).map(Msg::Engine),
            iced::window::close_requests().map(|_| Msg::CloseReq),
            iced::event::listen_with(|ev, _, _| match ev {
                iced::Event::Window(iced::window::Event::FileDropped(p)) => Some(Msg::FileDropped(p)),
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) => match key.as_ref() {
                    iced::keyboard::Key::Character("k") if modifiers.command() => Some(Msg::Key(Key::CtrlK)),
                    iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) => Some(Msg::Key(Key::Escape)),
                    _ => None,
                },
                _ => None,
            }),
            if !self.toasts.is_empty() { iced::time::every(std::time::Duration::from_millis(500)).map(|_| Msg::Tick) } else { iced::Subscription::none() },
            if self.animating() { iced::time::every(std::time::Duration::from_millis(16)).map(|_| Msg::Frame) } else { iced::Subscription::none() },
        ])
    }

    fn boot_t(&self) -> f32 {
        if self.lite { 1.0 } else { (self.boot_at.elapsed().as_secs_f32() / 0.42).min(1.0) }
    }

    fn close_t(&self) -> f32 {
        match self.closing_at {
            None => 0.0,
            Some(at) => if self.lite { 1.0 } else { (at.elapsed().as_secs_f32() / 0.24).min(1.0) },
        }
    }

    fn launching_active(&self) -> bool {
        let busy_run = self.run.states.values().any(|s| matches!(s.state.as_str(), "preparing" | "downloading" | "launching"));
        let recent_started = self.launch_anim.as_ref().is_some_and(|(_, at)| at.elapsed().as_secs_f32() < 1.8);
        busy_run || recent_started
    }

    fn page_t(&self) -> f32 {
        if self.lite { 1.0 } else { (self.page_at.elapsed().as_secs_f32() / 0.24).min(1.0) }
    }

    fn modal_t(&self) -> f32 {
        if self.lite { 1.0 } else { (self.modal_at.elapsed().as_secs_f32() / 0.20).min(1.0) }
    }

    /// Frames are only driven while something is moving, so an idle launcher costs nothing.
    fn animating(&self) -> bool {
        self.closing_at.is_some()
            || (!self.lite && (self.boot_t() < 1.0 || self.page_t() < 1.0 || self.launching_active() || (self.mods.is_some() && self.modal_t() < 1.0) || matches!(self.upd, Upd::Installing(_))))
    }

    fn start_update(&mut self, ver: String) -> Task<Msg> {
        let Some(e) = self.engine.clone() else { return Task::none() };
        self.upd = Upd::Installing(ver);
        let paths = e.paths().clone();
        Task::perform(async move { solocraft_core::update::apply_update(&paths, env!("CARGO_PKG_VERSION")).await.map_err(ops::err) }, Msg::UpdDone)
    }

    /// The Mods window of one instance, shown over whatever page is open.
    fn open_mods(&mut self, id: Option<String>) -> Task<Msg> {
        let Some(e) = self.engine.clone() else { return Task::none() };
        let id = id.or_else(|| self.inst.as_ref().and_then(|i| i.selected.clone()));
        let Some(id) = id else {
            self.toast(false, "Create an instance first".into());
            return Task::none();
        };
        match mods::State::new(&e, &id) {
            Some((s, t)) => {
                self.mods = Some(s);
                self.modal_at = Instant::now();
                t.map(Msg::Mods)
            }
            None => Task::none(),
        }
    }

    fn ensure_tools(&mut self, preselect: Option<String>) -> Task<Msg> {
        let Some(e) = self.engine.clone() else { return Task::none() };
        match &mut self.tools {
            Some(t) => {
                t.refresh_items(&e);
                match &preselect {
                    Some(id) => t.select(&e, id).map(Msg::Tools),
                    None => Task::none(),
                }
            }
            None => {
                let (t, task) = tools::State::new(&e, preselect.as_deref());
                self.tools = Some(t);
                task.map(Msg::Tools)
            }
        }
    }

    fn ensure_home(&mut self) -> Task<Msg> {
        match (&self.engine, &mut self.home) {
            (Some(e), Some(h)) => {
                h.reload_local(e);
                Task::none()
            }
            (Some(e), None) => {
                let (h, t) = home::State::new(e);
                self.home = Some(h);
                t.map(Msg::Home)
            }
            _ => Task::none(),
        }
    }

    fn launch(&mut self, id: String) -> Task<Msg> {
        let Some(engine) = self.engine.clone() else { return Task::none() };
        let name = engine.store.get_instance(&id).map(|i| i.name).unwrap_or_else(|_| "Minecraft".into());
        self.launch_anim = Some((name, Instant::now()));
        self.run.logs.remove(&id);
        self.run.progress = None;
        let (tx, rx) = mpsc::unbounded();
        let sink: Arc<dyn EventSink> = Arc::new(Sink(tx));
        let go = Task::perform(async move { engine.launch(&id, sink).await }, |_| Msg::LaunchDone);
        Task::batch([go, Task::run(rx, Msg::Engine)])
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let t = self.update_inner(msg);
        self.collect_notes();
        t
    }

    fn toast(&mut self, ok: bool, text: String) {
        // Msg::Tick runs every 500 ms, so 16 ticks = 8 s and 28 ticks = 14 s.
        self.toasts.push(Toast { ok, text, ttl: if ok { 16 } else { 28 } });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    fn event_sink(&mut self) -> (Arc<dyn EventSink>, Task<Msg>) {
        self.run.progress = None;
        let (tx, rx) = mpsc::unbounded();
        let sink: Arc<dyn EventSink> = Arc::new(Sink(tx));
        (sink, Task::run(rx, Msg::Engine))
    }

    /// Pages report results as notes; the shell shows them as toasts.
    fn collect_notes(&mut self) {
        let mut notes = vec![];
        if let Some(n) = self.inst.as_mut().and_then(|p| p.note.take()) {
            notes.push(n);
        }
        if let Some(n) = self.mods.as_mut().and_then(|p| p.take_note()) {
            notes.push(n);
        }
        if let Some(n) = self.fps.as_mut().and_then(|p| p.take_note()) {
            notes.push(n);
        }
        if let Some(n) = self.tools.as_mut().and_then(|p| p.take_note()) {
            notes.push(n);
        }
        if let Some(n) = self.set.as_mut().and_then(|p| p.take_note()) {
            notes.push(n);
        }
        for n in notes {
            match n {
                Ok(m) => self.toast(true, m),
                Err(m) => self.toast(false, m),
            }
        }
    }

    fn update_inner(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Tab(t) => {
                if self.tab != t {
                    self.page_at = Instant::now();
                }
                self.tab = t;
                if t == Tab::Java {
                    let first = self.set.is_none();
                    let t0 = self.ensure_settings();
                    if !first {
                        if let (Some(s), Some(e)) = (&mut self.set, self.engine.clone()) {
                            return s.update(&e, settings::Msg::Rescan).map(Msg::Set);
                        }
                    }
                    return t0;
                }
                if t == Tab::Settings {
                    let t0 = self.ensure_settings();
                    if let (Some(s), Some(e)) = (&mut self.set, &self.engine) {
                        s.refresh_targets(e);
                    }
                    return t0;
                }
                if t == Tab::Home {
                    return self.ensure_home();
                }
                if t == Tab::Fps {
                    let Some(e) = self.engine.clone() else { return Task::none() };
                    let sel = self.inst.as_ref().and_then(|i| i.selected.clone()).or_else(|| ops::default_instance_id(&e));
                    return match &mut self.fps {
                        Some(f) => f.refresh(&e, sel.as_deref()).map(Msg::Fps),
                        None => {
                            let (f, t) = fps::State::new(&e, sel.as_deref());
                            self.fps = Some(f);
                            t.map(Msg::Fps)
                        }
                    };
                }
                if t == Tab::Tools {
                    let sel = self.inst.as_ref().and_then(|i| i.selected.clone());
                    return self.ensure_tools(sel);
                }
            }
            Msg::Set(settings::Msg::InstallJava(major)) => {
                let Some(engine) = self.engine.clone() else { return Task::none() };
                if let Some(s) = &mut self.set {
                    let _ = s.update(&engine, settings::Msg::InstallJava(major));
                }
                self.run.progress = None;
                let (tx, rx) = mpsc::unbounded();
                let sink: Arc<dyn EventSink> = Arc::new(Sink(tx));
                let paths = engine.paths().clone();
                let go = Task::perform(async move { solocraft_core::java::install_temurin(&paths, major, sink, "java").await.map_err(ops::err) }, |r| Msg::Set(settings::Msg::JavaInstalled(r)));
                return Task::batch([go, Task::run(rx, Msg::Engine)]);
            }
            Msg::Set(m) => {
                if matches!(m, settings::Msg::OpenUpdate) {
                    return self.update_inner(Msg::UpdateNow);
                }
                if matches!(m, settings::Msg::OpenFpsLab) {
                    return self.update_inner(Msg::Tab(Tab::Fps));
                }
                if matches!(m, settings::Msg::Quit) {
                    return self.begin_close();
                }
                if let settings::Msg::Lite(v) = &m {
                    self.lite = *v;
                }
                if let settings::Msg::OptimizeDone(_, Ok(out)) = &m {
                    self.lite = out.lite_mode;
                    if let (Some(e), Some(i)) = (&self.engine, &mut self.inst) {
                        i.list = e.store.list_instances();
                    }
                }
                if let (Some(e), Some(s)) = (&self.engine, &mut self.set) {
                    return s.update(e, m).map(Msg::Set);
                }
            }
            Msg::Home(home::Msg::Play(id)) => {
                if let Some(i) = &mut self.inst {
                    i.selected = Some(id.clone());
                }
                let t = self.launch(id.clone());
                let _ = self.update(Msg::Tab(Tab::Instances)); // old UI: Play opens the Instances page
                let _ = self.update(Msg::Inst(instances::Msg::OpenConsole(id)));
                return t;
            }
            Msg::ViewConsole(id) => {
                let t = self.update(Msg::Tab(Tab::Instances));
                let _ = self.update(Msg::Inst(instances::Msg::OpenConsole(id)));
                return t;
            }
            Msg::FileDropped(p) => {
                if let Some(e) = &self.engine {
                    if self.tab == Tab::Tools {
                        if let Some(t) = &mut self.tools {
                            return t.update(e, tools::Msg::FileDropped(p)).map(Msg::Tools);
                        }
                    } else if self.tab == Tab::Instances {
                        if let Some(i) = &mut self.inst {
                            return i.update(e, instances::Msg::FileDropped(p)).map(Msg::Inst);
                        }
                    }
                }
            }
            Msg::Fps(fps::Msg::ManageMods) => {
                if let (Some(f), Some(i)) = (&self.fps, &mut self.inst) {
                    if let Some(id) = f.selected() {
                        i.selected = Some(id.to_string());
                    }
                }
                let id = self.fps.as_ref().and_then(|f| f.selected().map(|s| s.to_string()));
                return self.open_mods(id);
            }
            Msg::Fps(fps::Msg::JavaRuntimes) => return self.update(Msg::Tab(Tab::Java)),
            Msg::Fps(fps::Msg::Create) => {
                let t = self.update(Msg::Tab(Tab::Instances));
                let _ = self.update(Msg::Inst(instances::Msg::New));
                return t;
            }
            Msg::Fps(fps::Msg::Apply) => {
                if let Some(e) = self.engine.clone().filter(|_| self.fps.is_some()) {
                    let (sink, ev_task) = self.event_sink();
                    if let Some(f) = &mut self.fps {
                        let go = f.apply_with(&e, sink).map(Msg::Fps);
                        return Task::batch([go, ev_task]);
                    }
                }
            }
            Msg::Fps(fps::Msg::Applied(r)) => {
                self.run.progress = None;
                if let (Some(e), Some(f)) = (&self.engine, &mut self.fps) {
                    return f.update(e, fps::Msg::Applied(r)).map(Msg::Fps);
                }
            }
            Msg::Fps(m) => {
                if let (Some(e), Some(f)) = (&self.engine, &mut self.fps) {
                    return f.update(e, m).map(Msg::Fps);
                }
            }
            Msg::Tools(m) => {
                if let (Some(e), Some(s)) = (&self.engine, &mut self.tools) {
                    return s.update(e, m).map(Msg::Tools);
                }
            }
            Msg::Mods(mods::Msg::Close) => self.mods = None,
            Msg::Mods(mods::Msg::InstallFps) => {
                if let Some(e) = self.engine.clone().filter(|_| self.mods.is_some()) {
                    let (sink, ev_task) = self.event_sink();
                    if let Some(s) = &mut self.mods {
                        let go = s.install_fps_with(&e, sink).map(Msg::Mods);
                        return Task::batch([go, ev_task]);
                    }
                }
            }
            Msg::Mods(mods::Msg::FpsDone(r)) => {
                self.run.progress = None;
                if let (Some(e), Some(s)) = (&self.engine, &mut self.mods) {
                    return s.update(e, mods::Msg::FpsDone(r)).map(Msg::Mods);
                }
            }
            Msg::Mods(m) => {
                if let (Some(e), Some(s)) = (&self.engine, &mut self.mods) {
                    return s.update(e, m).map(Msg::Mods);
                }
            }
            Msg::Home(home::Msg::Stop(id)) => {
                if let Some(e) = &self.engine {
                    e.kill(&id);
                }
            }
            Msg::Home(home::Msg::Go(nav)) => {
                return match nav {
                    home::Nav::Instances => self.update(Msg::Tab(Tab::Instances)),
                    home::Nav::Mods => {
                        let sel = self.home.as_ref().and_then(|h| h.selected_id().map(str::to_string));
                        if let (Some(id), Some(i)) = (&sel, &mut self.inst) {
                            i.selected = Some(id.clone());
                        }
                        let t = self.update(Msg::Tab(Tab::Instances));
                        let k = self.open_mods(sel);
                        return Task::batch([t, k]);
                    }
                    home::Nav::Fps => {
                        if let (Some(h), Some(i)) = (&self.home, &mut self.inst) {
                            if let Some(id) = h.selected_id() {
                                i.selected = Some(id.to_string());
                            }
                        }
                        self.update(Msg::Tab(Tab::Fps))
                    }
                    home::Nav::Import => {
                        let t = self.update(Msg::Tab(Tab::Instances));
                        let k = self.update(Msg::Inst(instances::Msg::OpenScan));
                        return Task::batch([t, k]);
                    }
                    home::Nav::Settings => self.update(Msg::Tab(Tab::Settings)),
                    home::Nav::NewInstance => self.update(Msg::PaletteRun(Cmd::NewInstance)),
                };
            }
            Msg::Home(home::Msg::InstallPack(pid, title)) => {
                let t = self.update(Msg::Tab(Tab::Instances));
                let k = self.update(Msg::Inst(instances::Msg::Packs(dialogs::PMsg::Install(pid, title))));
                return Task::batch([t, k]);
            }
            Msg::Home(m) => {
                if let (Some(e), Some(h)) = (&self.engine, &mut self.home) {
                    return h.update(e, m).map(Msg::Home);
                }
            }
            Msg::Inst(instances::Msg::Play(id)) => {
                if let Some(i) = &mut self.inst {
                    let _ = i.update_console_open(id.clone());
                }
                return self.launch(id);
            }
            Msg::Inst(instances::Msg::Go(go)) => {
                let sel = self.inst.as_ref().and_then(|i| i.selected.clone());
                match go {
                    instances::GoTo::Servers => {
                        self.toast(false, "The Servers page is not ported yet. It comes in a later zip.".into());
                        return Task::none();
                    }
                    instances::GoTo::Mods => return self.open_mods(sel),
                    instances::GoTo::Packs | instances::GoTo::Import | instances::GoTo::Scan => return Task::none(),
                    instances::GoTo::Worlds | instances::GoTo::Logs => {
                        let t = self.ensure_tools(sel);
                        self.tab = Tab::Tools;
                        let which = if go == instances::GoTo::Logs { tools::Tab::Logs } else { tools::Tab::Maps };
                        let k = match (&self.engine, &mut self.tools) {
                            (Some(e), Some(s)) => s.update(e, tools::Msg::Tab(which)).map(Msg::Tools),
                            _ => Task::none(),
                        };
                        return Task::batch([t, k]);
                    }
                }
            }
            Msg::Inst(instances::Msg::ClearLog(id)) => {
                self.run.logs.remove(&id);
            }
            Msg::Inst(instances::Msg::CopyLog(id)) => {
                let text = self.run.logs.get(&id).map(|v| v.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default();
                self.toast(true, "Log copied".into());
                return iced::clipboard::write(text);
            }
            Msg::Inst(instances::Msg::Stop(id)) => {
                if let Some(e) = &self.engine {
                    e.kill(&id);
                }
            }
            Msg::Inst(m) => {
                if let (Some(e), Some(s)) = (&self.engine, &mut self.inst) {
                    return s.update(e, m).map(Msg::Inst);
                }
            }
            Msg::LaunchDone => {
                if let (Some(e), Some(s)) = (&self.engine, &mut self.inst) {
                    s.refresh(e); // last played / play time
                }
            }
            Msg::Engine(ev) => match ev {
                Event::Progress(p) => self.run.progress = Some(p),
                Event::State(st) => {
                    let name = self.engine.as_ref().and_then(|e| e.store.get_instance(&st.instance_id).ok()).map(|i| i.name).unwrap_or_default();
                    let prev = self.last_state.insert(st.instance_id.clone(), st.state.clone());
                    if prev.as_deref() != Some(st.state.as_str()) {
                        match st.state.as_str() {
                            "running" => {
                                self.launch_anim = Some((name.clone(), Instant::now()));
                                self.toast(true, format!("{name} is running"));
                            }
                            "stopped" | "crashed" | "error" => self.launch_anim = None,
                            _ => {}
                        }
                        if matches!(st.state.as_str(), "crashed") {
                            self.toast(false, format!("{name} closed unexpectedly. Open its logs from FPS Lab."));
                        } else if matches!(st.state.as_str(), "error") {
                            self.toast(false, format!("{name} could not start: {}", st.detail));
                        }
                    }
                    self.run.states.insert(st.instance_id.clone(), st);
                }
                Event::Log(l) => {
                    if let Some(t) = clean_log(&l.text) {
                        let v = self.run.logs.entry(l.instance_id.clone()).or_default();
                        v.push(LogEntry { level: l.level.clone(), text: t });
                        if v.len() > 3000 {
                            v.drain(..500);
                        }
                    }
                }
            },
            Msg::Tick => {
                for t in &mut self.toasts {
                    t.ttl = t.ttl.saturating_sub(1);
                }
                self.toasts.retain(|t| t.ttl > 0);
            }
            Msg::Frame => {
                if self.closing_at.is_some() && self.close_t() >= 1.0 {
                    return iced::exit();
                }
            }
            Msg::ForceExit => return iced::exit(),
            Msg::CloseReq => return self.begin_close(),
            Msg::UpdChecked(r) => {
                if let Ok(u) = r {
                    if u.available {
                        let auto = self.engine.as_ref().map(|e| e.store.load_settings().auto_update).unwrap_or(false);
                        if auto {
                            return self.start_update(u.latest);
                        }
                        self.upd = Upd::Available(u);
                    }
                }
            }
            Msg::UpdateNow => {
                let ver = match &self.upd {
                    Upd::Available(u) => u.latest.clone(),
                    _ => String::new(),
                };
                if matches!(self.upd, Upd::Installing(_)) {
                    return Task::none();
                }
                return self.start_update(ver);
            }
            Msg::UpdDone(r) => match r {
                Ok(res) if res.applied => {
                    let ver = res.message.clone();
                    self.upd = Upd::Ready { ver, installer: res.installer_path };
                }
                Ok(res) => {
                    if let Some(u) = res.fallback_url.filter(|u| solocraft_core::update::url_allowed(u)) {
                        let _ = open::that(u);
                    }
                    self.upd = Upd::None;
                    self.toast(true, res.message);
                }
                Err(e) => self.upd = Upd::Failed(e),
            },
            Msg::UpdLater => self.upd = Upd::None,
            Msg::UpdRestart => {
                if let Upd::Ready { installer, .. } = &self.upd {
                    if let Some(p) = installer {
                        let _ = open::that(p);
                    } else {
                        let appimage = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from).filter(|p| p.exists()).or_else(|| {
                            dirs::data_local_dir().map(|d| d.join("solocraft-launcher").join("SM-Craft-Launcher.AppImage")).filter(|p| p.exists())
                        });
                        let exe = appimage.or_else(|| std::env::current_exe().ok());
                        if let Some(x) = exe {
                            let _ = std::process::Command::new(x).spawn();
                        }
                    }
                    std::process::exit(0);
                }
            }
            Msg::OpenPalette => self.palette = Some(String::new()),
            Msg::Key(Key::CtrlK) => self.palette = if self.palette.is_some() { None } else { Some(String::new()) },
            Msg::Key(Key::Escape) => {
                self.palette = None;
                if let Some(h) = &mut self.home {
                    h.close_preview();
                }
            }
            Msg::Palette(q) => self.palette = Some(q),
            Msg::PaletteRun(cmd) => {
                self.palette = None;
                match cmd {
                    Cmd::Go(t) => return self.update(Msg::Tab(t)),
                    Cmd::PlayRecent => {
                        let id = self.engine.as_ref().and_then(|e| e.store.list_instances().into_iter().filter(|i| i.last_played.is_some()).max_by_key(|i| i.last_played).map(|i| i.id));
                        match id {
                            Some(id) => return self.launch(id),
                            None => self.toast(false, "Nothing played yet. Pick an instance and press Play.".into()),
                        }
                    }
                    Cmd::NewInstance => {
                        let t = self.update(Msg::Tab(Tab::Instances));
                        let n = self.update(Msg::Inst(instances::Msg::New));
                        return Task::batch([t, n]);
                    }
                }
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Msg> {
        if let Some(e) = &self.fatal {
            return container(text(format!("SM Craft could not start: {e}")).size(16)).padding(30).into();
        }

        // ---- dock (left rail)
        let mut nav = column![].spacing(6).align_x(iced::Center);
        for (t, label, ic) in Tab::ALL {
            let on = self.tab == t;
            let col = if on { Color::WHITE } else { theme::MUTED };
            nav = nav.push(
                button(column![icons::icon(ic, 20.0, col), text(label).size(11)].spacing(4).align_x(iced::Center).width(Fill))
                    .width(64)
                    .padding([9, 2])
                    .style(theme::dock_btn(on))
                    .on_press(Msg::Tab(t)),
            );
        }
        let active_letter = self
            .engine
            .as_ref()
            .and_then(|e| {
                let a = e.store.load_accounts();
                a.active.as_ref().and_then(|id| a.accounts.iter().find(|x| &x.id == id).cloned()).or_else(|| a.accounts.first().cloned())
            })
            .map(|a| a.username.chars().next().unwrap_or('?').to_uppercase().to_string())
            .unwrap_or_else(|| "+".into());
        let brand = container(icons::icon("cube", 24.0, Color::WHITE)).padding(10).style(|_| container::Style {
            background: Some(theme::accent_bg()),
            border: iced::Border { radius: 14.0.into(), ..Default::default() },
            ..Default::default()
        });
        let foot = column![
            button(container(icons::icon("search", 18.0, theme::MUTED)).center_x(Fill)).width(44).padding(10).style(theme::pill_btn).on_press(Msg::OpenPalette),
            button(container(icons::icon("plus", 18.0, Color::WHITE)).center_x(Fill)).width(44).padding(10).style(theme::primary).on_press(Msg::PaletteRun(Cmd::NewInstance)),
            button(container(text(active_letter).size(16)).center_x(Fill)).width(44).padding(9).style(theme::pill_btn).on_press(Msg::Tab(Tab::Settings)),
        ]
        .spacing(8)
        .align_x(iced::Center);
        let rail = container(column![brand, Space::new().height(14), nav, Space::new().height(Fill), foot].align_x(iced::Center))
            .padding(10)
            .width(84)
            .height(Fill)
            .style(theme::rail);

        // ---- top bar
        let topbar = container(
            row![
                text("SM CRAFT").size(15).font(iced::Font { weight: iced::font::Weight::Bold, ..iced::Font::DEFAULT }),
                container(text(format!("CLIENT {}", env!("CARGO_PKG_VERSION"))).size(11).color(theme::CYAN)).padding([3, 9]).style(theme::chip_accent),
                Space::new().width(Fill),
                button(
                    row![icons::icon("search", 14.0, theme::MUTED), text("Quick Command").size(13), container(text("Ctrl+K").size(10).font(iced::Font::MONOSPACE)).padding([2, 6]).style(theme::chip)]
                        .spacing(8)
                        .align_y(iced::Center)
                )
                .padding([7, 12])
                .style(theme::pill_btn)
                .on_press(Msg::OpenPalette),
            ]
            .spacing(12)
            .align_y(iced::Center),
        )
        .padding([10, 16])
        .width(Fill)
        .style(theme::bar);

        // ---- page
        let page: Element<Msg> = match (&self.tab, &self.inst, &self.engine) {
            (Tab::Home, _, _) => match &self.home {
                Some(h) => h.view(self.engine.as_deref(), &self.run).map(Msg::Home),
                None => text("Loading…").into(),
            },
            (Tab::Fps, _, Some(e)) => match &self.fps {
                Some(f) => f.view(e, &self.run).map(Msg::Fps),
                None => text("Loading…").into(),
            },
            (Tab::Tools, _, Some(e)) => match &self.tools {
                Some(t) => t.view(e, &self.run).map(Msg::Tools),
                None => text("Loading…").into(),
            },
            (Tab::Instances, Some(s), Some(e)) => s.view(e, &self.run).map(Msg::Inst),
            (Tab::Java, _, Some(_)) => match &self.set {
                Some(s) => s.java_view(&self.run).map(Msg::Set),
                None => text("Loading…").into(),
            },
            (Tab::Settings, _, Some(e)) => match &self.set {
                Some(s) => s.view(e, &self.run).map(Msg::Set),
                None => text("Loading…").into(),
            },
            _ => text("").into(),
        };
        let mut body = column![].spacing(10);
        if let Some(w) = &self.warning {
            body = body.push(container(text(w).size(13)).padding(10).width(Fill).style(theme::banner));
        }
        if let Some(b) = self.update_banner() {
            body = body.push(b);
        }
        if let Some(lb) = self.launch_banner() {
            body = body.push(lb);
        }
        // page transition: slide up 12px and fade in from the window colour
        let pt = ease(self.page_t());
        let page: Element<Msg> = if pt < 1.0 {
            let veil = container(Space::new()).width(Fill).height(Fill).style(move |_| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(0.031, 0.039, 0.063, (1.0 - pt) * 0.85))),
                ..Default::default()
            });
            iced::widget::Stack::new()
                .push(container(page).width(Fill).height(Fill).padding(iced::Padding { top: (1.0 - pt) * 12.0, ..Default::default() }))
                .push(veil)
                .into()
        } else {
            page
        };
        body = body.push(page);

        // ---- status bar
        let busy = self.run.states.values().any(|s| matches!(s.state.as_str(), "preparing" | "downloading" | "launching"));
        let running = self.run.states.values().filter(|s| s.state == "running").count();
        let failed = self.run.states.values().any(|s| matches!(s.state.as_str(), "error" | "crashed"));
        let fail = self.run.states.iter().find(|(_, s)| matches!(s.state.as_str(), "error" | "crashed")).map(|(id, s)| (id.clone(), s.detail.clone()));
        let (dotc, label) = if busy {
            (theme::WARN, self.run.progress.as_ref().map(|p| format!("{}: {}", p.task, p.stage)).unwrap_or_else(|| "Working…".into()))
        } else if running > 0 {
            (theme::OK, format!("{running} running"))
        } else if failed {
            let d = fail.as_ref().map(|f| f.1.clone()).unwrap_or_default();
            (theme::DANGER, if d.is_empty() { "The game closed unexpectedly. Open the console for details.".to_string() } else { format!("{d} Open the console for details.") })
        } else {
            (theme::MUTED, "Ready".into())
        };
        let lc = if failed && !busy && running == 0 { theme::DANGER } else { theme::MUTED };
        let mut sb = row![container(Space::new()).width(8).height(8).style(theme::dot(dotc)), text(label).size(12).color(lc)].spacing(8).align_y(iced::Center);
        if let (true, Some((fid, _))) = (failed && !busy && running == 0, fail) {
            sb = sb.push(button(text("View Console").size(11.5).font(theme::bold())).padding([3, 9]).style(theme::mini_btn).on_press(Msg::ViewConsole(fid)));
        }
        if busy {
            if let Some(p) = &self.run.progress {
                let frac = if p.total > 0 { p.current as f32 / p.total as f32 } else { 0.0 };
                sb = sb.push(container(iced::widget::progress_bar(0.0..=1.0, frac).girth(5)).width(180));
            }
        }
        let count = self.engine.as_ref().map(|e| e.store.list_instances().len()).unwrap_or(0);
        sb = sb.push(Space::new().width(Fill)).push(text(format!("{count} instance{}", if count == 1 { "" } else { "s" })).size(12).color(theme::MUTED));
        let statusbar = container(sb).padding([8, 16]).width(Fill).style(theme::bar);

        let main = column![topbar, container(body).width(Fill).height(Fill).padding([4, 0]), statusbar].spacing(10).width(Fill);
        let bt = ease(self.boot_t());
        let base_layout: Element<Msg> = container(row![rail, main].spacing(12)).padding(12).width(Fill).height(Fill).into();
        let layout: Element<Msg> = if bt < 1.0 {
            let boot_veil = container(Space::new()).width(Fill).height(Fill).style(move |_| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(0.031, 0.039, 0.063, (1.0 - bt) * 0.95))),
                ..Default::default()
            });
            iced::widget::Stack::new()
                .push(container(base_layout).width(Fill).height(Fill).padding(iced::Padding { top: (1.0 - bt) * 16.0, ..Default::default() }))
                .push(boot_veil)
                .into()
        } else {
            base_layout
        };

        // ---- overlays: Mods window, toasts, command palette, and closing curtain
        let mut layers = iced::widget::Stack::new().push(layout);
        if let Some(mw) = &self.mods {
            let mt = ease(self.modal_t());
            let scrim = move |_: &Theme| container::Style { background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.62 * mt))), ..Default::default() };
            let pad = iced::Padding { top: (1.0 - mt) * 18.0, ..Default::default() };
            layers = layers.push(iced::widget::opaque(container(container(mw.view().map(Msg::Mods)).padding(pad)).width(Fill).height(Fill).center_x(Fill).center_y(Fill).style(scrim)));
        }
        if !self.toasts.is_empty() {
            let mut col = column![].spacing(8).align_x(iced::alignment::Horizontal::Right);
            for t in &self.toasts {
                col = col.push(container(text(&t.text).size(13)).padding([10, 14]).max_width(420).style(theme::toast(t.ok)));
            }
            layers = layers.push(container(col).width(Fill).height(Fill).padding([54, 20]).align_x(iced::alignment::Horizontal::Right).align_y(iced::alignment::Vertical::Bottom));
        }
        if let Some(q) = &self.palette {
            let all: [(&str, Cmd); 6] = [
                ("Go to Play", Cmd::Go(Tab::Home)),
                ("Go to Instances", Cmd::Go(Tab::Instances)),
                ("Go to FPS Lab (booster, client, maps, logs)", Cmd::Go(Tab::Fps)),
                ("Go to Settings", Cmd::Go(Tab::Settings)),
                ("Launch the last played instance", Cmd::PlayRecent),
                ("New instance", Cmd::NewInstance),
            ];
            let ql = q.to_lowercase();
            let mut list = column![].spacing(4);
            for (label, cmd) in all.iter().filter(|(l, _)| l.to_lowercase().contains(&ql)) {
                list = list.push(button(text(*label).size(14)).width(Fill).padding([9, 12]).style(theme::row_btn(false)).on_press(Msg::PaletteRun(cmd.clone())));
            }
            let first = all.iter().find(|(l, _)| l.to_lowercase().contains(&ql)).map(|(_, c)| c.clone());
            let mut input = iced::widget::text_input("Type a command…", q).id("palette").style(theme::input).padding(10).on_input(Msg::Palette);
            if let Some(c) = first {
                input = input.on_submit(Msg::PaletteRun(c));
            }
            let card = container(column![input, list].spacing(10)).padding(14).width(560).style(theme::panel);
            layers = layers.push(
                iced::widget::opaque(container(column![Space::new().height(90), card].align_x(iced::Center)).width(Fill).height(Fill).center_x(Fill).style(theme::scrim)),
            );
        }
        if self.closing_at.is_some() {
            let ct = ease(self.close_t());
            let close_scrim = move |_: &Theme| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(0.031, 0.039, 0.063, ct * 0.96))),
                ..Default::default()
            };
            layers = layers.push(iced::widget::opaque(
                container(
                    container(
                        row![icons::icon("cube", 18.0, theme::CYAN), text("Closing SM Craft…").size(14).font(theme::bold()).color(theme::BONE)]
                            .spacing(10)
                            .align_y(iced::Center),
                    )
                    .padding([12, 18])
                    .style(theme::panel),
                )
                .width(Fill)
                .height(Fill)
                .center_x(Fill)
                .center_y(Fill)
                .style(close_scrim),
            ));
        }
        layers.into()
    }
}

impl App {
    fn begin_close(&mut self) -> Task<Msg> {
        if self.lite || self.closing_at.is_some() {
            return iced::exit();
        }
        self.closing_at = Some(Instant::now());
        // Safety fallback if Wayland pauses Frame callbacks while occluded by a fullscreen game.
        Task::perform(
            async {
                tokio::time::sleep(std::time::Duration::from_millis(280)).await;
            },
            |_| Msg::ForceExit,
        )
    }

    fn launch_banner(&self) -> Option<Element<'_, Msg>> {
        if !self.launching_active() {
            return None;
        }
        let active = self.run.states.iter().find(|(_, s)| matches!(s.state.as_str(), "preparing" | "downloading" | "launching" | "running"));
        let (inst_id, state_str, detail) = match active {
            Some((id, s)) => (Some(id.clone()), s.state.as_str(), s.detail.as_str()),
            None => (None, "preparing", "Starting launch pipeline…"),
        };
        let inst_name = inst_id
            .as_deref()
            .and_then(|id| self.engine.as_ref().and_then(|e| e.store.get_instance(id).ok()).map(|i| i.name))
            .or_else(|| self.launch_anim.as_ref().map(|(n, _)| n.clone()))
            .unwrap_or_else(|| "Minecraft".into());
        let t = self.t0.elapsed().as_secs_f32();
        let pulse = 0.5 + 0.5 * (t * 5.0).sin();
        let dot_color = if state_str == "running" {
            theme::OK
        } else {
            Color::from_rgba(theme::CYAN.r, theme::CYAN.g, theme::CYAN.b, 0.45 + 0.55 * pulse)
        };
        let bar_val = if state_str == "running" {
            1.0
        } else if let Some(p) = self.run.progress.as_ref().filter(|p| p.total > 0) {
            (p.current as f32 / p.total as f32).clamp(0.05, 1.0)
        } else {
            // Smooth oscillating launch bar when stage total is indeterminate
            0.2 + 0.65 * (0.5 - 0.5 * (t * 2.8).cos())
        };
        let stage_label = if detail.is_empty() {
            match state_str {
                "preparing" => "Preparing launch…",
                "downloading" => "Downloading game assets…",
                "launching" => "Starting Java process…",
                "running" => "Game window is live!",
                _ => "Launching…",
            }
        } else {
            detail
        };
        let mut r = row![
            container(Space::new()).width(10).height(10).style(theme::dot(dot_color)),
            icons::icon("bolt", 15.0, theme::CYAN),
            column![
                text(format!("Launching {inst_name}")).size(13).font(theme::bold()).color(theme::BONE),
                text(stage_label).size(11.5).color(theme::MUTED),
            ]
            .spacing(2)
            .width(Fill),
            container(iced::widget::progress_bar(0.0..=1.0, bar_val).girth(6)).width(180),
        ]
        .spacing(10)
        .align_y(iced::Center);
        if let Some(id) = inst_id {
            r = r.push(button(text("Console").size(11.5).font(theme::bold())).padding([5, 11]).style(theme::mini_btn).on_press(Msg::ViewConsole(id)));
        }
        Some(container(r).padding([10, 14]).width(Fill).style(theme::diag_info).into())
    }

    /// Banner for the launcher self-update (available / downloading / restart / failed).
    fn update_banner(&self) -> Option<Element<'_, Msg>> {
        let mini = |label: &'static str, m: Msg, primary: bool| -> Element<'_, Msg> {
            let b = button(text(label).size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([6, 14]);
            if primary { b.style(theme::btn_primary).on_press(m).into() } else { b.style(theme::plain_btn).on_press(m).into() }
        };
        let ico = |n: &'static str| -> Element<'static, Msg> { icons::icon(n, 16.0, theme::CYAN).into() };
        let body: Element<Msg> = match &self.upd {
            Upd::None => return None,
            Upd::Available(u) => row![ico("download"), text(format!("SM Craft {} is available (you have {}).", u.latest, u.current)).size(13).width(Fill), mini("Later", Msg::UpdLater, false), mini("Update now", Msg::UpdateNow, true)].spacing(10).align_y(iced::Center).into(),
            Upd::Installing(v) => {
                // indeterminate sweep: a short bar slides across the rail
                let t = self.t0.elapsed().as_secs_f32();
                let x = (t * 0.8).fract();
                let w = 0.28f32;
                let left = ((x * (1.0 + w)) - w).max(0.0);
                let right = (1.0 - (x * (1.0 + w))).max(0.0).min(1.0 - left);
                let mid = (1.0 - left - right).max(0.0);
                let lp = (left * 1000.0) as u16 + 1;
                let mp = (mid * 1000.0) as u16 + 1;
                let rp = (right * 1000.0) as u16 + 1;
                let bar = row![
                    Space::new().width(iced::Length::FillPortion(lp)),
                    container(Space::new()).width(iced::Length::FillPortion(mp)).height(5).style(|_| container::Style { background: Some(theme::accent_bg()), border: iced::Border { radius: 3.0.into(), ..Default::default() }, ..Default::default() }),
                    Space::new().width(iced::Length::FillPortion(rp)),
                ];
                let track = container(bar).width(Fill).height(5).style(|_| container::Style { background: Some(iced::Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.07))), border: iced::Border { radius: 3.0.into(), ..Default::default() }, ..Default::default() });
                column![text(if v.is_empty() { "Downloading the update…".to_string() } else { format!("Downloading SM Craft {v}…") }).size(13), track].spacing(8).width(Fill).into()
            }
            Upd::Ready { ver, installer } => row![ico("check"), text(ver.clone()).size(13).width(Fill), mini(if installer.is_some() { "Open installer" } else { "Restart now" }, Msg::UpdRestart, true), mini("Later", Msg::UpdLater, false)].spacing(10).align_y(iced::Center).into(),
            Upd::Failed(e) => row![text(format!("Update failed: {e}")).size(13).color(theme::DANGER).width(Fill), mini("Retry", Msg::UpdateNow, false), mini("Dismiss", Msg::UpdLater, false)].spacing(10).align_y(iced::Center).into(),
        };
        Some(container(body).padding([10, 14]).width(Fill).style(theme::diag_info).into())
    }
}

/// Turns one line of the game's log4j XML output into readable text (or drops pure markup).
fn clean_log(raw: &str) -> Option<String> {
    let t = raw.trim_end();
    if t.trim().is_empty() {
        return None;
    }
    if let Some(i) = t.find("<![CDATA[") {
        let rest = &t[i + 9..];
        let end = rest.find("]]>").unwrap_or(rest.len());
        let inner = rest[..end].trim_end();
        return if inner.is_empty() { None } else { Some(inner.to_string()) };
    }
    let tr = t.trim_start();
    if tr.starts_with("<log4j:") || tr.starts_with("</log4j:") || tr.starts_with("]]>") {
        return None;
    }
    Some(t.to_string())
}
