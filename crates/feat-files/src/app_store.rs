//! App Store pages of installed apps.

use crate::{
    clip, files, info,
    tool::{Spec, name},
};
use anyhow::{Context, Result, bail};
use nitfix_core::Output;
use nitfix_platform::{apps, file_meta, process};
use serde_json::Value;
use std::{path::Path, time::Duration};

pub const SHOW: Spec = Spec::new(|task| {
    let [app] = task.items()? else { bail!("Select one app first") };
    apps::open_url(&format!("macappstore://apps.apple.com/app/id{}", store_id(app)?))?;
    Ok(Output::default())
})
.menu(|look| look.entry_if(look.one().is_some_and(|fact| fact.is_app()), "bag"));
pub const COPY_URL: Spec = Spec::new(|task| {
    let links = files::each(task.items()?, |app| Ok(format!("https://apps.apple.com/app/id{}", store_id(app)?)))?;
    clip::copy(links.join("\n"))
})
.menu(|look| look.entry_if(look.all(|fact| fact.is_app()), "link"));

/// Spotlight knows apps installed from the store. Others may still be sold there under the same
/// identifier.
fn store_id(app: &Path) -> Result<i64> {
    if let Some(id) = file_meta::spotlight_number(app, "kMDItemAppStoreAdamID").filter(|id| *id > 0) {
        return Ok(id);
    }
    let bundle = info::app_id(app)?;
    let query = format!("bundleId={bundle}");
    let args = [
        "--silent",
        "--fail",
        "--max-time",
        "15",
        "--get",
        "--data-urlencode",
        &query,
        "https://itunes.apple.com/lookup",
    ];
    let answer =
        process::run("/usr/bin/curl", &args, Duration::from_secs(20)).context("The App Store could not be reached")?;
    parse(&answer, &bundle)?.with_context(|| format!("{} is not on the App Store", name(app)))
}

fn parse(answer: &str, bundle: &str) -> Result<Option<i64>> {
    let answer: Value = serde_json::from_str(answer).context("The App Store gave an unreadable answer")?;
    let results = answer.get("results").and_then(Value::as_array);
    let same = |result: &&Value| {
        result.get("bundleId").and_then(Value::as_str).is_some_and(|id| id.eq_ignore_ascii_case(bundle))
    };
    Ok(results.into_iter().flatten().find(same).and_then(|result| result.get("trackId")?.as_i64()))
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn only_the_same_app_counts_as_found() -> anyhow::Result<()> {
        let answer = r#"{"resultCount":1,"results":[{"bundleId":"com.example.App","trackId":42}]}"#;
        assert_eq!(parse(answer, "com.example.app")?, Some(42));
        assert_eq!(parse(answer, "com.example.other")?, None);
        assert_eq!(parse(r#"{"resultCount":0,"results":[]}"#, "x")?, None);
        assert!(parse("<html>", "x").is_err());
        Ok(())
    }
}
