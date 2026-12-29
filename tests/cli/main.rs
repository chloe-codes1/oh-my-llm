mod home;

use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    process::{Child, Stdio},
    thread,
    time::{Duration, Instant},
};

use serde_json::json;

use home::{Home, json, succeed, text};

const CONFIG: &str = r#"
ssh = ["at-home", "away"]
url = "http://llm.example:11434/"
model = "small-model"
context = 65536
[services]
ollama = "local.ollama"
chat = "local.chat"
notes = "local.notes"
"#;

/// Someone who may use the model but has no account on the server.
const NO_SSH: &str = r#"
url = "http://llm.example:11434/"
model = "small-model"
context = 65536
"#;

const TAGS: &str =
    r#"{"models":[{"name":"small-model:latest","size":19569275920},{"name":"other:30b","size":18556700761}]}"#;
const RUNNING: &str = r#"{"models":[{"name":"small-model:latest","size":23100000000,"context_length":65536,"expires_at":"2026-01-02T03:34:05-08:00"}]}"#;

/// A home whose `ssh` runs the script here, among stand-ins for the programs of a server.
fn server() -> Home {
    let home = Home::new();
    configure(&home, CONFIG);
    home.tool("ssh", r#"case "$*" in *"-t --"*) exit 0 ;; esac; exec sh -s"#);
    home.tool("uptime", "echo '10:00  up 3 days,  4:34, 2 users, load averages: 1.00 2.00 3.00'");
    home.tool("memory_pressure", "echo 'System-wide memory free percentage: 15%'");
    home.tool(
        "sysctl",
        r#"case "$2" in vm.swapusage) echo 'total = 2048.00M  used = 1000.50M  free = 1047.50M' ;; *) echo 26624 ;; esac"#,
    );
    home.tool("df", "echo Filesystem; echo '/dev/disk1 1000000 1 400000 60% /System/Volumes/Data'");
    home.tool(
        "ioreg",
        r#"echo '"Device Utilization %"=42,"In use system memory"=21700000000,"Alloc system memory"=9'"#,
    );
    let log = home.path.join("ollama.log");
    fs::write(
        &log,
        "noise\n\
         [GIN] 2026/01/02 - 03:04:05 | 200 |  1.5s |  127.0.0.1 | POST     \"/v1/messages?beta=true\"\n\
         [GIN] 2026/01/02 - 03:04:06 | 200 |  2.5s |  127.0.0.1 | GET      \"/api/tags\"\n\
         [GIN] 2026/01/02 - 03:04:07 | 500 |  7m0s |  127.0.0.1 | POST     \"/v1/responses\"\n\
         [GIN] 2026/01/02 - 03:04:08 | 200 |  3.5s |  127.0.0.1 | POST     \"/api/chat\"\n",
    )
    .unwrap();
    home.tool(
        "launchctl",
        &format!(
            r#"case "$2" in
system/local.ollama) printf '\tstate = running\n\tstdout path = {}\n\t\tOLLAMA_CONTEXT_LENGTH => 65536\n' ;;
system/local.chat) printf '\tstate = not running\n' ;;
*) exit 113 ;;
esac"#,
            log.display()
        ),
    );
    home.tool("curl", &format!("case \"$*\" in *api/ps) echo '{RUNNING}' ;; *api/tags) echo '{TAGS}' ;; esac"));
    home.tool("claude", r#"env | grep -E '^(ANTHROPIC|CLAUDE_CODE|SLASH)' | sort; printf '<%s>\n' "$@""#);
    home.tool("codex", r#"printf '<%s>\n' "$@""#);
    home
}

fn configure(home: &Home, config: &str) {
    let folder = home.path.join(".config/oh-my-llm");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("config.toml"), config).unwrap();
}

#[test]
fn status_reports_what_the_server_says() {
    let mut status = json(&server().run(&["status", "--json"]));
    assert!(status["clock"].take().is_string());
    assert_eq!(
        status,
        json!({
            "clock": null,
            "uptime": "3 days, 4:34",
            "gpu_percent": 42,
            "gpu_memory_bytes": 21_700_000_000_u64,
            "gpu_memory_limit_bytes": 27_917_287_424_u64,
            "memory_used_percent": 85,
            "swap_used_bytes": 1_048_576_000,
            "disk_free_bytes": 409_600_000,
            "disk_total_bytes": 1_024_000_000,
            "services": [
                { "name": "chat", "state": "stopped" },
                { "name": "notes", "state": "not_installed" },
                { "name": "ollama", "state": "running" },
            ],
            "models": [
                { "name": "small-model:latest", "disk_bytes": 19_569_275_920_u64, "loaded": {
                    "memory_bytes": 23_100_000_000_u64, "context": 65536, "expires_at": "2026-01-02T03:34:05-08:00" } },
                { "name": "other:30b", "disk_bytes": 18_556_700_761_u64, "loaded": null },
            ],
            "recent_requests": [
                { "at": "2026/01/02 03:04:05", "client": "claude_code", "duration": "1.5s", "status": 200 },
                { "at": "2026/01/02 03:04:07", "client": "codex", "duration": "7m0s", "status": 500 },
                { "at": "2026/01/02 03:04:08", "client": "chat", "duration": "3.5s", "status": 200 },
            ],
            "context": 65536,
        })
    );
}

#[test]
fn status_draws_the_same_facts_for_people() {
    let shown = succeed(&server().run(&["status"]));
    for fact in [
        "up 3 days, 4:34",
        "42%",
        "21.7 / 27.9 GB",
        "85% used, swap 1.0 GB",
        "chat          stopped",
        "notes         not installed",
        "23.1 GB in memory, 64K context, stays until 03:34",
        "18.6 GB on disk",
        "Disk        █████████████████░░░░░░░░░░░  0.4 GB free",
        "03:04:07  Codex",
    ] {
        assert!(shown.contains(fact), "{fact:?} is missing from\n{shown}");
    }
    assert!(!shown.contains('\x1b'), "a pipe gets no color codes");
}

#[test]
fn what_cannot_be_read_is_unknown_and_not_zero() {
    let home = server();
    for tool in ["ioreg", "sysctl", "memory_pressure", "df", "curl", "uptime"] {
        home.tool(tool, "exit 1");
    }
    let status = json(&home.run(&["status", "--json"]));
    for key in ["gpu_percent", "gpu_memory_limit_bytes", "memory_used_percent", "swap_used_bytes", "models"] {
        assert!(status[key].is_null(), "{key} is {}", status[key]);
    }
    let shown = succeed(&home.run(&["status"]));
    assert!(shown.contains("Ollama does not answer") && shown.contains("unknown"), "{shown}");
}

#[test]
fn a_log_that_cannot_be_read_is_not_an_empty_log() {
    let home = server();
    let log = home.path.join("ollama.log");
    fs::write(&log, "").unwrap();
    assert_eq!(json(&home.run(&["status", "--json"]))["recent_requests"], json!([]));
    fs::remove_file(&log).unwrap();
    assert!(json(&home.run(&["status", "--json"]))["recent_requests"].is_null());
    assert!(succeed(&home.run(&["status"])).ends_with("Recent requests\n  unknown"));
}

#[test]
fn ollama_is_asked_at_the_address_its_job_listens_on() {
    for (listens, asked) in [
        ("100.64.0.7:12345", "100.64.0.7:12345"),
        ("0.0.0.0", "0.0.0.0:11434"),
        (":12345", "127.0.0.1:12345"),
        ("http://127.0.0.1:12345/", "127.0.0.1:12345"),
    ] {
        let home = server();
        home.tool("launchctl", &format!("printf '\\tstate = running\\n\\t\\tOLLAMA_HOST => {listens}\\n'"));
        home.tool("curl", &format!("case \"$*\" in *http://{asked}/api/ps) echo '{RUNNING}' ;; *http://{asked}/api/tags) echo '{TAGS}' ;; *) exit 7 ;; esac"));
        assert!(json(&home.run(&["status", "--json"]))["models"].is_array(), "{listens}: {}", home.calls());
        home.tool("ollama", "echo \"at $OLLAMA_HOST\" >&2; exit 1");
        assert!(text(&home.run(&["free"])).contains(&format!("at {asked}")), "{listens}");
    }
}

#[test]
fn a_model_that_never_expires_shows_no_time() {
    let home = server();
    let forever = RUNNING.replace("2026-01-02", "2319-04-09");
    home.tool("curl", &format!("case \"$*\" in *api/ps) echo '{forever}' ;; *api/tags) echo '{TAGS}' ;; esac"));
    let shown = succeed(&home.run(&["status"]));
    assert!(shown.contains("64K context, stays loaded"), "{shown}");
}

#[test]
fn the_next_host_is_tried_when_the_first_does_not_answer() {
    let home = server();
    home.tool("ssh", r#"case "$*" in *" at-home "*) exit 255 ;; esac; exec sh -s"#);
    assert_eq!(json(&home.run(&["status", "--json"]))["gpu_percent"], 42);
}

#[test]
fn logs_and_restart_go_to_the_host_that_answered() {
    let home = server();
    home.tool("ssh", r#"case "$*" in *" at-home "*) exit 255 ;; *"-t --"*) exit 0 ;; esac; exec sh -s"#);
    succeed(&home.run(&["logs"]));
    succeed(&home.run(&["restart", "ollama"]));
    assert!(home.calls().contains("ssh -t -- away tail"), "{}", home.calls());
    assert!(home.calls().contains("ssh -t -- away sudo"), "{}", home.calls());
}

#[test]
fn ssh_never_waits_for_a_password_while_reading() {
    let home = server();
    succeed(&home.run(&["status"]));
    assert!(home.calls().contains("BatchMode=yes"), "{}", home.calls());
}

#[test]
fn a_reader_that_leaves_early_is_not_an_error() {
    let home = server();
    let mut status = home.oml().arg("status").stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    drop(status.stdout.take());
    let output = status.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", text(&output));
}

#[test]
fn a_gpu_without_a_limit_shows_only_what_is_in_use() {
    let home = server();
    home.tool("sysctl", "echo 0");
    assert!(json(&home.run(&["status", "--json"]))["gpu_memory_limit_bytes"].is_null());
    assert!(succeed(&home.run(&["status"])).contains("  21.7 GB\n"));
}

#[test]
fn an_unreachable_server_has_its_own_exit_code_and_a_reason() {
    let home = server();
    home.tool("ssh", "echo 'Host key verification failed.' >&2; exit 255");
    let output = home.run(&["status"]);
    assert_eq!(output.status.code(), Some(3));
    assert!(text(&output).contains("Host key verification failed."), "{}", text(&output));
}

#[test]
fn watch_survives_a_lost_connection() {
    let home = server();
    let lost = home.path.join("lost");
    home.tool("ssh", &format!("[ -e '{}' ] && exit 255; exec sh -s", lost.display()));
    let mut watch = home.oml().arg("watch").stdout(Stdio::piped()).spawn().unwrap();
    let mut stdout = watch.stdout.take().unwrap();
    let mut seen = String::new();
    let mut wait_for = |fact: &str| {
        let started = Instant::now();
        while !seen.contains(fact) {
            assert!(started.elapsed() < Duration::from_secs(20), "{fact:?} never came:\n{seen}");
            let mut buffer = [0; 8192];
            let count = stdout.read(&mut buffer).unwrap();
            seen.push_str(&String::from_utf8_lossy(&buffer[..count]));
            thread::sleep(Duration::from_millis(5));
        }
        seen.clear();
    };
    wait_for("ctrl+c to leave");
    fs::write(&lost, "").unwrap();
    wait_for("Trying again");
    fs::remove_file(&lost).unwrap();
    wait_for("up 3 days");
    watch.kill().unwrap();
    watch.wait().unwrap();
}

#[test]
fn free_unloads_every_loaded_model() {
    let home = server();
    home.tool("ollama", "[ \"$1\" = ps ] && printf 'NAME ID\\nsmall-model:latest abc\\nother:30b def\\n'; exit 0");
    let shown = succeed(&home.run(&["free"]));
    assert!(shown.contains("small-model:latest, other:30b"), "{shown}");
    assert!(home.calls().contains("ollama stop small-model:latest\nollama stop other:30b"), "{}", home.calls());
}

#[test]
fn free_says_when_nothing_was_loaded_and_when_ollama_is_down() {
    let home = server();
    home.tool("ollama", "echo 'NAME ID'");
    assert_eq!(succeed(&home.run(&["free"])), "No model was loaded.");
    home.tool("ollama", "echo 'could not connect to ollama' >&2; exit 1");
    let output = home.run(&["free"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output).contains("could not connect to ollama"), "{}", text(&output));
    home.tool("ollama", "[ \"$1\" = ps ] && printf 'NAME ID\\nsmall-model:latest abc\\n'");
    assert_eq!(home.run(&["free"]).status.code(), Some(1), "a model that does not stop is not reported as unloaded");
}

#[test]
fn restart_uses_the_label_and_leaves_the_password_to_sudo() {
    let home = server();
    succeed(&home.run(&["restart", "ollama"]));
    assert!(
        home.calls().contains("ssh -t -- at-home sudo launchctl kickstart -k system/local.ollama"),
        "{}",
        home.calls()
    );
}

#[test]
fn restart_refuses_a_service_that_is_not_there() {
    let home = server();
    assert_eq!(home.run(&["restart", "notes"]).status.code(), Some(1));
    assert_eq!(home.run(&["restart", "nope"]).status.code(), Some(2));
    assert_eq!(home.run(&["logs", "nope"]).status.code(), Some(2));
    assert!(!home.calls().contains("sudo"), "{}", home.calls());
}

#[test]
fn a_dry_run_touches_nothing() {
    let home = server();
    let shown = succeed(&home.run(&["restart", "ollama", "--dry-run"]));
    assert_eq!(shown, "sudo launchctl kickstart -k system/local.ollama");
    assert!(succeed(&home.run(&["free", "--dry-run"])).contains("ollama stop"));
    assert_eq!(home.calls(), "");
}

#[test]
fn logs_follows_the_file_launchd_writes_to() {
    let home = server();
    succeed(&home.run(&["logs"]));
    let follow = format!("ssh -t -- at-home tail -n 30 -F '{}'", home.path.join("ollama.log").display());
    assert!(home.calls().contains(&follow), "{}", home.calls());
    assert_eq!(home.run(&["logs", "chat"]).status.code(), Some(1), "this job has no log file");
}

#[test]
fn claude_gets_the_server_and_the_prompt_after_another_option() {
    let shown = succeed(&server().run(&["claude", "fix the bug", "-p", "--help"]));
    for line in [
        "ANTHROPIC_BASE_URL=http://llm.example:11434",
        "ANTHROPIC_API_KEY=",
        "ANTHROPIC_DEFAULT_HAIKU_MODEL=small-model",
        "CLAUDE_CODE_SUBAGENT_MODEL=small-model",
        "CLAUDE_CODE_MAX_CONTEXT_TOKENS=65536",
        "CLAUDE_CODE_DISABLE_AUTO_MEMORY=1",
        "SLASH_COMMAND_TOOL_CHAR_BUDGET=5000",
    ] {
        assert!(shown.lines().any(|shown| shown == line), "{line:?} is missing from\n{shown}");
    }
    assert!(shown.ends_with("<--strict-mcp-config>\n<fix the bug>\n<-p>\n<--help>"), "{shown}");
}

#[test]
fn claude_settings_that_name_another_provider_are_overruled() {
    let shown = succeed(&server().run(&["claude"]));
    let settings = shown.lines().skip_while(|line| *line != "<--settings>").nth(1).expect("--settings is passed");
    let settings: serde_json::Value = serde_json::from_str(&settings[1..settings.len() - 1]).unwrap();
    assert_eq!(settings["env"]["ANTHROPIC_BASE_URL"], "http://llm.example:11434");
    for provider in ["BEDROCK", "VERTEX", "FOUNDRY", "MANTLE", "ANTHROPIC_AWS", "ANTHROPIC_GOOGLE_CLOUD"] {
        assert_eq!(settings["env"][format!("CLAUDE_CODE_USE_{provider}")], "", "{provider}");
    }
}

#[test]
fn codex_gets_the_server_without_a_profile_file() {
    let home = server();
    let shown = succeed(&home.run(&["codex", "exec", "fix the bug"]));
    for line in [
        r#"<model="small-model">"#,
        "<model_context_window=65536>",
        r#"<model_providers.oml.base_url="http://llm.example:11434/v1/">"#,
        r#"<model_providers.oml.wire_api="responses">"#,
    ] {
        assert!(shown.lines().any(|shown| shown == line), "{line:?} is missing from\n{shown}");
    }
    assert!(shown.ends_with("<exec>\n<fix the bug>"), "{shown}");
    assert!(!home.path.join(".codex").exists());
}

#[test]
fn an_agent_does_not_start_when_ollama_does_not_answer() {
    let home = server();
    home.tool("curl", "exit 7");
    for agent in ["claude", "codex"] {
        let output = home.run(&[agent]);
        assert_eq!(output.status.code(), Some(1));
        assert!(text(&output).contains("http://llm.example:11434 does not answer"), "{}", text(&output));
    }
    assert!(!home.calls().contains("codex"), "{}", home.calls());
}

#[test]
fn doctor_passes_a_healthy_setup_and_names_each_problem() {
    let home = server();
    let healthy = CONFIG.replace("chat = \"local.chat\"\nnotes = \"local.notes\"\n", "");
    configure(&home, &healthy);
    succeed(&home.run(&["doctor"]));

    configure(&home, &CONFIG.replace("65536", "32768").replace("small-model", "missing"));
    let output = home.run(&["doctor", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let checks: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap();
    let failed: Vec<&str> = checks
        .iter()
        .filter(|check| !check["problem"].is_null())
        .map(|check| check["name"].as_str().unwrap())
        .collect();
    assert_eq!(failed, ["service chat", "service notes", "model missing", "context length"]);

    configure(&home, &healthy);
    home.tool("curl", "exit 7");
    fs::remove_file(home.tools().join("codex")).unwrap();
    let shown = text(&home.run(&["doctor"]));
    for problem in ["FAIL  Ollama from here", "FAIL  codex", "ok    claude"] {
        assert!(shown.contains(problem), "{problem:?} is missing from\n{shown}");
    }
}

#[test]
fn doctor_fails_for_an_agent_that_is_there_but_does_not_start() {
    let home = server();
    configure(&home, NO_SSH);
    home.tool("claude", "exit 1");
    let codex = home.tools().join("codex");
    fs::remove_file(&codex).unwrap();
    fs::write(&codex, "not executable").unwrap();
    let shown = text(&home.run(&["doctor"]));
    for problem in ["FAIL  claude: does not start", "FAIL  codex: does not start"] {
        assert!(shown.contains(problem), "{problem:?} is missing from\n{shown}");
    }
}

#[test]
fn without_ssh_the_agents_and_doctor_still_work() {
    let home = server();
    configure(&home, NO_SSH);
    assert!(succeed(&home.run(&["claude"])).contains("ANTHROPIC_BASE_URL=http://llm.example:11434"));
    assert!(succeed(&home.run(&["codex"])).contains("http://llm.example:11434/v1/"));
    let checks = json(&home.run(&["doctor", "--json"]));
    let names: Vec<&str> = checks.as_array().unwrap().iter().map(|check| check["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Ollama from here", "claude", "codex"]);
    assert!(!home.calls().contains("ssh"), "{}", home.calls());
}

#[test]
fn without_ssh_a_command_for_the_server_says_what_is_missing() {
    let home = server();
    configure(&home, NO_SSH);
    for command in [&["status"][..], &["watch"], &["logs"], &["free"], &["free", "--dry-run"], &["restart", "ollama"]] {
        let output = home.run(command);
        assert_eq!(output.status.code(), Some(2), "{command:?}: {}", text(&output));
        assert!(text(&output).contains("no ssh hosts"), "{command:?}: {}", text(&output));
    }
    assert_eq!(home.calls(), "");
}

#[test]
fn a_wrong_config_is_refused_before_anything_runs() {
    let home = server();
    for (from, to) in [
        ("local.chat", "x; rm -rf ~"),
        ("at-home", "-oProxyCommand=evil"),
        ("http://", "file://"),
        ("http://llm.example:11434/", "http://"),
        ("http://llm.example:11434/", "http://:11434"),
        ("at-home", "-v"),
        ("context", "contxt"),
        ("context", "typo = 1\ncontext"),
        ("ollama =", "llm ="),
        (r#"["at-home", "away"]"#, "[]"),
        (r#"ssh = ["at-home", "away"]"#, ""),
    ] {
        configure(&home, &CONFIG.replace(from, to));
        let output = home.run(&["status"]);
        assert_eq!(output.status.code(), Some(2), "{to:?}: {}", text(&output));
    }
    fs::remove_dir_all(home.path.join(".config")).unwrap();
    let output = home.run(&["status"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output).contains("config.example.toml"), "{}", text(&output));
    assert_eq!(home.calls(), "");
}

/// A running `oml app`, stopped at the end of the test.
struct App {
    child: Child,
    host: String,
    key: String,
}

impl App {
    fn start(home: &Home) -> Self {
        let mut child = home.oml().args(["app", "--no-open"]).stdout(Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let (host, key) = line.trim().strip_prefix("http://").unwrap().split_once("/#").unwrap();
        Self { child, host: host.to_owned(), key: key.to_owned() }
    }

    fn send(&self, request: &str, host: &str, key: &str) -> String {
        let mut stream = TcpStream::connect(&self.host).unwrap();
        write!(stream, "{request} HTTP/1.1\r\nHost: {host}\r\nX-Oml-Key: {key}\r\nConnection: close\r\n\r\n").unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    /// Asks like a page does, until the answer is ready.
    fn state(&self, ready: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
        let start = Instant::now();
        loop {
            let answer = self.send("GET /state", &self.host, &self.key);
            let state = serde_json::from_str(answer.split_once("\r\n\r\n").unwrap().1).unwrap();
            if ready(&state) {
                return state;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "never ready: {state}");
            thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

fn everything_was_read(state: &serde_json::Value) -> bool {
    !state["server"]["value"].is_null() && !state["agents"]["value"].is_null()
}

/// Four agents: Claude Code and Codex, each once on the server and once on a cloud model.
fn agents(home: &Home) {
    home.tool(
        "claude",
        r#"echo '[{"pid":1,"sessionId":"s1","cwd":"/work/site","status":"busy","name":"fix login"},{"pid":2,"sessionId":"s2","cwd":"/work/api","status":"new-word"}]'"#,
    );
    home.tool("pgrep", "echo 3; echo 4; echo 5");
    home.tool(
        "ps",
        r#"for pid; do :; done
printf 'Mon Dec 28 09:00:00 2026 '
case "$pid" in
1) echo 'claude --settings {"env":{"ANTHROPIC_BASE_URL":"http://llm.example:11434"}}' ;;
3) echo 'codex -c model_providers.oml.base_url="http://llm.example:11434/v1/"' ;;
5) echo 'codex app-server' ;;
*) echo agent ;;
esac"#,
    );
    let sessions = home.path.join("codex/sessions/2026");
    fs::create_dir_all(&sessions).unwrap();
    let meta = |id: &str| format!(r#"{{"type":"session_meta","payload":{{"id":"{id}","model_provider":"openai"}}}}"#);
    let event = |kind: &str| format!(r#"{{"type":"event_msg","payload":{{"type":"{kind}"}}}}"#);
    let (started, complete) = (event("task_started"), event("task_complete"));
    fs::write(sessions.join("3.jsonl"), format!("{}\n{started}\n{complete}\n{started}\n", meta("s3"))).unwrap();
    fs::write(sessions.join("4.jsonl"), format!("{}\n{started}\n{complete}\n", meta("s4"))).unwrap();
    fs::write(
        home.path.join("codex/session_index.jsonl"),
        "{\"id\":\"s4\",\"thread_name\":\"old\"}\n{\"id\":\"s4\",\"thread_name\":\"new\"}\n",
    )
    .unwrap();
    home.tool("lsof", &format!("printf 'p1\\nfcwd\\nn/work/tool\\nf9\\nn{}/%s.jsonl\\n' \"$3\"", sessions.display()));
}

/// tuios with the agents 2 and 3 in its panes, and one window on the session `front`.
fn tuios(home: &Home) {
    home.tool(
        "tuios",
        r#"case "$1" in
list-agents) echo '{"success":true,"agents":[
    {"session":"-back","window_id":"w2","agent_session_id":"s2","needs_you":false},
    {"session":"front","window_id":"w3","agent_session_id":"s3","needs_you":true},
    {"session":"front","window_id":"w9","agent_session_id":""}]}' ;;
list-clients) echo '[{"client_id":"c1","pid":70,"session":""},{"client_id":"c2","pid":71,"session":"front"}]' ;;
esac"#,
    );
}

#[test]
fn app_tells_which_agents_work_and_which_use_the_server() {
    let home = server();
    agents(&home);
    let state = App::start(&home).state(everything_was_read);
    assert_eq!(state["server"]["value"]["gpu_percent"], 42);
    let started = "Mon Dec 28 09:00:00 2026";
    assert_eq!(
        state["agents"]["value"],
        json!({ "unreadable": [], "found": [
            { "program": "claude_code", "pid": 1, "name": "fix login", "folder": "/work/site", "started": started,
              "state": "working", "on_server": true, "pane": null },
            { "program": "claude_code", "pid": 2, "name": null, "folder": "/work/api", "started": started,
              "state": null, "on_server": false, "pane": null },
            { "program": "codex", "pid": 3, "name": null, "folder": "/work/tool", "started": started,
              "state": "working", "on_server": true, "pane": null },
            { "program": "codex", "pid": 4, "name": "new", "folder": "/work/tool", "started": started,
              "state": "idle", "on_server": false, "pane": null },
        ] })
    );
}

#[test]
fn app_learns_from_tuios_who_waits_and_where() {
    let home = server();
    agents(&home);
    tuios(&home);
    let state = App::start(&home).state(everything_was_read);
    let found = &state["agents"]["value"]["found"];
    assert_eq!(found[0]["pane"], json!(null));
    assert_eq!(found[1]["pane"], json!({ "session": "-back", "window_id": "w2" }));
    assert_eq!(found[2]["state"], "waiting", "its file says working, but tuios knows better");
}

#[test]
fn app_does_not_call_a_tuios_that_it_cannot_read_absent() {
    let home = server();
    agents(&home);
    let unreadable = |script| {
        home.tool("tuios", script);
        let state = App::start(&home).state(everything_was_read);
        assert_eq!(state["agents"]["value"]["found"].as_array().unwrap().len(), 4);
        state["agents"]["value"]["unreadable"].clone()
    };
    assert_eq!(unreadable("echo '[]'"), json!(["tuios"]));
    assert_eq!(unreadable("exit 1"), json!(["tuios"]));
    assert_eq!(unreadable("exit 3"), json!([]), "it is not running");
}

#[test]
fn app_goes_to_the_pane_of_an_agent() {
    let home = server();
    agents(&home);
    tuios(&home);
    let app = App::start(&home);
    app.state(everything_was_read);
    let go = |pid: &str, key: &str| app.send(&format!("POST /go/{pid}"), &app.host, key);
    let moves = || -> Vec<String> {
        let moved = |line: &&str| line.contains("focus-window") || line.contains("switch-session");
        home.calls().lines().filter(moved).map(str::to_owned).collect()
    };

    assert!(go("2", "").starts_with("HTTP/1.1 403"));
    assert!(go("1", &app.key).starts_with("HTTP/1.1 404"), "it is in no pane");
    assert!(go("w2", &app.key).starts_with("HTTP/1.1 404"));
    assert_eq!(moves(), Vec::<String>::new());

    assert!(go("3", &app.key).starts_with("HTTP/1.1 204"));
    assert_eq!(moves(), ["tuios focus-window --session front w3"], "the window shows this session already");
    assert!(go("2", &app.key).starts_with("HTTP/1.1 204"));
    assert_eq!(moves()[1..], ["tuios focus-window --session -back w2", "tuios switch-session --client c2 -- -back"]);

    #[cfg(target_os = "macos")]
    {
        home.tool("open", "");
        let helper = "/Applications/My Term.app/Contents/Helper.app/Contents/MacOS/Helper";
        home.tool("ps", &format!("case \"$*\" in *71) echo ' 70 -zsh' ;; *70) echo '  1 {helper}' ;; esac"));
        assert!(go("3", &app.key).starts_with("HTTP/1.1 204"));
        assert!(home.calls().ends_with("\nopen /Applications/My Term.app\n"), "{}", home.calls());
    }

    home.tool("tuios", "[ $1 = list-clients ] && echo '[]'");
    let answer = go("2", &app.key);
    assert!(answer.starts_with("HTTP/1.1 409") && answer.contains("tuios attach -back"), "{answer}");
    home.tool("tuios", "printf 'the pane is gone\\nFix: look elsewhere\\n' >&2; exit 1");
    assert!(go("2", &app.key).ends_with("\r\n\r\nthe pane is gone"));
}

#[test]
fn app_does_not_call_agents_that_it_cannot_read_none() {
    let home = server();
    home.tool("claude", "exit 1");
    home.tool("pgrep", "exit 1");
    let state = App::start(&home).state(everything_was_read);
    assert_eq!(state["agents"]["value"], json!({ "found": [], "unreadable": ["claude_code"] }));
}

#[test]
fn app_answers_only_its_own_page() {
    let home = server();
    let app = App::start(&home);
    let page = app.send("GET /", &app.host, "");
    assert!(page.starts_with("HTTP/1.1 200") && page.contains("default-src 'none'"), "{page}");
    for (request, host, key, code) in [
        ("GET /state", app.host.as_str(), "", 403),
        ("GET /state", "evil.example", app.key.as_str(), 403),
        ("GET /", "evil.example", "", 403),
        ("POST /state", app.host.as_str(), app.key.as_str(), 405),
        ("GET /other", app.host.as_str(), app.key.as_str(), 404),
    ] {
        let answer = app.send(request, host, key);
        assert!(answer.starts_with(&format!("HTTP/1.1 {code}")), "{request} {host}: {answer}");
        assert!(!answer.contains("agents"), "{answer}");
    }
    assert_eq!(home.calls(), "", "nothing is read before a page asks");
}

#[test]
fn many_pages_ask_the_server_only_once() {
    let home = server();
    let app = App::start(&home);
    app.state(everything_was_read);
    for _ in 0..10 {
        app.state(everything_was_read);
    }
    assert_eq!(home.calls().matches("ssh ").count(), 1, "{}", home.calls());
}

#[test]
fn app_keeps_the_last_values_when_the_server_is_gone() {
    let home = server();
    let app = App::start(&home);
    app.state(everything_was_read);
    home.tool("ssh", "echo 'no route' >&2; exit 255");
    let state = app.state(|state| !state["server"]["problem"].is_null());
    assert!(state["server"]["problem"].as_str().unwrap().contains("no route"), "{state}");
    assert_eq!(state["server"]["value"]["gpu_percent"], 42);
}

#[test]
fn app_without_ssh_knows_the_models_and_nothing_else() {
    let home = server();
    configure(&home, NO_SSH);
    let state = App::start(&home).state(everything_was_read);
    let server = &state["server"]["value"];
    assert_eq!(state["ssh"], false);
    assert_eq!(server["models"][0]["loaded"]["memory_bytes"], 23_100_000_000_u64);
    assert_eq!(server["gpu_percent"], json!(null));
    assert!(!home.calls().contains("ssh"), "{}", home.calls());
}
