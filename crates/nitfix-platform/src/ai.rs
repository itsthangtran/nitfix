//! The `nitfix-ai` helper beside the app, which runs Apple's on-device models. One JSON request
//! on stdin, one JSON answer on stdout.

use crate::{file_meta, process};
use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    time::Duration,
};

/// Extended attribute that keeps the file name from before the first AI rename.
pub const ORIGINAL_NAME: &str = "io.github.itsthangtran.nitfix.original-name";

const DESCRIBE_TIMEOUT: Duration = Duration::from_secs(120);

/// The model answers one request at a time.
static BUSY: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NameStyle {
    /// `Kyoto hotel reservation`
    #[default]
    Sentence,
    /// `Kyoto Hotel Reservation`
    Title,
    /// `kyoto-hotel-reservation`
    Kebab,
}

impl NameStyle {
    /// Reads the saved `style` option of `screenshot-ai-naming`.
    pub fn parse(text: &str) -> Self {
        match text {
            "title" => Self::Title,
            "kebab" => Self::Kebab,
            _ => Self::Sentence,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Sentence => "sentence",
            Self::Title => "title",
            Self::Kebab => "kebab",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Description {
    /// Suggested file name without extension or date, already in the asked style.
    pub name: String,
    pub description: String,
}

/// `Contents/Helpers/nitfix-ai` of the running app.
pub fn helper() -> Result<PathBuf> {
    let program = std::env::current_exe()?;
    let contents = program.parent().and_then(Path::parent).context("The app bundle is incomplete")?;
    let helper = contents.join("Helpers/nitfix-ai");
    if helper.is_file() { Ok(helper) } else { bail!("The Apple Intelligence helper is missing from the app") }
}

/// Sends one request and waits for the answer. Call from a worker thread.
pub fn request(body: &Value, timeout: Duration) -> Result<Value> {
    let _turn: MutexGuard<'_, ()> = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
    let mut child = Command::new(helper()?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("The Apple Intelligence helper could not start")?;
    let sent = child.stdin.take().map(|mut pipe| pipe.write_all(body.to_string().as_bytes()));
    let mut output = child.stdout.take().context("The Apple Intelligence helper has no output")?;
    let (tx, rx) = mpsc::channel();
    let reader = std::thread::Builder::new().name("nitfix-ai".into()).spawn(move || {
        let mut text = String::new();
        let _ = tx.send(output.read_to_string(&mut text).map(|_| text));
    });
    let answer = reader
        .map_err(anyhow::Error::from)
        .and_then(|_| rx.recv_timeout(timeout).map_err(|_| anyhow!("Apple Intelligence took too long")));
    // After an answer the helper is done; without one it hangs. Either way it must not linger.
    let _ = child.kill();
    child.wait()?;
    let answer = answer??;
    if let Some(Err(error)) = sent.filter(|_| answer.is_empty()) {
        return Err(error).context("The Apple Intelligence helper stopped");
    }
    parse(&answer)
}

fn parse(answer: &str) -> Result<Value> {
    let value: Value = serde_json::from_str(answer).context("The Apple Intelligence helper gave no answer")?;
    match value.get("error").and_then(Value::as_str) {
        Some(error) => bail!("{error}"),
        None => Ok(value),
    }
}

/// Names and describes an image or the first page of a PDF.
pub fn describe_image(path: &Path, style: NameStyle) -> Result<Description> {
    let pdf = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"));
    let page = if pdf { Some(Page::render(path)?) } else { None };
    let image = page.as_ref().map_or(path, |page| &page.0);
    let image = image.to_str().with_context(|| format!("{} is not a readable path", path.display()))?;
    let answer = request(&json!({ "op": "describe-image", "path": image, "style": style.id() }), DESCRIBE_TIMEOUT)?;
    let text = |key: &str| answer.get(key).and_then(Value::as_str).map(str::to_owned);
    Ok(Description {
        name: text("name").filter(|name| !name.is_empty()).context("The model did not suggest a name")?,
        description: text("description").unwrap_or_default(),
    })
}

/// Remembers the name to restore. A second AI rename keeps the first name.
pub fn remember_name(path: &Path) -> Result<()> {
    if original_name(path).is_some() {
        return Ok(());
    }
    let name = path.file_name().context("The file has no name")?;
    file_meta::set_xattr(path, ORIGINAL_NAME, name.as_encoded_bytes())
}

/// The name from before the AI rename. Ignores a value that is not a plain file name.
pub fn original_name(path: &Path) -> Option<String> {
    let name = String::from_utf8(file_meta::xattr(path, ORIGINAL_NAME)?).ok()?;
    let plain = !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\0']);
    plain.then_some(name)
}

pub fn forget_name(path: &Path) -> Result<()> {
    file_meta::remove_xattr(path, ORIGINAL_NAME).map(|_| ())
}

/// The helper reads images only, so a PDF page becomes a temporary image.
struct Page(PathBuf);

impl Page {
    fn render(pdf: &Path) -> Result<Self> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let name = format!("nitfix-page-{}-{}.png", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
        let page = Self(std::env::temp_dir().join(name));
        let args = [
            "-s".as_ref(),
            "format".as_ref(),
            "png".as_ref(),
            "-Z".as_ref(),
            "1536".as_ref(),
            pdf.as_os_str(),
            "--out".as_ref(),
            page.0.as_os_str(),
        ];
        process::run("/usr/bin/sips", &args, Duration::from_secs(30)).context("The PDF could not be read")?;
        Ok(page)
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_errors_become_messages() {
        assert_eq!(parse(r#"{"error":"Turned off."}"#).expect_err("must fail").to_string(), "Turned off.");
        assert!(parse("").is_err());
        assert_eq!(parse(r#"{"name":"A"}"#).expect("answer")["name"], "A");
    }

    #[test]
    fn the_first_name_survives_a_second_rename_and_paths_are_refused() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("nitfix-ai-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let (first, second) = (dir.join("first.png"), dir.join("second.png"));
        fs::write(&first, "x")?;
        remember_name(&first)?;
        fs::rename(&first, &second)?;
        remember_name(&second)?;
        assert_eq!(original_name(&second).as_deref(), Some("first.png"));
        file_meta::set_xattr(&second, ORIGINAL_NAME, b"../../escape")?;
        assert_eq!(original_name(&second), None);
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
