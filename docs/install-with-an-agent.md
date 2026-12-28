# Install with an agent

This page is for a coding agent that sets up `oml` for someone, on their laptop.

## Before you change anything

1. Check what is there: `command -v brew cargo oml claude codex ssh`, and whether `~/.config/oh-my-llm/config.toml` exists. Never overwrite that file.
2. Ask the person, in one message:
   - What are the SSH hosts of the server, at home and away?
   - What is Ollama's address, and which model should agents use?
3. If there is no server yet, stop. Show them [Set up the server](server-setup.md). Its steps need their password.

## Install

After the person agrees:

```sh
brew install chloe-codes1/tap/oml
```

Without Homebrew but with Rust: `cargo install --locked --git https://github.com/chloe-codes1/oh-my-llm`. With neither, ask the person which one to install. Then write the config, following [Configuration](configuration.md). To find the values on the server, only read:

```sh
ssh HOST 'launchctl print system/LABEL | grep -E "state|OLLAMA_"'
ssh HOST 'curl -s http://127.0.0.1:11434/api/tags'
```

## Check

```sh
oml doctor --json
```

`problem` is `null` for a check that passed. Fix what is on the laptop. For anything on the server, show the person the command and let them run it.

Do not type a password, open a port, change SSH settings or restart a service. If a command fails, show its output and ask.
