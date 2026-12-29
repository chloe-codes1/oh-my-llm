//! The coding agents that run on this computer, whoever started them.

use std::{
    fs::{self, File},
    io::{BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use crate::{
    config::Url,
    tuios::{self, Pane},
};

#[derive(Debug, Serialize)]
pub(crate) struct Sessions {
    found: Vec<Session>,
    /// What could not be read. That is not the same as finding nothing.
    unreadable: Vec<Source>,
}

#[derive(Debug, Serialize)]
struct Session {
    program: Program,
    pid: u32,
    /// The names under which tuios can know it. Codex has one more for each helper.
    #[serde(skip)]
    ids: Vec<String>,
    /// What tells sessions in one folder apart.
    name: Option<String>,
    folder: Option<PathBuf>,
    /// Local time, as ps writes it.
    started: Option<String>,
    state: Option<State>,
    /// Whether it uses the model of the configured server.
    on_server: Option<bool>,
    /// Where it runs in tuios.
    pane: Option<Pane>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Program {
    ClaudeCode,
    Codex,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Source {
    ClaudeCode,
    Codex,
    Tuios,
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
    for (source, result) in [(Source::ClaudeCode, claude(url)), (Source::Codex, codex(url))] {
        match result {
            Ok(found) => sessions.found.extend(found),
            Err(_) => sessions.unreadable.push(source),
        }
    }
    let agents = tuios::agents().unwrap_or_else(|_| {
        sessions.unreadable.push(Source::Tuios);
        Vec::new()
    });
    for agent in agents {
        if let Some(session) = sessions.found.iter_mut().find(|session| session.ids.contains(&agent.agent_session_id)) {
            // Codex does not write down that it asks for approval, but tuios hears of it.
            if agent.needs_you {
                session.state = Some(State::Waiting);
            }
            session.pane = Some(agent.pane);
        }
    }
    sessions
}

impl Sessions {
    pub(crate) fn pane(&self, pid: u32) -> Option<&Pane> {
        self.found.iter().find(|session| session.pid == pid)?.pane.as_ref()
    }
}

fn claude(url: &Url) -> Result<Vec<Session>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Agent {
        pid: u32,
        session_id: Option<String>,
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
    let session = |agent: Agent| {
        let process = process(agent.pid);
        Session {
            program: Program::ClaudeCode,
            pid: agent.pid,
            ids: agent.session_id.into_iter().collect(),
            name: agent.name,
            folder: Some(agent.cwd),
            state: match agent.status.as_deref() {
                Some("busy") => Some(State::Working),
                Some("waiting") => Some(State::Waiting),
                Some("idle") => Some(State::Idle),
                _ => None,
            },
            on_server: process.as_ref().map(|process| process.arguments.contains(&mark)),
            started: process.map(|process| process.started),
            pane: None,
        }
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
        let Some(Process { started, arguments }) = process(pid) else { continue };
        // These serve an editor or another agent. They are nobody's session.
        if arguments.split_whitespace().any(|word| ["app-server", "mcp-server"].contains(&word)) {
            continue;
        }
        let (folder, files) = open_files(pid)?;
        let metas: Vec<Meta> = files.iter().filter_map(|file| meta(file).ok()).collect();
        // More than one file means that it runs helpers. It works as long as one of them does.
        let states: Vec<Option<State>> = files.iter().map(|file| last_state(file).ok()).collect();
        let working = states.iter().copied().flatten().find(|state| *state == State::Working);
        let on_server = if arguments.contains(&mark) {
            Some(true)
        } else {
            // Any other name can be this server too, under a name that the user gave it.
            metas.first().filter(|meta| meta.model_provider == "openai").map(|_| false)
        };
        sessions.push(Session {
            program: Program::Codex,
            pid,
            name: files.first().and_then(|file| thread_name(file, &metas)),
            ids: metas.into_iter().map(|meta| meta.id).collect(),
            folder,
            started: Some(started),
            state: working.or(states.first().copied().flatten()),
            on_server,
            pane: None,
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

struct Process {
    started: String,
    arguments: String,
}

fn process(pid: u32) -> Option<Process> {
    let output = Command::new("ps")
        .env("LC_ALL", "C")
        .args(["-ww", "-o", "lstart=", "-o", "args=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&output.stdout);
    // In this locale the time always has the same width: "Mon Dec 28 09:00:00 2026".
    let (started, arguments) = line.split_at_checked(24)?;
    Some(Process { started: started.to_owned(), arguments: arguments.to_owned() })
}

#[derive(Deserialize)]
struct Line<T> {
    payload: T,
}

#[derive(Deserialize)]
struct Meta {
    id: String,
    model_provider: String,
}

fn meta(file: &Path) -> Result<Meta> {
    let mut line = String::new();
    BufReader::new(File::open(file)?).read_line(&mut line)?;
    Ok(serde_json::from_str::<Line<Meta>>(&line)?.payload)
}

/// Codex keeps the names of all sessions in one file next to the folder of the session files.
fn thread_name(file: &Path, metas: &[Meta]) -> Option<String> {
    #[derive(Deserialize)]
    struct Entry {
        id: String,
        thread_name: String,
    }
    let sessions = file.ancestors().find(|folder| folder.ends_with("sessions"))?;
    let index = fs::read_to_string(sessions.with_file_name("session_index.jsonl")).ok()?;
    // A new name is added at the end, and the old one stays.
    index
        .lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<Entry>(line).ok())
        .find(|entry| metas.iter().any(|meta| meta.id == entry.id))
        .map(|entry| entry.thread_name)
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
