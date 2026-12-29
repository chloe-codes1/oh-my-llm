//! The coding agents that run on this computer, whoever started them.

use std::{
    fs::File,
    io::{BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use crate::config::Url;

#[derive(Debug, Serialize)]
pub(crate) struct Sessions {
    found: Vec<Session>,
    /// Programs whose sessions could not be read. That is not the same as none.
    unreadable: Vec<Program>,
}

#[derive(Debug, Serialize)]
struct Session {
    program: Program,
    pid: u32,
    /// What tells sessions in one folder apart. Codex has none.
    name: Option<String>,
    /// Only the last part of the path.
    folder: Option<String>,
    state: Option<State>,
    /// Whether it uses the model of the configured server.
    on_server: Option<bool>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Program {
    ClaudeCode,
    Codex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum State {
    Working,
    Waiting,
    Idle,
}

pub(crate) fn read(url: &Url) -> Sessions {
    let mut sessions = Sessions { found: Vec::new(), unreadable: Vec::new() };
    for (program, result) in [(Program::ClaudeCode, claude(url)), (Program::Codex, codex(url))] {
        match result {
            Ok(found) => sessions.found.extend(found),
            Err(_) => sessions.unreadable.push(program),
        }
    }
    sessions
}

fn claude(url: &Url) -> Result<Vec<Session>> {
    #[derive(Deserialize)]
    struct Agent {
        pid: u32,
        cwd: PathBuf,
        name: Option<String>,
        status: Option<String>,
    }
    let output = match Command::new("claude").args(["agents", "--json"]).output() {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        output => output?,
    };
    ensure!(output.status.success(), "claude agents failed");
    let agents: Vec<Agent> = serde_json::from_slice(&output.stdout)?;
    // This is how `oml claude` passes the address.
    let mark = format!("\"ANTHROPIC_BASE_URL\":\"{url}\"");
    let session = |agent: Agent| Session {
        program: Program::ClaudeCode,
        pid: agent.pid,
        name: agent.name,
        folder: last_part(&agent.cwd),
        state: match agent.status.as_deref() {
            Some("busy") => Some(State::Working),
            Some("waiting") => Some(State::Waiting),
            Some("idle") => Some(State::Idle),
            _ => None,
        },
        on_server: arguments(agent.pid).map(|arguments| arguments.contains(&mark)),
    };
    Ok(agents.into_iter().map(session).collect())
}

/// Codex has no command that lists its sessions, but it keeps the file of each one open.
fn codex(url: &Url) -> Result<Vec<Session>> {
    let pids = String::from_utf8(Command::new("pgrep").args(["-x", "codex"]).output()?.stdout)?;
    // This is how `oml codex` passes the address.
    let mark = format!("model_providers.oml.base_url=\"{url}/v1/\"");
    let mut sessions = Vec::new();
    for pid in pids.lines().filter_map(|line| line.parse().ok()) {
        // It ended after pgrep saw it.
        let Some(arguments) = arguments(pid) else { continue };
        // These serve an editor or another agent. They are nobody's session.
        if arguments.split_whitespace().any(|word| ["app-server", "mcp-server"].contains(&word)) {
            continue;
        }
        let (folder, files) = open_files(pid)?;
        // More than one file means that it runs helpers. It works as long as one of them does.
        let states: Vec<Option<State>> = files.iter().map(|file| last_state(file).ok()).collect();
        let working = states.iter().copied().flatten().find(|state| *state == State::Working);
        let on_server = if arguments.contains(&mark) {
            Some(true)
        } else {
            // Any other name can be this server too, under a name that the user gave it.
            files.first().and_then(|file| provider(file).ok()).filter(|name| name == "openai").map(|_| false)
        };
        sessions.push(Session {
            program: Program::Codex,
            pid,
            name: None,
            folder: folder.as_deref().and_then(last_part),
            state: working.or(states.first().copied().flatten()),
            on_server,
        });
    }
    Ok(sessions)
}

/// The working folder of a process, and the session files that it has open.
fn open_files(pid: u32) -> Result<(Option<PathBuf>, Vec<PathBuf>)> {
    // lsof also fails when it could read only a part, so its exit code says nothing.
    let output = Command::new("lsof").args(["-w", "-p", &pid.to_string(), "-Ffn"]).output()?;
    let mut folder = None;
    let mut files = Vec::new();
    let mut descriptor = "";
    for line in str::from_utf8(&output.stdout)?.lines() {
        if let Some(name) = line.strip_prefix('f') {
            descriptor = name;
        } else if let Some(path) = line.strip_prefix('n').map(PathBuf::from) {
            if descriptor == "cwd" {
                folder = Some(path);
            } else if path.extension().is_some_and(|end| end == "jsonl") && path.iter().any(|part| part == "sessions") {
                files.push(path);
            }
        }
    }
    Ok((folder, files))
}

fn last_part(folder: &Path) -> Option<String> {
    Some(folder.file_name()?.to_string_lossy().into_owned())
}

fn arguments(pid: u32) -> Option<String> {
    let output = Command::new("ps").args(["-ww", "-o", "args=", "-p", &pid.to_string()]).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[derive(Deserialize)]
struct Line<T> {
    payload: T,
}

fn provider(file: &Path) -> Result<String> {
    #[derive(Deserialize)]
    struct Meta {
        model_provider: String,
    }
    let mut line = String::new();
    BufReader::new(File::open(file)?).read_line(&mut line)?;
    Ok(serde_json::from_str::<Line<Meta>>(&line)?.payload.model_provider)
}

/// These files grow to tens of megabytes, so only the end is read.
fn last_state(file: &Path) -> Result<State> {
    const END: u64 = 256 * 1024;
    #[derive(Deserialize)]
    struct Event {
        #[serde(rename = "type")]
        kind: String,
    }
    let mut file = File::open(file)?;
    let start = file.metadata()?.len().saturating_sub(END);
    file.seek(SeekFrom::Start(start))?;
    let mut end = Vec::new();
    file.read_to_end(&mut end)?;
    let last =
        String::from_utf8_lossy(&end).lines().rev().find_map(|line| {
            match serde_json::from_str::<Line<Event>>(line).ok()?.payload.kind.as_str() {
                "task_started" => Some(State::Working),
                "task_complete" | "turn_aborted" => Some(State::Idle),
                _ => None,
            }
        });
    // Little is written after a task ends, so a long end without an event is the middle of a task.
    Ok(last.unwrap_or(if start > 0 { State::Working } else { State::Idle }))
}
