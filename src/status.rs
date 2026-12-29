//! What the server is doing now: one script collects it, one parser reads it.

use std::{fmt::Write, process::Command};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::{
    config::{Config, Name, OLLAMA, Url},
    ssh::Server,
};

/// A value that could not be read is `None`, never zero.
#[derive(Debug, Serialize)]
pub(crate) struct Status {
    pub(crate) clock: Option<String>,
    pub(crate) uptime: Option<String>,
    pub(crate) gpu_percent: Option<u64>,
    pub(crate) gpu_memory_bytes: Option<u64>,
    pub(crate) gpu_memory_limit_bytes: Option<u64>,
    pub(crate) memory_used_percent: Option<u64>,
    pub(crate) swap_used_bytes: Option<u64>,
    pub(crate) disk_free_bytes: Option<u64>,
    pub(crate) disk_total_bytes: Option<u64>,
    pub(crate) services: Vec<Service>,
    pub(crate) models: Option<Vec<Model>>,
    pub(crate) recent_requests: Option<Vec<Request>>,
    /// What Ollama was started with, from its launchd job.
    pub(crate) context: Option<u64>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Service {
    pub(crate) name: String,
    pub(crate) state: State,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    Running,
    Stopped,
    NotInstalled,
}

#[derive(Debug, Serialize)]
pub(crate) struct Model {
    pub(crate) name: String,
    pub(crate) disk_bytes: u64,
    pub(crate) loaded: Option<Loaded>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Loaded {
    pub(crate) memory_bytes: u64,
    pub(crate) context: u64,
    pub(crate) expires_at: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct Request {
    pub(crate) at: String,
    pub(crate) client: Client,
    pub(crate) duration: String,
    pub(crate) status: u16,
}

/// Told apart by the API each one speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Client {
    ClaudeCode,
    Codex,
    Chat,
}

const COLLECT: &str = r#"
echo "@clock"; date +%H:%M:%S
echo "@uptime"; uptime
echo "@free"; memory_pressure | tail -1
echo "@swap"; sysctl -n vm.swapusage
echo "@limit"; sysctl -n iogpu.wired_limit_mb
echo "@disk"; df -k /System/Volumes/Data | tail -1
echo "@gpu"; ioreg -r -d 1 -w 0 -c IOAccelerator | grep -oE '"(Device Utilization %|In use system memory)"=[0-9]+'
echo "@ps"; curl -s -m 4 "http://$OLLAMA_HOST/api/ps"; echo
echo "@tags"; curl -s -m 4 "http://$OLLAMA_HOST/api/tags"; echo
"#;

/// Reads the path from launchd, so that the job file stays the only place that names it.
pub(crate) fn log_path_script(label: &Name) -> String {
    format!("launchctl print system/{label} | sed -n 's/^[[:space:]]*stdout path = //p' | head -1")
}

/// Sets `OLLAMA_HOST` to the address that Ollama's job listens on, always with a port.
/// It may be another port, or only the Tailscale address.
pub(crate) fn ollama_host_script(label: &Name) -> String {
    format!(
        r#"OLLAMA_HOST=$(launchctl print system/{label} | sed -n 's/^[[:space:]]*OLLAMA_HOST => //p' | head -1)
OLLAMA_HOST=${{OLLAMA_HOST#http://}}; OLLAMA_HOST=${{OLLAMA_HOST%/}}
case "$OLLAMA_HOST" in
  "") OLLAMA_HOST=127.0.0.1:11434 ;;
  :*) OLLAMA_HOST=127.0.0.1$OLLAMA_HOST ;;
  *:*) ;;
  *) OLLAMA_HOST=$OLLAMA_HOST:11434 ;;
esac
export OLLAMA_HOST
"#
    )
}

fn script(config: &Config) -> Result<String> {
    let ollama = config.service(OLLAMA)?;
    let mut script = format!("{}{COLLECT}", ollama_host_script(ollama));
    for (name, label) in &config.services {
        writeln!(script, "echo '@service {name}'; launchctl print system/{label} 2>/dev/null | grep -m1 'state ='")?;
    }
    writeln!(script, "echo '@context'; launchctl print system/{ollama} | grep -m1 'OLLAMA_CONTEXT_LENGTH =>'")?;
    writeln!(script, "log=$({})", log_path_script(ollama))?;
    script.push_str(
        r#"[ -r "$log" ] && echo "@log" && grep -aE '\[GIN\].*POST +"/(v1|api)/(messages|responses|chat)' "$log" | tail -6"#,
    );
    script.push_str("\nexit 0\n");
    Ok(script)
}

pub(crate) fn read(config: &Config, server: &Server<'_>) -> Result<Status> {
    Ok(parse(&server.run(&script(config)?)?))
}

/// What Ollama itself tells to someone who has no account on the server: its models.
pub(crate) fn read_without_ssh(url: &Url) -> Result<Status> {
    let ask = |path: &str| {
        let output = Command::new("curl")
            .args(["-fsS", "-m", "5", &format!("{url}/api/{path}")])
            .output()
            .context("could not run curl")?;
        ensure!(output.status.success(), "Ollama at {url} does not answer. Run `oml doctor` to find out why");
        Ok(String::from_utf8_lossy(&output.stdout).replace('\n', " "))
    };
    Ok(parse(&format!("@ps\n{}\n@tags\n{}\n", ask("ps")?, ask("tags")?)))
}

fn parse(output: &str) -> Status {
    let mut sections: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in output.lines() {
        if let Some(name) = line.strip_prefix('@') {
            sections.push((name, Vec::new()));
        } else if let Some((_, lines)) = sections.last_mut() {
            lines.push(line.trim());
        }
    }
    let section = |name: &str| sections.iter().find(|(key, _)| *key == name).map(|(_, lines)| lines.as_slice());
    let lines = |name: &str| section(name).unwrap_or_default();
    let first = |name: &str| lines(name).first().copied().filter(|line| !line.is_empty());
    let gpu = |name: &str| lines("gpu").iter().find_map(|line| number(line.split_once(name)?.1));
    let disk = |column: usize| first("disk")?.split_whitespace().nth(column)?.parse::<u64>().ok().map(|kib| kib * 1024);

    Status {
        clock: first("clock").map(ToOwned::to_owned),
        uptime: first("uptime").and_then(uptime),
        gpu_percent: gpu("Utilization %\"="),
        gpu_memory_bytes: gpu("system memory\"="),
        gpu_memory_limit_bytes: first("limit").and_then(number).filter(|mib| *mib > 0).map(|mib| mib * 1_048_576),
        memory_used_percent: first("free")
            .and_then(|line| number(line.rsplit_once(' ')?.1))
            .and_then(|free| 100_u64.checked_sub(free)),
        swap_used_bytes: first("swap")
            .and_then(|line| number(line.split_once("used = ")?.1))
            .map(|mib| mib * 1_048_576),
        disk_free_bytes: disk(3),
        disk_total_bytes: disk(1),
        services: sections
            .iter()
            .filter_map(|(name, lines)| Some(service(name.strip_prefix("service ")?, lines)))
            .collect(),
        models: models(&lines("tags").concat(), &lines("ps").concat()),
        recent_requests: section("log").map(|lines| lines.iter().filter_map(|line| request(line)).collect()),
        context: first("context").and_then(|line| number(line.split_once("=> ")?.1)),
    }
}

/// The whole number at the start of a text.
fn number(text: &str) -> Option<u64> {
    let end = text.find(|letter: char| !letter.is_ascii_digit()).unwrap_or(text.len());
    text[..end].parse().ok()
}

/// `10:00  up 3 days,  4:34, 2 users, load averages: 1 2 3` gives `3 days, 4:34`.
fn uptime(line: &str) -> Option<String> {
    let (_, rest) = line.split_once("up ")?;
    let (time, _) = rest.split_once(" user")?.0.rsplit_once(',')?;
    Some(time.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn service(name: &str, lines: &[&str]) -> Service {
    let state = match lines.first() {
        Some(line) if line.ends_with("= running") => State::Running,
        Some(_) => State::Stopped,
        None => State::NotInstalled,
    };
    Service { name: name.to_owned(), state }
}

fn models(tags: &str, running: &str) -> Option<Vec<Model>> {
    #[derive(Deserialize)]
    struct Tags {
        models: Vec<Tag>,
    }
    #[derive(Deserialize)]
    struct Tag {
        name: String,
        size: u64,
    }
    #[derive(Deserialize)]
    struct Running {
        models: Vec<Run>,
    }
    #[derive(Deserialize)]
    struct Run {
        name: String,
        size: u64,
        context_length: u64,
        expires_at: String,
    }
    let tags: Tags = serde_json::from_str(tags).ok()?;
    let running: Running = serde_json::from_str(running).ok()?;
    let loaded = |name: &str| {
        let run = running.models.iter().find(|run| run.name == name)?;
        Some(Loaded { memory_bytes: run.size, context: run.context_length, expires_at: run.expires_at.clone() })
    };
    Some(
        tags.models
            .into_iter()
            .map(|tag| Model { loaded: loaded(&tag.name), name: tag.name, disk_bytes: tag.size })
            .collect(),
    )
}

/// `[GIN] 2026/01/02 - 03:04:05 | 200 | 1.5s | 127.0.0.1 | POST "/v1/messages"`
fn request(line: &str) -> Option<Request> {
    let mut fields = line.split('|').map(str::trim);
    let at = fields.next()?.strip_prefix("[GIN] ")?.replace(" - ", " ");
    let status = fields.next()?.parse().ok()?;
    let duration = fields.next()?.to_owned();
    let path = fields.nth(1)?;
    let client = if path.contains("/v1/messages") {
        Client::ClaudeCode
    } else if path.contains("/v1/responses") {
        Client::Codex
    } else {
        Client::Chat
    };
    Some(Request { at, client, duration, status })
}
