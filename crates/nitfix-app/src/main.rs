use nitfix_app::{
    apps,
    tray::{self, Live, Pick},
    ui::{self, Command, Page, State},
};
use nitfix_core::{FeatureId, Invocation, Output, ipc::FeatureState, ipc::SOCKET};
use nitfix_engine::{Engine, EngineHandle, StartError};
use nitfix_platform::{hid, main_thread};
use rune::{
    App, AppHandle, AppSpec, Chrome, LoginItemStatus, QuitKeyEvent, QuitKeyResponse, Tray, TrayEvent, TrayIcon,
    TraySpec, login_item, task,
};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::PathBuf,
    process::ExitCode,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

const APP_ID: &str = "io.github.itsthangtran.nitfix";
/// How long features may take to answer before the menu opens without them.
const MENU_BUDGET: Duration = Duration::from_millis(150);
const INSPECTOR_POLL: Duration = Duration::from_millis(200);
const INSPECTOR_TIMEOUT: Duration = Duration::from_secs(5);
const TRAFFIC_LIGHTS: (f32, f32) = (16.0, 17.0);

/// What the menu, the window and the engine share.
struct Shell {
    app: AppHandle<State>,
    engine: OnceLock<EngineHandle>,
    tray: OnceLock<Tray>,
    login: AtomicBool,
    live: Mutex<Live>,
    awake_icon: AtomicBool,
    /// A thread is following the shortcut inspector.
    inspecting: AtomicBool,
}

impl Shell {
    fn live(&self) -> MutexGuard<'_, Live> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn update_menu(&self, features: &[FeatureState]) {
        let (Some(tray), Some(engine)) = (self.tray.get(), self.engine.get()) else { return };
        let menu =
            tray::menu(features, &self.live(), engine.frontmost().as_deref(), self.login.load(Ordering::Relaxed));
        tray.set_menu(menu);
        let awake = tray::shows_awake_icon(features);
        if self.awake_icon.swap(awake, Ordering::Relaxed) != awake
            && let Err(error) = tray_icon(awake).and_then(|icon| tray.set_icon(icon))
        {
            eprintln!("nitfix: the menu bar icon did not change: {error}");
        }
    }

    /// Asks the features what the menu shows. Answers after the budget update the open menu.
    fn open_menu(self: &Arc<Self>) {
        let Some(engine) = self.engine.get() else { return };
        let features = engine.snapshot();
        self.live().forget();
        let (answered, answers) = mpsc::channel();
        for (id, args) in tray::questions(&features, engine.frontmost().as_deref()) {
            let (shell, answered) = (Arc::clone(self), answered.clone());
            engine.run(id, Invocation { args, ..Invocation::default() }, move |result| {
                // A feature that cannot tell, such as one missing a permission, stays unmarked.
                let Ok(Output { text: Some(text), .. }) = result else { return };
                shell.live().answer(id, &text);
                if answered.send(()).is_err()
                    && let Some(engine) = shell.engine.get()
                {
                    shell.update_menu(&engine.snapshot());
                }
            });
        }
        drop(answered);
        let deadline = Instant::now() + MENU_BUDGET;
        while answers.recv_timeout(deadline.saturating_duration_since(Instant::now())).is_ok() {}
        drop(answers);
        self.update_menu(&features);
    }

    fn run_with(&self, id: FeatureId, args: Value) {
        self.run(id, Invocation { args, ..Invocation::default() });
    }

    /// Shows the inspector's findings until detection stops.
    fn follow_inspector(&self) {
        if self.inspecting.swap(true, Ordering::AcqRel) {
            return;
        }
        let ask = |args: Value| -> anyhow::Result<String> {
            let engine = self.engine.get().ok_or_else(|| anyhow::anyhow!("Nitfix is still starting"))?;
            let (tx, rx) = mpsc::channel();
            engine.run(FeatureId::ShortcutInspector, Invocation { args, ..Invocation::default() }, move |result| {
                let _ = tx.send(result);
            });
            Ok(rx.recv_timeout(INSPECTOR_TIMEOUT)??.text.unwrap_or_default())
        };
        loop {
            // The state comes first, so the last look has the final result.
            let found =
                ask(json!({"state": "get"})).and_then(|state| Ok((state == "on", ask(json!({"result": true}))?)));
            let detecting = matches!(found, Ok((true, _)));
            if !detecting {
                self.inspecting.store(false, Ordering::Release);
            }
            match found {
                Ok((_, result)) => self.app.update(move |state, _| state.set_inspection(detecting, &result)),
                Err(error) => {
                    self.app.update(|state, _| state.set_inspection(false, "null"));
                    self.notice(format!("{error:#}"));
                }
            }
            if !detecting {
                return;
            }
            std::thread::sleep(INSPECTOR_POLL);
        }
    }

    fn features_changed(&self, features: Arc<Vec<FeatureState>>) {
        self.update_menu(&features);
        self.app.update(move |state, _| state.set_features(features));
        self.refresh_permissions();
    }

    fn refresh_permissions(&self) {
        let Some(engine) = self.engine.get() else { return };
        let permissions = engine.permissions();
        self.app.update(move |state, _| state.set_permissions(permissions));
    }

    fn login_changed(&self, status: LoginItemStatus) {
        self.login.store(status.is_enabled(), Ordering::Relaxed);
        self.app.update(move |state, _| state.set_login(status));
    }

    fn notice(&self, message: String) {
        self.app.update(move |state, _| state.set_notice(message));
    }

    /// Runs on the menu's thread, so slow work moves to a task.
    fn on_tray(self: &Arc<Self>, event: TrayEvent) {
        match event {
            TrayEvent::Activate { .. } => self.app.open(),
            TrayEvent::MenuOpened => self.open_menu(),
            TrayEvent::Menu(id) => match Pick::from_id(&id) {
                Some(Pick::Run(FeatureId::ShortcutInspector)) => {
                    self.app.update(|state, _| state.show(Page::ShortcutInspector));
                    self.app.open();
                }
                // Other features tell a menu click from a hotkey by the missing arguments.
                Some(Pick::Run(id)) => {
                    let flipped = id == FeatureId::KeepAwake && hid::modifiers().option;
                    self.run_with(id, if flipped { json!({"option": true}) } else { Value::Null });
                }
                Some(Pick::Shortcut(name)) => self.run_with(FeatureId::RunShortcutsMenu, json!({"name": name})),
                Some(Pick::Browser(bundle)) => {
                    self.run_with(
                        FeatureId::DefaultBrowser,
                        json!({"bundle": bundle, "open": hid::modifiers().option}),
                    );
                }
                Some(Pick::Options(id)) => {
                    self.app.update(move |state, tx| state.go_to(id, tx));
                    self.app.open();
                }
                Some(Pick::Settings) => self.app.open(),
                Some(Pick::LaunchAtLogin) => self.dispatch(Command::LaunchAtLogin(!self.login.load(Ordering::Relaxed))),
                Some(Pick::Quit) => self.app.quit(),
                None => {}
            },
            _ => {}
        }
    }

    fn run(&self, id: FeatureId, invocation: Invocation) {
        let Some(engine) = self.engine.get() else { return };
        engine.run(id, invocation, move |result| {
            if let Err(error) = result {
                nitfix_platform::panels::failure(&format!("{} did not work", id.descriptor().title), &error);
            }
        });
    }

    fn dispatch(self: &Arc<Self>, command: Command) {
        let Some(engine) = self.engine.get() else { return };
        match command {
            Command::Enable(id, on) => engine.set_enabled(id, on),
            Command::SetOptions(id, options) => engine.set_options(id, options),
            Command::SetHotkey(id, hotkey) => engine.set_hotkey(id, hotkey),
            Command::AllowPermission(permission) => self.background(move |shell| {
                let Some(engine) = shell.engine.get() else { return };
                engine.request_permission(permission);
                engine.open_permission_settings(permission);
            }),
            Command::Inspect(on) => {
                let shell = Arc::clone(self);
                let args = json!({"state": if on { "on" } else { "off" }});
                engine.run(FeatureId::ShortcutInspector, Invocation { args, ..Invocation::default() }, move |result| {
                    match result {
                        Ok(_) => shell.background(Self::follow_inspector),
                        Err(error) => {
                            shell.app.update(|state, _| state.set_inspection(false, "null"));
                            shell.notice(format!("{error:#}"));
                        }
                    }
                });
            }
            Command::FollowInspector => self.background(Self::follow_inspector),
            Command::RevealApp(path) => self.run_with(FeatureId::ShortcutInspector, json!({"reveal": path})),
            Command::Copy(text) => self.run_with(FeatureId::ShortcutInspector, json!({"copy": text})),
            Command::RefreshPermissions => self.background(Self::refresh_permissions),
            Command::LaunchAtLogin(on) => self.background(move |shell| {
                if let Err(error) = login_item::set_enabled(on) {
                    shell.notice(format!("Could not change launch at login: {error}"));
                }
                shell.login_changed(login_item::status());
            }),
            Command::OpenLoginSettings => self.background(|shell| {
                if let Err(error) = login_item::open_settings() {
                    shell.notice(error.to_string());
                }
            }),
            Command::ImportSettings(paths) => {
                self.run(FeatureId::ImportAppSettings, Invocation { paths, ..Invocation::default() })
            }
            Command::ShowWindow => self.app.open(),
            Command::ReadApp { slot, path } => self.background(move |shell| match apps::bundle_id(&path) {
                Ok(bundle) => shell.app.update(move |state, _| state.add_app(&slot, bundle, apps::display_name(&path))),
                Err(error) => shell.notice(error.to_string()),
            }),
            Command::NameApps(bundles) => self.background(move |shell| {
                let names = bundles
                    .into_iter()
                    .filter_map(|bundle| apps::name_of(&bundle).map(|name| (bundle, name)))
                    .collect();
                shell.app.update(move |state, _| state.name_apps(names));
            }),
        }
    }

    fn background(self: &Arc<Self>, work: impl FnOnce(&Self) + Send + 'static) {
        let shell = Arc::clone(self);
        if let Err(error) = task::spawn("nitfix shell", move || work(&shell)) {
            self.notice(format!("Could not start background work: {error}"));
        }
    }
}

/// True once per user. The marker is separate from the settings, which stay absent until a change.
fn first_launch() -> anyhow::Result<bool> {
    let home = env::var_os("HOME").map(PathBuf::from).ok_or_else(|| anyhow::anyhow!("HOME is not set"))?;
    let marker = home.join(SOCKET).with_file_name("launched");
    if marker.exists() {
        return Ok(false);
    }
    if let Some(folder) = marker.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(marker, "")?;
    Ok(true)
}

fn tray_icon(awake: bool) -> Result<TrayIcon, rune::TrayError> {
    let (small, large): (&[u8], &[u8]) = if awake {
        (include_bytes!("../assets/KeepAwakeTemplate.png"), include_bytes!("../assets/KeepAwakeTemplate@2x.png"))
    } else {
        (
            include_bytes!("../../../assets/MenuBarTemplate.png"),
            include_bytes!("../../../assets/MenuBarTemplate@2x.png"),
        )
    };
    let (small, large) = (TrayIcon::from_png(small)?, TrayIcon::from_png(large)?);
    Ok(small.with_representation(large).point_size(18.0, 18.0).template(true))
}

fn run() -> anyhow::Result<()> {
    let spec = AppSpec::<State> {
        min_size: Some((720.0, 460.0)),
        families: ui::FONTS,
        ..AppSpec::without_init("Nitfix Settings", ui::WINDOW, ui::view)
    };
    let app = App::new(spec)
        .args([])
        .accessory()
        .standard_menus()
        .windowless()
        .release_gpu_when_closed()
        .chrome(Chrome { full_size_content: true, traffic_lights: Some(TRAFFIC_LIGHTS), drag_regions: true })
        .on_close(|state, _| state.leave())
        .on_quit(|state, _| state.leave())
        // A menu bar app has no main menu that would answer Command+Q.
        .on_quit_key(|_, event, tx| match event {
            QuitKeyEvent::Pressed { .. } => {
                tx.quit();
                QuitKeyResponse::Consume
            }
            _ => QuitKeyResponse::PassThrough,
        })
        .on_focus(|state, focused, _| {
            if focused {
                state.refresh();
            }
        })
        .on_open_url(State::open_url)
        .on_open_files(State::open_files)
        .on_reopen(|state, _, _| {
            state.show_window();
            true
        });

    let shell = Arc::new(Shell {
        app: app.handle(),
        engine: OnceLock::new(),
        tray: OnceLock::new(),
        login: AtomicBool::new(false),
        live: Mutex::default(),
        awake_icon: AtomicBool::new(false),
        inspecting: AtomicBool::new(false),
    });
    let app = app.init({
        let shell = Arc::clone(&shell);
        move || State::new(move |command| shell.dispatch(command))
    });

    let on_change = {
        let shell = Arc::clone(&shell);
        move |features| shell.features_changed(features)
    };
    let engine = match Engine::start(on_change) {
        Ok(engine) => engine,
        Err(StartError::AlreadyRunning { pid }) => {
            eprintln!("Nitfix is already running (pid {pid})");
            return Ok(());
        }
        Err(StartError::Other(error)) => return Err(error),
    };
    let first = shell.engine.get_or_init(|| engine.clone()).snapshot();

    let spec = TraySpec::new(APP_ID, "Nitfix", tray_icon(false)?)
        .tooltip("Nitfix")
        .menu(tray::menu(&first, &Live::default(), None, false))
        .menu_on_primary_click(true);
    let on_event = {
        let shell = Arc::clone(&shell);
        move |event| shell.on_tray(event)
    };
    shell.tray.get_or_init({
        let tray = Tray::new(spec, on_event)?;
        || tray
    });
    // The engine may have reported changes before the menu and handle above were in place.
    shell.features_changed(engine.snapshot());
    shell.background(|shell| shell.login_changed(login_item::status()));
    match first_launch() {
        // A window opened before the app has launched ends the app when it closes.
        Ok(true) => {
            let app = shell.app.clone();
            main_thread::run(move || app.open());
        }
        Ok(false) => {}
        Err(error) => eprintln!("nitfix: could not record the first launch: {error:#}"),
    }

    // Every normal quit ends the process inside `try_run`: Command+Q, logout, a quit Apple event and
    // the menu. This hook is the last code that runs then. The call below covers failed starts.
    let last = engine.clone();
    let result = app.on_display_close(move || last.shutdown()).try_run().map_err(anyhow::Error::msg);
    engine.shutdown();
    result
}

fn main() -> ExitCode {
    if !rune::single_instance(APP_ID) {
        return ExitCode::SUCCESS;
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("nitfix: {error:#}");
            ExitCode::FAILURE
        }
    }
}
