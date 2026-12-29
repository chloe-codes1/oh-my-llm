//! `oml`: watch and use an LLM server that runs on your own Mac.

mod agents;
mod app;
mod config;
mod doctor;
mod sessions;
mod ssh;
mod status;
mod tuios;
mod view;

use std::{
    ffi::OsString,
    io::{self, Write},
    process::ExitCode,
    thread,
    time::Duration,
};

use anyhow::{Result, ensure};
use clap::{Args, Parser, Subcommand};

use crate::{
    config::{Config, OLLAMA, UnknownService},
    ssh::{NoHosts, Server, Unreachable},
    view::Paint,
};

const REFRESH: Duration = Duration::from_secs(3);
const FAILED: u8 = 1;
const WRONG_INPUT: u8 = 2;
const UNREACHABLE: u8 = 3;

/// Watch and use an LLM server that runs on your own Mac
#[derive(Debug, Parser)]
#[command(
    name = "oml",
    version,
    after_help = "Exit codes: 0 fine, 1 failed, 2 wrong usage or config, 3 server unreachable"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Show what the server is doing now
    Status(Output),
    /// Show the status and refresh it until ctrl+c
    Watch,
    /// Open a page that shows the server and the agents on this computer
    App {
        /// Print the address and open nothing
        #[arg(long)]
        no_open: bool,
    },
    /// Follow the log of a service
    Logs {
        #[arg(default_value = OLLAMA)]
        service: String,
    },
    /// Unload the model to free memory. The next request loads it again
    Free(Change),
    /// Restart a service. The server asks for its password
    Restart {
        service: String,
        #[command(flatten)]
        change: Change,
    },
    /// Start Claude Code on the server's model
    #[command(disable_help_flag = true)]
    Claude(Arguments),
    /// Start Codex on the server's model
    #[command(disable_help_flag = true)]
    Codex(Arguments),
    /// Check the setup and say how to fix it
    Doctor(Output),
}

#[derive(Debug, Args)]
struct Output {
    /// Print JSON
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct Change {
    /// Print what would run on the server, and do nothing
    #[arg(long)]
    dry_run: bool,
}

#[derive(Debug, Args)]
struct Arguments {
    /// Passed on unchanged
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    arguments: Vec<OsString>,
}

/// Prints the models it unloaded.
const FREE: &str = r#"PATH="$PATH:/opt/homebrew/bin:/usr/local/bin"
loaded=$(ollama ps </dev/null) || exit 1
for model in $(echo "$loaded" | awk 'NR > 1 {print $1}'); do
  ollama stop "$model" </dev/null >/dev/null || exit 1
  echo "$model"
done
"#;

fn main() -> ExitCode {
    let command = Cli::parse().command;
    let config = match Config::load() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("oml: {error:#}");
            return WRONG_INPUT.into();
        }
    };
    match run(command, &config) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("oml: {error:#}");
            if error.is::<Unreachable>() {
                UNREACHABLE.into()
            } else if error.is::<UnknownService>() || error.is::<NoHosts>() {
                WRONG_INPUT.into()
            } else {
                FAILED.into()
            }
        }
    }
}

fn run(command: Command, config: &Config) -> Result<ExitCode> {
    let server = Server::new(&config.ssh);
    match command {
        Command::Claude(arguments) => agents::claude(config, &arguments.arguments)?,
        Command::Codex(arguments) => agents::codex(config, &arguments.arguments)?,
        Command::Doctor(output) => return doctor(config, server.ok().as_ref(), &output),
        Command::Status(output) => {
            let status = status::read(config, &server?)?;
            let text = if output.json {
                serde_json::to_string_pretty(&status)?
            } else {
                view::status(&status, Paint::detect())
            };
            print(&text)?;
        }
        Command::Watch => watch(config, &server?)?,
        Command::App { no_open } => app::run(config, !no_open)?,
        Command::Logs { service } => {
            let server = server?;
            let path = server.run(&status::log_path_script(config.service(&service)?))?;
            ensure!(!path.trim().is_empty(), "launchd has no log file for {service}");
            server.hand_over(&format!("tail -n 30 -F '{}'", path.trim().replace('\'', r"'\''")))?;
        }
        Command::Free(change) => {
            let server = server?;
            let free = format!("{}{FREE}", status::ollama_host_script(config.service(OLLAMA)?));
            if change.dry_run {
                print(free.trim_end())?;
                return Ok(ExitCode::SUCCESS);
            }
            let stopped = server.run(&free)?;
            let models: Vec<&str> = stopped.lines().collect();
            print(&if models.is_empty() {
                "No model was loaded.".to_owned()
            } else {
                format!("Unloaded {}. The next request loads it again.", models.join(", "))
            })?;
        }
        Command::Restart { service, change } => {
            let server = server?;
            let label = config.service(&service)?;
            let restart = format!("sudo launchctl kickstart -k system/{label}");
            if change.dry_run {
                print(&restart)?;
            } else {
                server.run(&format!("launchctl print system/{label} >/dev/null"))?;
                server.hand_over(&restart)?;
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn watch(config: &Config, server: &Server<'_>) -> Result<()> {
    let paint = Paint::detect();
    loop {
        let body = match status::read(config, server) {
            Ok(status) => view::status(&status, paint),
            Err(error) => paint.alarm(&format!("{error:#}\n\nTrying again...")),
        };
        print(&format!("\x1b[H\x1b[J{body}\n\n{}", paint.note("Refreshes every 3 seconds. ctrl+c to leave.")))?;
        thread::sleep(REFRESH);
    }
}

fn doctor(config: &Config, server: Option<&Server<'_>>, output: &Output) -> Result<ExitCode> {
    let checks = doctor::run(config, server)?;
    let healthy = checks.iter().all(|check| check.problem.is_none());
    if output.json {
        print(&serde_json::to_string_pretty(&checks)?)?;
    } else {
        for check in &checks {
            match &check.problem {
                None => print(&format!("ok    {}", check.name))?,
                Some(problem) => print(&format!("FAIL  {}: {problem}", check.name))?,
            }
        }
    }
    Ok(if healthy { ExitCode::SUCCESS } else { FAILED.into() })
}

/// Unlike `println!`, does not panic when the reader is gone, as in `oml status | head`.
fn print(text: &str) -> Result<()> {
    // In one piece: a script that reads only the first line of `oml app` must not end it.
    match io::stdout().write_all(format!("{text}\n").as_bytes()) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => std::process::exit(0),
        result => Ok(result?),
    }
}
