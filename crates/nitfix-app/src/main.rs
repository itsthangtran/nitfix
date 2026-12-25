use nitfix_app::{
    apps,
    tray::{self, Pick},
    ui::{self, Command, State},
};
use nitfix_core::{FeatureId, Invocation, ipc::FeatureState, ipc::SOCKET};
use nitfix_engine::{Engine, EngineHandle, StartError};
use rune::{App, AppHandle, AppSpec, Chrome, LoginItemStatus, Tray, TrayEvent, TrayIcon, TraySpec, login_item, task};
use std::{
    env, fs,
    path::PathBuf,
    process::ExitCode,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

const APP_ID: &str = "io.github.itsthangtran.nitfix";
const TRAFFIC_LIGHTS: (f32, f32) = (16.0, 17.0);

/// What the menu, the window and the engine share.
struct Shell {
    app: AppHandle<State>,
    engine: OnceLock<EngineHandle>,
    tray: OnceLock<Tray>,
    login: AtomicBool,
}

impl Shell {
    fn update_menu(&self, features: &[FeatureState]) {
        let (Some(tray), Some(engine)) = (self.tray.get(), self.engine.get()) else { return };
        tray.set_menu(tray::menu(features, engine.frontmost().as_deref(), self.login.load(Ordering::Relaxed)));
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
            TrayEvent::MenuOpened => {
                if let Some(engine) = self.engine.get() {
                    self.update_menu(&engine.snapshot());
                }
            }
            TrayEvent::Menu(id) => match Pick::from_id(&id) {
                Some(Pick::Run(id)) => self.run(id, Invocation::default()),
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
            Command::AllowPermission(permission) => {
                engine.request_permission(permission);
                engine.open_permission_settings(permission);
            }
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

fn tray_icon() -> Result<TrayIcon, rune::TrayError> {
    let large = TrayIcon::from_png(include_bytes!("../../../assets/MenuBarTemplate@2x.png"))?;
    let small = TrayIcon::from_png(include_bytes!("../../../assets/MenuBarTemplate.png"))?;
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
        .on_close(|state, _| state.commit_fields())
        .on_quit(|state, _| state.commit_fields())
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

    let spec = TraySpec::new(APP_ID, "Nitfix", tray_icon()?)
        .tooltip("Nitfix")
        .menu(tray::menu(&first, None, false))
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
        Ok(true) => shell.app.open(),
        Ok(false) => {}
        Err(error) => eprintln!("nitfix: could not record the first launch: {error:#}"),
    }

    let result = app.try_run().map_err(anyhow::Error::msg);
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
