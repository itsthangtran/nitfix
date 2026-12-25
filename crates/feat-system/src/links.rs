//! Links to the messages selected in Mail and the notes selected in Notes.

use crate::{
    answers,
    support::{background, failure},
};
use anyhow::{Context, Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, Signal};
use nitfix_platform::{apps, pasteboard, paths, process};
use serde_json::Value;
use std::{collections::HashMap, fmt::Write, time::Duration};

const SCRIPT_TIMEOUT: Duration = Duration::from_secs(20);

/// Both scripts return `id, unit separator, title, record separator` for each item.
/// Inside a block for Mail, a variable named `key` cannot be set, so names stay unusual.
const MAIL_SELECTION: &str = r#"tell application id "com.apple.mail"
    set found to ""
    repeat with one in (get selection)
        set theID to message id of one
        if theID is missing value then set theID to ""
        set found to found & theID & (character id 31) & (subject of one) & (character id 30)
    end repeat
end tell
return found"#;

const NOTES_SELECTION: &str = r#"tell application id "com.apple.Notes"
    set found to ""
    repeat with one in (get selection)
        set found to found & (id of one) & (character id 31) & (name of one) & (character id 30)
    end repeat
end tell
return found"#;

#[derive(Clone, Debug, PartialEq)]
struct Link {
    url: String,
    title: String,
}

fn parse(reply: &str) -> Vec<(&str, &str)> {
    reply.split('\u{1e}').filter_map(|item| item.split_once('\u{1f}')).collect()
}

/// Leaves out messages without an id, which nothing can link to.
fn mail_links(reply: &str) -> Vec<Link> {
    let link = |(id, title): (&str, &str)| {
        let id = id.trim().trim_start_matches('<').trim_end_matches('>');
        (!id.is_empty()).then(|| Link { url: format!("message://%3c{}%3e", encode(id)), title: title.into() })
    };
    parse(reply).into_iter().filter_map(link).collect()
}

fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~@".contains(&byte) {
            out.push(char::from(byte));
        } else {
            // Writing to a string cannot fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// The database row in an id such as `x-coredata://STORE/ICNote/p42`.
fn note_row(id: &str) -> Option<u64> {
    id.rsplit_once("/p")?.1.parse().ok()
}

fn note_links(reply: &str, identifiers: &HashMap<u64, String>) -> Vec<Link> {
    let link = |(id, title): (&str, &str)| {
        let identifier = identifiers.get(&note_row(id)?)?;
        Some(Link { url: format!("applenotes:note/{identifier}"), title: title.into() })
    };
    parse(reply).into_iter().filter_map(link).collect()
}

/// Looks up the public identifiers, which Notes only keeps in its database.
fn note_identifiers(reply: &str, timeout: Duration) -> Result<HashMap<u64, String>> {
    let rows: Vec<String> = parse(reply).iter().filter_map(|(id, _)| note_row(id)).map(|row| row.to_string()).collect();
    if rows.is_empty() {
        return Ok(HashMap::new());
    }
    let database = paths::home().join("Library/Group Containers/group.com.apple.notes/NoteStore.sqlite");
    let query = format!(
        "SELECT Z_PK || ' ' || ZIDENTIFIER FROM ZICCLOUDSYNCINGOBJECT WHERE ZIDENTIFIER IS NOT NULL AND Z_PK IN ({})",
        rows.join(",")
    );
    let found = process::run("/usr/bin/sqlite3", &["-readonly", &database.to_string_lossy(), &query], timeout)
        .context("The Notes database could not be read")?;
    Ok(found
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter_map(|(row, id)| Some((row.parse().ok()?, id.into())))
        .collect())
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Rich text apps paste the titles as links, others the plain addresses.
fn html(links: &[Link]) -> String {
    let anchor = |link: &Link| {
        let title = if link.title.trim().is_empty() { &link.url } else { &link.title };
        format!("<a href=\"{}\">{}</a>", escape(&link.url), escape(title))
    };
    format!("<meta charset=\"utf-8\">{}", links.iter().map(anchor).collect::<Vec<_>>().join("<br>"))
}

fn plain(links: &[Link]) -> String {
    links.iter().map(|link| link.url.as_str()).collect::<Vec<_>>().join("\n")
}

fn copy(links: &[Link]) -> Result<()> {
    let (html, plain) = (html(links), plain(links));
    pasteboard::set_data(&[("public.html", html.as_bytes()), ("public.utf8-plain-text", plain.as_bytes())])
}

#[derive(Clone, Copy)]
struct Source {
    id: FeatureId,
    app: &'static str,
    name: &'static str,
    item: &'static str,
}

impl Source {
    fn read(self, timeout: Duration) -> Result<Vec<Link>> {
        let script = if self.id == FeatureId::MailCopyLink { MAIL_SELECTION } else { NOTES_SELECTION };
        let reply = process::osascript(script, &[], timeout)?;
        if reply.is_empty() {
            bail!("Select a {} in {} first", self.item, self.name);
        }
        let links = if self.id == FeatureId::MailCopyLink {
            mail_links(&reply)
        } else {
            note_links(&reply, &note_identifiers(&reply, timeout)?)
        };
        if links.is_empty() {
            bail!("The selected {} has no identifier to link to", self.item);
        }
        Ok(links)
    }
}

impl Feature for Source {
    fn id(&self) -> FeatureId {
        self.id
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        failure(signal)
    }

    /// `mode` is `get` to only read the links, or `copy` to also copy them; the links go to the
    /// caller's ticket. The menu and shortcuts pass no mode, so the app has to be in front.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        if let Some(answer) = answers::poll(&invocation.args) {
            return answer;
        }
        // A script would start the app.
        if apps::find(self.app).is_empty() {
            bail!("{} is not running", self.name);
        }
        let copies = match invocation.args.get("mode").and_then(Value::as_str) {
            Some("get") => false,
            Some("copy") => true,
            Some(mode) => bail!("Unknown mode {mode}. Use get or copy"),
            None if apps::frontmost().is_some_and(|app| app.bundle == self.app) => true,
            None => bail!("Bring {} to the front first", self.name),
        };
        let (source, ticket) = (*self, answers::Ticket::open(&invocation.args));
        background(host, self.id, move || {
            let result = source.read(SCRIPT_TIMEOUT).and_then(|links| {
                if copies {
                    copy(&links)?;
                }
                Ok(plain(&links))
            });
            ticket.close(result)
        })?;
        Ok(Output::default())
    }
}

pub fn features() -> Vec<Box<dyn Feature>> {
    vec![
        Box::new(Source { id: FeatureId::MailCopyLink, app: "com.apple.mail", name: "Mail", item: "message" }),
        Box::new(Source { id: FeatureId::NotesCopyLink, app: "com.apple.Notes", name: "Notes", item: "note" }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_ids_become_encoded_links() {
        let reply = "a+b/c=1@mail.example\u{1f}Hi\u{1e}\u{1f}No id\u{1e}<x@y>\u{1f}Two\nlines\u{1e}";
        let links = mail_links(reply);
        assert_eq!(plain(&links), "message://%3ca%2Bb%2Fc%3D1@mail.example%3e\nmessage://%3cx@y%3e");
        assert_eq!(links[1].title, "Two\nlines");
    }

    #[test]
    fn notes_match_their_database_row() {
        let reply = "x-coredata://AB-CD/ICNote/p42\u{1f}Plan\u{1e}x-coredata://AB-CD/ICNote/p7\u{1f}Gone\u{1e}";
        let links = note_links(reply, &HashMap::from([(42, "933C49CC".into())]));
        assert_eq!(links, [Link { url: "applenotes:note/933C49CC".into(), title: "Plan".into() }]);
        assert_eq!(note_row("x-coredata://AB/ICNote/p1 OR 1"), None);
    }

    #[test]
    fn titles_cannot_break_out_of_the_link() {
        let link = Link { url: "message://%3cx%3e".into(), title: "<b>\"A\" & B".into() };
        assert_eq!(
            html(&[link]),
            "<meta charset=\"utf-8\"><a href=\"message://%3cx%3e\">&lt;b&gt;&quot;A&quot; &amp; B</a>"
        );
        let untitled = Link { url: "message://%3cx%3e".into(), title: " ".into() };
        assert!(html(&[untitled]).ends_with(">message://%3cx%3e</a>"));
    }
}
