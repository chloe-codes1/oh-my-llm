//! Starts coding agents on the server's model.

use std::{
    collections::BTreeMap,
    env,
    ffi::OsString,
    os::unix::process::CommandExt,
    process::{Command, Stdio},
};

use anyhow::{Context, Result, ensure};

use crate::config::{Config, Url};

/// Every tool definition is read again by a slow model at the start of each session.
const CLAUDE_TOOLS: &str = "Bash,Read,Edit,Write,Skill,Agent";
const SKILL_LIST_LETTERS: &str = "5000";

/// Whether Ollama answers from this computer, which is the way the agents reach it.
pub(crate) fn answers(url: &Url) -> Result<bool> {
    let status = Command::new("curl")
        .args(["-fsS", "-m", "5", "-o", "/dev/null", &format!("{url}/api/version")])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("could not run curl")?;
    Ok(status.success())
}

fn check(url: &Url) -> Result<()> {
    ensure!(answers(url)?, "Ollama at {url} does not answer. Run `oml doctor` to find out why");
    Ok(())
}

/// Everything that decides which server and model Claude Code talks to.
fn claude_variables(config: &Config) -> BTreeMap<&'static str, String> {
    let mut variables = BTreeMap::from([
        ("ANTHROPIC_BASE_URL", config.url.to_string()),
        // Ollama ignores the token, but Claude Code asks for a login without one.
        ("ANTHROPIC_AUTH_TOKEN", "ollama".to_owned()),
        ("ANTHROPIC_API_KEY", String::new()),
        // Claude Code assumes 1M tokens for a model it does not know, and would compact too late.
        ("CLAUDE_CODE_MAX_CONTEXT_TOKENS", config.context.to_string()),
    ]);
    // Claude Code also calls smaller models in the background. Only one model fits on the server.
    for name in [
        "ANTHROPIC_DEFAULT_FABLE_MODEL",
        "ANTHROPIC_DEFAULT_OPUS_MODEL",
        "ANTHROPIC_DEFAULT_SONNET_MODEL",
        "ANTHROPIC_DEFAULT_HAIKU_MODEL",
        "CLAUDE_CODE_SUBAGENT_MODEL",
    ] {
        variables.insert(name, config.model.to_string());
    }
    // Any of these makes Claude Code ignore ANTHROPIC_BASE_URL and send prompts to a cloud.
    for name in [
        "CLAUDE_CODE_USE_BEDROCK",
        "CLAUDE_CODE_USE_VERTEX",
        "CLAUDE_CODE_USE_FOUNDRY",
        "CLAUDE_CODE_USE_MANTLE",
        "CLAUDE_CODE_USE_ANTHROPIC_AWS",
        "CLAUDE_CODE_USE_ANTHROPIC_GOOGLE_CLOUD",
    ] {
        variables.insert(name, String::new());
    }
    variables
}

/// Returns only when Claude Code cannot be started.
pub(crate) fn claude(config: &Config, arguments: &[OsString]) -> Result<()> {
    check(&config.url)?;
    let variables = claude_variables(config);
    // The "env" of the user's settings files wins over the environment, and --settings wins over those.
    let settings = serde_json::json!({ "env": variables }).to_string();
    let mut command = Command::new("claude");
    command.envs(&variables).env("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1");
    if env::var_os("SLASH_COMMAND_TOOL_CHAR_BUDGET").is_none() {
        command.env("SLASH_COMMAND_TOOL_CHAR_BUDGET", SKILL_LIST_LETTERS);
    }
    // --tools takes every word after it, so another option must stand between it and the prompt.
    command
        .args(["--model", config.model.as_str(), "--tools", CLAUDE_TOOLS, "--settings", &settings])
        .args(["--exclude-dynamic-system-prompt-sections", "--strict-mcp-config"])
        .args(arguments);
    Err(command.exec()).context("could not run claude")
}

/// Returns only when Codex cannot be started.
pub(crate) fn codex(config: &Config, arguments: &[OsString]) -> Result<()> {
    check(&config.url)?;
    let text = |value: &str| toml::Value::String(value.to_owned()).to_string();
    let settings = [
        ("model", text(config.model.as_str())),
        ("model_provider", text("oml")),
        ("model_context_window", config.context.to_string()),
        ("model_providers.oml.name", text("oh-my-llm")),
        ("model_providers.oml.base_url", text(&format!("{}/v1/", config.url))),
        ("model_providers.oml.wire_api", text("responses")),
    ];
    let mut command = Command::new("codex");
    for (key, value) in settings {
        command.arg("-c").arg(format!("{key}={value}"));
    }
    Err(command.args(arguments).exec()).context("could not run codex")
}
