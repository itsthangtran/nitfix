use nitfix_app::ui::{Command, Event, State, questions};
use nitfix_core::{FeatureId, Invocation, Output, ipc::FeatureState};
use nitfix_engine::{Engine, EngineHandle, StartError};
use nitfix_platform::{finder_extension, log, panels, ui};
use serde_json::json;
use std::{
    process::ExitCode,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

/// How long features may take to answer before the menu opens without them.
const MENU_BUDGET: Duration = Duration::from_millis(150);
const ACCESS_POLL: Duration = Duration::from_secs(1);

/// What the window, the menu and the engine share.
struct Shell {
    engine: EngineHandle,
    /// Never held while calling the engine or macOS.
    state: Mutex<State>,
    /// The permission step is on screen.
    watching: AtomicBool,
}

impl Shell {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn model(&self) -> String {
        let model = self.state().model();
        serde_json::to_string(&model).unwrap_or_default()
    }

    /// Changes the state from any thread and shows the result.
    fn update(self: &Arc<Self>, change: impl FnOnce(&mut State)) {
        change(&mut self.state());
        let shell = Arc::clone(self);
        ui::update(move || shell.model());
    }

    /// Runs on the main thread and answers with what to show.
    fn on_event(self: &Arc<Self>, text: &str) -> String {
        match serde_json::from_str(text) {
            Ok(Event::Quit) => self.engine.shutdown(),
            Ok(Event::MenuOpened) => self.ask_features(),
            Ok(Event::Run { id }) => self.run(id),
            Ok(event) => {
                let commands = {
                    let mut state = self.state();
                    state.handle(event);
                    state.take_commands()
                };
                for command in commands {
                    self.dispatch(command);
                }
            }
            Err(error) => log::error(format_args!("the window sent {text}: {error}")),
        }
        self.model()
    }

    /// Asks the features what the menu shows. Answers after the budget update the open menu.
    fn ask_features(self: &Arc<Self>) {
        self.state().forget_answers();
        let (answered, answers) = mpsc::channel();
        for id in questions(&self.engine.snapshot()) {
            let (shell, answered) = (Arc::clone(self), answered.clone());
            let invocation = Invocation { args: json!({"state": "get"}), ..Invocation::default() };
            self.engine.run(id, invocation, move |result| {
                // A feature that cannot tell stays unmarked.
                if let Ok(Output { text: Some(text), .. }) = result
                    && text == "on"
                {
                    shell.state().set_on(id);
                    if answered.send(()).is_err() {
                        shell.update(|_| {});
                    }
                }
            });
        }
        drop(answered);
        let deadline = Instant::now() + MENU_BUDGET;
        while answers.recv_timeout(deadline.saturating_duration_since(Instant::now())).is_ok() {}
    }

    fn run(&self, id: FeatureId) {
        self.engine.run(id, Invocation::default(), move |result| {
            if let Err(error) = result {
                panels::failure(&format!("{} did not work", id.descriptor().title), &error);
            }
        });
    }

    fn dispatch(self: &Arc<Self>, command: Command) {
        match command {
            Command::TurnOn(ids) => self.engine.turn_on(ids),
            Command::Enable(id, on) => self.engine.set_enabled(id, on),
            Command::SetOptions(id, options) => self.engine.set_options(id, options),
            Command::SetHotkey(id, hotkey) => self.engine.set_hotkey(id, hotkey),
            Command::Allow(need) => self.background(move |shell| match need.permission() {
                Some(permission) => {
                    shell.engine.request_permission(permission);
                    shell.engine.open_permission_settings(permission);
                }
                None => {
                    if let Err(error) = finder_extension::show_settings() {
                        shell.update(|state| state.set_notice(format!("{error:#}")));
                    }
                }
            }),
            Command::RefreshAccess => self.background(|shell| {
                shell.refresh_access();
                shell.update(|state| state.set_login(ui::login_item()));
            }),
            Command::WatchAccess(on) => {
                self.watching.store(on, Ordering::Relaxed);
                if on {
                    self.background(|shell| {
                        while shell.watching.load(Ordering::Relaxed) {
                            shell.refresh_access();
                            thread::sleep(ACCESS_POLL);
                        }
                    });
                }
            }
            Command::LaunchAtLogin(on) => self.background(move |shell| {
                let result = ui::set_login_item(on);
                let login = ui::login_item();
                shell.update(|state| {
                    state.set_login(login);
                    if let Err(error) = result {
                        state.set_notice(format!("Could not change launch at login: {error}"));
                    }
                });
            }),
            Command::OpenLoginSettings => ui::open_login_settings(),
        }
    }

    /// Asks the main thread about the extension, so it must not run there or hold up the engine.
    fn refresh_access(self: &Arc<Self>) {
        let permissions = self.engine.permissions().into_iter();
        let allowed = permissions.filter_map(|(permission, on)| on.then_some(permission)).collect();
        // Nothing useful can be offered when macOS does not answer.
        let extension = finder_extension::is_enabled().unwrap_or(true);
        self.update(|state| state.set_access(allowed, extension));
    }

    fn background(self: &Arc<Self>, work: impl FnOnce(&Arc<Self>) + Send + 'static) {
        let shell = Arc::clone(self);
        thread::spawn(move || work(&shell));
    }

    fn features_changed(self: &Arc<Self>, features: Arc<Vec<FeatureState>>) {
        self.update(|state| state.set_features(features));
        self.background(Self::refresh_access);
    }
}

fn run() -> anyhow::Result<()> {
    let first_run = nitfix_engine::is_first_run();
    let shared: Arc<OnceLock<Arc<Shell>>> = Arc::default();
    let on_change = {
        let shared = Arc::clone(&shared);
        move |features| {
            if let Some(shell) = shared.get() {
                shell.features_changed(features);
            }
        }
    };
    // Before anything is on screen, so a second copy never shows an icon.
    let engine = match Engine::start(on_change) {
        Ok(engine) => engine,
        Err(StartError::AlreadyRunning { pid }) => {
            eprintln!("Nitfix is already running (pid {pid})");
            return Ok(());
        }
        Err(StartError::Other(error)) => return Err(error),
    };
    let state = State::new(first_run, engine.snapshot());
    let shell = Arc::new(Shell { engine: engine.clone(), state: Mutex::new(state), watching: AtomicBool::new(false) });
    let shell = shared.get_or_init(|| shell);
    // The engine may have reported changes before the shell was in place.
    shell.features_changed(engine.snapshot());
    shell.background(|shell| shell.update(|state| state.set_login(ui::login_item())));
    let shell = Arc::clone(shell);
    ui::run(move |event| shell.on_event(event));
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("nitfix: {error:#}");
            ExitCode::FAILURE
        }
    }
}
