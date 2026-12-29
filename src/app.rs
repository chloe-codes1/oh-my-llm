//! `oml app`: the server and the agents on one page, for this computer only.

use std::{
    fs::File,
    io::Read,
    net::Ipv4Addr,
    process::{Command, Stdio},
    sync::{Condvar, Mutex, PoisonError},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, anyhow};
use serde::Serialize;
use tiny_http::{Header, Method, Request, Response};

use crate::{
    config::Config,
    print,
    sessions::{self, Sessions},
    ssh::Server,
    status::{self, Status},
};

const PAGE: &str = include_str!("app.html");
const REFRESH: Duration = Duration::from_secs(3);
/// After this long without a question from a page, nothing is read any more.
const NOBODY_LOOKS: Duration = Duration::from_secs(10);
const KEY_HEADER: &str = "X-Oml-Key";

/// The last value that could be read stays, with its time, when a later read fails.
#[derive(Debug, Serialize)]
struct Reading<T> {
    value: Option<T>,
    /// Seconds since 1970.
    read_at: Option<u64>,
    problem: Option<String>,
}

impl<T> Reading<T> {
    const fn new() -> Self {
        Self { value: None, read_at: None, problem: None }
    }

    fn update(&mut self, result: Result<T>) {
        match result {
            Ok(value) => {
                let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
                *self = Self { value: Some(value), read_at: Some(now.as_secs()), problem: None };
            }
            Err(error) => self.problem = Some(format!("{error:#}")),
        }
    }
}

#[derive(Debug, Serialize)]
struct View {
    /// Without SSH only the models of the server are known.
    ssh: bool,
    server: Reading<Status>,
    agents: Reading<Sessions>,
    #[serde(skip)]
    asked: Option<Instant>,
}

/// Shared by all pages, so that ten tabs ask the server as often as one.
struct Shared {
    view: Mutex<View>,
    page_asked: Condvar,
}

impl Shared {
    fn with<T>(&self, change: impl FnOnce(&mut View) -> T) -> T {
        change(&mut self.view.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn wait_for_a_page(&self) {
        let nobody = |view: &mut View| view.asked.is_none_or(|asked| asked.elapsed() > NOBODY_LOOKS);
        let view = self.view.lock().unwrap_or_else(PoisonError::into_inner);
        drop(self.page_asked.wait_while(view, nobody));
    }
}

pub(crate) fn run(config: &Config, open: bool) -> Result<()> {
    let http = tiny_http::Server::http((Ipv4Addr::LOCALHOST, 0)).map_err(|error| anyhow!("no local port: {error}"))?;
    let host = http.server_addr().to_string();
    let key = key()?;
    // Browsers do not send what follows the #, so the key stays out of every request line.
    let address = format!("http://{host}/#{key}");
    let shared = Shared {
        view: Mutex::new(View {
            ssh: !config.ssh.is_empty(),
            server: Reading::new(),
            agents: Reading::new(),
            asked: None,
        }),
        page_asked: Condvar::new(),
    };
    print(&format!("{address}\nctrl+c to stop."))?;
    if open && !open_browser(&address) {
        eprintln!("oml: could not open a browser. Open the address above yourself.");
    }
    thread::scope(|scope| {
        // Apart, so that a slow server does not hold back what this computer knows.
        scope.spawn(|| {
            let server = Server::new(&config.ssh).ok();
            loop {
                shared.wait_for_a_page();
                let result = match &server {
                    Some(server) => status::read(config, server),
                    None => status::read_without_ssh(&config.url),
                };
                shared.with(|view| view.server.update(result));
                thread::sleep(REFRESH);
            }
        });
        scope.spawn(|| {
            loop {
                shared.wait_for_a_page();
                let sessions = sessions::read(&config.url);
                shared.with(|view| view.agents.update(Ok(sessions)));
                thread::sleep(REFRESH);
            }
        });
        let (host, key, shared) = (&host, &key, &shared);
        for request in http.incoming_requests() {
            // Going to a pane can take a while, and the page asks for the state meanwhile.
            scope.spawn(move || {
                let response = answer(&request, host, key, shared);
                // Fails when the page is already closed.
                request.respond(response).ok();
            });
        }
    });
    Ok(())
}

fn answer(request: &Request, host: &str, key: &str, shared: &Shared) -> Response<std::io::Cursor<Vec<u8>>> {
    let header = |name: &'static str| {
        request.headers().iter().find(|header| header.field.equiv(name)).map(|header| header.value.as_str())
    };
    let empty = |code: u16| Response::from_string("").with_status_code(code);
    // Another site can point its own name at this computer. Its requests carry that name.
    if header("Host") != Some(host) {
        return empty(403);
    }
    if let (Method::Post, Some(pid)) = (request.method(), request.url().strip_prefix("/go/")) {
        if header(KEY_HEADER) != Some(key) {
            return empty(403);
        }
        // The page names an agent that this program found itself, and never a pane or a command.
        let pane = pid.parse().ok().and_then(|pid| shared.with(|view| view.agents.value.as_ref()?.pane(pid).cloned()));
        return match pane.map(|pane| pane.show()) {
            None => empty(404),
            Some(Ok(())) => empty(204),
            Some(Err(error)) => Response::from_string(format!("{error:#}")).with_status_code(409),
        };
    }
    if *request.method() != Method::Get {
        return empty(405);
    }
    let (kind, body) = match request.url() {
        "/" => ("text/html; charset=utf-8", PAGE.to_owned()),
        "/state" if header(KEY_HEADER) != Some(key) => return empty(403),
        "/state" => {
            let body = shared.with(|view| {
                view.asked = Some(Instant::now());
                serde_json::to_string(view)
            });
            shared.page_asked.notify_all();
            match body {
                Ok(body) => ("application/json", body),
                Err(_) => return empty(500),
            }
        }
        _ => return empty(404),
    };
    [
        ("Content-Type", kind),
        ("Cache-Control", "no-store"),
        ("X-Content-Type-Options", "nosniff"),
        (
            "Content-Security-Policy",
            "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; \
             frame-ancestors 'none'",
        ),
    ]
    .iter()
    .filter_map(|(name, value)| Header::from_bytes(*name, *value).ok())
    .fold(Response::from_string(body), Response::with_header)
}

/// Other users of this computer can reach the port too.
fn key() -> Result<String> {
    let mut bytes = [0; 16];
    File::open("/dev/urandom").and_then(|mut file| file.read_exact(&mut bytes)).context("no random numbers")?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn open_browser(address: &str) -> bool {
    let program = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    Command::new(program)
        .arg(address)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}
