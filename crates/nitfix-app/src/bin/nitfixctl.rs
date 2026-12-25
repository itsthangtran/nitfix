use nitfix_app::ctl;
use nitfix_engine::client;
use std::{
    env,
    io::{self, Write},
    process::ExitCode,
};

fn run() -> anyhow::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    if matches!(args.first().map(String::as_str), Some("help" | "--help" | "-h")) {
        io::stdout().write_all(ctl::USAGE.as_bytes())?;
        return Ok(());
    }
    let command = ctl::parse(&args, &env::current_dir()?)?;
    let text = ctl::render(client::send(&command.request)?, command.json)?;
    match io::stdout().write_all(text.as_bytes()) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        other => Ok(other?),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error:#}");
            ExitCode::FAILURE
        }
    }
}
