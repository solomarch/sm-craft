//! Settings page: accounts (offline + Microsoft), Java, general options and data folder.
use crate::ops::{self, Res};
use crate::{icons, theme};
use iced::widget::{button, checkbox, column, container, row, scrollable, text, text_input, toggler, Space};
use iced::{Element, Fill, Task};
use solocraft_core::booster::SystemReport;
use solocraft_core::models::{AccountStore, JavaInstall, Settings};
use solocraft_core::storage::{DriveInfo, UsageItem};
use solocraft_core::update::UpdateInfo;
use solocraft_core::msauth::{self, DeviceCode};
use solocraft_core::{java, Engine};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub enum Msg {
    OfflineName(String),
    AddOffline,
    UseAccount(String),
    RemoveAccount(String),
    Verify(String),
    Verified(Res<String>),
    MsBegin,
    MsCode(Res<DeviceCode>),
    MsOpenPage,
    MsCopyCode,
    MsCancel,
    MsDone(Res<AccountStore>),
    Rescan,
    JavaList(Vec<JavaInstall>),
    /// handled by the app shell (needs an event sink for download progress)
    InstallJava(u32),
    JavaInstalled(Res<JavaInstall>),
    MinRam(String),
    MaxRam(String),
    CloseOnLaunch(bool),
    CfKey(String),
    MsId(String),
    SaveSettings,
    OpenData,
    Grid(String),
    Lite(bool),
    AutoUpd(bool),
    NewGroup(String),
    AddGroup,
    RemoveGroup(String),
    Usage(Vec<UsageItem>),
    Drives(Vec<DriveInfo>),
    ToggleChange,
    StorePath(String),
    StoreBrowse,
    StorePicked(Option<std::path::PathBuf>),
    StoreMove,
    StoreMoved(Res<String>),
    SysScan,
    SysReport(Option<SystemReport>),
    CheckUpd,
    UpdRes(Res<UpdateInfo>),
    OpenUpdate,
    Quit,
}

enum Ms {
    Idle,
    Starting,
    Waiting(DeviceCode),
}

pub struct State {
    accounts: AccountStore,
    java: Vec<JavaInstall>,
    java_busy: bool,
    pub java_note: Option<String>,
    offline: String,
    ms: Ms,
    ms_cancel: Arc<AtomicBool>,
    min_ram: String,
    max_ram: String,
    close_on_launch: bool,
    cf_key: String,
    ms_id: String,
    verifying: Option<String>,
    grid: String,
    lite: bool,
    auto_upd: bool,
    groups: Vec<String>,
    new_group: String,
    usage: Option<Vec<UsageItem>>,
    drives: Vec<DriveInfo>,
    changing: bool,
    spath: String,
    smoving: bool,
    sdone: Option<String>,
    report: Option<SystemReport>,
    scanning: bool,
    upd: Option<Res<UpdateInfo>>,
    upd_busy: bool,
    note: Option<Result<String, String>>,
}

impl State {
    pub fn take_note(&mut self) -> Option<Result<String, String>> {
        self.note.take()
    }

    pub fn new(engine: &Engine) -> (Self, Task<Msg>) {
        let s = engine.store.load_settings();
        let st = State {
            accounts: engine.store.load_accounts(),
            java: vec![],
            java_busy: true,
            java_note: None,
            offline: String::new(),
            ms: Ms::Idle,
            ms_cancel: Arc::new(AtomicBool::new(false)),
            min_ram: s.default_min_ram_mb.to_string(),
            max_ram: s.default_max_ram_mb.to_string(),
            close_on_launch: s.close_on_launch,
            cf_key: s.curseforge_api_key.clone(),
            ms_id: s.ms_client_id.clone(),
            verifying: None,
            grid: s.grid_density.clone(),
            lite: s.lite_mode,
            auto_upd: s.auto_update,
            groups: s.groups.clone(),
            new_group: String::new(),
            usage: None,
            drives: vec![],
            changing: false,
            spath: String::new(),
            smoving: false,
            sdone: None,
            report: None,
            scanning: false,
            upd: None,
            upd_busy: true,
            note: None,
        };
        let paths = engine.paths().clone();
        let root = paths.root.clone();
        let t = Task::batch([
            Task::perform(async move { java::detect_installs(&paths).await }, Msg::JavaList),
            Task::perform(async move { tokio::task::spawn_blocking(move || solocraft_core::storage::usage(&root)).await.unwrap_or_default() }, Msg::Usage),
            Task::perform(async { tokio::task::spawn_blocking(solocraft_core::storage::list_drives).await.unwrap_or_default() }, Msg::Drives),
            Task::perform(async { solocraft_core::update::check(env!("CARGO_PKG_VERSION")).await.map_err(ops::err) }, Msg::UpdRes),
        ]);
        (st, t)
    }

    pub fn update(&mut self, engine: &Arc<Engine>, msg: Msg) -> Task<Msg> {
        self.update_inner(msg, engine)
    }

    fn update_inner(&mut self, msg: Msg, engine: &Arc<Engine>) -> Task<Msg> {
        match msg {
            Msg::OfflineName(v) => self.offline = v,
            Msg::AddOffline => {
                let name = self.offline.trim().to_string();
                if name.is_empty() {
                    self.note = Some(Err("Type a username first".into()));
                } else {
                    match engine.store.add_offline_account(&name) {
                        Ok(_) => {
                            self.offline.clear();
                            self.accounts = engine.store.load_accounts();
                            self.note = Some(Ok(format!("Added offline account {name}")));
                        }
                        Err(e) => self.note = Some(Err(ops::err(e))),
                    }
                }
            }
            Msg::UseAccount(id) => {
                if let Err(e) = engine.store.set_active_account(&id) {
                    self.note = Some(Err(ops::err(e)));
                }
                self.accounts = engine.store.load_accounts();
            }
            Msg::RemoveAccount(id) => {
                if let Some(acc) = self.accounts.accounts.iter().find(|a| a.id == id).cloned() {
                    if acc.kind == "microsoft" {
                        msauth::forget(&engine.store, &id);
                    }
                }
                if let Err(e) = engine.store.remove_account(&id) {
                    self.note = Some(Err(ops::err(e)));
                }
                self.accounts = engine.store.load_accounts();
            }
            Msg::Verify(id) => {
                let Some(acc) = self.accounts.accounts.iter().find(|a| a.id == id).cloned() else { return Task::none() };
                if acc.kind != "microsoft" {
                    self.note = Some(Err("Only Microsoft accounts can be verified".into()));
                    return Task::none();
                }
                self.verifying = Some(id);
                self.note = Some(Ok("Checking the account with Microsoft…".into()));
                let eng = engine.clone();
                return Task::perform(
                    async move {
                        let s = msauth::verify(&eng.store, &acc).await.map_err(ops::err)?;
                        Ok(format!("Signed in as {}. Minecraft: Java Edition is owned and the token works.", s.username))
                    },
                    Msg::Verified,
                );
            }
            Msg::Verified(r) => {
                self.verifying = None;
                self.note = Some(r);
            }
            Msg::MsBegin => {
                self.ms = Ms::Starting;
                self.note = None;
                self.ms_cancel.store(false, Ordering::SeqCst);
                let cid = msauth::effective_client_id(&engine.store);
                return Task::perform(async move { msauth::begin_device_login(&cid).await.map_err(ops::err) }, Msg::MsCode);
            }
            Msg::MsCode(r) => match r {
                Ok(dc) => {
                    let cid = msauth::effective_client_id(&engine.store);
                    let cancel = self.ms_cancel.clone();
                    let eng = engine.clone();
                    self.ms = Ms::Waiting(dc.clone());
                    return Task::perform(
                        async move {
                            let tokens = msauth::poll_device_login(&cid, &dc, &cancel).await.map_err(ops::err)?;
                            let session = msauth::minecraft_session(&tokens.access).await.map_err(ops::err)?;
                            msauth::save_login(&eng.store, &tokens, &session).map_err(ops::err)?;
                            Ok(eng.store.load_accounts())
                        },
                        Msg::MsDone,
                    );
                }
                Err(e) => {
                    self.ms = Ms::Idle;
                    self.note = Some(Err(e));
                }
            },
            Msg::MsOpenPage => {
                if let Ms::Waiting(dc) = &self.ms {
                    let ok = ["https://www.microsoft.com/", "https://microsoft.com/", "https://login.live.com/", "https://login.microsoftonline.com/", "https://aka.ms/"]
                        .iter()
                        .any(|p| dc.verification_uri.starts_with(p));
                    if ok {
                        let _ = open::that(&dc.verification_uri);
                    } else {
                        self.note = Some(Err("Refusing to open a non-Microsoft address".into()));
                    }
                }
            }
            Msg::MsCopyCode => {
                if let Ms::Waiting(dc) = &self.ms {
                    return iced::clipboard::write(dc.user_code.clone());
                }
            }
            Msg::MsCancel => {
                self.ms_cancel.store(true, Ordering::SeqCst);
                self.ms = Ms::Idle;
            }
            Msg::MsDone(r) => {
                self.ms = Ms::Idle;
                match r {
                    Ok(a) => {
                        self.accounts = a;
                        self.note = Some(Ok("Signed in with Microsoft".into()));
                    }
                    Err(e) => {
                        if !self.ms_cancel.load(Ordering::SeqCst) {
                            self.note = Some(Err(e));
                        }
                    }
                }
            }
            Msg::Rescan => {
                self.java_busy = true;
                let paths = engine.paths().clone();
                return Task::perform(async move { java::detect_installs(&paths).await }, Msg::JavaList);
            }
            Msg::JavaList(l) => {
                self.java = l;
                self.java_busy = false;
            }
            Msg::InstallJava(_) => {
                self.java_busy = true;
                self.java_note = Some("Downloading Java…".into());
            }
            Msg::JavaInstalled(r) => {
                self.java_busy = false;
                match r {
                    Ok(j) => {
                        self.java_note = Some(format!("Installed Java {} ({})", j.major, j.vendor));
                        return self.update_inner(Msg::Rescan, engine);
                    }
                    Err(e) => self.java_note = Some(format!("Java install failed: {e}")),
                }
            }
            Msg::MinRam(v) => self.min_ram = v,
            Msg::MaxRam(v) => self.max_ram = v,
            Msg::CloseOnLaunch(v) => self.close_on_launch = v,
            Msg::CfKey(v) => self.cf_key = v,
            Msg::MsId(v) => self.ms_id = v,
            Msg::SaveSettings => {
                let (Ok(min), Ok(max)) = (self.min_ram.trim().parse::<u32>(), self.max_ram.trim().parse::<u32>()) else {
                    self.note = Some(Err("RAM values must be whole numbers (MB)".into()));
                    return Task::none();
                };
                if min < 256 || max < min {
                    self.note = Some(Err("RAM must be at least 256 MB and Max must be >= Min".into()));
                    return Task::none();
                }
                let mut s: Settings = engine.store.load_settings();
                s.default_min_ram_mb = min;
                s.default_max_ram_mb = max;
                s.close_on_launch = self.close_on_launch;
                s.curseforge_api_key = self.cf_key.trim().to_string();
                s.ms_client_id = self.ms_id.trim().to_string();
                self.note = Some(match engine.store.save_settings(&s) {
                    Ok(()) => Ok("Settings saved".into()),
                    Err(e) => Err(ops::err(e)),
                });
            }
            Msg::OpenData => {
                if let Err(e) = ops::open_dir(engine.paths().root.clone()) {
                    self.note = Some(Err(e));
                }
            }
            Msg::Grid(g) => {
                self.grid = g.clone();
                self.save_with(engine, |s| s.grid_density = g);
            }
            Msg::Lite(v) => {
                self.lite = v;
                self.save_with(engine, |s| s.lite_mode = v);
            }
            Msg::AutoUpd(v) => {
                self.auto_upd = v;
                self.save_with(engine, |s| s.auto_update = v);
            }
            Msg::NewGroup(g) => self.new_group = g,
            Msg::AddGroup => {
                let g = self.new_group.trim().to_string();
                if !g.is_empty() && !self.groups.contains(&g) {
                    self.groups.push(g);
                    let gs = self.groups.clone();
                    self.save_with(engine, |s| s.groups = gs);
                }
                self.new_group.clear();
            }
            Msg::RemoveGroup(g) => {
                self.groups.retain(|x| *x != g);
                let gs = self.groups.clone();
                self.save_with(engine, |s| s.groups = gs);
            }
            Msg::Usage(u) => self.usage = Some(u),
            Msg::Drives(d) => self.drives = d,
            Msg::ToggleChange => self.changing = !self.changing,
            Msg::StorePath(p) => self.spath = p,
            Msg::StoreBrowse => {
                return Task::perform(async { rfd::AsyncFileDialog::new().set_title("Choose where SM Craft stores its data").pick_folder().await.map(|f| f.path().to_path_buf()) }, Msg::StorePicked);
            }
            Msg::StorePicked(p) => {
                if let Some(p) = p {
                    self.spath = p.display().to_string();
                }
            }
            Msg::StoreMove => {
                if !engine.running_ids().is_empty() {
                    self.note = Some(Err("Close the running game first".into()));
                    return Task::none();
                }
                let old = engine.paths().root.clone();
                let target = solocraft_core::storage::normalize_target(&std::path::PathBuf::from(self.spath.trim()));
                if let Some(e) = self.preview_error(engine) {
                    self.note = Some(Err(e));
                    return Task::none();
                }
                self.smoving = true;
                return Task::perform(
                    async move {
                        let t2 = target.clone();
                        tokio::task::spawn_blocking(move || solocraft_core::storage::move_data(&old, &t2, &|_, _| {}).map(|_| t2.to_string_lossy().to_string()).map_err(ops::err)).await.map_err(ops::err)?
                    },
                    Msg::StoreMoved,
                );
            }
            Msg::StoreMoved(r) => {
                self.smoving = false;
                match r {
                    Ok(p) => self.sdone = Some(p),
                    Err(e) => self.note = Some(Err(e)),
                }
            }
            Msg::SysScan => {
                self.scanning = true;
                let root = engine.paths().root.clone();
                return Task::perform(async move { tokio::task::spawn_blocking(move || solocraft_core::booster::system_scan(&root)).await.ok() }, Msg::SysReport);
            }
            Msg::SysReport(r) => {
                self.scanning = false;
                self.report = r;
            }
            Msg::CheckUpd => {
                self.upd_busy = true;
                return Task::perform(async { solocraft_core::update::check(env!("CARGO_PKG_VERSION")).await.map_err(ops::err) }, Msg::UpdRes);
            }
            Msg::UpdRes(r) => {
                self.upd_busy = false;
                self.upd = Some(r);
            }
            Msg::OpenUpdate => {
                if let Some(Ok(u)) = &self.upd {
                    let url = if u.download_url.is_empty() { u.page_url.clone() } else { u.download_url.clone() };
                    if solocraft_core::update::url_allowed(&url) {
                        let _ = open::that(url);
                    }
                }
            }
            Msg::Quit => std::process::exit(0),
        }
        Task::none()
    }

    fn save_with(&mut self, engine: &Engine, f: impl FnOnce(&mut Settings)) {
        let mut s = engine.store.load_settings();
        f(&mut s);
        if let Err(e) = engine.store.save_settings(&s) {
            self.note = Some(Err(ops::err(e)));
        }
    }

    fn preview_error(&self, engine: &Engine) -> Option<String> {
        use solocraft_core::storage as st;
        let target = st::normalize_target(&std::path::PathBuf::from(self.spath.trim()));
        let old = &engine.paths().root;
        if self.spath.trim().is_empty() {
            None
        } else if !target.is_absolute() {
            Some("Choose a full folder path such as /mnt/games/SoloCraft".to_string())
        } else if target == *old {
            Some("That is already the current location".to_string())
        } else if target.starts_with(old) || old.starts_with(&target) {
            Some("The new folder cannot be inside the current one (or the other way round)".to_string())
        } else if target.exists() && std::fs::read_dir(&target).map(|mut r| r.next().is_some()).unwrap_or(false) {
            Some("That folder is not empty. Pick an empty folder or a new one.".to_string())
        } else {
            None
        }
    }

    /// Java page, ported 1:1 from the old JavaPage.tsx.
    pub fn java_view<'a>(&'a self, run: &'a crate::Run) -> Element<'a, Msg> {
        let heading = |t: &'static str| text(t).size(15).font(theme::bold());
        let how = container(
            column![
                heading("How Java works here"),
                text("Each instance picks the Java its Minecraft version needs. If none is installed, SM Craft downloads a portable Eclipse Temurin into its own folder, so nothing changes on your system. You can also pre-install one below.")
                    .size(13.5)
                    .color(theme::MUTED),
            ]
            .spacing(8),
        )
        .padding(16)
        .width(Fill)
        .style(theme::panel);

        let mut choices = row![].spacing(8);
        for m in [8u32, 17, 21, 25] {
            let installed = self.java.iter().any(|j| j.major == m && j.managed);
            let label = format!("Java {}{}", m, if installed { " (installed)" } else { "" });
            let ic: Element<Msg> = icons::icon("download", 14.0, theme::MUTED).into();
            let b = button(row![ic, text(label).size(13).font(theme::bold())].spacing(7).align_y(iced::Center)).padding([8, 14]).style(theme::secondary);
            choices = choices.push(if self.java_busy || installed { b } else { b.on_press(Msg::InstallJava(m)) });
        }
        let mut dl = column![heading("Download Java"), choices].spacing(12);
        if let Some(p) = run.progress.as_ref().filter(|p| self.java_busy && p.task == "java") {
            let frac = if p.total > 0 { p.current as f32 / p.total as f32 } else { 0.0 };
            dl = dl.push(text(&p.stage).size(12.5).color(theme::MUTED));
            dl = dl.push(iced::widget::progress_bar(0.0..=1.0, frac).girth(6));
        } else if let Some(n) = &self.java_note {
            dl = dl.push(text(n).size(12.5).color(theme::MUTED));
        }
        let dl = container(dl).padding(16).width(Fill).style(theme::panel);

        let rescan_ic: Element<Msg> = icons::icon("refresh", 14.0, theme::MUTED).into();
        let rescan = button(row![rescan_ic, text(if self.java_busy { "Scanning…" } else { "Rescan" }).size(13).font(theme::bold())].spacing(7).align_y(iced::Center))
            .padding([8, 14])
            .style(theme::secondary);
        let rescan = if self.java_busy { rescan } else { rescan.on_press(Msg::Rescan) };
        let mut list = column![row![heading("Detected Java installs"), Space::new().width(Fill), rescan].align_y(iced::Center)].spacing(10);
        if self.java.is_empty() && !self.java_busy {
            list = list.push(container(text("No Java found. It will be downloaded automatically when you launch.").size(13).color(theme::MUTED)).padding(14).center_x(Fill));
        }
        for (k, j) in self.java.iter().enumerate() {
            if k > 0 {
                list = list.push(container(Space::new()).width(Fill).height(1).style(theme::hairline));
            }
            let mut head = row![text(format!("Java {}", j.major)).size(14).font(theme::bold()), text(format!("· {}", j.version)).size(14).color(theme::MUTED)].spacing(6).align_y(iced::Center);
            if j.managed {
                head = head.push(container(text("SM Craft").size(11).font(theme::bold()).color(theme::CYAN)).padding([2, 7]).style(theme::chip_accent));
            }
            if !j.arch.contains("64") {
                head = head.push(container(text("32-bit").size(11).font(theme::bold()).color(theme::MUTED)).padding([2, 7]).style(theme::chip));
            }
            let vendor = if j.vendor.is_empty() { "Unknown vendor" } else { j.vendor.as_str() };
            list = list.push(column![head, text(format!("{} · {}", vendor, j.path)).size(12).color(theme::MUTED)].spacing(3));
        }
        let list = container(list).padding(16).width(Fill).style(theme::panel);

        scrollable(container(column![how, dl, list].spacing(14).max_width(1360)).center_x(Fill).padding(iced::Padding { right: 14.0, ..Default::default() })).into()
    }

    /// Settings page, ported 1:1 from SettingsPage.tsx + Storage.tsx (see the video).
    pub fn view<'a>(&'a self, engine: &'a Engine, _run: &'a crate::Run) -> Element<'a, Msg> {
        fn card<'a>(title: &'a str, body: Element<'a, Msg>) -> Element<'a, Msg> {
            container(column![text(title).size(14).font(theme::bold()), body].spacing(10)).padding(16).width(Fill).style(theme::panel).into()
        }
        fn ico(n: &'static str, c: iced::Color) -> Element<'static, Msg> {
            icons::icon(n, 14.0, c).into()
        }
        let btn = |label: &'a str, m: Option<Msg>| -> Element<'a, Msg> {
            let b = button(text(label).size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None)).padding([8, 14]).style(theme::plain_btn);
            match m { Some(m) => b.on_press(m).into(), None => b.into() }
        };
        let primary = |label: &'a str, ic: Option<&'static str>, m: Option<Msg>| -> Element<'a, Msg> {
            let mut r = row![].spacing(6).align_y(iced::Center);
            if let Some(i) = ic {
                r = r.push(ico(i, iced::Color::WHITE));
            }
            r = r.push(text(label).size(12.5).font(theme::bold()).wrapping(iced::widget::text::Wrapping::None));
            let b = button(r).padding([8, 14]).style(theme::btn_primary);
            match m { Some(m) => b.on_press(m).into(), None => b.into() }
        };
        let muted = |t: String| -> Element<'a, Msg> { text(t).size(12.5).color(theme::MUTED).into() };
        let field = |ph: &'a str, v: &'a str, m: fn(String) -> Msg, w: f32| -> Element<'a, Msg> { text_input(ph, v).style(theme::search_input).padding([8, 11]).size(13).on_input(m).width(w).into() };
        let tag = |t: &'a str| container(text(t).size(10.5).font(theme::bold()).color(theme::CYAN)).padding([2, 7]).style(theme::chip_accent);

        // ── Accounts
        let mut acc = column![].spacing(0);
        if self.accounts.accounts.is_empty() {
            acc = acc.push(container(muted("Add an offline account to start playing.".into())).padding([0, 0]));
        }
        let n = self.accounts.accounts.len();
        for (k, a) in self.accounts.accounts.iter().enumerate() {
            let active = self.accounts.active.as_deref() == Some(a.id.as_str());
            let mut name = row![text(&a.username).size(13.5).font(theme::bold())].spacing(8).align_y(iced::Center);
            if active {
                name = name.push(tag("Active"));
            }
            let mut r = row![ico("user", theme::MUTED), column![name, text(if a.kind == "microsoft" { "Microsoft account (official)" } else { "Offline account" }).size(11.5).color(theme::MUTED)].spacing(2).width(Fill)].spacing(10).align_y(iced::Center);
            if a.kind == "microsoft" {
                let busy = self.verifying.as_deref() == Some(a.id.as_str());
                r = r.push(btn(if busy { "Checking…" } else { "Verify" }, (self.verifying.is_none()).then(|| Msg::Verify(a.id.clone()))));
            }
            if !active {
                r = r.push(btn("Make active", Some(Msg::UseAccount(a.id.clone()))));
            }
            let del: Element<Msg> = button(ico("trash", theme::DANGER)).padding([8, 11]).style(theme::plain_btn).on_press(Msg::RemoveAccount(a.id.clone())).into();
            r = r.push(del);
            acc = acc.push(container(r.spacing(8)).padding([9, 0]));
            if k + 1 < n {
                acc = acc.push(container(Space::new()).width(Fill).height(1).style(theme::hairline));
            }
        }
        acc = acc.push(Space::new().height(10));
        acc = acc.push(row![field("Username", &self.offline, Msg::OfflineName, 220.0), primary("Add offline account", Some("plus"), Some(Msg::AddOffline))].spacing(8).align_y(iced::Center));
        let ms_body: Element<Msg> = match &self.ms {
            Ms::Idle => primary("Sign in with Microsoft", None, Some(Msg::MsBegin)),
            Ms::Starting => muted("Asking Microsoft for a code…".into()),
            Ms::Waiting(dc) => container(
                column![
                    muted(format!("Open {} in any browser (a private window works) and enter this code:", dc.verification_uri)),
                    text(&dc.user_code).size(21).font(iced::Font::MONOSPACE).color(theme::CYAN),
                    row![btn("Copy code", Some(Msg::MsCopyCode)), btn("Open page", Some(Msg::MsOpenPage)), button(text("Cancel").size(12.5).font(theme::bold()).color(theme::DANGER)).padding([8, 14]).style(theme::plain_btn).on_press(Msg::MsCancel), muted("Waiting for you to enter the code…".into())].spacing(8).align_y(iced::Center),
                ]
                .spacing(6),
            )
            .padding(10)
            .width(Fill)
            .style(theme::box2)
            .into(),
        };
        acc = acc.push(Space::new().height(10));
        acc = acc.push(
            container(column![text("Microsoft account (official)").size(13).font(theme::bold()), muted("Needed for online servers. Sign-in is just a code: SM Craft shows you a code, you type it on the page shown, in any browser (a private window keeps your other logins untouched).".into()), ms_body].spacing(7))
                .padding(12)
                .width(Fill)
                .style(theme::box2),
        );
        acc = acc.push(Space::new().height(6));
        acc = acc.push(muted("Offline accounts cannot join online-mode servers.".into()));

        // ── Storage
        let total: u64 = self.usage.as_ref().map(|u| u.iter().map(|x| x.bytes).sum()).unwrap_or(0);
        let fmt = |b: u64| -> String {
            if b >= 1 << 30 { format!("{:.1} GB", b as f64 / (1u64 << 30) as f64) } else if b >= 1 << 20 { format!("{} MB", b >> 20) } else { format!("{} KB", b >> 10) }
        };
        let mut st = column![row![
            column![muted("Games, mods, Java and assets are stored in".into()), text(engine.paths().root.display().to_string()).size(13.5).font(theme::bold())].spacing(2).width(Fill),
            muted(format!("Total used: {}", if self.usage.is_some() { fmt(total) } else { "…".into() })),
            btn(if self.changing { "Cancel" } else { "Change location…" }, Some(Msg::ToggleChange)),
        ]
        .spacing(14)
        .align_y(iced::Center)]
        .spacing(10);
        if let Some(u) = &self.usage {
            let mut chips = row![].spacing(8);
            for it in u.iter().filter(|x| x.bytes > 0).take(6) {
                chips = chips.push(container(row![text(it.name.clone()).size(12), text(fmt(it.bytes)).size(12).font(theme::bold())].spacing(7)).padding([6, 11]).style(theme::chip));
            }
            st = st.push(chips);
        }
        if self.changing {
            let body: Element<Msg> = if let Some(done) = &self.sdone {
                column![text(format!("Done. Data is now in {done}")).size(13).font(theme::bold()), muted("Close SM Craft and open it again so it uses the new location.".into()), primary("Quit SM Craft", None, Some(Msg::Quit))].spacing(7).into()
            } else {
                let mut d = column![].spacing(6);
                for dr in &self.drives {
                    let used = if dr.total > 0 { ((dr.total - dr.free) as f32 / dr.total as f32).clamp(0.0, 1.0) } else { 0.0 };
                    let mut nm = row![text(dr.path.clone()).size(12.5)].spacing(8);
                    if dr.system {
                        nm = nm.push(tag("system drive"));
                    }
                    d = d.push(
                        button(row![ico("folder", theme::MUTED), column![nm, iced::widget::progress_bar(0.0..=1.0, used).girth(4)].spacing(5).width(Fill), muted(format!("{} free of {}", fmt(dr.free), fmt(dr.total)))].spacing(10).align_y(iced::Center))
                            .width(Fill)
                            .padding([8, 10])
                            .style(theme::row_btn(false))
                            .on_press(Msg::StorePath(dr.path.clone())),
                    );
                }
                let err = self.preview_error(engine);
                let ok = !self.spath.trim().is_empty() && err.is_none();
                let mut c = column![
                    d,
                    row![text_input("Folder, for example /mnt/games", &self.spath).style(theme::search_input).padding([8, 11]).size(13).on_input(Msg::StorePath).width(Fill), btn("Browse…", Some(Msg::StoreBrowse))].spacing(8).align_y(iced::Center),
                ]
                .spacing(8);
                if let Some(e) = err {
                    c = c.push(text(e).size(12).color(theme::DANGER));
                } else if !self.spath.trim().is_empty() {
                    let t = solocraft_core::storage::normalize_target(&std::path::PathBuf::from(self.spath.trim()));
                    c = c.push(muted(format!("Data will be stored in {} ({} free there)", t.display(), fmt(solocraft_core::storage::free_space(&t)))));
                }
                c = c.push(primary(if self.smoving { "Moving…" } else { "Move data here" }, None, (ok && !self.smoving).then_some(Msg::StoreMove)));
                c.into()
            };
            st = st.push(container(column![muted("Pick a drive or folder. Everything is copied, checked, and only then removed from the old place. Works for external and secondary drives.".into()), body].spacing(8)).padding(12).width(Fill).style(theme::box2));
        }

        // ── System scan
        let mut sys = column![muted("Checks hardware, Windows/Linux graphics-driver status, free space, and Java compatibility. This is a read-only system check; it does not scan personal files.".into()), primary(if self.scanning { "Scanning this device…" } else { "Scan this device" }, None, (!self.scanning).then_some(Msg::SysScan))].spacing(10);
        if let Some(r) = &self.report {
            let mut c = column![
                text(format!("{} · {}", r.os, r.architecture)).size(13).font(theme::bold()),
                muted(format!("Processor: {} · {} cores / {} logical threads", if r.processor.is_empty() { "Not identified" } else { &r.processor }, r.physical_cores, r.hardware.threads)),
                muted(format!("RAM: {:.1} GB total, {:.1} GB available", r.hardware.ram_mb as f64 / 1024.0, r.available_ram_mb as f64 / 1024.0)),
                muted(format!("Graphics: {}{}", if r.hardware.gpu.is_empty() { "Not identified" } else { &r.hardware.gpu }, if r.hardware.discrete_gpu { " · dedicated GPU detected" } else { " · integrated/unknown GPU" })),
                muted(format!("Launcher drive: {}", r.free_disk_mb.map(|m| format!("{:.1} GB free", m as f64 / 1024.0)).unwrap_or_else(|| "Free space unavailable".into()))),
                muted(format!("Java: {}", if self.java.is_empty() { "No Java installation detected".to_string() } else { self.java.iter().map(|j| format!("Java {} ({})", j.major, j.vendor)).collect::<Vec<_>>().join(", ") })),
            ]
            .spacing(3);
            for d in &r.diagnoses {
                c = c.push(text(format!("•  {d}")).size(12.5));
            }
            sys = sys.push(c);
        }

        // ── small cards
        let pill = |label: &'a str, on: bool, v: &'a str| button(text(label).size(11.5).font(theme::bold())).padding([5, 12]).style(theme::gchip(on)).on_press(Msg::Grid(v.to_string()));
        let appearance = card(
            "Appearance",
            column![
                column![text("Grid density").size(12).font(theme::bold()).color(theme::MUTED), row![pill("Comfortable", self.grid == "comfortable", "comfortable"), pill("Compact", self.grid == "compact", "compact")].spacing(6)].spacing(6),
                column![text("Lite mode").size(12).font(theme::bold()).color(theme::MUTED), row![toggler(self.lite).size(20).on_toggle(Msg::Lite), muted("Turns off glass blur & animations for low-end GPUs".into())].spacing(10).align_y(iced::Center)].spacing(6),
            ]
            .spacing(14)
            .into(),
        );
        let mut gchips = row![].spacing(6);
        for g in &self.groups {
            gchips = gchips.push(container(row![text(g.clone()).size(11.5), button(ico("x", theme::MUTED)).padding([0, 2]).style(theme::ghost_btn).on_press(Msg::RemoveGroup(g.clone()))].spacing(4).align_y(iced::Center)).padding([3, 8]).style(theme::chip));
        }
        let groups = card(
            "Groups",
            column![
                scrollable(gchips).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(3).scroller_width(3))),
                row![text_input("New group", &self.new_group).style(theme::search_input).padding([8, 11]).size(13).on_input(Msg::NewGroup).on_submit(Msg::AddGroup).width(Fill), btn("Add group", Some(Msg::AddGroup))].spacing(8).align_y(iced::Center),
            ]
            .spacing(10)
            .into(),
        );
        let upd_msg = match (&self.upd, self.upd_busy) {
            (_, true) => "Checking…".to_string(),
            (Some(Err(_)), _) => "Could not check for updates right now.".to_string(),
            (Some(Ok(u)), _) if u.available => format!("Version {} is available (you have {}).", u.latest, u.current),
            (Some(Ok(u)), _) => format!("You are up to date (version {}).", u.current),
            (None, _) => "Checking…".to_string(),
        };
        let mut urow = row![btn(if self.upd_busy { "Checking…" } else { "Check for updates" }, (!self.upd_busy).then_some(Msg::CheckUpd))].spacing(8);
        if matches!(&self.upd, Some(Ok(u)) if u.available) {
            urow = urow.push(primary("Update now", Some("download"), Some(Msg::OpenUpdate)));
        }
        let updates = card(
            "Updates & Publisher",
            column![row![text("Published by ").size(12.5).color(theme::MUTED), text("SoLoMarch").size(12.5).font(theme::bold())], text(upd_msg).size(13), urow, row![toggler(self.auto_upd).size(20).on_toggle(Msg::AutoUpd), muted("Update automatically in the background".into())].spacing(10).align_y(iced::Center)].spacing(8).into(),
        );
        let data = card("Data", button(row![ico("folder", theme::BONE), text("Open SM Craft data folder").size(12.5).font(theme::bold())].spacing(7).align_y(iced::Center)).padding([8, 14]).style(theme::plain_btn).on_press(Msg::OpenData).into());

        // ── advanced (kept from the first Rust port: the old UI had no place for these)
        let adv = card(
            "Advanced",
            column![
                row![
                    column![text("Default min RAM (MB)").size(12).color(theme::MUTED), field("512", &self.min_ram, Msg::MinRam, 140.0)].spacing(4),
                    column![text("Default max RAM (MB)").size(12).color(theme::MUTED), field("4096", &self.max_ram, Msg::MaxRam, 140.0)].spacing(4),
                    column![text("CurseForge API key (optional)").size(12).color(theme::MUTED), field("", &self.cf_key, Msg::CfKey, 320.0)].spacing(4),
                ]
                .spacing(12),
                checkbox(self.close_on_launch).label("Close the launcher when the game starts").on_toggle(Msg::CloseOnLaunch),
                if msauth::builtin_client_id().trim().is_empty() { column![text("Microsoft app (client) ID").size(12).color(theme::MUTED), field("", &self.ms_id, Msg::MsId, 420.0)].spacing(4) } else { column![] },
                primary("Save settings", None, Some(Msg::SaveSettings)),
            ]
            .spacing(10)
            .into(),
        );

        let mut page = column![].spacing(14).width(Fill);
        if let Some(n) = &self.note {
            let (m, stl): (&str, fn(&iced::Theme) -> container::Style) = match n { Ok(m) => (m, theme::diag_info), Err(m) => (m, theme::diag_bad) };
            page = page.push(container(text(m).size(13)).padding([9, 12]).width(Fill).style(stl));
        }
        page = page.push(card("Accounts", acc.into())).push(card("Storage", st.into())).push(card("System scan & diagnosis", sys.into()));

        let sized = |e: Element<'a, Msg>| -> Element<'a, Msg> { container(e).width(iced::Length::Fixed(372.0)).into() };
        let small: Vec<Element<'a, Msg>> = vec![sized(appearance), sized(groups), sized(updates), sized(data)];
        page = page.push(iced::widget::Row::with_children(small).spacing(14).wrap().vertical_spacing(14.0));
        page = page.push(adv);
        scrollable(container(page).padding(iced::Padding { top: 4.0, right: 14.0, bottom: 14.0, left: 0.0 })).height(Fill).into()
    }
}
