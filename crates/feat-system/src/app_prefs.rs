//! Hidden settings of Safari, TextEdit and Maps. Each app reads them when it starts, so the
//! user is asked once whether to restart a running app.

use crate::{
    state,
    support::{background, failure},
};
use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, Host, Signal,
    settings::{Control, OptionSpec},
};
use nitfix_platform::{apps, defaults::Domain, system_panes};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread::sleep,
    time::{Duration, Instant},
};

/// Long enough that quitting Nitfix, which restores the setting, never shows the question.
const ASK_DELAY: Duration = Duration::from_millis(1200);
const QUIT_PATIENCE: Duration = Duration::from_secs(120);

/// The value a setting had before Nitfix changed it, kept in a file until it is back.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    /// `Some(None)` means the setting was not set.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "double")]
    prior: Option<Option<Value>>,
    /// Which value the running copy of the app has, as far as the user should be bothered.
    #[serde(default)]
    settled: Option<Settled>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Settled {
    pid: i32,
    value: Value,
}

/// Keeps "was not set" apart from "nothing saved" in JSON.
mod double {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use serde_json::Value;

    pub fn serialize<S: Serializer>(value: &Option<Option<Value>>, out: S) -> Result<S::Ok, S::Error> {
        value.as_ref().and_then(Option::as_ref).serialize(out)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(input: D) -> Result<Option<Option<Value>>, D::Error> {
        Option::deserialize(input).map(Some)
    }
}

impl Saved {
    /// Changes a setting and returns whether it was different.
    pub fn replace(file: &state::File, domain: &Domain, key: &str, value: Option<&Value>) -> Result<bool> {
        let mut saved: Self = file.load()?;
        if saved.prior.is_none() {
            saved.prior = Some(domain.read(key)?);
            file.save(&saved)?;
        }
        domain.write(key, value)
    }

    /// Puts the old value back. Does nothing when there is none.
    pub fn restore(file: &state::File, domain: &Domain, key: &str) -> Result<bool> {
        let mut saved: Self = file.load()?;
        let Some(prior) = saved.prior.take() else { return Ok(false) };
        let changed = domain.write(key, prior.as_ref())?;
        file.save(&saved)?;
        Ok(changed)
    }

    fn settle(file: &state::File, pid: i32, value: &Option<Value>) -> Result<()> {
        let saved: Self = file.load()?;
        file.save(&Self { settled: Some(Settled { pid, value: json!(value) }), ..saved })
    }

    fn needs_restart(&self, pid: i32, value: &Option<Value>) -> bool {
        self.settled.as_ref().is_none_or(|settled| settled.pid != pid || settled.value != json!(value))
    }
}

struct AppPreference {
    id: FeatureId,
    app: &'static str,
    name: &'static str,
    key: &'static str,
    /// The value to set for the given options, `None` to remove the setting.
    value: fn(&Value) -> Option<Value>,
    specs: fn() -> Vec<OptionSpec>,
    /// Counts changes, so only the newest one asks.
    round: Arc<AtomicU64>,
}

impl AppPreference {
    fn file(&self) -> state::File {
        state::File::new(self.id.slug())
    }

    fn domain(&self) -> Domain {
        Domain::container(self.app)
    }

    /// Asks about a restart when the running app still has another value.
    fn offer_restart(&self, host: &dyn Host) -> Result<()> {
        let (rounds, file, domain) = (self.round.clone(), self.file(), self.domain());
        let (app, name, key) = (self.app, self.name, self.key);
        let round = rounds.fetch_add(1, Ordering::Relaxed) + 1;
        background(host, self.id, move || {
            sleep(ASK_DELAY);
            let Some(running) = apps::find(app).into_iter().next() else { return Ok(()) };
            let value = domain.read(key)?;
            if rounds.load(Ordering::Relaxed) != round || !file.load::<Saved>()?.needs_restart(running.pid, &value) {
                return Ok(());
            }
            Saved::settle(&file, running.pid, &value)?;
            let question = format!("Restart {name} now?");
            let reason = format!("The change takes effect the next time {name} opens.");
            if system_panes::ask(&question, &reason, "Restart", "Later")? { restart(app, running.pid) } else { Ok(()) }
        })
    }
}

/// The app may ask about unsaved work first. If the user cancels there, it stays open.
fn restart(app: &str, pid: i32) -> Result<()> {
    apps::terminate(pid, false)?;
    let deadline = Instant::now() + QUIT_PATIENCE;
    while apps::find(app).iter().any(|running| running.pid == pid) {
        if Instant::now() >= deadline {
            return Ok(());
        }
        sleep(Duration::from_millis(200));
    }
    apps::launch(app, true)
}

impl Feature for AppPreference {
    fn id(&self) -> FeatureId {
        self.id
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let value = (self.value)(&host.options(self.id));
        if Saved::replace(&self.file(), &self.domain(), self.key, value.as_ref())? {
            self.offer_restart(host)?;
        }
        Ok(())
    }

    fn disable(&mut self, host: &dyn Host) -> Result<()> {
        if Saved::restore(&self.file(), &self.domain(), self.key)? {
            self.offer_restart(host)?;
        }
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        match signal {
            // It starts with the current value.
            Signal::AppLaunched { bundle, pid } if bundle == self.app => {
                Saved::settle(&self.file(), *pid, &self.domain().read(self.key)?)
            }
            _ => failure(signal),
        }
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        (self.specs)()
    }
}

const SYSTEM_LANGUAGE: &str = "system";

/// Languages the Maps app is translated into.
const LANGUAGES: [(&str, &str); 45] = [
    ("ar", "العربية"),
    ("ca", "Català"),
    ("cs", "Čeština"),
    ("da", "Dansk"),
    ("de", "Deutsch"),
    ("el", "Ελληνικά"),
    ("en", "English"),
    ("en-AU", "English (Australia)"),
    ("en-CA", "English (Canada)"),
    ("en-GB", "English (UK)"),
    ("en-IN", "English (India)"),
    ("en-PH", "English (Philippines)"),
    ("es", "Español"),
    ("es-419", "Español (Latinoamérica)"),
    ("es-US", "Español (Estados Unidos)"),
    ("fi", "Suomi"),
    ("fr", "Français"),
    ("fr-CA", "Français (Canada)"),
    ("he", "עברית"),
    ("hi", "हिन्दी"),
    ("hr", "Hrvatski"),
    ("hu", "Magyar"),
    ("id", "Bahasa Indonesia"),
    ("it", "Italiano"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("ms", "Bahasa Melayu"),
    ("nl", "Nederlands"),
    ("no", "Norsk"),
    ("pl", "Polski"),
    ("pt-BR", "Português (Brasil)"),
    ("pt-PT", "Português (Portugal)"),
    ("ro", "Română"),
    ("ru", "Русский"),
    ("sk", "Slovenčina"),
    ("sl", "Slovenščina"),
    ("sv", "Svenska"),
    ("th", "ไทย"),
    ("tr", "Türkçe"),
    ("uk", "Українська"),
    ("vi", "Tiếng Việt"),
    ("yue-CN", "粤语"),
    ("zh-Hans", "简体中文"),
    ("zh-Hant-HK", "繁體中文（香港）"),
    ("zh-Hant-TW", "繁體中文（台灣）"),
];

fn maps_language(options: &Value) -> Option<Value> {
    let chosen = options.get("language").and_then(Value::as_str)?;
    LANGUAGES.iter().any(|(code, _)| *code == chosen).then(|| json!([chosen]))
}

fn maps_specs() -> Vec<OptionSpec> {
    let choices = [(SYSTEM_LANGUAGE, "System default")].iter().chain(&LANGUAGES);
    vec![OptionSpec {
        key: "language".into(),
        label: "Language".into(),
        control: Control::Choice {
            default: SYSTEM_LANGUAGE.into(),
            choices: choices.map(|(code, name)| ((*code).into(), (*name).into())).collect(),
        },
    }]
}

pub fn features() -> Vec<Box<dyn Feature>> {
    vec![
        Box::new(AppPreference {
            id: FeatureId::SafariDeleteNavigation,
            app: "com.apple.Safari",
            name: "Safari",
            key: "com.apple.Safari.ContentPageGroupIdentifier.WebKit2BackspaceKeyNavigationEnabled",
            value: |_| Some(json!(true)),
            specs: Vec::new,
            round: Arc::default(),
        }),
        Box::new(AppPreference {
            id: FeatureId::TexteditBlankDocument,
            app: "com.apple.TextEdit",
            name: "TextEdit",
            key: "NSShowAppCentricOpenPanelInsteadOfUntitledFile",
            value: |_| Some(json!(false)),
            specs: Vec::new,
            round: Arc::default(),
        }),
        Box::new(AppPreference {
            id: FeatureId::MapsLanguage,
            app: "com.apple.Maps",
            name: "Maps",
            key: "AppleLanguages",
            value: maps_language,
            specs: maps_specs,
            round: Arc::default(),
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    fn folder(name: &str) -> Result<PathBuf> {
        let folder = std::env::temp_dir().canonicalize()?.join(format!("nitfix-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder)?;
        Ok(folder)
    }

    #[test]
    fn the_first_value_comes_back_after_repeated_changes() -> Result<()> {
        let folder = folder("prefs")?;
        let (file, domain) = (state::File::at(&folder, "demo"), Domain::app(folder.join("app").to_string_lossy()));

        domain.write("set", Some(&json!(3)))?;
        assert!(Saved::replace(&file, &domain, "set", Some(&json!(1)))?);
        assert!(!Saved::replace(&file, &domain, "set", Some(&json!(1)))?);
        assert!(Saved::replace(&file, &domain, "set", None)?);
        assert!(Saved::restore(&file, &domain, "set")?);
        assert_eq!(domain.read("set")?, Some(json!(3)));

        // A setting that did not exist is removed again, also after a restart of this process.
        assert!(Saved::replace(&file, &domain, "unset", Some(&json!(true)))?);
        assert_eq!(file.load::<Saved>()?.prior, Some(None));
        assert!(Saved::restore(&file, &domain, "unset")?);
        assert_eq!(domain.read("unset")?, None);

        // Without a saved value there is nothing to restore.
        domain.write("unset", Some(&json!(5)))?;
        assert!(!Saved::restore(&file, &domain, "unset")?);
        assert_eq!(domain.read("unset")?, Some(json!(5)));
        fs::remove_dir_all(&folder)?;
        Ok(())
    }

    #[test]
    fn an_app_is_offered_a_restart_once_per_value() -> Result<()> {
        let folder = folder("settled")?;
        let file = state::File::at(&folder, "demo");
        let on = Some(json!(true));
        assert!(file.load::<Saved>()?.needs_restart(7, &on));
        Saved::settle(&file, 7, &on)?;
        let saved: Saved = file.load()?;
        assert!(!saved.needs_restart(7, &on));
        assert!(saved.needs_restart(7, &None));
        assert!(saved.needs_restart(8, &on));
        assert_eq!(saved.prior, None);
        fs::remove_dir_all(&folder)?;
        Ok(())
    }

    #[test]
    fn maps_follows_the_system_unless_a_known_language_is_set() {
        assert_eq!(maps_language(&Value::Null), None);
        assert_eq!(maps_language(&json!({"language": "system"})), None);
        assert_eq!(maps_language(&json!({"language": "xx"})), None);
        assert_eq!(maps_language(&json!({"language": "ja"})), Some(json!(["ja"])));
    }
}
