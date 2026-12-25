//! Accent colors that macOS reserves for the iMac and the MacBook Neo.

use crate::support::{flag, text};
use anyhow::{Context, Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, Signal};
use nitfix_platform::{
    appearance,
    color_panel::{self, Section, Swatch},
    defaults::{self, Domain},
};
use serde_json::{Map, Value, json};

const SIMULATE: &str = "NSColorSimulateHardwareAccent";
const NUMBER: &str = "NSColorSimulatedHardwareEnclosureNumber";
/// Any of these set by the user wins over the simulated color.
const CHOSEN: [&str; 3] = ["AppleAccentColor", "AppleHighlightColor", "AppleAquaColorVariant"];
const PICKED: &str = "picked";
const DEFAULT: &str = "default";

const fn swatch(id: &'static str, title: &'static str, rgb: [u8; 3]) -> Swatch {
    Swatch { id, title, rgb }
}

const SECTIONS: &[Section] = &[
    (
        "iMac",
        &[
            swatch("imac-yellow", "iMac yellow", [243, 176, 54]),
            swatch("imac-green", "iMac green", [66, 126, 130]),
            swatch("imac-blue", "iMac blue", [80, 119, 145]),
            swatch("imac-pink", "iMac pink", [205, 86, 90]),
            swatch("imac-purple", "iMac purple", [93, 98, 145]),
            swatch("imac-orange", "iMac orange", [239, 128, 86]),
        ],
    ),
    (
        "MacBook Neo",
        &[
            swatch("neo-indigo", "MacBook Neo indigo", [152, 168, 217]),
            swatch("neo-citrus", "MacBook Neo citrus", [181, 214, 90]),
            swatch("neo-blush", "MacBook Neo blush", [255, 127, 153]),
        ],
    ),
];

/// The number macOS gives each case color.
const CASES: [(&str, i64); 9] = [
    ("imac-yellow", 3),
    ("imac-green", 4),
    ("imac-blue", 5),
    ("imac-pink", 6),
    ("imac-purple", 7),
    ("imac-orange", 8),
    ("neo-indigo", 15),
    ("neo-citrus", 16),
    ("neo-blush", 17),
];

/// The preferences of one Mac, so tests can use their own.
struct Accent<'a> {
    domain: Domain,
    host: &'a dyn Host,
}

impl Accent<'_> {
    fn current(&self) -> Result<Option<&'static str>> {
        if !flag(self.domain.read(SIMULATE)?.as_ref(), false) {
            return Ok(None);
        }
        let number = self.domain.read(NUMBER)?.and_then(|value| value.as_i64());
        Ok(CASES.iter().find(|(_, case)| Some(*case) == number).map(|(id, _)| *id))
    }

    fn apply(&self, id: &str) -> Result<()> {
        let number = CASES.iter().find(|(case, _)| *case == id).with_context(|| format!("Unknown color {id}"))?.1;
        if self.host.options(FeatureId::HiddenAccentColors).get("saved").is_none() {
            let mut saved = Map::new();
            for key in CHOSEN {
                saved.insert(key.into(), self.domain.read(key)?.unwrap_or(Value::Null));
            }
            self.host.set_options(FeatureId::HiddenAccentColors, json!({"saved": saved}));
        }
        for key in CHOSEN {
            self.domain.write(key, None)?;
        }
        self.domain.write(NUMBER, Some(&json!(number)))?;
        self.domain.write(SIMULATE, Some(&json!(true)))?;
        Ok(())
    }

    fn reset(&self) -> Result<()> {
        self.domain.write(SIMULATE, None)?;
        self.domain.write(NUMBER, None)?;
        let options = self.host.options(FeatureId::HiddenAccentColors);
        if let Some(saved) = options.get("saved") {
            for key in CHOSEN {
                self.domain.write(key, saved.get(key).filter(|value| !value.is_null()))?;
            }
            self.host.set_options(FeatureId::HiddenAccentColors, Value::Null);
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct HiddenAccent {
    /// AppKit in this process may keep reporting a simulated color after a reset.
    simulated: bool,
}

impl HiddenAccent {
    fn choose(&mut self, id: &str, host: &dyn Host) -> Result<()> {
        let accent = Accent { domain: Domain::global(), host };
        if id == DEFAULT {
            accent.reset()?;
        } else {
            self.check(&accent)?;
            accent.apply(id)?;
            self.simulated = true;
        }
        defaults::notify("AppleColorPreferencesChangedNotification");
        defaults::notify("AppleAquaColorVariantChanged");
        Ok(())
    }

    fn check(&mut self, accent: &Accent) -> Result<()> {
        self.simulated |= flag(accent.domain.read(SIMULATE)?.as_ref(), false);
        if !self.simulated && appearance::has_case_accent() {
            bail!("The built-in color of this Mac cannot be changed");
        }
        Ok(())
    }
}

impl Feature for HiddenAccent {
    fn id(&self) -> FeatureId {
        FeatureId::HiddenAccentColors
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::Custom { name, data } if *name == PICKED => self.choose(data.as_str().unwrap_or(DEFAULT), host),
            _ => Ok(()),
        }
    }

    /// `color` applies one directly. Without it the chooser opens.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let accent = Accent { domain: Domain::global(), host };
        let current = accent.current()?;
        if invocation.args.get("state").and_then(Value::as_str) == Some("get") {
            return Ok(text(current.unwrap_or(DEFAULT)));
        }
        if let Some(color) = invocation.args.get("color").and_then(Value::as_str) {
            self.choose(color, host)?;
            return Ok(text(color));
        }
        self.check(&accent)?;
        let post = host.poster(self.id());
        color_panel::show("Hidden accent colors", SECTIONS, current.map(Into::into), move |id| {
            post(PICKED, json!(id.unwrap_or(DEFAULT)));
        });
        Ok(Output::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::{FilterSlot, InputFilter};
    use std::{cell::RefCell, fs, path::PathBuf, time::Duration};

    #[derive(Default)]
    struct Store(RefCell<Value>);

    impl Host for Store {
        fn add_filter(&self, _: FeatureId, _: FilterSlot, _: Box<dyn InputFilter>) {}
        fn remove_filters(&self, _: FeatureId) {}
        fn poster(&self, _: FeatureId) -> Box<dyn Fn(&'static str, Value) + Send + Sync> {
            Box::new(|_, _| {})
        }
        fn wake_after(&self, _: FeatureId, _: Duration, _: u64) {}
        fn watch(&self, _: FeatureId, _: PathBuf) {}
        fn unwatch(&self, _: FeatureId) {}
        fn set_enabled(&self, _: FeatureId, _: bool) {}
        fn options(&self, _: FeatureId) -> Value {
            self.0.borrow().clone()
        }
        fn set_options(&self, _: FeatureId, value: Value) {
            self.0.replace(value);
        }
        fn invoke(&self, _: FeatureId, _: Invocation) {}
    }

    #[test]
    fn reset_brings_back_the_color_from_before_the_first_choice() -> Result<()> {
        let folder = std::env::temp_dir().canonicalize()?.join(format!("nitfix-accent-{}", std::process::id()));
        fs::create_dir_all(&folder)?;
        let store = Store::default();
        let accent = Accent { domain: Domain::app(folder.join("global").to_string_lossy()), host: &store };
        accent.domain.write("AppleAccentColor", Some(&json!(4)))?;

        accent.apply("imac-green")?;
        accent.apply("neo-citrus")?;
        assert_eq!(accent.current()?, Some("neo-citrus"));
        assert_eq!(accent.domain.read("AppleAccentColor")?, None);
        assert!(accent.apply("neo-silver").is_err());

        accent.reset()?;
        assert_eq!(accent.current()?, None);
        assert_eq!(accent.domain.read("AppleAccentColor")?, Some(json!(4)));
        assert_eq!(accent.domain.read("AppleHighlightColor")?, None);

        // A second reset must not undo a color the user picked in System Settings since.
        accent.domain.write("AppleAccentColor", Some(&json!(6)))?;
        accent.reset()?;
        assert_eq!(accent.domain.read("AppleAccentColor")?, Some(json!(6)));
        fs::remove_dir_all(&folder)?;
        Ok(())
    }

    #[test]
    fn every_swatch_has_a_case_number() {
        let swatches: Vec<_> =
            SECTIONS.iter().flat_map(|(_, swatches)| swatches.iter().map(|swatch| swatch.id)).collect();
        assert_eq!(swatches, CASES.map(|(id, _)| id));
    }
}
