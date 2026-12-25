//! The whole engine with fake features and a fake Mac, over a real socket.

use crate::{
    client,
    gate::{Gate, OwnParts, Question},
    handle::{Engine, EngineHandle, Parts, StartError},
    system::{Guard, OnInput, System},
};
use anyhow::{Context, Result, bail};
use nitfix_core::{
    CATALOG, Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Invocation, Key, Kind, Mods, Output, Permission,
    Signal, Verdict,
    ipc::{FeatureState, MenuEntry, Request, Response},
    settings::Hotkey,
};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

const PATIENCE: Duration = Duration::from_secs(10);

/// Short, because a socket path holds only 104 bytes.
pub(crate) struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path =
            PathBuf::from(format!("/tmp/nitfix-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Default)]
struct World {
    granted: Vec<Permission>,
    tap: Option<OnInput>,
    on_lost: Option<Box<dyn FnOnce() + Send>>,
    hotkeys: Vec<(Hotkey, Box<dyn Fn() + Send + Sync>)>,
    refused: Option<Hotkey>,
    /// Checks callers like the real app.
    strict: bool,
    unattended: bool,
    agrees: bool,
    disable_fails: bool,
    log: Vec<String>,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<World>>);

impl Fake {
    fn world(&self) -> MutexGuard<'_, World> {
        self.0.lock().unwrap()
    }

    fn note(&self, line: impl Into<String>) {
        self.world().log.push(line.into());
    }

    fn log(&self) -> Vec<String> {
        self.world().log.clone()
    }

    fn until(&self, what: &str, ready: impl Fn(&mut World) -> bool) -> Result<()> {
        let start = Instant::now();
        while !ready(&mut self.world()) {
            if start.elapsed() > PATIENCE {
                bail!("gave up waiting for {what}");
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    }
}

struct OnDrop<F: FnMut() + Send>(F);

impl<F: FnMut() + Send> Drop for OnDrop<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

impl System for Fake {
    fn granted(&self, permission: Permission) -> bool {
        self.world().granted.contains(&permission)
    }

    fn frontmost(&self) -> Option<String> {
        Some("front.app".into())
    }

    fn tap(&self, on_input: OnInput, on_lost: Box<dyn FnOnce() + Send>) -> Result<Guard> {
        let mut world = self.world();
        world.tap = Some(on_input);
        world.on_lost = Some(on_lost);
        let fake = self.clone();
        Ok(Box::new(OnDrop(move || fake.world().tap = None)))
    }

    fn hotkey(&self, hotkey: Hotkey, on_press: Box<dyn Fn() + Send + Sync>) -> Result<Guard> {
        let mut world = self.world();
        if world.refused == Some(hotkey) {
            bail!("refused");
        }
        world.hotkeys.push((hotkey, on_press));
        let fake = self.clone();
        Ok(Box::new(OnDrop(move || fake.world().hotkeys.retain(|(other, _)| *other != hotkey))))
    }

    fn workspace(&self, _: Box<dyn Fn(Signal) + Send + Sync>) -> Guard {
        Box::new(())
    }

    fn pasteboard(&self, _: Box<dyn Fn(Signal) + Send>) -> Result<Guard> {
        Ok(Box::new(()))
    }

    fn folder(&self, dir: &Path, _: Box<dyn Fn(PathBuf) + Send>) -> Result<Guard> {
        bail!("{} cannot be watched", dir.display())
    }

    fn show_failure(&self, title: &str, error: &anyhow::Error) {
        self.note(format!("alert: {title}: {error:#}"));
    }

    fn finish(&self) {
        self.note("finish");
    }
}

impl Gate for Fake {
    fn admit(&self, stream: &UnixStream) -> Result<()> {
        if self.world().strict { OwnParts::default().admit(stream) } else { Ok(()) }
    }

    fn is_unattended(&self) -> bool {
        self.world().unattended
    }

    fn confirm(&self, question: &Question) -> Result<bool> {
        self.note(&question.title);
        Ok(self.world().agrees)
    }
}

/// Behaves as its options say and writes what happens to the fake's log.
struct Probe {
    id: FeatureId,
    fake: Fake,
}

struct ConsumeFrom(&'static str);

impl InputFilter for ConsumeFrom {
    fn on_input(&mut self, _: &Input, front: Option<&str>) -> Verdict {
        if front == Some(self.0) { Verdict::Consume } else { Verdict::Pass }
    }
}

impl Feature for Probe {
    fn id(&self) -> FeatureId {
        self.id
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.fake.note("enable");
        let options = host.options(self.id);
        match options["enable"].as_str() {
            Some("fail") => bail!("no such setting"),
            Some("panic") => panic!("enable broke"),
            Some("filter") => host.add_filter(self.id, FilterSlot::Normal, Box::new(ConsumeFrom("front.app"))),
            Some("watch") => host.watch(self.id, "/missing".into()),
            Some("timer") => host.wake_after(self.id, Duration::from_millis(1), 7),
            _ => {}
        }
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.fake.note("disable");
        if self.fake.world().disable_fails { bail!("not restored") } else { Ok(()) }
    }

    fn on_signal(&mut self, signal: &Signal, _: &dyn Host) -> Result<()> {
        self.fake.note(match signal {
            Signal::Timer { token } => format!("timer {token}"),
            Signal::Custom { name, data } => format!("{name} {data}"),
            other => format!("{other:?}"),
        });
        Ok(())
    }

    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        match invocation.text.as_deref() {
            Some("panic") => panic!("run broke"),
            Some("args") => self.fake.note(invocation.args.to_string()),
            Some("fail") => bail!("run failed"),
            Some("turn off") => {
                host.set_enabled(self.id, false);
                self.fake.note("still running");
            }
            Some("post") => host.poster(self.id)("posted", json!(1)),
            _ => self.fake.note("run"),
        }
        Ok(Output {
            text: invocation.text.clone().or_else(|| Some(invocation.args.to_string())),
            paths: invocation.paths.clone(),
        })
    }

    fn finder_entries(&mut self, invocation: &Invocation, host: &dyn Host) -> Vec<MenuEntry> {
        if let Some(delay) = host.options(self.id)["delay"].as_u64() {
            std::thread::sleep(Duration::from_millis(delay));
        }
        let title = format!("{} items", invocation.paths.len());
        vec![MenuEntry { id: self.id, title, arg: Value::Null, symbol: None, children: Vec::new() }]
    }
}

struct Setup {
    dir: TempDir,
    fake: Fake,
    engine: EngineHandle,
}

impl Setup {
    fn new(ids: &[FeatureId], settings: Value) -> Result<Self> {
        let dir = TempDir::new()?;
        fs::write(dir.path().join("settings.json"), settings.to_string())?;
        let fake = Fake::default();
        let engine = start(&dir, &fake, ids)?;
        Ok(Self { dir, fake, engine })
    }

    fn ask(&self, request: &Request) -> Result<Response> {
        client::exchange(&self.dir.path().join("s"), request, PATIENCE)
    }

    /// Asks over the socket, so every earlier command has been handled.
    fn state(&self, id: FeatureId) -> Result<FeatureState> {
        match self.ask(&Request::List)? {
            Response::Features { features } => {
                features.into_iter().find(|state| state.id == id).context("feature is missing")
            }
            other => bail!("{other:?}"),
        }
    }

    fn settle(&self, id: FeatureId, what: &str, ready: impl Fn(&FeatureState) -> bool) -> Result<()> {
        let start = Instant::now();
        while !ready(&self.state(id)?) {
            if start.elapsed() > PATIENCE {
                bail!("gave up waiting for {what}");
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    }

    fn saved(&self) -> Result<Value> {
        Ok(serde_json::from_slice(&fs::read(self.dir.path().join("settings.json"))?)?)
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        self.engine.shutdown();
    }
}

fn start(dir: &TempDir, fake: &Fake, ids: &[FeatureId]) -> Result<EngineHandle, StartError> {
    let parts = Parts {
        features: ids.iter().map(|id| Box::new(Probe { id: *id, fake: fake.clone() }) as Box<dyn Feature>).collect(),
        dir: dir.path().to_owned(),
        socket: dir.path().join("s"),
        system: Box::new(fake.clone()),
        gate: Arc::new(fake.clone()),
        poll: Duration::from_millis(5),
    };
    Engine::start_with(parts, Box::new(|_| {}))
}

fn pick(kind: Kind, needs: &[Permission], skip: usize) -> FeatureId {
    CATALOG.iter().filter(|entry| entry.kind == kind && entry.needs == needs).nth(skip).expect("catalog entry").id
}

fn enabled(id: FeatureId, options: Value) -> Value {
    json!({ "features": { id.slug(): { "enabled": true, "options": options } } })
}

fn is_error(response: &Response, text: &str) -> bool {
    matches!(response, Response::Error { message } if message.contains(text))
}

#[test]
fn requests_over_the_socket_reach_the_feature() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let action = pick(Kind::Action, &[], 0);
    let setup = Setup::new(&[action], json!({}))?;
    assert!(matches!(setup.ask(&Request::Ping)?, Response::Pong { pid, .. } if pid == std::process::id()));
    assert_eq!(fs::metadata(setup.dir.path().join("s"))?.permissions().mode() & 0o777, 0o600);
    let invocation = Invocation { paths: vec!["/a b".into()], text: Some("hi".into()), ..Invocation::default() };
    match setup.ask(&Request::Run { id: action, invocation })? {
        Response::Output { output } => {
            assert_eq!(output, Output { text: Some("hi".into()), paths: vec!["/a b".into()] })
        }
        other => bail!("{other:?}"),
    }
    let other = pick(Kind::Action, &[], 1);
    assert!(is_error(
        &setup.ask(&Request::Run { id: other, invocation: Invocation::default() })?,
        "not part of this version"
    ));
    let mut stream = UnixStream::connect(setup.dir.path().join("s"))?;
    std::io::Write::write_all(&mut stream, b"{\"op\":\"nonsense\"}\n")?;
    let mut reply = String::new();
    std::io::Read::read_to_string(&mut stream, &mut reply)?;
    assert!(is_error(&serde_json::from_str(&reply)?, "Unreadable request"));
    Ok(())
}

#[test]
fn a_second_copy_is_refused_and_a_stale_socket_is_replaced() -> Result<()> {
    let setup = Setup::new(&[], json!({}))?;
    let second = start(&setup.dir, &setup.fake, &[]);
    assert!(matches!(second, Err(StartError::AlreadyRunning { pid }) if pid == std::process::id()));
    setup.engine.shutdown();
    drop(std::os::unix::net::UnixListener::bind(setup.dir.path().join("s"))?);
    let third = start(&setup.dir, &setup.fake, &[])?;
    assert!(matches!(setup.ask(&Request::Ping)?, Response::Pong { .. }));
    third.shutdown();
    assert!(!setup.dir.path().join("s").exists());
    Ok(())
}

#[test]
fn quitting_restores_the_mac_but_keeps_the_switch_on() -> Result<()> {
    let (on, off) = (pick(Kind::Behavior, &[], 0), pick(Kind::Behavior, &[], 1));
    let setup = Setup::new(&[on, off], json!({}))?;
    setup.ask(&Request::Enable { id: on, on: true })?;
    setup.ask(&Request::Enable { id: off, on: true })?;
    setup.ask(&Request::Enable { id: off, on: false })?;
    assert_eq!(setup.fake.log(), ["enable", "enable", "disable"]);
    setup.engine.shutdown();
    assert_eq!(setup.fake.log()[3..], ["disable", "finish"]);
    assert_eq!(setup.saved()?["features"][on.slug()]["enabled"], json!(true));
    assert_eq!(setup.saved()?["features"][off.slug()]["enabled"], json!(false));
    let again = start(&setup.dir, &setup.fake, &[on, off])?;
    setup.fake.until("the feature to start again", |world| world.log.len() == 6)?;
    again.shutdown();
    assert_eq!(setup.fake.log()[5..], ["enable", "disable", "finish"]);
    Ok(())
}

#[test]
fn a_failed_enable_is_rolled_back_and_reported() -> Result<()> {
    let id = pick(Kind::Behavior, &[], 0);
    let setup = Setup::new(&[id], enabled(id, json!({"enable": "fail"})))?;
    let state = setup.state(id)?;
    assert!(state.enabled);
    assert_eq!(state.problem.as_deref(), Some("no such setting"));
    assert_eq!(setup.fake.log(), ["enable", "disable"]);
    setup.ask(&Request::SetOptions { id, options: json!({"enable": "watch"}) })?;
    assert_eq!(setup.state(id)?.problem.as_deref(), Some("/missing cannot be watched"));
    setup.ask(&Request::SetOptions { id, options: json!({"enable": "timer"}) })?;
    assert_eq!(setup.state(id)?.problem, None);
    setup.fake.until("the timer", |world| world.log.last().is_some_and(|line| line == "timer 7"))?;
    assert!(is_error(&setup.ask(&Request::SetOptions { id, options: json!([1]) })?, "must be an object"));
    Ok(())
}

#[test]
fn a_panic_stops_one_feature_only() -> Result<()> {
    let (broken, action) = (pick(Kind::Behavior, &[], 0), pick(Kind::Action, &[], 0));
    let setup = Setup::new(&[broken, action], enabled(broken, json!({"enable": "panic"})))?;
    let state = setup.state(broken)?;
    assert!(state.enabled && state.problem.is_some_and(|problem| problem.contains("internal error")));
    let run = |text: &str| Request::Run {
        id: action,
        invocation: Invocation { text: Some(text.into()), ..Invocation::default() },
    };
    assert!(is_error(&setup.ask(&run("panic"))?, "internal error"));
    assert!(setup.state(action)?.problem.is_some());
    assert!(matches!(setup.ask(&run("fine"))?, Response::Output { .. }));
    assert_eq!(setup.state(action)?.problem, None);
    setup.ask(&Request::SetOptions { id: broken, options: json!({}) })?;
    assert_eq!(setup.state(broken)?.problem, None);
    Ok(())
}

#[test]
fn a_feature_waits_for_its_permission_and_loses_it_cleanly() -> Result<()> {
    let id = pick(Kind::Behavior, &[Permission::Accessibility], 0);
    let setup = Setup::new(&[id], enabled(id, json!({"enable": "filter"})))?;
    assert_eq!(setup.state(id)?.problem.as_deref(), Some("Needs permission: Accessibility"));
    // An earlier session may have crashed, so its changes are undone before the wait.
    assert_eq!(setup.fake.log(), ["disable"]);
    assert!(setup.fake.world().tap.is_none());

    setup.fake.world().granted.push(Permission::Accessibility);
    setup.fake.until("the tap", |world| world.tap.is_some())?;
    setup.settle(id, "the feature to run", |state| state.problem.is_none())?;
    let input = Input::MouseMoved { at: (0.0, 0.0) };
    // The filter arrives by message right after the tap starts.
    setup.fake.until("the filter", |world| world.tap.as_mut().is_some_and(|tap| tap(&input) == Verdict::Consume))?;

    setup.fake.world().granted.clear();
    let lost = setup.fake.world().on_lost.take().context("no tap")?;
    lost();
    assert_eq!(setup.state(id)?.problem.as_deref(), Some("Needs permission: Accessibility"));
    assert!(setup.fake.world().tap.is_none());
    assert_eq!(setup.fake.log(), ["disable", "enable", "disable"]);

    setup.fake.world().granted.push(Permission::Accessibility);
    setup.settle(id, "the feature to run again", |state| state.problem.is_none())?;
    setup.ask(&Request::Enable { id, on: false })?;
    setup.state(id)?;
    assert!(setup.fake.world().tap.is_none());
    Ok(())
}

#[test]
fn hotkeys_run_actions_and_bad_ones_are_not_saved() -> Result<()> {
    let (action, other) = (pick(Kind::Action, &[], 0), pick(Kind::Action, &[], 1));
    let setup = Setup::new(&[action, other], json!({}))?;
    let key = |code| Hotkey { key: Key(code), mods: Mods { command: true, ..Mods::default() } };
    setup.fake.world().refused = Some(key(2));
    assert!(is_error(&setup.ask(&Request::SetHotkey { id: action, hotkey: Some(key(2)) })?, "refused"));
    let state = setup.state(action)?;
    assert_eq!((state.hotkey, state.problem.as_deref()), (None, Some("refused")));
    assert!(matches!(setup.ask(&Request::SetHotkey { id: action, hotkey: Some(key(1)) })?, Response::Ok));
    assert_eq!(setup.state(action)?.problem, None);
    assert!(is_error(&setup.ask(&Request::SetHotkey { id: other, hotkey: Some(key(1)) })?, "already used by"));
    (setup.fake.world().hotkeys[0].1)();
    setup.fake.until("the action", |world| world.log == ["run"])?;
    setup.ask(&Request::SetHotkey { id: action, hotkey: None })?;
    assert!(setup.fake.world().hotkeys.is_empty());
    Ok(())
}

#[test]
fn a_disabled_action_still_gets_its_own_messages() -> Result<()> {
    let action = pick(Kind::Action, &[], 0);
    let setup = Setup::new(&[action], json!({}))?;
    setup.ask(&Request::Run {
        id: action,
        invocation: Invocation { text: Some("post".into()), ..Invocation::default() },
    })?;
    setup.fake.until("the message", |world| world.log == ["posted 1"])
}

#[test]
fn the_finder_menu_has_enabled_items_in_order_and_arrives_in_time() -> Result<()> {
    let ids: Vec<_> = (0..4).map(|skip| pick(Kind::FinderItem, &[], skip)).collect();
    let settings = json!({ "features": {
        ids[0].slug(): { "enabled": true },
        ids[2].slug(): { "enabled": true },
        ids[3].slug(): { "enabled": true, "options": { "delay": 1500 } },
    } });
    let mut unordered = ids.clone();
    unordered.reverse();
    let setup = Setup::new(&unordered, settings)?;
    setup.state(ids[0])?;
    let invocation = Invocation { paths: vec!["/x".into(), "/y".into()], ..Invocation::default() };
    let start = Instant::now();
    match setup.ask(&Request::FinderMenu { invocation: invocation.clone() })? {
        Response::Menu { entries } => {
            assert_eq!(entries.iter().map(|entry| entry.id).collect::<Vec<_>>(), [ids[0], ids[2]]);
            assert_eq!(entries[0].title, "2 items");
        }
        other => bail!("{other:?}"),
    }
    assert!(start.elapsed() < Duration::from_millis(1200));
    match setup.ask(&Request::FinderPick { id: ids[0], arg: json!("choice"), invocation: invocation.clone() })? {
        Response::Output { output } => assert_eq!(output.text.as_deref(), Some("\"choice\"")),
        other => bail!("{other:?}"),
    }
    assert!(is_error(&setup.ask(&Request::FinderPick { id: ids[1], arg: Value::Null, invocation })?, "not available"));
    Ok(())
}

#[test]
fn a_feature_can_turn_itself_off_while_it_runs() -> Result<()> {
    let id = pick(Kind::Behavior, &[], 0);
    let setup = Setup::new(&[id], enabled(id, json!({"size": 3})))?;
    let invocation = Invocation { text: Some("turn off".into()), ..Invocation::default() };
    assert!(matches!(setup.ask(&Request::Run { id, invocation })?, Response::Output { .. }));
    assert!(!setup.state(id)?.enabled);
    assert_eq!(setup.fake.log(), ["enable", "still running", "disable"]);
    assert_eq!(setup.saved()?["features"][id.slug()], json!({"enabled": false, "options": {"size": 3}}));
    Ok(())
}

#[test]
fn the_engine_answers_state_requests_of_behaviors() -> Result<()> {
    let (id, locked) = (pick(Kind::Behavior, &[], 0), pick(Kind::Behavior, &[Permission::Accessibility], 0));
    let action = pick(Kind::Action, &[], 0);
    let setup = Setup::new(&[id, locked, action], json!({}))?;
    let ask =
        |id, args: Value| setup.ask(&Request::Run { id, invocation: Invocation { args, ..Invocation::default() } });
    let text = |id, args| match ask(id, args)? {
        Response::Output { output } => output.text.context("no text"),
        other => bail!("{other:?}"),
    };
    for (state, answer) in
        [("get", "off"), ("off", "off"), ("on", "on"), ("on", "on"), ("get", "on"), ("toggle", "off"), ("toggle", "on")]
    {
        assert_eq!(text(id, json!({ "state": state }))?, answer, "{state}");
    }
    assert_eq!(setup.fake.log(), ["enable", "disable", "enable"]);
    assert_eq!(setup.saved()?["features"][id.slug()]["enabled"], json!(true));
    for bad in [json!("maybe"), json!(true), Value::Null] {
        assert!(is_error(&ask(id, json!({ "state": bad }))?, "state must be"));
    }
    assert_eq!(text(id, json!({"size": 1}))?, r#"{"size":1}"#);
    assert_eq!(text(action, json!({"state": "get"}))?, r#"{"state":"get"}"#);

    assert!(is_error(&ask(locked, json!({"state": "on"}))?, "Needs permission: Accessibility"));
    assert_eq!(text(locked, json!({"state": "get"}))?, "on");
    assert_eq!(text(locked, json!({"state": "off"}))?, "off");
    Ok(())
}

#[test]
fn only_failures_nobody_else_shows_become_alerts() -> Result<()> {
    let (item, action) = (pick(Kind::FinderItem, &[], 0), pick(Kind::Action, &[Permission::Accessibility], 0));
    let setup = Setup::new(&[item, action], enabled(item, json!({})))?;
    let invocation = Invocation { text: Some("fail".into()), ..Invocation::default() };
    assert!(is_error(&setup.ask(&Request::Run { id: item, invocation: invocation.clone() })?, "run failed"));
    assert_eq!(setup.fake.log(), ["enable"]);
    assert!(is_error(&setup.ask(&Request::FinderPick { id: item, arg: Value::Null, invocation })?, "run failed"));
    let hotkey = Hotkey { key: Key(1), mods: Mods { command: true, ..Mods::default() } };
    setup.ask(&Request::SetHotkey { id: action, hotkey: Some(hotkey) })?;
    (setup.fake.world().hotkeys[0].1)();
    setup.state(action)?;
    let alert = |id: FeatureId, reason| format!("alert: {} did not work: {reason}", id.descriptor().title);
    assert_eq!(setup.fake.log()[1..], [alert(item, "run failed"), alert(action, "Needs permission: Accessibility")]);
    Ok(())
}

#[test]
fn a_process_outside_the_bundle_is_refused() -> Result<()> {
    let action = pick(Kind::Action, &[], 0);
    let setup = Setup::new(&[action], json!({}))?;
    setup.fake.world().strict = true;
    for request in [Request::Ping, Request::List, Request::Run { id: action, invocation: Invocation::default() }] {
        assert!(is_error(&setup.ask(&request)?, "only accepts requests from its own extensions"));
    }
    // The answer comes without a request.
    let mut reply = String::new();
    std::io::Read::read_to_string(&mut UnixStream::connect(setup.dir.path().join("s"))?, &mut reply)?;
    assert!(is_error(&serde_json::from_str(&reply)?, "own extensions"));
    assert!(setup.fake.log().is_empty());
    Ok(())
}

#[test]
fn services_and_finder_items_run_only_while_turned_on() -> Result<()> {
    let ids = [pick(Kind::Service, &[], 0), pick(Kind::FinderItem, &[], 0)];
    let setup = Setup::new(&ids, json!({}))?;
    for id in ids {
        let run = Request::Run { id, invocation: Invocation::default() };
        assert!(is_error(&setup.ask(&run)?, "Turn on"));
        setup.ask(&Request::Enable { id, on: true })?;
        assert!(matches!(setup.ask(&run)?, Response::Output { .. }));
    }
    assert_eq!(setup.fake.log(), ["enable", "run", "enable", "run"]);
    Ok(())
}

#[test]
fn menu_items_behind_shortcuts_actions_run_while_turned_off() -> Result<()> {
    let behind =
        [FeatureId::ServiceToggleHiddenFiles, FeatureId::FinderMenuFolderColor, FeatureId::ServiceRenameWithAi];
    let other = FeatureId::ServiceCopyPath;
    let ids: Vec<_> = behind.into_iter().chain([other]).collect();
    let setup = Setup::new(&ids, json!({}))?;
    setup.fake.world().granted.extend([Permission::Accessibility, Permission::Automation]);
    let run = |id| setup.ask(&Request::Run { id, invocation: Invocation::default() });
    for id in behind {
        assert!(matches!(run(id)?, Response::Output { .. }), "{}", id.slug());
    }
    assert!(is_error(&run(other)?, "Turn on"));
    assert_eq!(setup.fake.log(), ["run", "run", "run"]);
    Ok(())
}

#[test]
fn dangerous_requests_from_the_socket_need_the_user() -> Result<()> {
    let (import, reset, browser) =
        (FeatureId::ImportAppSettings, FeatureId::ResetAppPermissions, FeatureId::DefaultBrowser);
    let setup = Setup::new(&[import, reset, browser], json!({}))?;
    setup.fake.world().granted.push(Permission::FullDiskAccess);
    let ask = |id, args: Value| {
        setup.fake.world().log.clear();
        let invocation = Invocation { text: Some("args".into()), args, ..Invocation::default() };
        setup.ask(&Request::Run { id, invocation }).map(|response| (response, setup.fake.log()))
    };
    let app = json!({"app": "test.none"});
    let change = json!({"bundle": "test.none"});
    let reset_question = "Reset the privacy permissions of test.none?";
    let browser_question = "Make test.none your default browser?";
    for (id, args, question) in [(reset, &app, reset_question), (browser, &change, browser_question)] {
        let (response, log) = ask(id, args.clone())?;
        assert!(is_error(&response, "Cancelled"));
        assert_eq!(log, [question]);
    }
    setup.fake.world().agrees = true;
    assert_eq!(ask(reset, app.clone())?.1, [reset_question.to_owned(), app.to_string()]);
    assert_eq!(ask(browser, json!({"list": true}))?.1, [r#"{"list":true}"#]);
    assert_eq!(ask(import, json!({"confirm": false}))?.1, ["{}"]);
    setup.fake.world().unattended = true;
    assert_eq!(ask(import, json!({"confirm": false}))?.1, [r#"{"confirm":false}"#]);
    assert_eq!(ask(reset, app.clone())?.1, [app.to_string()]);
    Ok(())
}

#[test]
fn turning_a_feature_off_restores_it_even_when_it_is_not_running() -> Result<()> {
    let waiting = pick(Kind::Behavior, &[Permission::Accessibility], 0);
    let failed = pick(Kind::Behavior, &[], 0);
    let settings = json!({ "features": {
        waiting.slug(): { "enabled": true },
        failed.slug(): { "enabled": true, "options": { "enable": "fail" } },
    } });
    let setup = Setup::new(&[waiting, failed], settings)?;
    assert!(setup.state(waiting)?.problem.is_some());
    for id in [waiting, failed] {
        setup.fake.world().log.clear();
        setup.ask(&Request::Enable { id, on: false })?;
        setup.ask(&Request::Enable { id, on: false })?;
        assert_eq!(setup.fake.log(), ["disable"], "{}", id.slug());
        assert_eq!(setup.state(id)?.problem, None);
    }
    Ok(())
}

#[test]
fn a_crash_is_cleaned_up_once_when_the_permission_is_gone_at_relaunch() -> Result<()> {
    let id = pick(Kind::Behavior, &[Permission::Accessibility], 0);
    let crashed = Setup::new(&[id], json!({}))?;
    crashed.fake.world().granted.push(Permission::Accessibility);
    crashed.ask(&Request::Enable { id, on: true })?;
    assert_eq!(crashed.fake.log(), ["enable"]);

    // The first engine never shuts down before the second starts from its settings.
    for (fails, at_quit) in [(false, &["finish"][..]), (true, &["disable", "finish"])] {
        let (dir, fake) = (TempDir::new()?, Fake::default());
        fs::write(dir.path().join("settings.json"), crashed.saved()?.to_string())?;
        fake.world().disable_fails = fails;
        let engine = start(&dir, &fake, &[id])?;
        let next = Setup { dir, fake, engine };
        next.ask(&Request::SetOptions { id, options: json!({"size": 1}) })?;
        next.settle(id, "the feature to wait", |state| state.problem.is_some())?;
        // Several rounds of the permission poll.
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(next.fake.log(), ["disable"]);
        next.engine.shutdown();
        assert_eq!(&next.fake.log()[1..], at_quit);
    }
    Ok(())
}

#[test]
fn a_tap_lost_with_the_permission_intact_comes_back() -> Result<()> {
    let id = pick(Kind::Behavior, &[Permission::Accessibility], 0);
    let setup = Setup::new(&[id], json!({}))?;
    setup.fake.world().granted.push(Permission::Accessibility);
    setup.ask(&Request::SetOptions { id, options: json!({"enable": "filter"}) })?;
    setup.ask(&Request::Enable { id, on: true })?;
    setup.fake.until("the tap", |world| world.on_lost.is_some())?;
    let lost = setup.fake.world().on_lost.take().context("no tap")?;
    lost();
    setup.fake.until("a new tap", |world| world.on_lost.is_some() && world.tap.is_some())?;
    setup.settle(id, "the feature to run again", |state| state.problem.is_none())?;
    assert_eq!(setup.fake.log(), ["enable", "disable", "enable"]);
    Ok(())
}
