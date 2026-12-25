//! Argument parsing and output for `nitfixctl`.

use crate::hotkey;
use anyhow::{Context, Result, bail};
use nitfix_core::{
    FeatureId, Invocation, Permission,
    ipc::{Request, Response},
};
use serde_json::Value;
use std::{fmt::Write as _, path::Path};

pub const USAGE: &str = "\
Usage: nitfixctl <command>

  ping                                      Check that Nitfix is running
  list [--json]                             Show every feature and its state
  enable <slug>                             Turn a feature on
  disable <slug>                            Turn a feature off
  set <slug> <json>                         Replace a feature's options
  hotkey <slug> <key|none>                  Set or clear a hotkey, such as cmd+shift+k
  run <slug> [paths...] [--container dir] [--text t] [--args json]
                                            Run a feature once
  finder-menu [paths...] [--container dir]  Show the Finder menu for a selection
  pick <slug> <arg-json> [paths...] [--container dir]
                                            Run one entry of that menu
  permissions                               Show granted and missing permissions
";

#[derive(Debug)]
pub struct Command {
    pub request: Request,
    pub json: bool,
}

/// `cwd` makes relative paths absolute, since the app runs in another folder.
pub fn parse(args: &[String], cwd: &Path) -> Result<Command> {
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
        ("set", [slug, options]) => Request::SetOptions { id: feature(slug)?, options: value("options", options)? },
        ("hotkey", [slug, key]) => {
            Request::SetHotkey { id: feature(slug)?, hotkey: (key != "none").then(|| hotkey::parse(key)).transpose()? }
        }
        ("run", [slug, rest @ ..]) => Request::Run { id: feature(slug)?, invocation: invocation(rest, cwd)? },
        ("finder-menu", rest) => Request::FinderMenu { invocation: invocation(rest, cwd)? },
        ("pick", [slug, arg, rest @ ..]) => {
            Request::FinderPick { id: feature(slug)?, arg: value("argument", arg)?, invocation: invocation(rest, cwd)? }
        }
        ("permissions", []) => Request::Permissions,
        _ => bail!("{USAGE}"),
    };
    Ok(Command { request, json })
}

fn feature(slug: &str) -> Result<FeatureId> {
    FeatureId::from_slug(slug).with_context(|| format!("unknown feature {slug:?}; run `nitfixctl list` to see them"))
}

fn value(what: &str, text: &str) -> Result<Value> {
    serde_json::from_str(text).with_context(|| format!("the {what} {text:?} is not JSON"))
}

fn invocation(args: &[String], cwd: &Path) -> Result<Invocation> {
    let mut out = Invocation::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--" => {
                out.paths.extend(args.by_ref().map(|path| cwd.join(path)));
            }
            flag @ ("--container" | "--text" | "--args") => {
                let next = args.next().with_context(|| format!("{flag} needs a value"))?;
                match flag {
                    "--container" => out.container = Some(cwd.join(next)),
                    "--text" => out.text = Some(next.clone()),
                    _ => out.args = value("value of --args", next)?,
                }
            }
            flag if flag.starts_with("--") => bail!("unknown option {flag}; put paths that start with - after --"),
            path => out.paths.push(cwd.join(path)),
        }
    }
    Ok(out)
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
            for path in output.paths {
                writeln!(out, "{}", path.display())?;
            }
        }
        Response::Menu { entries } => writeln!(out, "{}", serde_json::to_string_pretty(&entries)?)?,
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
    use serde_json::json;

    fn request(line: &[&str]) -> Result<Value> {
        let args: Vec<String> = line.iter().map(|arg| (*arg).to_owned()).collect();
        Ok(serde_json::to_value(parse(&args, Path::new("/work"))?.request)?)
    }

    #[test]
    fn run_collects_paths_and_options_in_any_order() {
        let slug = CATALOG[0].slug;
        let got = request(&[
            "run",
            slug,
            "a.txt",
            "--text",
            "hi",
            "--args",
            "{\"n\":1}",
            "/abs",
            "--container",
            "dir",
            "--",
            "-odd",
        ]);
        assert_eq!(
            got.unwrap(),
            json!({"op": "run", "id": slug, "invocation": {
                "paths": ["/work/a.txt", "/abs", "/work/-odd"], "container": "/work/dir", "text": "hi", "args": {"n": 1}
            }})
        );
    }

    #[test]
    fn bad_input_never_becomes_a_request() {
        let slug = CATALOG[0].slug;
        for line in [
            &[][..],
            &["enable"],
            &["enable", "no-such-feature"],
            &["set", slug, "{oops"],
            &["run", slug, "--text"],
            &["run", slug, "--txt", "hi"],
            &["hotkey", slug, "k"],
        ] {
            assert!(request(line).is_err(), "{line:?} was accepted");
        }
    }

    #[test]
    fn an_error_response_carries_the_message() {
        let error = render(Response::Error { message: "Turn it on first".into() }, false).unwrap_err();
        assert_eq!(error.to_string(), "Turn it on first");
    }
}
