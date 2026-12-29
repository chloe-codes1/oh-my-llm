//! The panes of tuios, for people who run their agents in it.

use std::{
    io::ErrorKind,
    process::{Command, Output},
};

use anyhow::{Context, Result, anyhow, ensure};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Pane {
    session: String,
    window_id: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Agent {
    #[serde(flatten)]
    pub(crate) pane: Pane,
    /// The name that Claude Code or Codex gave to its session. Empty when tuios does not know it.
    #[serde(default)]
    pub(crate) agent_session_id: String,
    #[serde(default)]
    pub(crate) needs_you: bool,
}

/// None at all without tuios, or while it is not running.
pub(crate) fn agents() -> Result<Vec<Agent>> {
    #[derive(Deserialize)]
    struct Listing {
        agents: Vec<Agent>,
    }
    const NOT_RUNNING: i32 = 3;
    let output = match Command::new("tuios").args(["list-agents", "--all-sessions", "--json"]).output() {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        output => output?,
    };
    if output.status.code() == Some(NOT_RUNNING) {
        return Ok(Vec::new());
    }
    Ok(serde_json::from_slice::<Listing>(&answer(output)?)?.agents)
}

impl Pane {
    /// Brings the pane to the front of the window that shows tuios.
    pub(crate) fn show(&self) -> Result<()> {
        #[derive(Deserialize)]
        struct Client {
            client_id: String,
            pid: u32,
            /// Empty for a program that only asks questions.
            session: String,
        }
        let mut clients: Vec<Client> = serde_json::from_slice(&run(&["list-clients", "--json"])?)?;
        clients.retain(|client| !client.session.is_empty());
        let client = clients
            .iter()
            .find(|client| client.session == self.session)
            .or(clients.first())
            .ok_or_else(|| anyhow!("no terminal shows tuios. Run: tuios attach {}", self.session))?;
        run(&["focus-window", "--session", &self.session, &self.window_id])?;
        if client.session != self.session {
            // A name can start with a dash.
            run(&["switch-session", "--client", &client.client_id, "--", &self.session])?;
        }
        if cfg!(target_os = "macos")
            && let Some(app) = app_of(client.pid)
        {
            Command::new("open").arg(app).status().ok();
        }
        Ok(())
    }
}

fn run(arguments: &[&str]) -> Result<Vec<u8>> {
    answer(Command::new("tuios").args(arguments).output().context("could not run tuios")?)
}

fn answer(output: Output) -> Result<Vec<u8>> {
    // After the first line come likely causes and fixes, for someone who typed the command.
    let message = String::from_utf8_lossy(&output.stderr);
    ensure!(output.status.success(), "{}", message.lines().next().unwrap_or("tuios failed"));
    Ok(output.stdout)
}

/// The Mac app that a process runs in, such as the terminal.
fn app_of(mut pid: u32) -> Option<String> {
    while pid > 1 {
        let output = Command::new("ps").args(["-o", "ppid=,comm=", "-p", &pid.to_string()]).output().ok()?;
        let line = String::from_utf8(output.stdout).ok()?;
        let (parent, program) = line.trim().split_once(' ')?;
        // The first one, because an app can hold helper apps.
        if let Some((app, _)) = program.split_once(".app/") {
            return Some(format!("{}.app", app.trim()));
        }
        pid = parent.parse().ok()?;
    }
    None
}
