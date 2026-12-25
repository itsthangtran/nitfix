//! Switches macOS already has, reachable from the menu or a shortcut.

use crate::support::toggle;
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output};
use nitfix_platform::{accessibility_display, appearance, function_keys, night_shift, system_panes::beep};

struct Toggle {
    id: FeatureId,
    get: fn() -> Result<bool>,
    set: fn(bool) -> Result<()>,
    /// Beep when the Mac cannot do it.
    beeps: bool,
}

impl Feature for Toggle {
    fn id(&self) -> FeatureId {
        self.id
    }

    fn run(&mut self, invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        let result = (self.get)().and_then(|now| toggle(invocation, now, self.set));
        if result.is_err() && self.beeps {
            beep();
        }
        result
    }
}

pub fn features() -> Vec<Box<dyn Feature>> {
    let toggle = |id, get, set, beeps| Box::new(Toggle { id, get, set, beeps }) as Box<dyn Feature>;
    vec![
        toggle(FeatureId::DarkModeToggle, appearance::dark_mode, appearance::set_dark_mode, false),
        toggle(FeatureId::NightShiftToggle, night_shift::night_shift, night_shift::set_night_shift, true),
        toggle(FeatureId::TrueToneToggle, night_shift::true_tone, night_shift::set_true_tone, true),
        toggle(
            FeatureId::GrayscaleToggle,
            accessibility_display::grayscale,
            accessibility_display::set_grayscale,
            false,
        ),
        toggle(FeatureId::MenuBarAutohideToggle, appearance::menu_bar_hides, appearance::set_menu_bar_hides, false),
        toggle(FeatureId::FunctionKeysToggle, function_keys::standard, function_keys::set_standard, false),
    ]
}
