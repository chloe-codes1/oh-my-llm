use std::{collections::BTreeMap, env, fmt, fs, path::PathBuf};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

pub(crate) const OLLAMA: &str = "ollama";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config {
    /// SSH hosts of the same server, tried in this order. Empty for someone who only uses the model.
    #[serde(default)]
    pub(crate) ssh: Vec<Name>,
    pub(crate) url: Url,
    pub(crate) model: Name,
    pub(crate) context: u64,
    /// The name you type, and the label launchd knows it by. Empty exactly when `ssh` is.
    #[serde(default)]
    pub(crate) services: BTreeMap<Name, Name>,
}

/// A word that is safe in a remote shell and cannot be read as an option.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub(crate) struct Name(String);

impl Name {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Name {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let plain = |letter: char| letter.is_ascii_alphanumeric() || "._-@:/".contains(letter);
        if text.is_empty() || text.starts_with('-') || !text.chars().all(plain) {
            return Err(format!("{text:?} may contain only letters, digits and ._-@:/ and cannot start with -"));
        }
        Ok(Self(text))
    }
}

impl From<Name> for String {
    fn from(name: Name) -> Self {
        name.0
    }
}

impl fmt::Display for Name {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0)
    }
}

/// The address of Ollama, without a slash at the end.
#[derive(Debug, Deserialize)]
#[serde(try_from = "String")]
pub(crate) struct Url(String);

impl TryFrom<String> for Url {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let address = text.strip_prefix("http://").or_else(|| text.strip_prefix("https://")).unwrap_or_default();
        if address.is_empty() || address.starts_with(['/', ':']) || address.contains(char::is_whitespace) {
            return Err(format!("{text:?} is not an http:// or https:// address"));
        }
        Ok(Self(text.trim_end_matches('/').to_owned()))
    }
}

impl fmt::Display for Url {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0)
    }
}

impl Config {
    pub(crate) fn load() -> Result<Self> {
        let path = path()?;
        let text = fs::read_to_string(&path).with_context(|| {
            format!("cannot read {}. Copy config.example.toml there and fill in your server", path.display())
        })?;
        let config: Self = toml::from_str(&text).with_context(|| format!("{} is not valid", path.display()))?;
        if config.ssh.is_empty() {
            ensure!(config.services.is_empty(), "{}: [services] needs at least one host in ssh", path.display());
        } else {
            config.service(OLLAMA).with_context(|| format!("{} is not valid", path.display()))?;
        }
        Ok(config)
    }

    /// The launchd label of a service.
    pub(crate) fn service(&self, name: &str) -> Result<&Name, UnknownService> {
        self.services.iter().find_map(|(key, label)| (key.as_str() == name).then_some(label)).ok_or_else(|| {
            UnknownService { name: name.to_owned(), known: self.services.keys().map(Name::to_string).collect() }
        })
    }
}

#[derive(Debug)]
pub(crate) struct UnknownService {
    name: String,
    known: Vec<String>,
}

impl fmt::Display for UnknownService {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "there is no service {:?} in [services]. Known: {}", self.name, self.known.join(", "))
    }
}

impl std::error::Error for UnknownService {}

fn path() -> Result<PathBuf> {
    if let Some(path) = env::var_os("OML_CONFIG") {
        return Ok(path.into());
    }
    let home = env::var_os("HOME").context("HOME is not set")?;
    Ok(PathBuf::from(home).join(".config/oh-my-llm/config.toml"))
}
