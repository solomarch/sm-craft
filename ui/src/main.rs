#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! SM Craft, pure-Rust UI. Talks to `solocraft-core` directly (no webview, no Tauri).
mod companion;
mod dialogs;
mod drawer;
mod fps;
mod home;
mod icons;
mod instances;
mod liquid;
mod mods;
mod onboarding;
mod ops;
mod pixscene;
mod servers;
mod settings;
mod skin;
mod theme;

use iced::futures::channel::mpsc;
use iced::widget::{button, column, container, row, text, Space};
use iced::{Color, Element, Fill, Task, Theme};
use smcraft_core::events::EventSink;
use smcraft_core::models::{GameState, LogLine, Progress};
use smcraft_core::{storage, Engine};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

/// Launcher self-update state, shown as a banner above every page.
#[derive(Debug, Clone)]
enum Upd {
    None,
    Available(smcraft_core::update::UpdateInfo),
    Installing(String),
    Ready { ver: String, installer: Option<std::path::PathBuf> },
    Failed(String),
}

/// Ease-out cubic, 0..1.
fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn write_trace(line: &str) {
    use std::io::Write;
    let p = storage::resolve().root.join("launcher-ui-trace.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = writeln!(f, "[{ts}] {line}");
    }
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn seh_crash_filter(info: *const std::ffi::c_void) -> i32 {
    if !info.is_null() {
        #[repr(C)]
        struct ExceptionPointers {
            record: *const ExceptionRecord,
            _context: *const std::ffi::c_void,
        }
        #[repr(C)]
        struct ExceptionRecord {
            code: u32,
            flags: u32,
            _next: *const std::ffi::c_void,
            addr: *const std::ffi::c_void,
        }
        let ptrs = &*(info as *const ExceptionPointers);
        if !ptrs.record.is_null() {
            let rec = &*ptrs.record;
            write_trace(&format!("NATIVE_SEH_CRASH code=0x{:08X} flags=0x{:X} addr={:?}", rec.code, rec.flags, rec.addr));
        }
    }
    0 // EXCEPTION_CONTINUE_SEARCH
}

#[cfg(target_os = "windows")]
fn install_seh_crash_hook() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetUnhandledExceptionFilter(
            handler: Option<unsafe extern "system" fn(*const std::ffi::c_void) -> i32>,
        ) -> *const std::ffi::c_void;
    }
    unsafe {
        let _ = SetUnhandledExceptionFilter(Some(seh_crash_filter));
    }
}

fn main() -> iced::Result {
    #[cfg(target_os = "windows")]
    install_seh_crash_hook();
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let loc = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_default();
        let bt = std::backtrace::Backtrace::force_capture();
        write_trace(&format!("PANIC at {loc}: {info}\n{bt}"));
        prev_hook(info);
    }));
    if std::env::args().any(|a| a == "--uninstall-client") {
        let loc = storage::resolve();
        smcraft_core::clientmod::remove_all_client_files(&smcraft_core::paths::Paths::new(loc.root.clone()));
        let def = storage::default_root();
        if def != loc.root {
            smcraft_core::clientmod::remove_all_client_files(&smcraft_core::paths::Paths::new(def));
        }
        return Ok(());
    }
    let window = iced::window::Settings {
        size: iced::Size::new(1440.0, 900.0),
        icon: load_window_icon(),
        exit_on_close_request: false,
        ..Default::default()
    };
    #[cfg(target_os = "windows")]
    if std::env::var_os("WGPU_POWER_PREF").is_none() {
        unsafe { std::env::set_var("WGPU_POWER_PREF", "low"); }
    }
    #[cfg(target_os = "windows")]
    {
        #[link(name = "shell32")]
        extern "system" {
            fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
        }
        let app_id: Vec<u16> = "SMCraft.Launcher.1.8.16\0".encode_utf16().collect();
        unsafe {
            let _ = SetCurrentProcessExplicitAppUserModelID(app_id.as_ptr());
        }
    }
    #[cfg(target_os = "windows")]
    spawn_win32_taskbar_icon_fix();
    let res = iced::application(App::boot, App::update, App::view)
        .title("SM Craft")
        .scale_factor(|_: &App| 1.15)
        .subscription(App::subscription)
        .theme(|_: &App| -> Theme { theme::penumbra() })
        .window(window)
        .run();
    write_trace(&format!("iced::application returned: {res:?}"));
    res
}

/// Work around iced_winit 0.14 leaving winit's `taskbar_icon` as `None`, which calls
/// `unset_for_window(hwnd, IconType::Big)` and clears the Windows taskbar / Alt-Tab icon.
#[cfg(target_os = "windows")]
fn spawn_win32_taskbar_icon_fix() {
    use std::ffi::c_void;
    const WM_SETICON: u32 = 0x0080;
    const ICON_SMALL: usize = 0;
    const ICON_BIG: usize = 1;
    const GCLP_HICON: i32 = -14;
    const GCLP_HICONSM: i32 = -34;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcessId() -> u32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(cb: extern "system" fn(*mut c_void, isize) -> i32, lparam: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
        fn SendMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn SetClassLongPtrW(hwnd: *mut c_void, index: i32, new_long: isize) -> isize;
        fn CreateIconFromResourceEx(
            presbits: *const u8,
            dw_res_size: u32,
            f_icon: i32,
            dw_ver: u32,
            cx_desired: i32,
            cy_desired: i32,
            flags: u32,
        ) -> *mut c_void;
    }

    unsafe fn hicon_from_png(size: i32) -> *mut c_void {
        CreateIconFromResourceEx(
            LOGO_BYTES.as_ptr(),
            LOGO_BYTES.len() as u32,
            1,
            0x0003_0000,
            size,
            size,
            0,
        )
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
        let big = hicon_from_png(64);
        let small = hicon_from_png(32);
        write_trace(&format!("taskbar icon handles: big_ok={} small_ok={}", !big.is_null(), !small.is_null()));
        if big.is_null() && small.is_null() {
            return;
        }
        let pid = GetCurrentProcessId();
        for attempt in 0..100 {
            let mut ctx = Ctx { pid, big, small, applied: false };
            EnumWindows(cb, &mut ctx as *mut Ctx as isize);
            if ctx.applied && attempt >= 40 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
}

static LOGO_BYTES: &[u8] = include_bytes!("../assets/logo.png");

fn load_window_icon() -> Option<iced::window::Icon> {
    let img = image::load_from_memory(LOGO_BYTES).ok()?;
    let small = image::imageops::resize(&img.to_rgba8(), 48, 48, image::imageops::FilterType::Lanczos3);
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

    fn index(self) -> usize {
        match self {
            Tab::Home => 0,
            Tab::Fps => 1,
            Tab::Instances => 2,
            Tab::Servers => 3,
            Tab::Settings => 4,
        }
    }
}

struct Toast {
    ok: bool,
    text: String,
    ttl: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Go(Tab),
    JumpInstance(String),
    ApplyPreset(String),
    SetPerfMode(String),
    PlayRecent,
    NewInstance,
    ScanPc,
}

struct App {
    engine: Option<Arc<Engine>>,
    server_host: Arc<smcraft_core::server::ServerHost>,
    fatal: Option<String>,
    warning: Option<String>,
    tab: Tab,
    home: Option<home::State>,
    inst: Option<instances::State>,
    servers: Option<servers::State>,
    mods: Option<mods::State>,
    mods_open: bool,
    onboarding: Option<onboarding::State>,
    fps: Option<fps::State>,
    set: Option<settings::State>,
    drawer: Option<drawer::State>,
    run: Run,
    toasts: Vec<Toast>,
    palette: Option<String>,
    last_state: HashMap<String, String>,
    upd: Upd,
    page_at: Instant,
    modal_at: Instant,
    boot_at: Instant,
    boot_skipped: bool,
    closing_at: Option<Instant>,
    launch_anim: Option<(String, Instant)>,
    launch_target: Option<String>,
    launch_overlay_hidden: bool,
    pending_quick_play: Option<(String, smcraft_core::launch::QuickPlay)>,
    t0: Instant,
    lite: bool,
    launch_animations: bool,
    perf_mode: String,
    dock_spring: liquid::DockSpring,
    telemetry: liquid::Telemetry,
    companion: companion::CompanionState,
    notch_started: HashMap<String, Instant>,
    last_cursor: Option<iced::Point>,
    cursor_pos: Option<iced::Point>,
    glow_pos: Option<iced::Point>,
    logo_handle: iced::widget::image::Handle,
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
    Onboarding(onboarding::Msg),
    Fps(fps::Msg),
    Set(settings::Msg),
    Drawer(drawer::Msg),
    Engine(Event),
    LaunchDone,
    FileDropped(std::path::PathBuf),
    Tick,
    StartupSyncDone,
    StartupSyncLoaded(
        String,
        Vec<smcraft_core::packs::PackItem>,
        Vec<smcraft_core::packs::PackItem>,
        Vec<smcraft_core::modrinth::LocalModFile>,
    ),
    DismissToast(usize),
    CursorMoved(iced::Point),
    CursorLeft,
    LeftPressed,
    LeftReleased,
    SkipBoot,
    HideLaunchOverlay,
    CancelLaunch(String),
    Frame,
    UpdChecked(ops::Res<smcraft_core::update::UpdateInfo>),
    UpdateNow,
    UpdDone(ops::Res<smcraft_core::update::UpdateInstallResult>),
    UpdRestart,
    UpdLater,
    Key(Key),
    Palette(String),
    PaletteRun(Cmd),
    #[allow(dead_code)]
    OpenPalette,
    CloseReq,
    ForceExit,
}

#[derive(Debug, Clone, Copy)]
pub enum Key {
    CtrlK,
    Escape,
    ArrowLeft,
    ArrowRight,
    Flip,
}

impl App {
    fn boot() -> (Self, Task<Msg>) {
        let loc = storage::resolve();
        let initial_tab = if std::env::var("SMCRAFT_TAB").as_deref() == Ok("inst") { Tab::Instances } else { Tab::Home };
        let mut app = App {
            engine: None,
            server_host: Arc::new(smcraft_core::server::ServerHost::default()),
            fatal: None,
            warning: loc.warning.clone(),
            tab: initial_tab,
            home: None,
            inst: None,
            servers: None,
            mods: None,
            mods_open: false,
            onboarding: None,
            fps: None,
            set: None,
            drawer: None,
            run: Run::default(),
            toasts: vec![],
            palette: None,
            last_state: HashMap::new(),
            upd: Upd::None,
            page_at: Instant::now(),
            modal_at: Instant::now(),
            boot_at: Instant::now(),
            boot_skipped: std::env::var_os("SMCRAFT_SKIP_INTRO").is_some(),
            closing_at: None,
            launch_anim: None,
            launch_target: None,
            launch_overlay_hidden: false,
            pending_quick_play: None,
            t0: Instant::now(),
            lite: false,
            launch_animations: true,
            perf_mode: "Eco Smart".into(),
            dock_spring: liquid::DockSpring::new(initial_tab.index()),
            telemetry: liquid::Telemetry::new(),
            companion: companion::CompanionState::new(),
            notch_started: HashMap::new(),
            last_cursor: None,
            cursor_pos: None,
            glow_pos: None,
            logo_handle: iced::widget::image::Handle::from_bytes(LOGO_BYTES),
        };
        let mut drawer_init = Task::none();
        let mut startup_sync = Task::none();
        match Engine::new(loc.root) {
            Ok(engine) => {
                let mut s = engine.store.load_settings();
                s.clamp_optics();
                theme::apply_settings(&s);
                app.lite = s.lite_mode;
                app.launch_animations = s.launch_animations;
                app.perf_mode = s.perf_mode.clone();
                if !s.onboarding_done && engine.store.list_instances().is_empty() {
                    let (ob, _) = onboarding::State::open(&engine);
                    app.onboarding = Some(ob);
                }
                let sync_engine = engine.clone();
                startup_sync = Task::perform(
                    tokio::task::spawn_blocking(move || {
                        for inst in sync_engine.store.list_instances() {
                            let _ = smcraft_core::packs::ensure_bundled_packs(sync_engine.paths(), &inst.id);
                            if smcraft_core::clientmod::is_installed(sync_engine.paths(), &inst.id) {
                                let _ = smcraft_core::clientmod::refresh(sync_engine.paths(), &inst);
                            }
                        }
                    }),
                    |_| Msg::StartupSyncDone,
                );
                let inst_state = instances::State::new(&engine);
                let sel_id = inst_state.selected.clone();
                app.inst = Some(inst_state);
                let (d_st, d_t) = drawer::State::new(&engine, sel_id.as_deref());
                app.drawer = Some(d_st);
                drawer_init = d_t.map(Msg::Drawer);
                app.engine = Some(engine);
            }
            Err(e) => app.fatal = Some(format!("{e:#}")),
        }
        let mut t = Task::batch([app.ensure_home(), drawer_init, startup_sync]);
        if app.engine.is_some() && std::env::var_os("SMCRAFT_NO_UPDATE").is_none() {
            t = Task::batch([t, Task::perform(async { smcraft_core::update::check(env!("CARGO_PKG_VERSION")).await.map_err(ops::err) }, Msg::UpdChecked)]);
        }
        // dev-only: open a pop-up at start for screenshots
        if let Some(dev_open) = std::env::var("SMCRAFT_OPEN").ok() {
            app.boot_skipped = true;
            match dev_open.as_str() {
                "settings" => t = Task::batch([t, Task::done(Msg::Tab(Tab::Settings))]),
                "java" => t = Task::batch([t, Task::done(Msg::Tab(Tab::Settings))]),
                "fps" => t = Task::batch([t, Task::done(Msg::Tab(Tab::Fps))]),
                "drawer" => t = Task::batch([t, Task::done(Msg::Drawer(drawer::Msg::Toggle))]),
                "mods" => t = Task::batch([t, Task::done(Msg::Tab(Tab::Instances)), Task::done(Msg::Inst(instances::Msg::Go(instances::GoTo::Mods)))]),
                "scan" => t = Task::batch([t, Task::done(Msg::Inst(instances::Msg::OpenScan))]),
                "add" => t = Task::batch([t, Task::done(Msg::Inst(instances::Msg::New))]),
                "packs" => t = Task::batch([t, Task::done(Msg::Tab(Tab::Instances)), Task::done(Msg::Inst(instances::Msg::New)), Task::done(Msg::Inst(instances::Msg::AddTab(instances::AddTab::Packs)))]),
                "import" => t = Task::batch([t, Task::done(Msg::Inst(instances::Msg::New)), Task::done(Msg::Inst(instances::Msg::AddTab(instances::AddTab::Import)))]),
                _ => {}
            }
        }
        match std::env::var("SMCRAFT_UPD").as_deref() {
            Ok("avail") => app.upd = Upd::Available(smcraft_core::update::UpdateInfo { available: true, current: env!("CARGO_PKG_VERSION").into(), latest: env!("CARGO_PKG_VERSION").into(), ..Default::default() }),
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
            iced::event::listen_with(|ev, status, _| match ev {
                iced::Event::Window(iced::window::Event::FileDropped(p)) => Some(Msg::FileDropped(p)),
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => Some(Msg::CursorMoved(position)),
                iced::Event::Mouse(iced::mouse::Event::CursorLeft) => Some(Msg::CursorLeft),
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) => Some(Msg::LeftPressed),
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => Some(Msg::LeftReleased),
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) => match key.as_ref() {
                    iced::keyboard::Key::Character("k") if modifiers.command() => Some(Msg::Key(Key::CtrlK)),
                    iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) => Some(Msg::Key(Key::Escape)),
                    iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowLeft) if status == iced::event::Status::Ignored => Some(Msg::Key(Key::ArrowLeft)),
                    iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowRight) if status == iced::event::Status::Ignored => Some(Msg::Key(Key::ArrowRight)),
                    iced::keyboard::Key::Character("f" | "F") if status == iced::event::Status::Ignored && !modifiers.command() && !modifiers.alt() => Some(Msg::Key(Key::Flip)),
                    _ => None,
                },
                _ => None,
            }),
            if !self.toasts.is_empty() || !self.running_notch_ids().is_empty() || matches!(self.tab, Tab::Settings | Tab::Fps) {
                iced::time::every(std::time::Duration::from_millis(500)).map(|_| Msg::Tick)
            } else {
                iced::Subscription::none()
            },
            if self.tab == Tab::Servers && self.servers.as_ref().is_some_and(|s| s.is_busy_any()) {
                iced::time::every(std::time::Duration::from_millis(2500)).map(|_| Msg::TickServers)
            } else {
                iced::Subscription::none()
            },
            if self.animating() { iced::window::frames().map(|_| Msg::Frame) } else { iced::Subscription::none() },
        ])
    }

    fn is_low_spec(&self) -> bool {
        self.lite || self.perf_mode == "Low Spec"
    }

    fn boot_t(&self) -> f32 {
        if self.boot_skipped || !self.launch_animations || self.is_low_spec() {
            1.0
        } else {
            (self.boot_at.elapsed().as_secs_f32() / 4.8).min(1.0)
        }
    }

    fn close_t(&self) -> f32 {
        match self.closing_at {
            None => 0.0,
            Some(at) => {
                if !self.launch_animations || self.is_low_spec() {
                    1.0
                } else {
                    (at.elapsed().as_secs_f32() / 2.2).min(1.0)
                }
            }
        }
    }

    fn launching_active(&self) -> bool {
        let busy_run = self.run.states.values().any(|s| matches!(s.state.as_str(), "preparing" | "downloading" | "launching"));
        let recent_started = self.launch_anim.as_ref().is_some_and(|(_, at)| at.elapsed().as_secs_f32() < 2.2);
        busy_run || recent_started
    }

    fn page_t(&self) -> f32 {
        if self.is_low_spec() { 1.0 } else { (self.page_at.elapsed().as_secs_f32() / 0.30).min(1.0) }
    }

    fn glow_moving(&self) -> bool {
        if self.is_low_spec() {
            return false;
        }
        match (self.cursor_pos, self.glow_pos) {
            (Some(target), Some(cur)) => (target.x - cur.x).hypot(target.y - cur.y) > 0.75,
            (Some(_), None) => true,
            _ => false,
        }
    }

    fn modal_t(&self) -> f32 {
        if self.is_low_spec() { 1.0 } else { (self.modal_at.elapsed().as_secs_f32() / 0.20).min(1.0) }
    }

    /// Frames run continuously on Ultra 60Hz when no game is running, or for active transitions/live companion.
    fn animating(&self) -> bool {
        let game_running = !self.running_notch_ids().is_empty();
        self.closing_at.is_some()
            || (!self.is_low_spec()
                && ((!game_running && self.perf_mode == "Ultra 60Hz")
                    || (!game_running && matches!(self.tab, Tab::Home | Tab::Settings) && self.palette.is_none() && !self.mods_open)
                    || (!game_running && self.companion.live)
                    || self.boot_t() < 1.0
                    || self.page_t() < 1.0
                    || self.drawer.as_ref().is_some_and(|d| d.animating())
                    || self.glow_moving()
                    || self.dock_spring.moving()
                    || self.launching_active()
                    || (self.mods_open && self.modal_t() < 1.0)
                    || matches!(self.upd, Upd::Installing(_))))
    }

    fn start_update(&mut self, ver: String) -> Task<Msg> {
        let Some(e) = self.engine.clone() else { return Task::none() };
        self.upd = Upd::Installing(ver);
        let paths = e.paths().clone();
        Task::perform(async move { smcraft_core::update::apply_update(&paths, env!("CARGO_PKG_VERSION")).await.map_err(ops::err) }, Msg::UpdDone)
    }

    /// The Mods window of one instance, shown over whatever page is open.
    fn open_mods(&mut self, id: Option<String>) -> Task<Msg> {
        let Some(e) = self.engine.clone() else { return Task::none() };
        let id = id.or_else(|| self.inst.as_ref().and_then(|i| i.selected.clone()));
        let Some(id) = id else {
            self.toast(false, "Create an instance first".into());
            return Task::none();
        };
        if let Some(m) = &self.mods {
            if m.is_busy() {
                if m.id == id {
                    self.mods_open = true;
                    self.modal_at = Instant::now();
                } else {
                    self.toast(false, format!("Wait for {}'s mod task to finish first", m.name));
                }
                return Task::none();
            }
        }
        match mods::State::new(&e, &id) {
            Some((s, t)) => {
                self.mods = Some(s);
                self.mods_open = true;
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
        smcraft_core::server::list_servers(e.paths(), &e.store, &self.server_host)
            .map(|list| list.iter().any(|s| s.running || self.server_host.is_busy(&s.id)))
            .unwrap_or(false)
    }

    fn ensure_home(&mut self) -> Task<Msg> {
        match (&self.engine, &mut self.home) {
            (Some(e), Some(h)) => {
                h.reload_local_task(e, &mut self.companion).map(Msg::Home)
            }
            (Some(e), None) => {
                let (h, t) = home::State::new(e, &mut self.companion, self.logo_handle.clone());
                self.home = Some(h);
                t.map(Msg::Home)
            }
            _ => Task::none(),
        }
    }

    fn launch(&mut self, id: String) -> Task<Msg> {
        self.launch_with_quick_play(id, None)
    }

    fn launch_with_quick_play(&mut self, id: String, qp: Option<smcraft_core::launch::QuickPlay>) -> Task<Msg> {
        if self.inst.as_ref().is_some_and(|i| i.is_editing_busy(&id)) {
            self.toast(false, "Wait for the active instance edit to finish before launching".into());
            return Task::none();
        }
        if let Some(mods) = self.mods.as_ref().filter(|mods| mods.is_busy() && mods.id == id) {
            self.toast(false, format!("Wait for {}'s active Mods task to finish before launching", mods.name));
            return Task::none();
        }
        let Some(engine) = self.engine.clone() else { return Task::none() };
        if engine.is_running(&id) {
            if let Some(target_qp) = qp {
                self.pending_quick_play = Some((id.clone(), target_qp));
                let _ = engine.kill(&id);
                self.toast(true, "Stopping current session to direct-join…".into());
            } else {
                self.toast(false, "That instance is already running.".into());
            }
            return Task::none();
        }
        let name = engine.store.get_instance(&id).map(|i| i.name).unwrap_or_else(|_| "Minecraft".into());
        self.launch_target = qp.as_ref().map(|q| match q {
            smcraft_core::launch::QuickPlay::Singleplayer(w) => format!("Entering World · {w}"),
            smcraft_core::launch::QuickPlay::Multiplayer(ip) => format!("Joining Server · {ip}"),
        });
        self.launch_overlay_hidden = false;
        self.launch_anim = Some((name, Instant::now()));
        self.notch_started.entry(id.clone()).or_insert_with(Instant::now);
        self.companion.trigger_cheer(2.8);
        self.run.logs.remove(&id);
        self.run.progress = None;
        let (tx, rx) = mpsc::unbounded();
        let sink: Arc<dyn EventSink> = Arc::new(Sink(tx));
        let go = Task::perform(async move { engine.launch_with_quick_play(&id, qp, sink).await }, |_| Msg::LaunchDone);
        Task::batch([go, Task::run(rx, Msg::Engine)])
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let t = self.update_inner(msg);
        self.collect_notes();
        if !self.mods_open && self.mods.as_ref().is_some_and(|m| !m.is_busy()) {
            self.mods = None;
        }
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
        if let Some(n) = self.drawer.as_mut().and_then(|d| d.take_note()) {
            notes.push(n);
        }
        if let Some(msg) = self.companion.status_toast.take() {
            self.toast(true, msg);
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
                self.dock_spring.set_target(t.index(), self.is_low_spec());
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
            Msg::Set(settings::Msg::OpenSetupWizard) => {
                if let Some(e) = &self.engine {
                    let (ob, t) = onboarding::State::open(e);
                    self.onboarding = Some(ob);
                    return t.map(Msg::Onboarding);
                }
            }
            Msg::Onboarding(m) => {
                if let (Some(e), Some(ob)) = (&self.engine, &mut self.onboarding) {
                    let (t, out) = ob.update(e, m);
                    if let onboarding::Out::Done(msg) = out {
                        self.onboarding = None;
                        let mut s = e.store.load_settings();
                        s.clamp_optics();
                        theme::apply_settings(&s);
                        self.launch_animations = s.launch_animations;
                        self.perf_mode = s.perf_mode;
                        self.inst = Some(instances::State::new(e));
                        if let Some(h) = &mut self.home {
                            h.reload_local(e, &mut self.companion);
                        }
                        if let Some(txt) = msg {
                            self.toast(true, txt);
                        }
                    }
                    return t.map(Msg::Onboarding);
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
                let go = Task::perform(async move { smcraft_core::java::install_temurin(&paths, major, sink, "java").await.map_err(ops::err) }, |r| Msg::Set(settings::Msg::JavaInstalled(r)));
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
                    if *v {
                        self.perf_mode = "Low Spec".into();
                    } else if self.perf_mode == "Low Spec" {
                        self.perf_mode = "Eco Smart".into();
                    }
                }
                if let settings::Msg::LaunchAnimations(v) = &m {
                    self.launch_animations = *v;
                }
                if let settings::Msg::OptimizeDone(_, Ok(out)) = &m {
                    self.lite = out.lite_mode;
                    if out.lite_mode {
                        self.perf_mode = "Low Spec".into();
                    }
                    if let (Some(e), Some(i)) = (&self.engine, &mut self.inst) {
                        i.list = e.store.list_instances();
                    }
                }
                if let (Some(e), Some(s)) = (&self.engine, &mut self.set) {
                    return s.update(e, m).map(Msg::Set);
                }
            }
            Msg::Drawer(m) => {
                if let (Some(e), Some(d)) = (&self.engine, &mut self.drawer) {
                    let (t, out) = d.update(e, m);
                    let extra = match out {
                        drawer::Out::None => Task::none(),
                        drawer::Out::LaunchQuickPlay(id, qp) => self.launch_with_quick_play(id, Some(qp)),
                        drawer::Out::OpenConsole(id) => self.update_inner(Msg::ViewConsole(id)),
                        drawer::Out::OpenMods(id) => self.open_mods(Some(id)),
                        drawer::Out::StopInst(id) => {
                            e.kill(&id);
                            Task::none()
                        }
                    };
                    return Task::batch([t.map(Msg::Drawer), extra]);
                }
            }
            Msg::Home(home::Msg::Play(id)) => {
                if let Some(i) = &mut self.inst {
                    i.selected = Some(id.clone());
                }
                return self.launch(id);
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
                let sel = self.fps.as_ref().and_then(|f| f.selected());
                if let Some(mods) = self.mods.as_ref().filter(|mods| mods.is_busy() && Some(mods.id.as_str()) == sel) {
                    self.toast(false, format!("Wait for {}'s active Mods task to finish before applying FPS Lab", mods.name));
                    return Task::none();
                }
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
                if matches!(m, fps::Msg::Undo | fps::Msg::MinMb(_) | fps::Msg::MaxMb(_) | fps::Msg::MinGb(_) | fps::Msg::MaxGb(_)) {
                    let sel = self.fps.as_ref().and_then(|f| f.selected());
                    if let Some(mods) = self.mods.as_ref().filter(|mods| mods.is_busy() && Some(mods.id.as_str()) == sel) {
                        self.toast(false, format!("Wait for {}'s active Mods task to finish before changing FPS Lab", mods.name));
                        return Task::none();
                    }
                }
                if let (Some(e), Some(f)) = (&self.engine, &mut self.fps) {
                    return f.update(e, m).map(Msg::Fps);
                }
            }
            Msg::Mods(mods::Msg::Close) => {
                self.mods_open = false;
            }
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
                    home::Nav::EditSelected => {
                        let sel = self.home.as_ref().and_then(|h| h.selected_id().map(str::to_string));
                        let t1 = self.update(Msg::Tab(Tab::Instances));
                        let t2 = if let Some(id) = sel {
                            let s = self.update(Msg::Inst(instances::Msg::Select(id)));
                            let e = self.update(Msg::Inst(instances::Msg::Edit));
                            Task::batch([s, e])
                        } else {
                            Task::none()
                        };
                        Task::batch([t1, t2])
                    }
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
            Msg::Home(home::Msg::OpenConsole(id)) => return self.update(Msg::ViewConsole(id)),
            Msg::Home(m) => {
                if let (Some(e), Some(h)) = (&self.engine, &mut self.home) {
                    let t = h.update(e, &mut self.companion, m).map(Msg::Home);
                    if let (Some(d), Some(sel)) = (&mut self.drawer, h.selected_id()) {
                        d.set_selected_instance(e, Some(sel));
                    }
                    return t;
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
                let target_id = match m {
                    instances::Msg::ConfirmDelete => self.inst.as_ref().and_then(|i| i.selected.as_deref()),
                    instances::Msg::Save => self.inst.as_ref().and_then(|i| i.editing_instance_id()),
                    _ => None,
                };
                if let Some(tid) = target_id {
                    if let Some(mods) = self.mods.as_ref().filter(|mods| mods.is_busy() && mods.id == tid) {
                        let act = if matches!(m, instances::Msg::ConfirmDelete) { "deleting" } else { "saving edits to" };
                        self.toast(false, format!("Wait for {}'s active Mods task to finish before {act} it", mods.name));
                        return Task::none();
                    }
                }
                if let (Some(e), Some(s)) = (&self.engine, &mut self.inst) {
                    return s.update(e, m).map(Msg::Inst);
                }
            }
            Msg::LaunchDone => {
                if let (Some(e), Some(s)) = (&self.engine, &mut self.inst) {
                    s.refresh(e); // last played / play time
                }
                if let (Some(e), Some(h)) = (&self.engine, &mut self.home) {
                    h.reload_local(e, &mut self.companion);
                }
                if let (Some(e), Some(d)) = (&self.engine, &mut self.drawer) {
                    d.reload_sync(e, None);
                }
            }
            Msg::Engine(ev) => match ev {
                Event::Progress(p) => self.run.progress = Some(p),
                Event::State(st) => {
                    let name = self.engine.as_ref().and_then(|e| e.store.get_instance(&st.instance_id).ok()).map(|i| i.name).unwrap_or_default();
                    let prev = self.last_state.insert(st.instance_id.clone(), st.state.clone());
                    let mut follow_up = Task::none();
                    if prev.as_deref() != Some(st.state.as_str()) {
                        match st.state.as_str() {
                            "preparing" | "downloading" | "launching" | "running" => {
                                self.notch_started.entry(st.instance_id.clone()).or_insert_with(Instant::now);
                            }
                            _ => {}
                        }
                        match st.state.as_str() {
                            "running" => {
                                write_trace(&format!("instance {} entered running", st.instance_id));
                                self.launch_anim = Some((name.clone(), Instant::now()));
                                self.toast(true, format!("{name} is running"));
                                let col = self.engine.as_ref().is_some_and(|e| e.store.load_settings().close_on_launch);
                                if col {
                                    write_trace("close_on_launch=true triggered begin_close_launcher_only");
                                    follow_up = self.begin_close_launcher_only();
                                } else {
                                    // Minimize the wgpu window while Minecraft runs so the launcher uses ~0% GPU.
                                    follow_up = iced::window::oldest().and_then(|id| iced::window::minimize(id, true));
                                }
                            }
                            "stopped" | "crashed" | "error" => {
                                self.launch_anim = None;
                                self.launch_target = None;
                                self.launch_overlay_hidden = false;
                                self.notch_started.remove(&st.instance_id);
                                let mut restarting_qp = false;
                                if st.state == "stopped" {
                                    if let Some((qid, qp)) = self.pending_quick_play.take() {
                                        if qid == st.instance_id {
                                            restarting_qp = true;
                                            follow_up = self.launch_with_quick_play(qid, Some(qp));
                                        }
                                    }
                                } else {
                                    self.pending_quick_play = None;
                                }
                                let any_other_running = self.run.states.iter().any(|(id, s)| id != &st.instance_id && matches!(s.state.as_str(), "preparing" | "downloading" | "launching" | "running"));
                                if !restarting_qp && !any_other_running && self.pending_quick_play.is_none() {
                                    follow_up = Task::batch([follow_up, iced::window::oldest().and_then(|id| iced::window::minimize(id, false))]);
                                }
                            }
                            _ => {}
                        }
                        if matches!(st.state.as_str(), "crashed") {
                            self.toast(false, format!("{name} closed unexpectedly. Open its logs from FPS Lab."));
                        } else if matches!(st.state.as_str(), "error") {
                            self.toast(false, format!("{name} could not start: {}", st.detail));
                        }
                    }
                    self.run.states.insert(st.instance_id.clone(), st);
                    return follow_up;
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
                self.telemetry.record_idle_tick(self.animating());
            }
            Msg::StartupSyncDone => {
                if let (Some(e), Some(d)) = (&self.engine, &self.drawer) {
                    if d.open {
                        if let Some(id) = d.selected_id().map(str::to_string) {
                            let paths = e.paths().clone();
                            return Task::perform(
                                tokio::task::spawn_blocking(move || {
                                    let rp = smcraft_core::packs::list_resourcepacks(&paths, &id);
                                    let sp = smcraft_core::packs::list_shaderpacks(&paths, &id);
                                    let mods = smcraft_core::modrinth::list_mod_files_sync(&paths, &id);
                                    (id, rp, sp, mods)
                                }),
                                |res| match res {
                                    Ok((id, rp, sp, mods)) => Msg::StartupSyncLoaded(id, rp, sp, mods),
                                    Err(_) => Msg::Tick,
                                },
                            );
                        }
                    }
                }
            }
            Msg::StartupSyncLoaded(id, rp, sp, mods) => {
                if let Some(d) = &mut self.drawer {
                    d.apply_pack_mod_snapshot(&id, rp, sp, mods);
                }
            }
            Msg::DismissToast(idx) => {
                if idx < self.toasts.len() {
                    self.toasts.remove(idx);
                }
            }
            Msg::CursorMoved(p) => {
                self.last_cursor = Some(p);
                if self.tab == Tab::Home && self.palette.is_none() && !self.mods_open {
                    self.companion.handle_pointer_moved(p);
                }
                let win = self.companion.layout.borrow().window;
                let eng_ref = self.engine.as_deref();
                if let Some(d) = &mut self.drawer {
                    d.handle_cursor_edge(Some(p), win, eng_ref);
                }
                if !self.is_low_spec() {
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
            Msg::LeftPressed => {
                if self.tab == Tab::Home {
                    if let Some(p) = self.last_cursor {
                        let modal_open = self.palette.is_some() || self.mods_open;
                        self.companion.handle_pointer_pressed(p, modal_open);
                    }
                }
            }
            Msg::LeftReleased => {
                if self.tab == Tab::Home {
                    self.companion.handle_pointer_released();
                }
            }
            Msg::SkipBoot => self.boot_skipped = true,
            Msg::HideLaunchOverlay => self.launch_overlay_hidden = true,
            Msg::CancelLaunch(id) => {
                if let Some(e) = &self.engine {
                    e.kill(&id);
                }
                self.pending_quick_play = None;
                self.launch_anim = None;
                self.launch_target = None;
                self.launch_overlay_hidden = false;
            }
            Msg::Frame => {
                if (self.tab == Tab::Home || self.companion.live) && self.palette.is_none() && !self.mods_open {
                    self.companion.step(self.t0.elapsed().as_secs_f32());
                }
                let low = self.is_low_spec();
                let win = self.companion.layout.borrow().window;
                let eng_ref = self.engine.as_deref();
                if let Some(d) = &mut self.drawer {
                    d.handle_cursor_edge(self.last_cursor, win, eng_ref);
                    d.step_anim(low);
                }
                if let (Some(target), Some(cur)) = (self.cursor_pos, self.glow_pos) {
                    let dx = target.x - cur.x;
                    let dy = target.y - cur.y;
                    if dx.hypot(dy) <= 0.75 {
                        self.glow_pos = Some(target);
                    } else {
                        self.glow_pos = Some(iced::Point::new(cur.x + dx * 0.22, cur.y + dy * 0.22));
                    }
                }
                self.dock_spring.step(self.is_low_spec());
                self.telemetry.record_frame();
                if self.closing_at.is_some() && self.close_t() >= 1.0 {
                    return iced::exit();
                }
            }
            Msg::ForceExit => {
                write_trace("Msg::ForceExit triggered");
                return iced::exit();
            }
            Msg::CloseReq => {
                write_trace("Msg::CloseReq triggered (window close requested)");
                return self.begin_close();
            }
            Msg::UpdChecked(r) => {
                if let Ok(u) = r {
                    if u.available {
                        let auto = self.engine.as_ref().map(|e| e.store.load_settings().auto_update).unwrap_or(false);
                        let busy = self.launching_active() || self.engine.as_ref().is_some_and(|e| !e.running_ids().is_empty()) || self.any_server_running();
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
                    if let Some(u) = res.fallback_url.filter(|u| smcraft_core::update::url_allowed(u)) {
                        let _ = open::that(u);
                    }
                    self.upd = Upd::None;
                    self.toast(true, res.message);
                }
                Err(e) => self.upd = Upd::Failed(e),
            },
            Msg::UpdLater => self.upd = Upd::None,
            Msg::UpdRestart => {
                if self.launching_active() || self.engine.as_ref().is_some_and(|e| !e.running_ids().is_empty()) || self.any_server_running() {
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
            Msg::OpenPalette => {
                self.palette = Some(String::new());
                return iced::widget::operation::focus("palette");
            }
            Msg::Key(Key::CtrlK) => {
                if self.palette.is_some() {
                    self.palette = None;
                } else {
                    self.palette = Some(String::new());
                    return iced::widget::operation::focus("palette");
                }
            }
            Msg::Key(Key::Escape) => {
                if self.palette.take().is_some() {
                    return Task::none();
                }
                if self.mods_open {
                    self.mods_open = false;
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
                if self.drawer.as_ref().is_some_and(|d| d.open) {
                    return self.update_inner(Msg::Drawer(drawer::Msg::Close));
                }
            }
            Msg::Key(Key::ArrowLeft) => {
                if self.tab == Tab::Home && self.palette.is_none() && !self.mods_open {
                    return self.update_inner(Msg::Home(home::Msg::PrevDeck));
                }
            }
            Msg::Key(Key::ArrowRight) => {
                if self.tab == Tab::Home && self.palette.is_none() && !self.mods_open {
                    return self.update_inner(Msg::Home(home::Msg::NextDeck));
                }
            }
            Msg::Key(Key::Flip) => {
                if self.tab == Tab::Home && self.palette.is_none() && !self.mods_open {
                    return self.update_inner(Msg::Home(home::Msg::ToggleFlip));
                }
            }
            Msg::Palette(q) => self.palette = Some(q),
            Msg::PaletteRun(cmd) => {
                self.palette = None;
                match cmd {
                    Cmd::Go(t) => return self.update(Msg::Tab(t)),
                    Cmd::JumpInstance(id) => {
                        if let Some(i) = &mut self.inst {
                            i.selected = Some(id.clone());
                        }
                        let t1 = self.update(Msg::Tab(Tab::Home));
                        let t2 = self.update(Msg::Home(home::Msg::SelectCard(id)));
                        return Task::batch([t1, t2]);
                    }
                    Cmd::ApplyPreset(name) => {
                        let p = theme::optical_preset(&name);
                        if let Some(e) = &self.engine {
                            let mut s = e.store.load_settings();
                            s.optical_preset = p.name.to_string();
                            s.accent = p.accent.to_string();
                            s.glass_glow = p.glass_glow.to_string();
                            s.ior = p.ior;
                            s.glass_thickness = p.glass_thickness;
                            s.dispersion = p.dispersion;
                            s.corner_tension = p.corner_tension;
                            s.clamp_optics();
                            theme::apply_settings(&s);
                            let _ = e.store.save_settings(&s);
                            if let Some(set) = &mut self.set {
                                set.sync_optics_from_settings(&s);
                            }
                        } else {
                            theme::set_preset_meta(p.name);
                            theme::set_accent(p.accent);
                            theme::set_glass_glow(p.glass_glow);
                            theme::set_optics(p.ior, p.glass_thickness, p.dispersion, p.corner_tension);
                        }
                        self.toast(true, format!("Optical preset: {}", p.name));
                    }
                    Cmd::SetPerfMode(mode) => {
                        let clean = match mode.as_str() {
                            "Ultra 60Hz" => "Ultra 60Hz",
                            "Low Spec" => "Low Spec",
                            _ => "Eco Smart",
                        }
                        .to_string();
                        self.perf_mode = clean.clone();
                        self.lite = clean == "Low Spec";
                        if let Some(e) = &self.engine {
                            let mut s = e.store.load_settings();
                            s.perf_mode = clean.clone();
                            s.lite_mode = self.lite;
                            let _ = e.store.save_settings(&s);
                            if let Some(set) = &mut self.set {
                                set.sync_optics_from_settings(&s);
                            }
                        }
                        self.toast(true, format!("Render mode: {clean}"));
                    }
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

        // ---- dock (left rail) with spring-physics sliding crystal-lens indicator
        const NAV_H: f32 = 54.0;
        const NAV_GAP: f32 = 6.0;
        let nav_total_h = Tab::ALL.len() as f32 * NAV_H + (Tab::ALL.len().saturating_sub(1)) as f32 * NAV_GAP;
        let mut nav_buttons = column![].spacing(NAV_GAP).align_x(iced::Center);
        for (t, label, ic) in Tab::ALL {
            let on = self.tab == t;
            let col = if on { Color::WHITE } else { theme::MUTED };
            let btn = button(
                column![icons::icon(ic, 19.0, col), text(label).size(11)]
                    .spacing(4)
                    .align_x(iced::Center)
                    .width(Fill),
            )
            .width(64)
            .height(NAV_H)
            .padding([8, 2])
            .style(theme::dock_btn(on))
            .on_press(Msg::Tab(t));
            nav_buttons = nav_buttons.push(container(btn).width(68).center_x(68));
        }
        let lens_y = (self.dock_spring.pos * (NAV_H + NAV_GAP)).clamp(0.0, nav_total_h - NAV_H);
        let stretch = (self.dock_spring.vel.abs() * 1.4).min(8.0);
        let lens_pill = container(Space::new())
            .width(64)
            .height(NAV_H + stretch)
            .style(theme::dock_lens);
        let lens_layer = container(container(lens_pill).width(68).center_x(68))
            .width(68)
            .height(nav_total_h)
            .padding(iced::Padding { top: lens_y, ..Default::default() });
        let nav = iced::widget::Stack::new()
            .push(lens_layer)
            .push(nav_buttons)
            .width(68)
            .height(nav_total_h);
        let active_letter = self
            .engine
            .as_ref()
            .and_then(|e| {
                let a = e.store.load_accounts();
                a.active.as_ref().and_then(|id| a.accounts.iter().find(|x| &x.id == id).cloned()).or_else(|| a.accounts.first().cloned())
            })
            .map(|a| a.username.chars().next().unwrap_or('?').to_uppercase().to_string())
            .unwrap_or_else(|| "S".into());
        let pulse = if self.lite { 0.5 } else { 0.5 + 0.5 * (self.t0.elapsed().as_secs_f32() * 2.1).sin() };
        let bob_pad = if self.lite { 0.0 } else { (1.0 - pulse) * 2.2 };
        let brand = container(
            container(
                iced::widget::image(self.logo_handle.clone())
                    .width(44)
                    .height(44)
                    .content_fit(iced::ContentFit::Contain),
            )
            .padding(2)
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.85))),
                border: iced::Border {
                    color: Color::from_rgba(0.22, 0.74, 0.97, 0.22 + 0.34 * pulse),
                    width: 1.2,
                    radius: 12.0.into(),
                },
                ..Default::default()
            }),
        )
        .padding(iced::Padding { top: bob_pad, ..Default::default() })
        .width(48)
        .height(48)
        .center_x(48)
        .center_y(48);
        let foot = button(container(text(active_letter).size(16).font(theme::bold())).center_x(Fill))
            .width(44)
            .padding(9)
            .style(theme::pill_btn)
            .on_press(Msg::Tab(Tab::Settings));
        let nav_capsule = theme::glass_frame(
            container(nav).width(68).center_x(68),
            [8, 8],
            22.0,
        );
        let nav_wrap = container(nav_capsule).width(84).center_x(84);
        let rail = container(column![brand, Space::new().height(Fill), nav_wrap, Space::new().height(Fill), foot].align_x(iced::Center))
            .padding([16, 8])
            .width(102)
            .height(Fill);

        // ---- page (flush shell, top-center seamless notch clears cleanly)
        let animating_now = self.animating();
        let page: Element<Msg> = match (&self.tab, &self.inst, &self.engine) {
            (Tab::Home, _, _) => match &self.home {
                Some(h) => h.view(self.engine.as_deref(), &self.run, &self.companion).map(Msg::Home),
                None => text("Loading…").into(),
            },
            (Tab::Fps, _, Some(e)) => match &self.fps {
                Some(f) => f.view(e, &self.run, &self.telemetry, &self.perf_mode, animating_now).map(Msg::Fps),
                None => text("Loading…").into(),
            },
            (Tab::Instances, Some(s), Some(e)) => s.view(e, &self.run).map(Msg::Inst),
            (Tab::Servers, _, Some(_)) => match &self.servers {
                Some(s) => s.view(&self.run).map(Msg::Servers),
                None => text("Loading…").into(),
            },
            (Tab::Settings, _, Some(e)) => match &self.set {
                Some(s) => s.view(e, &self.run, &self.telemetry, animating_now).map(Msg::Set),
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
        let pt = ease(self.page_t());
        let page: Element<Msg> = if pt < 1.0 {
            let bg = theme::backdrop_color();
            let veil = container(Space::new()).width(Fill).height(Fill).style(move |_| container::Style {
                background: Some(iced::Background::Color(Color { a: (1.0 - pt) * 0.90, ..bg })),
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

        let main = container(body)
            .width(Fill)
            .height(Fill)
            .padding(iced::Padding { top: 44.0, right: 38.0, bottom: 14.0, left: 10.0 });
        let bt = ease(self.boot_t());
        let running_ids = self.running_notch_ids();
        let base_layout: Element<Msg> = {
            let shell = row![
                rail,
                main,
            ]
            .width(Fill)
            .height(Fill);
            let mut bg_stack = iced::widget::Stack::new().width(Fill).height(Fill);
            if !self.is_low_spec() {
                let t_secs = self.t0.elapsed().as_secs_f32();
                let (model_interact, profile_interact) = if self.tab == Tab::Home {
                    self.companion.shader_targets()
                } else {
                    ([0.0; 4], [0.0; 4])
                };
                bg_stack = bg_stack.push(liquid::backdrop(
                    t_secs,
                    self.glow_pos,
                    true,
                    model_interact,
                    profile_interact,
                ));
            } else {
                let bg = theme::backdrop_color();
                bg_stack = bg_stack.push(container(Space::new()).width(Fill).height(Fill).style(move |_| container::Style {
                    background: Some(iced::Background::Color(bg)),
                    ..Default::default()
                }));
            }
            bg_stack = bg_stack.push(shell);
            bg_stack = bg_stack.push(self.top_notch_bar(&running_ids));
            if let Some(d) = &self.drawer {
                bg_stack = bg_stack.push(d.view(self.engine.as_deref(), &self.run, &self.notch_started, &running_ids).map(Msg::Drawer));
            }
            // Isolated topmost playground layer for the 3D companion (never clips behind cards/drawer)
            if self.tab == Tab::Home {
                bg_stack = bg_stack.push(companion::roam_layer(&self.companion, companion::RenderLayer::Front));
            }
            bg_stack.into()
        };
        let mut layers = iced::widget::Stack::new().push(base_layout);
        if let Some(loading_ui) = self.instance_loading_overlay() {
            layers = layers.push(iced::widget::opaque(loading_ui));
        }
        if bt < 1.0 {
            layers = layers.push(iced::widget::opaque(self.startup_splash_overlay(self.boot_t())));
        }
        if self.mods_open {
            if let Some(mw) = &self.mods {
            let mt = ease(self.modal_t());
            let scrim = move |_: &Theme| container::Style { background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.62 * mt))), ..Default::default() };
            let pad = iced::Padding { top: (1.0 - mt) * 18.0, ..Default::default() };
            layers = layers.push(iced::widget::opaque(
                container(container(mw.view().map(Msg::Mods)).max_width(860).max_height(640).padding(pad))
                    .width(Fill)
                    .height(Fill)
                    .center_x(Fill)
                    .center_y(Fill)
                    .style(scrim),
            ));
            }
        }
        if let Some(ob) = &self.onboarding {
            layers = layers.push(iced::widget::opaque(
                container(ob.view().map(Msg::Onboarding))
                    .width(Fill)
                    .height(Fill)
                    .center_x(Fill)
                    .center_y(Fill)
                    .style(theme::scrim),
            ));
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
            layers = layers.push(container(col).width(Fill).height(Fill).padding([56, 20]).align_x(iced::alignment::Horizontal::Right).align_y(iced::alignment::Vertical::Top));
        }
        if let Some(q) = &self.palette {
            let mut entries: Vec<(String, &'static str, Cmd)> = Vec::new();
            if let Some(e) = &self.engine {
                for inst in e.store.list_instances() {
                    entries.push((
                        format!("Jump to {} ({} · {})", inst.name, inst.mc_version, inst.loader),
                        "INSTANCE",
                        Cmd::JumpInstance(inst.id),
                    ));
                }
            }
            for p in theme::OPTICAL_PRESETS {
                entries.push((format!("Optical Preset: {}", p.name), "OPTICS", Cmd::ApplyPreset(p.name.to_string())));
            }
            for mode in ["Ultra 60Hz", "Eco Smart", "Low Spec"] {
                entries.push((format!("Render Mode: {mode}"), "PERF", Cmd::SetPerfMode(mode.to_string())));
            }
            entries.extend([
                ("Go to Play".to_string(), "NAV", Cmd::Go(Tab::Home)),
                ("Go to FPS Lab (telemetry, booster, RAM)".to_string(), "NAV", Cmd::Go(Tab::Fps)),
                ("Go to Instances".to_string(), "NAV", Cmd::Go(Tab::Instances)),
                ("Go to Servers".to_string(), "NAV", Cmd::Go(Tab::Servers)),
                ("Go to Settings (Optical Studio & Java)".to_string(), "NAV", Cmd::Go(Tab::Settings)),
                ("Launch the last played instance".to_string(), "PLAY", Cmd::PlayRecent),
                ("New instance".to_string(), "ACTION", Cmd::NewInstance),
                ("Scan this PC for existing installations".to_string(), "ACTION", Cmd::ScanPc),
            ]);

            let ql = q.to_lowercase();
            let filtered: Vec<_> = entries
                .iter()
                .filter(|(label, kind, _)| ql.is_empty() || label.to_lowercase().contains(&ql) || kind.to_lowercase().contains(&ql))
                .take(14)
                .collect();
            let mut list = column![].spacing(4);
            for (label, kind, cmd) in &filtered {
                list = list.push(
                    button(
                        row![
                            text(label.clone()).size(13.5).width(Fill),
                            container(text(*kind).size(9.5).font(theme::bold()).color(theme::accent()))
                                .padding([2, 6])
                                .style(theme::chip_accent),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .width(Fill)
                    .padding([8, 12])
                    .style(theme::row_btn(false))
                    .on_press(Msg::PaletteRun(cmd.clone())),
                );
            }
            let first = filtered.first().map(|(_, _, c)| c.clone());
            let mut input = iced::widget::text_input("Search instances, optical presets, or commands…", q)
                .id("palette")
                .style(theme::input)
                .padding(10)
                .on_input(Msg::Palette);
            if let Some(c) = first {
                input = input.on_submit(Msg::PaletteRun(c));
            }
            let list_view = container(iced::widget::scrollable(list)).max_height(340.0);
            let card = container(theme::glass_frame(column![input, list_view].spacing(10), 14, 14.0)).width(580);
            layers = layers.push(
                iced::widget::opaque(container(column![Space::new().height(84), card].align_x(iced::Center)).width(Fill).height(Fill).center_x(Fill).style(theme::scrim)),
            );
        }
        if self.closing_at.is_some() {
            let raw_t = self.close_t();
            let ct = ease(raw_t);
            let close_scrim = move |_: &Theme| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.72 + 0.28 * ct))),
                ..Default::default()
            };
            let close_card = theme::glass_frame(
                column![
                    row![
                        iced::widget::image(self.logo_handle.clone()).width(28).height(28).content_fit(iced::ContentFit::Contain),
                        text("Closing SM Craft…").size(15).font(theme::bold()).color(Color::WHITE),
                    ]
                    .spacing(12)
                    .align_y(iced::Center),
                    iced::widget::progress_bar(0.0..=1.0, raw_t).girth(5),
                    text("Saving profile state cleanly (running games remain untouched unless configured).").size(11).color(theme::MUTED),
                ]
                .spacing(10)
                .align_x(iced::Center),
                [18, 24],
                16.0,
            );
            layers = layers.push(iced::widget::opaque(
                container(container(close_card).max_width(420))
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
    fn running_notch_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .run
            .states
            .iter()
            .filter(|(_, s)| matches!(s.state.as_str(), "preparing" | "downloading" | "launching" | "running"))
            .map(|(id, _)| id.clone())
            .collect();
        if let Some(e) = &self.engine {
            for rid in e.running_ids() {
                if !ids.contains(&rid) {
                    ids.push(rid);
                }
            }
        }
        ids.sort();
        ids
    }

    fn startup_splash_overlay(&self, raw_t: f32) -> Element<'_, Msg> {
        let p = raw_t.clamp(0.0, 1.0);
        let pct = (p * 100.0).round() as u32;
        let stage = if p < 0.25 {
            "Initializing Core Engine…"
        } else if p < 0.55 {
            "Loading Profiles, Worlds & Servers…"
        } else if p < 0.85 {
            "Warming Crystal Glass & 3D Companion…"
        } else {
            "Welcome to SM Craft"
        };
        let fade_out = if p > 0.88 { 1.0 - ((p - 0.88) / 0.12) } else { 1.0 };
        let card = theme::glass_frame(
            column![
                iced::widget::image(self.logo_handle.clone())
                    .width(68)
                    .height(68)
                    .content_fit(iced::ContentFit::Contain),
                text("SM CRAFT").size(24).font(theme::bold()).color(Color::WHITE),
                text(stage).size(12.5).color(theme::MUTED),
                container(iced::widget::progress_bar(0.0..=1.0, p).girth(6)).width(320),
                row![
                    text(format!("{pct}%")).size(11).font(iced::Font::MONOSPACE).color(theme::DIM).width(Fill),
                    button(text("Skip").size(11).font(theme::bold())).padding([4, 12]).style(theme::mini_btn).on_press(Msg::SkipBoot),
                ]
                .width(320)
                .align_y(iced::Center),
            ]
            .spacing(12)
            .align_x(iced::Center),
            [28, 36],
            20.0,
        );
        container(container(card).max_width(430))
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .center_y(Fill)
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.94 * fade_out))),
                ..Default::default()
            })
            .into()
    }

    fn instance_loading_overlay(&self) -> Option<Element<'_, Msg>> {
        if !self.launching_active() || self.launch_overlay_hidden || !self.launch_animations {
            return None;
        }
        let active = self.run.states.iter().find(|(_, s)| matches!(s.state.as_str(), "preparing" | "downloading" | "launching" | "running"));
        let (inst_id, state_str, detail) = match active {
            Some((id, s)) => (Some(id.clone()), s.state.as_str(), s.detail.as_str()),
            None => (None, "preparing", "Preparing launch…"),
        };
        let inst_name = inst_id
            .as_deref()
            .and_then(|id| self.engine.as_ref().and_then(|e| e.store.get_instance(id).ok()).map(|i| i.name))
            .or_else(|| self.launch_anim.as_ref().map(|(n, _)| n.clone()))
            .unwrap_or_else(|| "Minecraft".into());
        let heading = self
            .launch_target
            .clone()
            .unwrap_or_else(|| format!("LAUNCHING {inst_name}"));
        let t = self.t0.elapsed().as_secs_f32();
        let bar_val = if state_str == "running" {
            1.0
        } else if let Some(p) = self.run.progress.as_ref().filter(|p| p.total > 0) {
            (p.current as f32 / p.total as f32).clamp(0.08, 1.0)
        } else {
            0.22 + 0.62 * (0.5 - 0.5 * (t * 2.4).cos())
        };
        let stage_idx: usize = match state_str {
            "preparing" => 0,
            "downloading" => 1,
            "launching" => 2,
            _ => 3,
        };
        let stages = ["Preparing", "Assets & Loader", "Starting JVM", "Live in Game"];
        let pills = row(stages.into_iter().enumerate().map(|(i, s)| {
            let active_s = i <= stage_idx;
            container(text(s).size(10.5).font(theme::bold()).color(if active_s { Color::BLACK } else { theme::MUTED }))
                .padding([4, 10])
                .style(if active_s { theme::live_badge } else { theme::chip })
                .into()
        }))
        .spacing(8)
        .align_y(iced::Center);
        let elapsed_s = inst_id
            .as_deref()
            .and_then(|id| self.notch_started.get(id))
            .map(|st| st.elapsed().as_secs())
            .unwrap_or(0);
        let mut actions = row![
            button(text("Keep in Background").size(11.5).font(theme::bold()))
                .padding([7, 13])
                .style(theme::btn_primary)
                .on_press(Msg::HideLaunchOverlay),
        ]
        .spacing(8)
        .align_y(iced::Center);
        if let Some(id) = inst_id {
            actions = actions.push(
                button(text("Console").size(11.5).font(theme::bold()))
                    .padding([7, 12])
                    .style(theme::sec_btn)
                    .on_press(Msg::ViewConsole(id.clone())),
            );
            actions = actions.push(
                button(text("Stop").size(11.5).font(theme::bold()))
                    .padding([7, 12])
                    .style(theme::notch_stop_btn)
                    .on_press(Msg::CancelLaunch(id)),
            );
        }
        let card = theme::glass_frame(
            column![
                row![
                    iced::widget::image(self.logo_handle.clone()).width(40).height(40).content_fit(iced::ContentFit::Contain),
                    column![
                        text(heading).size(18).font(theme::bold()).color(Color::WHITE),
                        text(format!("{inst_name} · {}:{:02}", elapsed_s / 60, elapsed_s % 60)).size(11.5).color(theme::MUTED),
                    ]
                    .spacing(2)
                    .width(Fill),
                ]
                .spacing(12)
                .align_y(iced::Center),
                pills,
                text(if detail.is_empty() { "Starting game…" } else { detail }).size(12.5).color(Color::WHITE),
                iced::widget::progress_bar(0.0..=1.0, bar_val).girth(7),
                actions,
            ]
            .spacing(14),
            [24, 28],
            20.0,
        );
        Some(
            container(container(card).max_width(560))
                .width(Fill)
                .height(Fill)
                .center_x(Fill)
                .center_y(Fill)
                .style(|_| container::Style {
                    background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.78))),
                    ..Default::default()
                })
                .into(),
        )
    }

    fn top_notch_bar(&self, running_ids: &[String]) -> Element<'_, Msg> {
        let mut r = row![].spacing(10).align_y(iced::Center);
        if let Some(id) = running_ids.first() {
            let name = self
                .engine
                .as_ref()
                .and_then(|e| e.store.get_instance(id).ok())
                .map(|i| i.name)
                .unwrap_or_else(|| id.clone());
            let state = self
                .run
                .states
                .get(id)
                .map(|s| s.state.as_str())
                .unwrap_or("running");
            let secs = self
                .notch_started
                .get(id)
                .map(|t| t.elapsed().as_secs())
                .unwrap_or(0);
            let uptime = format!("{:02}:{:02}", secs / 60, secs % 60);
            r = r
                .push(container(Space::new()).width(7).height(7).style(theme::dot(Color::WHITE)))
                .push(text(name).size(12).font(theme::bold()).color(Color::WHITE))
                .push(text(format!("{state} · {uptime}")).size(11).color(theme::MUTED))
                .push(
                    button(text("Console").size(10.5).font(theme::bold()))
                        .padding([3, 9])
                        .style(theme::ghost_btn)
                        .on_press(Msg::ViewConsole(id.clone())),
                )
                .push(
                    button(text("Stop").size(10.5).font(theme::bold()))
                        .padding([3, 9])
                        .style(theme::notch_stop_btn)
                        .on_press(Msg::Drawer(drawer::Msg::StopInst(id.clone()))),
                );
        } else {
            r = r
                .push(container(Space::new()).width(6).height(6).style(theme::dot(Color::from_rgba(1.0, 1.0, 1.0, 0.72))))
                .push(text("SM Craft").size(11.5).font(theme::bold()).color(Color::WHITE))
                .push(text(format!("v{}", env!("CARGO_PKG_VERSION"))).size(10.5).color(theme::MUTED));
        }
        let pill = container(r)
            .padding([6, 26])
            .style(|_| container::Style {
                background: Some(iced::Background::Color(Color::BLACK)),
                border: iced::Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: iced::border::Radius {
                        top_left: 0.0,
                        top_right: 0.0,
                        bottom_left: 22.0,
                        bottom_right: 22.0,
                    },
                },
                shadow: iced::Shadow {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.16),
                    offset: iced::Vector::new(0.0, 2.0),
                    blur_radius: 16.0,
                },
                ..Default::default()
            });
        let tracked = companion::track_box(self.companion.layout.clone(), companion::TargetKind::Notch, pill);
        container(tracked)
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .align_y(iced::alignment::Vertical::Top)
            .into()
    }

    fn begin_close_launcher_only(&mut self) -> Task<Msg> {
        write_trace("begin_close_launcher_only invoked");
        if self.is_low_spec() || !self.launch_animations {
            return iced::exit();
        }
        if self.closing_at.is_none() {
            self.closing_at = Some(Instant::now());
        }
        Task::perform(
            async {
                tokio::time::sleep(std::time::Duration::from_millis(2400)).await;
            },
            |_| Msg::ForceExit,
        )
    }

    fn begin_close(&mut self) -> Task<Msg> {
        write_trace("begin_close invoked");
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
        if ((self.is_low_spec() || !self.launch_animations) && !killed_any) || self.closing_at.is_some() {
            return iced::exit();
        }
        self.closing_at = Some(Instant::now());
        let wait_ms = if self.launch_animations && !self.is_low_spec() { 2400 } else { 280 };
        Task::perform(
            async move {
                tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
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
