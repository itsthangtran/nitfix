//! Quits or hides chosen apps some time after the person left them.

use crate::{
    common::{Options, app, background, choice, number, switch},
    desktop,
};
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host, Signal, settings::OptionSpec};
use nitfix_platform::{apps, log, tcc};
use serde_json::json;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

const ID: FeatureId = FeatureId::AutoQuitApps;
/// How soon a paused rule looks again.
const RECHECK: Duration = Duration::from_secs(20);
/// Empty rows that Settings offers after the used ones.
const SPARE_ROWS: usize = 1;
const MIN_ROWS: usize = 3;

#[derive(Clone, Debug, PartialEq)]
struct Rule {
    bundle: String,
    quit: bool,
    after: Duration,
    ignore_media: bool,
}

/// Rules are stored as numbered rows: `app-1`, `action-1`, `minutes-1`, `ignore-media-1`.
fn rules(options: &Options) -> Vec<Rule> {
    (1..=options.rows("app-"))
        .filter_map(|row| {
            Some(Rule {
                bundle: options.app(&format!("app-{row}"))?,
                quit: options.text(&format!("action-{row}"), "quit") != "hide",
                after: Duration::from_secs_f64(
                    options.number(&format!("minutes-{row}"), 3.0).clamp(1.0, 24.0 * 60.0) * 60.0,
                ),
                ignore_media: options.flag(&format!("ignore-media-{row}"), false),
            })
        })
        .collect()
}

/// When each watched app was left. An app that was handled waits for the next visit.
#[derive(Default)]
struct Clock {
    left: HashMap<String, Left>,
}

struct Left {
    at: Instant,
    /// Set while a due rule is paused or being carried out.
    not_before: Instant,
}

impl Left {
    fn due(&self, rule: &Rule) -> Instant {
        (self.at + rule.after).max(self.not_before)
    }
}

impl Clock {
    fn enter(&mut self, bundle: &str) {
        self.left.remove(bundle);
    }

    fn leave(&mut self, bundle: &str, now: Instant) {
        self.left.insert(bundle.to_owned(), Left { at: now, not_before: now });
    }

    /// The rules to carry out now. They count as due again after [`RECHECK`] unless handled.
    fn take_due(&mut self, rules: &[Rule], now: Instant) -> Vec<Rule> {
        let due: Vec<Rule> = rules
            .iter()
            .filter(|rule| self.left.get(&rule.bundle).is_some_and(|left| left.due(rule) <= now))
            .cloned()
            .collect();
        for rule in &due {
            if let Some(left) = self.left.get_mut(&rule.bundle) {
                left.not_before = now + RECHECK;
            }
        }
        due
    }

    /// Time until the next rule is due, counting from now.
    fn next(&self, rules: &[Rule], now: Instant) -> Option<Duration> {
        rules
            .iter()
            .filter_map(|rule| Some(self.left.get(&rule.bundle)?.due(rule).saturating_duration_since(now)))
            .min()
    }
}

/// What records right now. Asking takes a while, so a worker does it.
struct Media {
    camera_or_screen: bool,
    microphone: Vec<String>,
}

impl Media {
    fn read() -> Self {
        let known = |result: Result<bool>| {
            result.unwrap_or_else(|error| {
                log::error(format_args!("{}: {error:#}", ID.slug()));
                // Quitting an app in a call is worse than keeping one too long.
                true
            })
        };
        Self {
            camera_or_screen: known(tcc::camera_in_use()) || known(tcc::screen_captured()),
            microphone: tcc::microphone_users().unwrap_or_default(),
        }
    }

    fn pauses(&self, rule: &Rule) -> bool {
        // Helpers such as `com.google.Chrome.helper` record for their app.
        let own = |user: &String| {
            user.strip_prefix(&rule.bundle).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        !rule.ignore_media && (self.camera_or_screen || self.microphone.iter().any(own))
    }
}

#[derive(Default)]
pub struct AutoQuit {
    rules: Vec<Rule>,
    clock: Clock,
    rows: usize,
}

impl AutoQuit {
    fn schedule(&self, host: &dyn Host) {
        if let Some(delay) = self.clock.next(&self.rules, Instant::now()) {
            host.wake_after(ID, delay + Duration::from_millis(50), 0);
        }
    }
}

impl Feature for AutoQuit {
    fn id(&self) -> FeatureId {
        ID
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let options = Options::load(host, ID);
        self.rules = rules(&options);
        self.rows = options.rows("app-");
        let (now, running) = (Instant::now(), apps::running());
        self.clock.left.retain(|bundle, _| self.rules.iter().any(|rule| rule.bundle == *bundle));
        for rule in &self.rules {
            let waiting = running.iter().any(|app| app.bundle == rule.bundle && !app.active);
            if waiting && !self.clock.left.contains_key(&rule.bundle) {
                self.clock.leave(&rule.bundle, now);
            }
        }
        self.schedule(host);
        Ok(())
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        self.clock = Clock::default();
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        let watched = |bundle: &str| self.rules.iter().any(|rule| rule.bundle == *bundle);
        match signal {
            Signal::AppActivated { bundle, .. } | Signal::AppTerminated { bundle, .. } => self.clock.enter(bundle),
            Signal::AppDeactivated { bundle, .. } | Signal::AppLaunched { bundle, .. } if watched(bundle) => {
                // An app that launches in front reports its activation as well, in either order.
                if apps::frontmost().is_none_or(|front| front.bundle != *bundle) {
                    self.clock.leave(bundle, Instant::now());
                    self.schedule(host);
                }
            }
            Signal::Timer { .. } => {
                let due = self.clock.take_due(&self.rules, Instant::now());
                self.schedule(host);
                if due.is_empty() {
                    return Ok(());
                }
                let post = host.poster(ID);
                background(ID, move || {
                    let media = Media::read();
                    for rule in due {
                        if media.pauses(&rule) {
                            continue;
                        }
                        // Handled, whatever happens: an app that shows a save question is not asked again.
                        post("handled", json!(rule.bundle));
                        if let Err(error) = act(&rule) {
                            log::info(format_args!("{} was not quit or hidden: {error:#}", rule.bundle));
                        }
                    }
                    Ok(())
                });
            }
            Signal::Custom { name: "handled", data } => self.clock.enter(data.as_str().unwrap_or_default()),
            _ => {}
        }
        Ok(())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        (1..=(self.rows + SPARE_ROWS).max(MIN_ROWS))
            .flat_map(|row| {
                [
                    app(&format!("app-{row}"), &format!("App {row}")),
                    choice(&format!("action-{row}"), "Action", "quit", &[("quit", "Quit"), ("hide", "Hide")]),
                    number(&format!("minutes-{row}"), "After", 3.0, (1.0, 1440.0, 1.0), "min"),
                    switch(
                        &format!("ignore-media-{row}"),
                        "Also while the camera, microphone or screen is recorded",
                        false,
                    ),
                ]
            })
            .collect()
    }
}

fn act(rule: &Rule) -> Result<()> {
    for app in apps::find(&rule.bundle).iter().filter(|app| app.regular && !app.active) {
        if rule.quit {
            desktop::quit(app)?;
        } else if !app.hidden {
            desktop::hide(app.pid)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    fn rule(bundle: &str, minutes: u32) -> Rule {
        Rule { bundle: bundle.into(), quit: true, after: MINUTE * minutes, ignore_media: false }
    }

    #[test]
    fn rows_become_rules_and_unfinished_rows_are_skipped() {
        let options = Options::from(json!({
            "app-1": "com.chat", "app-2": "", "app-3": "com.mail", "action-3": "hide", "minutes-3": 9000, "ignore-media-3": true,
        }));
        let hide = Rule { bundle: "com.mail".into(), quit: false, after: MINUTE * 1440, ignore_media: true };
        assert_eq!(rules(&options), [rule("com.chat", 3), hide]);
        assert!(rules(&Options::default()).is_empty());
    }

    #[test]
    fn the_time_starts_over_after_each_visit() {
        let (rules, start, mut clock) = ([rule("a", 3), rule("b", 10)], Instant::now(), Clock::default());
        clock.leave("a", start);
        clock.leave("b", start);
        assert_eq!(clock.next(&rules, start + MINUTE), Some(MINUTE * 2));
        assert!(clock.take_due(&rules, start + MINUTE * 2).is_empty());
        clock.enter("a");
        assert!(clock.take_due(&rules, start + MINUTE * 5).is_empty());
        clock.leave("a", start + MINUTE * 5);
        assert_eq!(clock.take_due(&rules, start + MINUTE * 8), rules[..1]);
        // Paused rules come back after a while, handled ones only after another visit.
        assert_eq!(clock.next(&rules, start + MINUTE * 8), Some(RECHECK));
        assert!(clock.take_due(&rules, start + MINUTE * 8).is_empty());
        assert_eq!(clock.take_due(&rules, start + MINUTE * 10), rules);
        clock.enter("a");
        assert_eq!(clock.take_due(&rules, start + MINUTE * 20), rules[1..]);
    }

    #[test]
    fn recording_pauses_only_the_rules_it_concerns() {
        let quiet = Media {
            camera_or_screen: false,
            microphone: vec!["com.google.Chrome.helper".into(), "com.mailbox".into()],
        };
        assert!(quiet.pauses(&rule("com.google.Chrome", 1)));
        assert!(!quiet.pauses(&rule("com.mail", 1)));
        assert!(!quiet.pauses(&Rule { ignore_media: true, ..rule("com.google.Chrome", 1) }));
        let call = Media { camera_or_screen: true, microphone: Vec::new() };
        assert!(call.pauses(&rule("com.mail", 1)));
        assert!(!call.pauses(&Rule { ignore_media: true, ..rule("com.mail", 1) }));
    }
}
