use crate::{
    process::{Workspace, capture, cargo},
    status,
};
use anyhow::{Result, bail};
use nitfix_core::CATALOG;
use std::collections::BTreeMap;

pub fn check(workspace: &Workspace) -> Result<()> {
    let listed = capture(cargo(workspace).args([
        "run",
        "-q",
        "-p",
        "nitfix-engine",
        "--example",
        "list-features",
    ]))?;
    let mut problems = problems(CATALOG.iter().map(|entry| entry.slug), &listed);
    if !status::is_current(workspace)? {
        problems.push(format!(
            "{} is out of date; run cargo xtask status",
            status::TABLE
        ));
    }
    if !problems.is_empty() {
        bail!("{}", problems.join("\n"));
    }
    println!(
        "all {} catalog features are implemented once and have a status",
        CATALOG.len()
    );
    Ok(())
}

fn problems<'a>(catalog: impl Iterator<Item = &'a str>, listed: &'a str) -> Vec<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for slug in listed
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        *counts.entry(slug).or_default() += 1;
    }
    let mut problems = Vec::new();
    for slug in catalog {
        match counts.remove(slug) {
            None => problems.push(format!("{slug} has no feature")),
            Some(1) => {}
            Some(count) => problems.push(format!("{slug} is returned {count} times")),
        }
    }
    problems.extend(
        counts
            .keys()
            .map(|slug| format!("{slug} is not in the catalog")),
    );
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_missing_repeated_and_unknown_features() {
        let found = problems(["a", "b", "c"].into_iter(), "a\nb\nb\nd\n");
        assert_eq!(
            found,
            [
                "b is returned 2 times",
                "c has no feature",
                "d is not in the catalog"
            ]
        );
        assert!(problems(["a"].into_iter(), "a\n").is_empty());
    }
}
