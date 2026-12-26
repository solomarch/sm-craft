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
mod servers;
mod settings;
mod skin;
mod theme;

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
        solocraft_core::clientmod::remove_all_client_files(&solocraft_core::paths::Paths::new(loc.root.clone()));
        let def = storage::default_root();
        if def != loc.root {
            solocraft_core::clientmod::remove_all_client_files(&solocraft_core::paths::Paths::new(def));
        }
        return Ok(());
    }
    let window = iced::window::Settings {
        size: iced::Size::new(1280.0, 800.0),
        icon: load_window_icon(),
        exit_on_close_request: false,
        ..Default::default()
    };
    #[cfg(target_os = "windows")]
    spawn_win32_taskbar_icon_fix();
    iced::application(App::boot, App::update, App::view)
        .title("SM Craft")
        .scale_factor(|_: &App| 1.15)
        .subscription(App::subscription)
        .theme(|_: &App| -> Theme { theme::penumbra() })
        .window(window)
        .run()
}

/// Work around iced_winit 0.14 leaving winit's `taskbar_icon` as `None`, which calls
/// `unset_for_window(hwnd, IconType::Big)` and clears the Windows taskbar / Alt-Tab icon.
#[cfg(target_os = "windows")]
fn spawn_win32_taskbar_icon_fix() {
    use std::ffi::c_void;
    const IMAGE_ICON: u32 = 1;
    const LR_SHARED: u32 = 0x8000;
    const WM_SETICON: u32 = 0x0080;
    const ICON_SMALL: usize = 0;
    const ICON_BIG: usize = 1;
    const GCLP_HICON: i32 = -14;
    const GCLP_HICONSM: i32 = -34;
    const SM_CXICON: i32 = 11;
    const SM_CYICON: i32 = 12;
    const SM_CXSMICON: i32 = 49;
    const SM_CYSMICON: i32 = 50;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetCurrentProcessId() -> u32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn LoadImageW(hinst: *mut c_void, name: *const u16, kind: u32, cx: i32, cy: i32, flags: u32) -> *mut c_void;
        fn GetSystemMetrics(index: i32) -> i32;
        fn EnumWindows(cb: extern "system" fn(*mut c_void, isize) -> i32, lparam: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
        fn SendMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn SetClassLongPtrW(hwnd: *mut c_void, index: i32, new_long: isize) -> isize;
    }

    struct Ctx {
        pid: u32,
        big: *mut c_void,
        small: *mut c_void,
        applied: bool,
    }
    extern "system" fn cb(hwnd: *mut c_void, lparam: isize) -> i32 {
        unsafe {
            let ctx = &mut *(lparam as *mut Ctx);
            let mut win_pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut win_pid);
            if win_pid == ctx.pid && IsWindowVisible(hwnd) != 0 {
                if !ctx.big.is_null() {
                    SendMessageW(hwnd, WM_SETICON, ICON_BIG, ctx.big as isize);
                    SetClassLongPtrW(hwnd, GCLP_HICON, ctx.big as isize);
                }
                if !ctx.small.is_null() {
                    SendMessageW(hwnd, WM_SETICON, ICON_SMALL, ctx.small as isize);
                    SetClassLongPtrW(hwnd, GCLP_HICONSM, ctx.small as isize);
                }
                ctx.applied = true;
            }
        }
        1
    }

    std::thread::spawn(|| unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let big_w = GetSystemMetrics(SM_CXICON).max(32);
        let big_h = GetSystemMetrics(SM_CYICON).max(32);
        let sm_w = GetSystemMetrics(SM_CXSMICON).max(16);
        let sm_h = GetSystemMetrics(SM_CYSMICON).max(16);
        let big = LoadImageW(hinst, 1usize as *const u16, IMAGE_ICON, big_w, big_h, LR_SHARED);
        let small = LoadImageW(hinst, 1usize as *const u16, IMAGE_ICON, sm_w, sm_h, LR_SHARED);
        if big.is_null() && small.is_null() {
            return;
        }
        let pid = GetCurrentProcessId();
        for attempt in 0..40 {
            let mut ctx = Ctx { pid, big, small, applied: false };
            EnumWindows(cb, &mut ctx as *mut Ctx as isize);
            if ctx.applied && attempt >= 4 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
    });
}

static LOGO_BYTES: &[u8] = include_bytes!("../assets/logo.png");

fn load_window_icon() -> Option<iced::window::Icon> {
    let img = image::load_from_memory(LOGO_BYTES).ok()?;
    let small = image::imageops::resize(&img.to_rgba8(), 32, 32, image::imageops::FilterType::CatmullRom);
    let (w, h) = small.dimensions();
    iced::window::icon::from_rgba(small.into_raw(), w, h).ok()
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
    let rx = CHANNEL.1.lock().unwrap_or_else(|e| e.into_inner()).take();
    iced::futures::stream::unfold(rx, |mut opt| async move {
        let rx = opt.as_mut()?;
        use iced::futures::StreamExt;
        let ev = rx.next().await?;
        Some((ev, opt))
    })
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
    Servers,
    Fps,
    Settings,
}

impl Tab {
    const ALL: [(Tab, &'static str, &'static str); 5] = [
        (Tab::Home, "Play", "play"),
        (Tab::Fps, "FPS Lab", "bolt"),
        (Tab::Instances, "Instances", "grid"),
        (Tab::Servers, "Servers", "server"),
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
    ScanPc,
}

struct App {
    engine: Option<Arc<Engine>>,
    server_host: Arc<solocraft_core::server::ServerHost>,
    fatal: Option<String>,
    warning: Option<String>,
    tab: Tab,
    home: Option<home::State>,
    inst: Option<instances::State>,
    servers: Option<servers::State>,
    mods: Option<mods::State>,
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
    cursor_pos: Option<iced::Point>,
    glow_pos: Option<iced::Point>,
    glow_rgb: [u8; 3],
    glow_handle: iced::widget::image::Handle,
    orbs_rgb: [u8; 3],
    orbs_handle: iced::widget::image::Handle,
    logo_handle: iced::widget::image::Handle,
}

const ORBS_W: u32 = 640;
const ORBS_H: u32 = 400;
/// Generates dark translucent glassmorphism spheres on a pure black backdrop with opposite-edge faded rim highlights.
fn build_orbs(rgb: [u8; 3]) -> iced::widget::image::Handle {
    let [gr, gg, gb] = rgb;
    let w = ORBS_W as usize;
    let h = ORBS_H as usize;
    // (cx, cy, radius, intensity) — subtle composition echoing the reference glassmorphism spheres
    let orbs: [(f32, f32, f32, f32); 6] = [
        (0.08, 0.08, 0.22, 0.42),
        (0.67, 0.20, 0.20, 0.56),
        (0.14, 0.52, 0.13, 0.46),
        (0.92, 0.44, 0.12, 0.44),
        (0.56, 0.72, 0.10, 0.30),
        (0.84, 0.86, 0.15, 0.24),
    ];
    let mut px = vec![0u8; w * h * 4];
    let aspect = w as f32 / h as f32;
    for y in 0..h {
        let ny = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let nx = (x as f32 + 0.5) / w as f32;
            let mut acc_a = 0.0f32;
            for &(cx, cy, rad, inten) in &orbs {
                let dx = (nx - cx) * aspect;
                let dy = ny - cy;
                let dist = (dx * dx + dy * dy).sqrt();
                let u = dist / rad;
                if u < 1.0 {
                    // Subtle glassy rim concentrated near u ~ 0.90..0.99, brighter on top-right & bottom-left diagonal
                    let ang_x = if dist > 1e-4 { dx / dist } else { 0.0 };
                    let ang_y = if dist > 1e-4 { dy / dist } else { 0.0 };
                    let diag = (ang_x * 0.7071 - ang_y * 0.7071).abs(); // peaks at top-right & bottom-left
                    let rim = ((u - 0.58).max(0.0) / 0.42).powi(3) * (1.0 - ((u - 0.94).max(0.0) / 0.06).min(1.0).powi(2));
                    let body = (1.0 - u * u).max(0.0) * 0.06;
                    let a = (rim * (0.28 + 0.72 * diag) * 0.34 + body) * inten;
                    acc_a = (acc_a + a).min(0.42);
                }
            }
            if acc_a > 0.002 {
                let idx = (y * w + x) * 4;
                px[idx] = gr;
                px[idx + 1] = gg;
                px[idx + 2] = gb;
                px[idx + 3] = (acc_a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    iced::widget::image::Handle::from_rgba(ORBS_W, ORBS_H, px)
}

const GLOW_SIZE: u32 = 460;
fn build_glow(rgb: [u8; 3]) -> iced::widget::image::Handle {
    let [r, g, b] = rgb;
    let s = GLOW_SIZE as usize;
    let half = GLOW_SIZE as f32 * 0.5;
    let mut px = vec![0u8; s * s * 4];
    for y in 0..s {
        for x in 0..s {
            let dx = (x as f32 + 0.5 - half) / half;
            let dy = (y as f32 + 0.5 - half) / half;
            let r2 = dx * dx + dy * dy;
            if r2 < 1.0 {
                let falloff = (1.0 - r2).powi(3);
                let idx = (y * s + x) * 4;
                px[idx] = r;
                px[idx + 1] = g;
                px[idx + 2] = b;
                px[idx + 3] = (falloff * 90.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    iced::widget::image::Handle::from_rgba(GLOW_SIZE, GLOW_SIZE, px)
}

#[derive(Debug, Clone)]
enum Msg {
    Tab(Tab),
    Home(home::Msg),
    Inst(instances::Msg),
    Servers(servers::Msg),
    TickServers,
    ViewConsole(String),
    Mods(mods::Msg),
    Fps(fps::Msg),
    Set(settings::Msg),
    Engine(Event),
    LaunchDone,
    FileDropped(std::path::PathBuf),
    Tick,
    DismissToast(usize),
    CursorMoved(iced::Point),
    CursorLeft,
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
            server_host: Arc::new(solocraft_core::server::ServerHost::default()),
            fatal: None,
            warning: loc.warning.clone(),
            tab: if std::env::var("SMCRAFT_TAB").as_deref() == Ok("inst") { Tab::Instances } else { Tab::Home },
            home: None,
            inst: None,
            servers: None,
            mods: None,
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
            cursor_pos: None,
            glow_pos: None,
            glow_rgb: theme::accent_rgb(),
            glow_handle: build_glow(theme::accent_rgb()),
            orbs_rgb: theme::glass_glow_rgb(),
            orbs_handle: build_orbs(theme::glass_glow_rgb()),
            logo_handle: iced::widget::image::Handle::from_bytes(LOGO_BYTES),
        };
        match Engine::new(loc.root) {
            Ok(engine) => {
                let s = engine.store.load_settings();
                theme::set_accent(&s.accent);
                theme::set_glass_glow(&s.glass_glow);
                let rgb = theme::accent_rgb();
                app.glow_rgb = rgb;
                app.glow_handle = build_glow(rgb);
                let grgb = theme::glass_glow_rgb();
                app.orbs_rgb = grgb;
                app.orbs_handle = build_orbs(grgb);
                app.lite = s.lite_mode;
                app.inst = Some(instances::State::new(&engine));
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
            Ok("java") => t = Task::batch([t, Task::done(Msg::Tab(Tab::Settings))]),
            Ok("fps") => t = Task::batch([t, Task::done(Msg::Tab(Tab::Fps))]),
            Ok("mods") => t = Task::batch([t, Task::done(Msg::Tab(Tab::Instances)), Task::done(Msg::Inst(instances::Msg::Go(instances::GoTo::Mods)))]),
            Ok("scan") => t = Task::batch([t, Task::done(Msg::Inst(instances::Msg::OpenScan))]),
            Ok("add") => t = Task::batch([t, Task::done(Msg::Inst(instances::Msg::New))]),
            Ok("packs") => t = Task::batch([t, Task::done(Msg::Inst(instances::Msg::New)), Task::done(Msg::Inst(instances::Msg::AddTab(instances::AddTab::Packs)))]),
            Ok("import") => t = Task::batch([t, Task::done(Msg::Inst(instances::Msg::New)), Task::done(Msg::Inst(instances::Msg::AddTab(instances::AddTab::Import)))]),
            _ => {}
        }
        match std::env::var("SMCRAFT_UPD").as_deref() {
            Ok("avail") => app.upd = Upd::Available(solocraft_core::update::UpdateInfo { available: true, current: env!("CARGO_PKG_VERSION").into(), latest: env!("CARGO_PKG_VERSION").into(), ..Default::default() }),
            Ok("install") => app.upd = Upd::Installing(env!("CARGO_PKG_VERSION").into()),
            Ok("ready") => app.upd = Upd::Ready { ver: format!("Updated to v{}! Restart SM Craft to run the new version.", env!("CARGO_PKG_VERSION")), installer: None },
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
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => Some(Msg::CursorMoved(position)),
                iced::Event::Mouse(iced::mouse::Event::CursorLeft) => Some(Msg::CursorLeft),
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) => match key.as_ref() {
                    iced::keyboard::Key::Character("k") if modifiers.command() => Some(Msg::Key(Key::CtrlK)),
                    iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) => Some(Msg::Key(Key::Escape)),
                    _ => None,
                },
                _ => None,
            }),
            if !self.toasts.is_empty() { iced::time::every(std::time::Duration::from_millis(500)).map(|_| Msg::Tick) } else { iced::Subscription::none() },
            if self.tab == Tab::Servers && self.servers.as_ref().is_some_and(|s| s.is_busy_any()) {
                iced::time::every(std::time::Duration::from_millis(2500)).map(|_| Msg::TickServers)
            } else {
                iced::Subscription::none()
            },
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
        if self.lite { 1.0 } else { (self.page_at.elapsed().as_secs_f32() / 0.30).min(1.0) }
    }

    fn glow_moving(&self) -> bool {
        if self.lite {
            return false;
        }
        match (self.cursor_pos, self.glow_pos) {
            (Some(target), Some(cur)) => (target.x - cur.x).hypot(target.y - cur.y) > 0.75,
            (Some(_), None) => true,
            _ => false,
        }
    }

    fn modal_t(&self) -> f32 {
        if self.lite { 1.0 } else { (self.modal_at.elapsed().as_secs_f32() / 0.20).min(1.0) }
    }

    /// Frames are only driven while something is moving, so an idle launcher costs nothing.
    fn animating(&self) -> bool {
        self.closing_at.is_some()
            || (!self.lite
                && (self.boot_t() < 1.0
                    || self.page_t() < 1.0
                    || self.glow_moving()
                    || self.launching_active()
                    || (self.mods.is_some() && self.modal_t() < 1.0)
                    || matches!(self.upd, Upd::Installing(_))))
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

    fn ensure_servers(&mut self, preselect: Option<String>) -> Task<Msg> {
        let Some(e) = self.engine.clone() else { return Task::none() };
        match &mut self.servers {
            Some(s) => s.refresh(&e).map(Msg::Servers),
            None => {
                let (s, t) = servers::State::new(&e, self.server_host.clone(), preselect.as_deref());
                self.servers = Some(s);
                t.map(Msg::Servers)
            }
        }
    }

    fn any_server_running(&self) -> bool {
        if let Some(s) = &self.servers {
            return s.is_busy_any();
        }
        let Some(e) = &self.engine else { return false };
        solocraft_core::server::list_servers(e.paths(), &e.store, &self.server_host)
            .map(|list| list.iter().any(|s| s.running || self.server_host.is_busy(&s.id)))
            .unwrap_or(false)
    }

    fn ensure_home(&mut self) -> Task<Msg> {
        match (&self.engine, &mut self.home) {
            (Some(e), Some(h)) => {
                h.reload_local_task(e).map(Msg::Home)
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
        if let Some(n) = self.servers.as_mut().and_then(|p| p.take_note()) {
            notes.push(n);
        }
        if let Some(n) = self.mods.as_mut().and_then(|p| p.take_note()) {
            notes.push(n);
        }
        if let Some(n) = self.fps.as_mut().and_then(|p| p.take_note()) {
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
                if t == Tab::Settings {
                    let first = self.set.is_none();
                    let t0 = self.ensure_settings();
                    if let (Some(s), Some(e)) = (&mut self.set, &self.engine) {
                        s.refresh_targets(e);
                    }
                    if !first {
                        if let (Some(s), Some(e)) = (&mut self.set, self.engine.clone()) {
                            return Task::batch([t0, s.update(&e, settings::Msg::Rescan).map(Msg::Set)]);
                        }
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
                if t == Tab::Servers {
                    let sel = self.inst.as_ref().and_then(|i| i.selected.clone());
                    return self.ensure_servers(sel);
                }
            }
            Msg::Servers(m) => {
                if let (Some(e), Some(s)) = (&self.engine, &mut self.servers) {
                    return s.update(e, m).map(Msg::Servers);
                }
            }
            Msg::TickServers => {
                if let (Some(e), Some(s)) = (&self.engine, &mut self.servers) {
                    s.refresh_status(e);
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
                if let settings::Msg::Accent(hex) = &m {
                    if theme::set_accent(hex) {
                        let rgb = theme::accent_rgb();
                        if rgb != self.glow_rgb {
                            self.glow_rgb = rgb;
                            self.glow_handle = build_glow(rgb);
                        }
                    }
                }
                if let settings::Msg::GlassGlow(hex) = &m {
                    if theme::set_glass_glow(hex) {
                        let grgb = theme::glass_glow_rgb();
                        if grgb != self.orbs_rgb {
                            self.orbs_rgb = grgb;
                            self.orbs_handle = build_orbs(grgb);
                        }
                    }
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
                let t1 = self.launch(id.clone());
                let t2 = self.update(Msg::Tab(Tab::Instances));
                let t3 = self.update(Msg::Inst(instances::Msg::OpenConsole(id)));
                return Task::batch([t1, t2, t3]);
            }
            Msg::ViewConsole(id) => {
                let t1 = self.update(Msg::Tab(Tab::Instances));
                let t2 = self.update(Msg::Inst(instances::Msg::OpenConsole(id)));
                return Task::batch([t1, t2]);
            }
            Msg::FileDropped(p) => {
                if let Some(e) = &self.engine {
                    if self.tab == Tab::Instances {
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
            Msg::Fps(fps::Msg::JavaRuntimes) => return self.update(Msg::Tab(Tab::Settings)),
            Msg::Fps(fps::Msg::Create) => {
                let t1 = self.update(Msg::Tab(Tab::Instances));
                let t2 = self.update(Msg::Inst(instances::Msg::New));
                return Task::batch([t1, t2]);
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
                        self.tab = Tab::Servers;
                        self.page_at = Instant::now();
                        return self.ensure_servers(sel);
                    }
                    instances::GoTo::Mods => return self.open_mods(sel),
                    instances::GoTo::Packs => {
                        let t1 = self.update(Msg::Inst(instances::Msg::New));
                        let t2 = self.update(Msg::Inst(instances::Msg::AddTab(instances::AddTab::Packs)));
                        return Task::batch([t1, t2]);
                    }
                    instances::GoTo::Import => {
                        let t1 = self.update(Msg::Inst(instances::Msg::New));
                        let t2 = self.update(Msg::Inst(instances::Msg::AddTab(instances::AddTab::Import)));
                        return Task::batch([t1, t2]);
                    }
                    instances::GoTo::Scan => return self.update(Msg::Inst(instances::Msg::OpenScan)),
                    instances::GoTo::Worlds | instances::GoTo::Logs => {
                        if let (Some(e), Some(id)) = (&self.engine, sel) {
                            let kind = if go == instances::GoTo::Logs { "logs" } else { "worlds" };
                            if let Err(err) = ops::open_instance_sub(e, &id, kind) {
                                self.toast(false, err);
                            }
                        }
                        return Task::none();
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
            Msg::DismissToast(idx) => {
                if idx < self.toasts.len() {
                    self.toasts.remove(idx);
                }
            }
            Msg::CursorMoved(p) => {
                if !self.lite {
                    self.cursor_pos = Some(p);
                    if self.glow_pos.is_none() {
                        self.glow_pos = Some(p);
                    }
                }
            }
            Msg::CursorLeft => {
                self.cursor_pos = None;
                self.glow_pos = None;
            }
            Msg::Frame => {
                if let (Some(target), Some(cur)) = (self.cursor_pos, self.glow_pos) {
                    let dx = target.x - cur.x;
                    let dy = target.y - cur.y;
                    if dx.hypot(dy) <= 0.75 {
                        self.glow_pos = Some(target);
                    } else {
                        self.glow_pos = Some(iced::Point::new(cur.x + dx * 0.22, cur.y + dy * 0.22));
                    }
                }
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
                        let busy = self.engine.as_ref().is_some_and(|e| !e.running_ids().is_empty()) || self.any_server_running();
                        if auto && !busy {
                            return self.start_update(u.latest);
                        }
                        self.upd = Upd::Available(u);
                    }
                }
            }
            Msg::UpdateNow => {
                if self.engine.as_ref().is_some_and(|e| !e.running_ids().is_empty()) || self.any_server_running() {
                    self.toast(false, "Close running games and servers before updating SM Craft.".into());
                    return Task::none();
                }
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
                if self.engine.as_ref().is_some_and(|e| !e.running_ids().is_empty()) || self.any_server_running() {
                    self.toast(false, "Close running games and servers before restarting to update.".into());
                    return Task::none();
                }
                if let Upd::Ready { installer, .. } = &self.upd {
                    if let Some(p) = installer {
                        if let Err(e) = open::that(p) {
                            self.toast(false, format!("Could not launch installer: {e}"));
                            return Task::none();
                        }
                        std::process::exit(0);
                    } else {
                        let appimage = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from).filter(|p| p.exists()).or_else(|| {
                            dirs::data_local_dir().map(|d| d.join("solocraft-launcher").join("SM-Craft-Launcher.AppImage")).filter(|p| p.exists())
                        });
                        let exe = appimage.or_else(|| std::env::current_exe().ok());
                        let Some(x) = exe else {
                            self.toast(false, "Could not locate launcher executable to restart.".into());
                            return Task::none();
                        };
                        match std::process::Command::new(x).spawn() {
                            Ok(_) => std::process::exit(0),
                            Err(e) => self.toast(false, format!("Could not restart automatically: {e}")),
                        }
                    }
                }
            }
            Msg::OpenPalette => self.palette = Some(String::new()),
            Msg::Key(Key::CtrlK) => self.palette = if self.palette.is_some() { None } else { Some(String::new()) },
            Msg::Key(Key::Escape) => {
                if self.palette.take().is_some() {
                    return Task::none();
                }
                if let Some(m) = &self.mods {
                    if !m.is_busy() {
                        self.mods = None;
                    }
                    return Task::none();
                }
                if let Some(s) = &mut self.servers {
                    if s.has_modal() {
                        s.close_modal();
                        return Task::none();
                    }
                }
                if let Some(i) = &mut self.inst {
                    if i.has_modal() {
                        i.close_modal();
                        return Task::none();
                    }
                }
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
                    Cmd::ScanPc => {
                        let t = self.update(Msg::Tab(Tab::Instances));
                        let n = self.update(Msg::Inst(instances::Msg::OpenScan));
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

        // ---- dock (left rail) with active accent line indicator
        let mut nav = column![].spacing(6).align_x(iced::Center);
        for (t, label, ic) in Tab::ALL {
            let on = self.tab == t;
            let col = if on { Color::WHITE } else { theme::MUTED };
            let bar: Element<Msg> = if on {
                container(Space::new()).width(3).height(24).style(|_| container::Style {
                    background: Some(theme::accent().into()),
                    border: iced::Border { radius: 999.0.into(), ..Default::default() },
                    ..Default::default()
                }).into()
            } else {
                Space::new().width(3).height(24).into()
            };
            let btn = button(column![icons::icon(ic, 20.0, col), text(label).size(11)].spacing(4).align_x(iced::Center).width(Fill))
                .width(62)
                .padding([9, 2])
                .style(theme::dock_btn(on))
                .on_press(Msg::Tab(t));
            nav = nav.push(row![bar, btn].spacing(3).align_y(iced::Center));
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
        let brand = container(
            iced::widget::image(self.logo_handle.clone())
                .width(44)
                .height(44)
                .border_radius(10.0)
                .content_fit(iced::ContentFit::Contain),
        )
        .width(46)
        .height(46)
        .center_x(46)
        .center_y(46);
        let foot = column![
            button(container(icons::icon("search", 18.0, theme::MUTED)).center_x(Fill)).width(44).padding(10).style(theme::pill_btn).on_press(Msg::OpenPalette),
            button(container(icons::icon("plus", 18.0, theme::on_accent())).center_x(Fill)).width(44).padding(10).style(theme::primary).on_press(Msg::PaletteRun(Cmd::NewInstance)),
            button(container(text(active_letter).size(16)).center_x(Fill)).width(44).padding(9).style(theme::pill_btn).on_press(Msg::Tab(Tab::Settings)),
        ]
        .spacing(8)
        .align_x(iced::Center);
        let rail = container(column![brand, Space::new().height(Fill), nav, Space::new().height(Fill), foot].align_x(iced::Center))
            .padding([12, 8])
            .width(80)
            .height(Fill)
            .style(|_| container::Style {
                background: Some(theme::glass_fill_gradient(0)),
                ..Default::default()
            });

        // ---- top bar (flush, no floating bevel)
        let topbar = container(
            row![
                text("SM CRAFT").size(15).font(iced::Font { weight: iced::font::Weight::Bold, ..iced::Font::DEFAULT }),
                container(text(format!("CLIENT {}", env!("CARGO_PKG_VERSION"))).size(11).color(theme::accent())).padding([3, 9]).style(theme::chip_accent),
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
        .padding([10, 18])
        .width(Fill)
        .style(|_| container::Style {
            background: Some(theme::glass_fill_gradient(0)),
            ..Default::default()
        });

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
            (Tab::Instances, Some(s), Some(e)) => s.view(e, &self.run).map(Msg::Inst),
            (Tab::Servers, _, Some(_)) => match &self.servers {
                Some(s) => s.view(&self.run).map(Msg::Servers),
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
        // page transition: crisp 18px upward glide + smooth opacity reveal over pure black
        let pt = ease(self.page_t());
        let page: Element<Msg> = if pt < 1.0 {
            let veil = container(Space::new()).width(Fill).height(Fill).style(move |_| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, (1.0 - pt) * 0.90))),
                ..Default::default()
            });
            iced::widget::Stack::new()
                .push(container(page).width(Fill).height(Fill).padding(iced::Padding { top: (1.0 - pt) * 18.0, ..Default::default() }))
                .push(veil)
                .into()
        } else {
            page
        };
        body = body.push(page);

        let main = column![
            topbar,
            container(Space::new()).width(Fill).height(1).style(theme::hairline),
            container(body).width(Fill).height(Fill).padding([12, 16]),
        ]
        .width(Fill)
        .height(Fill);
        let bt = ease(self.boot_t());
        let base_layout: Element<Msg> = {
            let shell = row![
                rail,
                container(Space::new()).width(1).height(Fill).style(theme::hairline),
                main,
            ]
            .width(Fill)
            .height(Fill);
            let mut bg_stack = iced::widget::Stack::new().width(Fill).height(Fill);
            if !self.lite {
                let orbs_layer = iced::widget::image(self.orbs_handle.clone())
                    .width(Fill)
                    .height(Fill)
                    .content_fit(iced::ContentFit::Cover);
                bg_stack = bg_stack.push(orbs_layer);
            }
            if let (false, Some(gp)) = (self.lite, self.glow_pos) {
                let half = GLOW_SIZE as f32 * 0.5;
                let left = (gp.x - half).max(0.0);
                let top = (gp.y - half).max(0.0);
                let glow_layer = container(
                    iced::widget::image(self.glow_handle.clone())
                        .width(GLOW_SIZE as f32)
                        .height(GLOW_SIZE as f32),
                )
                .width(Fill)
                .height(Fill)
                .padding(iced::Padding { top, left, right: 0.0, bottom: 0.0 })
                .clip(true);
                bg_stack = bg_stack.push(glow_layer);
            }
            bg_stack.push(shell).into()
        };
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
            for (idx, t) in self.toasts.iter().enumerate() {
                let close_ic: Element<'static, Msg> = icons::icon("x", 11.0, theme::MUTED).into();
                col = col.push(
                    container(
                        row![
                            text(&t.text).size(13).width(Fill),
                            button(close_ic).padding([2, 5]).style(theme::ghost_btn).on_press(Msg::DismissToast(idx)),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .padding([10, 12])
                    .max_width(420)
                    .style(theme::toast(t.ok)),
                );
            }
            layers = layers.push(container(col).width(Fill).height(Fill).padding([54, 20]).align_x(iced::alignment::Horizontal::Right).align_y(iced::alignment::Vertical::Bottom));
        }
        if let Some(q) = &self.palette {
            let all: [(&str, Cmd); 8] = [
                ("Go to Play", Cmd::Go(Tab::Home)),
                ("Go to Instances", Cmd::Go(Tab::Instances)),
                ("Go to Servers", Cmd::Go(Tab::Servers)),
                ("Go to FPS Lab (booster, client, maps, logs)", Cmd::Go(Tab::Fps)),
                ("Go to Settings (includes Java runtimes)", Cmd::Go(Tab::Settings)),
                ("Launch the last played instance", Cmd::PlayRecent),
                ("New instance", Cmd::NewInstance),
                ("Scan this PC for existing installations", Cmd::ScanPc),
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
            let card = container(theme::glass_frame(column![input, list].spacing(10), 14, 14.0)).width(560);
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
                        row![
                            iced::widget::image(self.logo_handle.clone()).width(22).height(22).content_fit(iced::ContentFit::Contain),
                            text("Closing SM Craft…").size(14).font(theme::bold()).color(theme::BONE),
                        ]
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
        let mut killed_any = false;
        if let Some(e) = &self.engine {
            if e.store.load_settings().close_games_on_exit {
                for id in e.running_ids() {
                    if e.kill(&id) {
                        killed_any = true;
                    }
                }
            }
        }
        if (self.lite && !killed_any) || self.closing_at.is_some() {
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
