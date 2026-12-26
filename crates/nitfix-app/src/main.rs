use nitfix_app::{
    apps,
    tray::{self, Pick},
    ui::{self, Command, State},
};
use nitfix_core::{FeatureId, Invocation, Output, ipc::FeatureState};
use nitfix_engine::{Engine, EngineHandle, StartError};
use nitfix_platform::{finder_extension, main_thread, panels};
use rune::{
    App, AppHandle, AppSpec, Chrome, LoginItemStatus, QuitKeyEvent, QuitKeyResponse, Tray, TrayEvent, TrayIcon,
    TraySpec, login_item, task,
};
use serde_json::json;
use std::{
    collections::HashSet,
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
const ACCESS_POLL: Duration = Duration::from_secs(1);

/// What the menu, the window and the engine share.
struct Shell {
    app: AppHandle<State>,
    engine: OnceLock<EngineHandle>,
    tray: OnceLock<Tray>,
    login: AtomicBool,
    /// Features that answered that they are on, since the menu last opened.
    on: Mutex<HashSet<FeatureId>>,
    /// The permission step is on screen.
    watching: AtomicBool,
}

impl Shell {
    fn on(&self) -> MutexGuard<'_, HashSet<FeatureId>> {
        self.on.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn update_menu(&self, features: &[FeatureState]) {
        let Some(tray) = self.tray.get() else { return };
        tray.set_menu(tray::menu(features, &self.on(), self.login.load(Ordering::Relaxed)));
    }

    /// Asks the features what the menu shows. Answers after the budget update the open menu.
    fn open_menu(self: &Arc<Self>) {
        let Some(engine) = self.engine.get() else { return };
        let features = engine.snapshot();
        self.on().clear();
        let (answered, answers) = mpsc::channel();
        for id in tray::questions(&features) {
            let (shell, answered) = (Arc::clone(self), answered.clone());
            let invocation = Invocation { args: json!({"state": "get"}), ..Invocation::default() };
            engine.run(id, invocation, move |result| {
                // A feature that cannot tell stays unmarked.
                let Ok(Output { text: Some(text), .. }) = result else { return };
                if text == "on" {
                    shell.on().insert(id);
                }
                if answered.send(()).is_err()
                    && let Some(engine) = shell.engine.get()
                {
                    shell.update_menu(&engine.snapshot());
                }
            });
        }
        drop(answered);
        let deadline = Instant::now() + MENU_BUDGET;
        main_thread::finish_deactivating(Duration::from_millis(100));
        while answers.recv_timeout(deadline.saturating_duration_since(Instant::now())).is_ok() {}
        drop(answers);
        self.update_menu(&features);
    }

    fn features_changed(self: &Arc<Self>, features: Arc<Vec<FeatureState>>) {
        self.update_menu(&features);
        self.app.update(move |state, _| state.set_features(features));
        self.background(Self::refresh_access);
    }

    /// Asks the main thread about the extension, so it must not run there or hold up the engine.
    fn refresh_access(&self) {
        let Some(engine) = self.engine.get() else { return };
        let allowed =
            engine.permissions().into_iter().filter_map(|(permission, on)| on.then_some(permission)).collect();
        // Nothing useful can be offered when macOS does not answer.
        let extension = finder_extension::is_enabled().unwrap_or(true);
        self.app.update(move |state, _| state.set_access(allowed, extension));
    }

    fn watch_access(&self) {
        while self.watching.load(Ordering::Relaxed) {
            self.refresh_access();
            std::thread::sleep(ACCESS_POLL);
        }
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
                Some(Pick::Run(id)) => self.run(id),
                Some(Pick::Settings) => self.app.open(),
                Some(Pick::LaunchAtLogin) => self.dispatch(Command::LaunchAtLogin(!self.login.load(Ordering::Relaxed))),
                Some(Pick::Quit) => self.app.quit(),
                None => {}
            },
            _ => {}
        }
    }

    fn run(&self, id: FeatureId) {
        let Some(engine) = self.engine.get() else { return };
        engine.run(id, Invocation::default(), move |result| {
            if let Err(error) = result {
                panels::failure(&format!("{} did not work", id.descriptor().title), &error);
            }
        });
    }

    fn dispatch(self: &Arc<Self>, command: Command) {
        let Some(engine) = self.engine.get() else { return };
        match command {
            Command::TurnOn(ids) => engine.turn_on(ids),
            Command::Enable(id, on) => engine.set_enabled(id, on),
            Command::SetOptions(id, options) => engine.set_options(id, options),
            Command::SetHotkey(id, hotkey) => engine.set_hotkey(id, hotkey),
            Command::AllowPermission(permission) => self.background(move |shell| {
                let Some(engine) = shell.engine.get() else { return };
                engine.request_permission(permission);
                engine.open_permission_settings(permission);
            }),
            Command::ShowFinderExtension => self.background(|shell| {
                if let Err(error) = finder_extension::show_settings() {
                    shell.notice(format!("{error:#}"));
                }
            }),
            Command::RefreshAccess => self.background(Self::refresh_access),
            Command::WatchAccess(on) => {
                self.watching.store(on, Ordering::Relaxed);
                if on {
                    self.background(Self::watch_access);
                }
            }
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

fn tray_icon() -> Result<TrayIcon, rune::TrayError> {
    let small = TrayIcon::from_png(include_bytes!("../../../assets/MenuBarTemplate.png"))?;
    let large = TrayIcon::from_png(include_bytes!("../../../assets/MenuBarTemplate@2x.png"))?;
    Ok(small.with_representation(large).point_size(18.0, 18.0).template(true))
}

fn run() -> anyhow::Result<()> {
    let first_run = nitfix_engine::is_first_run();
    let spec = AppSpec::<State> {
        min_size: Some((480.0, 400.0)),
        families: ui::FONTS,
        ..AppSpec::without_init("Nitfix", ui::WINDOW, ui::view)
    };
    let app = App::new(spec)
        .args([])
        .accessory()
        .standard_menus()
        .windowless()
        // Rune draws under the title bar unless told otherwise.
        .chrome(Chrome { full_size_content: false, ..Chrome::DEFAULT })
        // Leave out `release_gpu_when_closed`: it corrupts the hidden view of this Rune version at the next update.
        .on_close(|state, _| state.leave())
        .on_quit(|state, _| state.leave())
        // A menu bar app has no main menu that would answer Command+Q.
        .on_quit_key(|_, event, tx| match event {
            QuitKeyEvent::Pressed => {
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
        .on_reopen(|state, _, _| {
            state.show_window();
            true
        });

    let shell = Arc::new(Shell {
        app: app.handle(),
        engine: OnceLock::new(),
        tray: OnceLock::new(),
        login: AtomicBool::new(false),
        on: Mutex::default(),
        watching: AtomicBool::new(false),
    });
    let app = app.init({
        let shell = Arc::clone(&shell);
        move || State::new(first_run, move |command| shell.dispatch(command))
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

    let spec = TraySpec::new(APP_ID, "Nitfix", tray_icon()?)
        .tooltip("Nitfix")
        .menu(tray::menu(&first, &HashSet::new(), false))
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
    if first_run {
        shell.app.open();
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
