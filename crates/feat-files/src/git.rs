//! Git items. Reads the repository files directly, because `git` itself may not be installed.

use crate::{
    finder_ui,
    tool::{Form, Look, Spec, Task, made, said},
};
use anyhow::{Context, Result, bail};
use nitfix_core::Output;
use nitfix_platform::apps;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const ROOT: Spec = Spec::new(|task| {
    let repository = Repository::find(&task.place()?).context("This folder is not in a Git repository")?;
    finder_ui::go_to(&repository.root)?;
    Ok(made(vec![repository.root]))
})
.menu(|look| look.entry_if(look.place().and_then(Repository::find).is_some(), "arrow.up.to.line"));
pub const GITHUB: Spec = Spec::new(github_run).menu(|look| {
    let single = look.container.is_some() || look.paths.len() == 1;
    let github = single
        && start(look).and_then(|path| Repository::find(&path)).and_then(|repository| repository.github()).is_some();
    look.entry_if(github, "arrow.up.right.square")
});

/// A selected repository folder counts as inside itself.
fn start(look: &Look) -> Option<PathBuf> {
    match look.one() {
        Some(fact) if fact.form == Form::Folder => Some(fact.path.clone()),
        _ => look.place().map(Path::to_owned),
    }
}

struct Repository {
    root: PathBuf,
    /// Holds `HEAD`. Differs per worktree.
    private: PathBuf,
    /// Holds the config, branches and tags.
    common: PathBuf,
}

impl Repository {
    fn find(place: &Path) -> Option<Self> {
        for root in place.ancestors() {
            let entry = root.join(".git");
            let private = if entry.is_dir() {
                entry
            } else if let Ok(text) = fs::read_to_string(&entry) {
                // Worktrees and submodules point to the real folder.
                root.join(text.strip_prefix("gitdir:")?.trim())
            } else {
                continue;
            };
            if !private.join("HEAD").is_file() {
                continue;
            }
            let common = fs::read_to_string(private.join("commondir"))
                .map_or_else(|_| private.clone(), |text| private.join(text.trim()));
            return Some(Self { root: root.to_owned(), private, common });
        }
        None
    }

    fn head(&self) -> Result<String> {
        let head = fs::read_to_string(self.private.join("HEAD"))?;
        let head = head.trim();
        let Some(branch) = head.strip_prefix("ref:").map(str::trim) else { return Ok(head.to_owned()) };
        for folder in [&self.private, &self.common] {
            if let Ok(commit) = fs::read_to_string(folder.join(branch)) {
                return Ok(commit.trim().to_owned());
            }
        }
        let packed = fs::read_to_string(self.common.join("packed-refs")).unwrap_or_default();
        let commit = packed.lines().find_map(|line| {
            line.split_once(' ').filter(|(_, name)| *name == branch).map(|(commit, _)| commit.to_owned())
        });
        commit.context("The repository has no commit yet")
    }

    /// `owner/name` of the origin remote, else of upstream.
    fn github(&self) -> Option<String> {
        let config = fs::read_to_string(self.common.join("config")).ok()?;
        ["origin", "upstream"].iter().find_map(|remote| remote_url(&config, remote).and_then(github_name))
    }
}

fn remote_url<'a>(config: &'a str, remote: &str) -> Option<&'a str> {
    let header = format!("[remote \"{remote}\"]");
    let section = config.lines().map(str::trim).skip_while(|line| *line != header).skip(1);
    section.take_while(|line| !line.starts_with('[')).find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "url").then(|| value.trim().trim_matches('"'))
    })
}

/// Understands `https://github.com/o/r.git`, `git@github.com:o/r` and `ssh://git@github.com/o/r`.
fn github_name(url: &str) -> Option<String> {
    let rest = match url.split_once("://") {
        Some((_, rest)) => rest.split_once('/')?,
        None => url.split_once(':')?,
    };
    let (host, path) = rest;
    let host = host.rsplit('@').next()?.split(':').next()?;
    if !matches!(host.to_ascii_lowercase().as_str(), "github.com" | "www.github.com" | "ssh.github.com") {
        return None;
    }
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let mut parts = path.split('/').filter(|part| !part.is_empty());
    let name = format!("{}/{}", parts.next()?, parts.next()?);
    parts.next().is_none().then_some(name)
}

fn encode(path: &Path) -> String {
    let mut text = String::new();
    for byte in path.as_os_str().as_encoded_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => text.push(char::from(*byte)),
            _ => text.push_str(&format!("%{byte:02X}")),
        }
    }
    text
}

fn page(item: &Path) -> Result<String> {
    let folder = item.is_dir();
    let place = if folder { item } else { item.parent().context("The item has no folder")? };
    let repository = Repository::find(place).context("This item is not in a Git repository")?;
    let name = repository.github().context("The repository has no origin or upstream remote on GitHub")?;
    let inside = item.strip_prefix(&repository.root)?;
    let kind = if folder { "tree" } else { "blob" };
    Ok(format!("https://github.com/{name}/{kind}/{}/{}", repository.head()?, encode(inside))
        .trim_end_matches('/')
        .to_owned())
}

fn github_run(task: &Task) -> Result<Output> {
    let item = match (&task.container, &task.paths[..]) {
        (_, [item]) => item.clone(),
        (Some(folder), []) => folder.clone(),
        _ => bail!("Select one item first"),
    };
    let page = page(&item)?;
    apps::open_url(&page)?;
    Ok(said(page))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Scratch;

    #[test]
    fn github_remotes_are_recognized_in_every_form() {
        for url in [
            "https://github.com/owner/repo.git",
            "https://user:token@github.com/owner/repo",
            "git@github.com:owner/repo.git",
            "ssh://git@github.com/owner/repo.git",
            "ssh://git@ssh.github.com:443/owner/repo.git/",
        ] {
            assert_eq!(github_name(url).as_deref(), Some("owner/repo"), "{url}");
        }
        for url in [
            "https://gitlab.com/owner/repo",
            "git@github.com.evil.example:owner/repo",
            "/local/repo",
            "https://github.com/owner",
        ] {
            assert_eq!(github_name(url), None, "{url}");
        }
    }

    #[test]
    fn pages_use_the_current_commit_and_prefer_origin() -> Result<()> {
        let scratch = Scratch::new();
        scratch.file("repo/.git/HEAD", "ref: refs/heads/main\n");
        let config = "[remote \"upstream\"]\n\turl = git@github.com:up/repo.git\n[remote \"origin\"]\n\tfetch = +refs\n\turl = https://github.com/me/repo.git\n";
        scratch.file("repo/.git/config", config);
        scratch.file("repo/.git/packed-refs", "# pack-refs\nabc123 refs/heads/main\n");
        let file = scratch.file("repo/docs/a b#1.md", "");
        assert_eq!(page(&file)?, "https://github.com/me/repo/blob/abc123/docs/a%20b%231.md");
        scratch.file("repo/.git/refs/heads/main", "def456\n");
        assert_eq!(page(&scratch.0.join("repo"))?, "https://github.com/me/repo/tree/def456");
        assert!(page(&scratch.file("outside", "")).is_err());
        Ok(())
    }

    #[test]
    fn worktrees_use_their_own_head_and_the_shared_config() -> Result<()> {
        let scratch = Scratch::new();
        scratch.file("repo/.git/config", "[remote \"upstream\"]\nurl = git@github.com:up/repo.git\n");
        scratch.file("repo/.git/refs/heads/topic", "topic1\n");
        scratch.file("repo/.git/worktrees/w/HEAD", "ref: refs/heads/topic\n");
        scratch.file("repo/.git/worktrees/w/commondir", "../..\n");
        scratch.file("w/.git", &format!("gitdir: {}\n", scratch.0.join("repo/.git/worktrees/w").display()));
        assert_eq!(page(&scratch.file("w/a", ""))?, "https://github.com/up/repo/blob/topic1/a");
        Ok(())
    }
}
