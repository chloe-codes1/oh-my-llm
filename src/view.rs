//! Draws a status as text.

use std::{env, io::IsTerminal};

use unicode_width::UnicodeWidthStr;

use crate::status::{Client, State, Status};

const BAR: u64 = 28;
const UNKNOWN: &str = "unknown";

#[derive(Debug, Clone, Copy)]
pub(crate) enum Paint {
    Color,
    Plain,
}

#[derive(Debug, Clone, Copy)]
enum Ink {
    Bold,
    Gray,
    Green,
    Yellow,
    Red,
}

impl Paint {
    pub(crate) fn detect() -> Self {
        let wanted = env::var_os("NO_COLOR").is_none_or(|value| value.is_empty());
        if wanted && std::io::stdout().is_terminal() { Self::Color } else { Self::Plain }
    }

    fn ink(self, ink: Ink, text: &str) -> String {
        let code = match ink {
            Ink::Bold => 1,
            Ink::Gray => 90,
            Ink::Green => 32,
            Ink::Yellow => 33,
            Ink::Red => 31,
        };
        match self {
            Self::Color => format!("\x1b[{code}m{text}\x1b[0m"),
            Self::Plain => text.to_owned(),
        }
    }

    pub(crate) fn note(self, text: &str) -> String {
        self.ink(Ink::Gray, text)
    }

    pub(crate) fn alarm(self, text: &str) -> String {
        self.ink(Ink::Red, text)
    }

    fn bar(self, value: u64, total: u64, warn_percent: u64) -> String {
        let total = total.max(1);
        let filled = ((value * BAR + total / 2) / total).min(BAR);
        let ink = if value * 100 >= total * warn_percent { Ink::Yellow } else { Ink::Green };
        let cells = |count: u64, cell: &str| cell.repeat(usize::try_from(count).unwrap_or_default());
        format!("{}{}", self.ink(ink, &cells(filled, "█")), self.ink(Ink::Gray, &cells(BAR - filled, "░")))
    }

    fn row(self, label: &str, measure: Option<(u64, u64)>, warn_percent: u64, text: &str) -> String {
        let bar = match measure {
            Some((value, total)) => self.bar(value, total, warn_percent),
            None => " ".repeat(usize::try_from(BAR).unwrap_or_default()),
        };
        format!("  {}{bar}  {text}", pad(label, 12))
    }
}

fn pad(text: &str, width: usize) -> String {
    format!("{text}{}", " ".repeat(width.saturating_sub(text.width()).max(1)))
}

fn gigabytes(bytes: u64) -> String {
    let tenths = (bytes + 50_000_000) / 100_000_000;
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// Ollama writes a date some 290 years away for a model that it never unloads.
fn stay(expires_at: &str) -> String {
    match (expires_at.get(..4), expires_at.get(11..16)) {
        (Some(year), Some(minute)) if year < "2200" => format!("stays until {minute}"),
        _ => "stays loaded".to_owned(),
    }
}

pub(crate) fn status(status: &Status, paint: Paint) -> String {
    let known = |text: Option<String>| text.unwrap_or_else(|| UNKNOWN.to_owned());
    let title = |text: &str| paint.ink(Ink::Bold, text);
    let uptime = status.uptime.as_deref().unwrap_or(UNKNOWN);
    let clock = status.clock.as_deref().unwrap_or_default();
    let mut out = vec![format!("{} {}", title("LLM server"), paint.note(&format!("  up {uptime}   {clock}")))];

    out.extend([String::new(), title("Resources")]);
    let percent = |value: u64| (value, 100);
    out.push(paint.row(
        "GPU",
        status.gpu_percent.map(percent),
        101,
        &known(status.gpu_percent.map(|value| format!("{value}%"))),
    ));
    let gpu_memory = status.gpu_memory_bytes.zip(status.gpu_memory_limit_bytes);
    let gpu_text = match gpu_memory {
        Some((used, limit)) => format!("{} / {} GB", gigabytes(used), gigabytes(limit)),
        None => known(status.gpu_memory_bytes.map(|used| format!("{} GB", gigabytes(used)))),
    };
    out.push(paint.row("GPU memory", gpu_memory, 97, &gpu_text));
    let memory = known(status.memory_used_percent.map(|used| format!("{used}% used")));
    let swap = known(status.swap_used_bytes.map(|used| format!("{} GB", gigabytes(used))));
    out.push(paint.row("Memory", status.memory_used_percent.map(percent), 90, &format!("{memory}, swap {swap}")));
    let disk = status.disk_free_bytes.zip(status.disk_total_bytes);
    out.push(paint.row(
        "Disk",
        disk.map(|(free, total)| (total.saturating_sub(free), total)),
        90,
        &known(status.disk_free_bytes.map(|free| format!("{} GB free", gigabytes(free)))),
    ));

    out.extend([String::new(), title("Services")]);
    for service in &status.services {
        let (dot, state) = match service.state {
            State::Running => (paint.ink(Ink::Green, "●"), "running".to_owned()),
            State::Stopped => (paint.alarm("○"), paint.alarm("stopped")),
            State::NotInstalled => (paint.alarm("○"), paint.alarm("not installed")),
        };
        out.push(format!("  {dot} {}{state}", pad(&service.name, 14)));
    }

    out.extend([String::new(), title("Models")]);
    match &status.models {
        None => out.push(format!("  {}", paint.alarm("Ollama does not answer"))),
        Some(models) if models.is_empty() => out.push("  none installed".to_owned()),
        Some(models) => out.extend(models.iter().map(|model| {
            let name = pad(&model.name, 26);
            match &model.loaded {
                Some(loaded) => format!(
                    "  {} {name}{} GB in memory, {}K context, {}",
                    paint.ink(Ink::Green, "●"),
                    gigabytes(loaded.memory_bytes),
                    loaded.context / 1024,
                    stay(&loaded.expires_at)
                ),
                None => {
                    let disk = paint.note(&format!("{} GB on disk", gigabytes(model.disk_bytes)));
                    format!("  {} {name}{disk}", paint.note("○"))
                }
            }
        })),
    }

    out.extend([String::new(), title("Recent requests")]);
    match &status.recent_requests {
        None => out.push(format!("  {UNKNOWN}")),
        Some(requests) if requests.is_empty() => out.push("  none".to_owned()),
        Some(_) => {}
    }
    for request in status.recent_requests.iter().flatten() {
        let client = match request.client {
            Client::ClaudeCode => "Claude Code",
            Client::Codex => "Codex",
            Client::Chat => "Chat",
        };
        let time = request.at.split_whitespace().last().unwrap_or(&request.at);
        let code = request.status.to_string();
        let code = if request.status < 400 { code } else { paint.alarm(&code) };
        out.push(format!("  {time}  {}{:>10}  {code}", pad(client, 14), request.duration));
    }
    out.join("\n")
}
