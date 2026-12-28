//! Argument parsing and output for `nitfixctl`.

use crate::hotkey;
use anyhow::{Context, Result, bail};
use nitfix_core::{
    FeatureId, Permission,
    ipc::{Request, Response},
};
use serde_json::Value;
use std::fmt::Write as _;

pub const USAGE: &str = "\
Usage: nitfixctl <command>

  ping                                      Check that Nitfix is running
  list [--json]                             Show every feature and its state
  enable <slug>                             Turn a feature on
  disable <slug>                            Turn a feature off
  set <slug> <json>                         Replace a feature's options
  hotkey <slug> <key|none>                  Set or clear a hotkey, such as cmd+shift+k
  run <slug>                                Run a feature once
  state <slug>                              Print on or off, or nothing for a feature without a state
  permissions                               Show granted and missing permissions
";

#[derive(Debug)]
pub struct Command {
    pub request: Request,
    pub json: bool,
}

pub fn parse(args: &[String]) -> Result<Command> {
    let Some((name, rest)) = args.split_first() else { bail!("{USAGE}") };
    let mut json = false;
    let request = match (name.as_str(), rest) {
        ("ping", []) => Request::Ping,
        ("list", []) => Request::List,
        ("list", [flag]) if flag == "--json" => {
            json = true;
            Request::List
        }
        ("enable", [slug]) => Request::Enable { id: feature(slug)?, on: true },
        ("disable", [slug]) => Request::Enable { id: feature(slug)?, on: false },
        ("set", [slug, options]) => {
            let options = serde_json::from_str(options).with_context(|| format!("{options:?} is not JSON"))?;
            Request::SetOptions { id: feature(slug)?, options }
        }
        ("hotkey", [slug, key]) => {
            Request::SetHotkey { id: feature(slug)?, hotkey: (key != "none").then(|| hotkey::parse(key)).transpose()? }
        }
        ("run", [slug]) => Request::Run { id: feature(slug)? },
        ("state", [slug]) => Request::State { id: feature(slug)? },
        ("permissions", []) => Request::Permissions,
        _ => bail!("{USAGE}"),
    };
    Ok(Command { request, json })
}

fn feature(slug: &str) -> Result<FeatureId> {
    FeatureId::from_slug(slug).with_context(|| format!("unknown feature {slug:?}; run `nitfixctl list` to see them"))
}

/// The text to print. A refused request is an error carrying the app's message.
pub fn render(response: Response, json: bool) -> Result<String> {
    let mut out = String::new();
    match response {
        Response::Ok => {}
        Response::Pong { version, pid } => writeln!(out, "Nitfix {version} (pid {pid})")?,
        Response::Features { features } if json => writeln!(out, "{}", serde_json::to_string_pretty(&features)?)?,
        Response::Features { features } => {
            for state in features {
                let entry = state.id.descriptor();
                write!(out, "{}  {:<44}{}", if state.enabled { "on " } else { "off" }, entry.slug, entry.title)?;
                if let Some(key) = state.hotkey {
                    write!(out, "  [{}]", hotkey::accelerator(key))?;
                }
                if let Some(problem) = state.problem {
                    write!(out, "  ! {problem}")?;
                }
                out.push('\n');
            }
        }
        Response::Output { output } => {
            if let Some(text) = output.text {
                writeln!(out, "{text}")?;
            }
        }
        Response::State { on } => {
            if let Some(on) = on {
                writeln!(out, "{}", if on { "on" } else { "off" })?;
            }
        }
        Response::Permissions { granted, missing } => {
            for (state, list) in [("granted", granted), ("missing", missing)] {
                for permission in list {
                    writeln!(out, "{state}  {}", permission_slug(permission)?)?;
                }
            }
        }
        Response::Error { message } => bail!(message),
    }
    Ok(out)
}

fn permission_slug(permission: Permission) -> Result<String> {
    match serde_json::to_value(permission)? {
        Value::String(slug) => Ok(slug),
        other => bail!("unexpected permission {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::CATALOG;

    #[test]
    fn bad_input_never_becomes_a_request() {
        let slug = CATALOG[0].slug;
        for line in [
            &[][..],
            &["enable"],
            &["enable", "no-such-feature"],
            &["set", slug, "{oops"],
            &["run", slug, "extra"],
            &["state"],
            &["hotkey", slug, "k"],
        ] {
            let args: Vec<String> = line.iter().map(|arg| (*arg).to_owned()).collect();
            assert!(parse(&args).is_err(), "{line:?} was accepted");
        }
    }

    #[test]
    fn a_state_prints_one_word_or_nothing() {
        for (on, text) in [(Some(true), "on\n"), (Some(false), "off\n"), (None, "")] {
            assert_eq!(render(Response::State { on }, false).unwrap(), text);
        }
    }

    #[test]
    fn an_error_response_carries_the_message() {
        let error = render(Response::Error { message: "Turn it on first".into() }, false).unwrap_err();
        assert_eq!(error.to_string(), "Turn it on first");
    }
}
