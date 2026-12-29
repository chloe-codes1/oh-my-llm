use std::{io::ErrorKind, process::Command};

use anyhow::Result;
use serde::Serialize;

use crate::{
    agents,
    config::Config,
    ssh::Server,
    status::{self, State},
};

#[derive(Debug, Serialize)]
pub(crate) struct Check {
    pub(crate) name: String,
    /// What is wrong and how to fix it. `None` when all is well.
    pub(crate) problem: Option<String>,
}

pub(crate) fn run(config: &Config, server: Option<&Server<'_>>) -> Result<Vec<Check>> {
    let mut checks = Vec::new();
    let mut check = |name: String, problem: Option<String>| checks.push(Check { name, problem });

    match server.map(|server| status::read(config, server)).transpose() {
        Ok(None) => {}
        Err(error) => check("SSH".to_owned(), Some(format!("{error:#}"))),
        Ok(Some(status)) => {
            check("SSH".to_owned(), None);
            for service in &status.services {
                let name = &service.name;
                let problem = match service.state {
                    State::Running => None,
                    State::Stopped => Some(format!("stopped. Try `oml restart {name}`, then `oml logs {name}`")),
                    State::NotInstalled => Some("launchd does not know it. Check its label in [services]".to_owned()),
                };
                check(format!("service {name}"), problem);
            }
            let model = config.model.as_str();
            let installed = |found: &str| found == model || found.strip_suffix(":latest") == Some(model);
            check(
                format!("model {model}"),
                match &status.models {
                    None => Some("Ollama does not answer on the server itself. See `oml logs ollama`".to_owned()),
                    Some(models) if models.iter().any(|found| installed(&found.name)) => None,
                    Some(_) => Some(format!("not installed. Run `ollama pull {model}` on the server")),
                },
            );
            check(
                "context length".to_owned(),
                match status.context {
                    Some(context) if context == config.context => None,
                    Some(context) => Some(format!(
                        "Ollama runs with {context} but the config says {}. Agents would compact at the wrong time",
                        config.context
                    )),
                    None => Some("Ollama's launchd job does not set OLLAMA_CONTEXT_LENGTH".to_owned()),
                },
            );
        }
    }
    let url = &config.url;
    check(
        "Ollama from here".to_owned(),
        (!agents::answers(url)?)
            .then(|| format!("{url} does not answer. Is Tailscale on, and does OLLAMA_HOST allow it?")),
    );
    for program in ["claude", "codex"] {
        // A file with that name is not enough. It can lack a library, or the permission to run.
        let problem = match Command::new(program).arg("--version").output() {
            Ok(output) if output.status.success() => None,
            Err(error) if error.kind() == ErrorKind::NotFound => Some("not installed on this computer".to_owned()),
            _ => Some(format!("does not start. Run `{program} --version` to see why")),
        };
        check(program.to_owned(), problem);
    }
    Ok(checks)
}
