<p align="center">
  <img src="docs/images/logo.svg" width="280" alt="Oml, a small purple server with llama ears, between two laptops that use it">
</p>

<h1 align="center">oh-my-llm</h1>

**Use your Mac as a private LLM server for Claude Code and Codex.** `oml` runs on your laptop. It shows what the server is doing, and starts your coding agents on the server's model instead of a cloud API.

> **Early version.** It works with a server that already runs. It does not set one up yet, but [the steps are written down](docs/server-setup.md).

![oml status: GPU, memory, services, models and the last requests of the server](docs/images/status.png)

<sub>Made-up data.</sub>

## Quick start

You need a Mac that runs Ollama ([how to set it up](docs/server-setup.md)), and a laptop with [Homebrew](https://brew.sh) and Claude Code or Codex. On the laptop:

```sh
brew install chloe-codes1/tap/oml
mkdir -p ~/.config/oh-my-llm
curl -fsSL --no-clobber https://raw.githubusercontent.com/chloe-codes1/oh-my-llm/main/config.example.toml -o ~/.config/oh-my-llm/config.toml
```

With [Rust](https://rustup.rs) instead of Homebrew: `cargo install --locked --git https://github.com/chloe-codes1/oh-my-llm`

Fill in your server in `~/.config/oh-my-llm/config.toml`. Then:

```sh
oml doctor    # checks everything and says how to fix it
oml claude    # Claude Code on your own model
```

Or let an agent you already have do it. Paste this into it:

```text
Set up oh-my-llm for me. Follow https://raw.githubusercontent.com/chloe-codes1/oh-my-llm/main/docs/install-with-an-agent.md
```

## Commands

| Command | What it does |
|---|---|
| `oml status` | GPU, memory, disk, services, models and recent requests |
| `oml watch` | The same, refreshed every 3 seconds |
| `oml claude [ARGS]` | Claude Code on the server's model |
| `oml codex [ARGS]` | Codex on the server's model |
| `oml logs [SERVICE]` | Follow the log of a service |
| `oml free` | Unload the model to free memory |
| `oml restart SERVICE` | Restart a service. The server asks for its password |
| `oml app` | Open a page that shows the server, the agents on this computer, and which of them use the server. For an agent in [tuios](https://github.com/Gaurav-Gosain/tuios), it can go to its pane |
| `oml doctor` | Check the setup and say how to fix it |

`oml claude` and `oml codex` pass every argument on: `oml claude "fix the failing test"`, `oml codex exec "explain this repo"`.

## How it works

```text
laptop                                  server, a Mac
  oml status, logs, free  ── SSH ─────▶   launchd, Ollama
  oml claude, oml codex   ── HTTP ────▶   Ollama ── model on the GPU
```

Nothing of `oml` is installed on the server. At home it uses your network. Away from home, put both on [Tailscale](https://tailscale.com).

**Ollama has no login.** Anyone who can reach its port can use it, so never open that port to the internet. See [Security](SECURITY.md).

## For scripts and agents

- `oml status --json` and `oml doctor --json` print JSON. A value that could not be read is `null`, never zero.
- `oml free --dry-run` and `oml restart SERVICE --dry-run` print what would run on the server, and do nothing.
- Exit codes: `0` fine, `1` failed, `2` wrong usage or config, `3` server unreachable. `oml doctor` exits with `1` when any check fails.
- `oml` never asks for a password or token and never stores one. `oml restart` hands your terminal to `sudo` on the server.

## What `oml claude` changes

A home server reads a prompt far more slowly than a cloud API, so `oml claude` starts with a smaller one: six tools, no MCP servers, no auto memory, and a shorter list of skills. It also tells Claude Code the real context size, so that long sessions are compacted in time.

Your own settings cannot send these prompts to another provider: the server's address wins over the environment and your Claude Code settings files. Only settings that your organization manages, or a `--settings` you pass yourself, can change that.

It changes no settings in `~/.claude` or `~/.codex`. Plain `claude` and `codex` work as before.

## Documentation

- [Set up the server](docs/server-setup.md)
- [Install with an agent](docs/install-with-an-agent.md)
- [Configuration](docs/configuration.md)
- [Troubleshooting](docs/troubleshooting.md)
- [Contributing](CONTRIBUTING.md), [Security](SECURITY.md), [Changelog](CHANGELOG.md)

## Status

Early. Tested on one Mac Studio (M1 Max, 32 GB) with Ollama 0.40. [Reports from other Macs](CONTRIBUTING.md) are welcome.

A sibling of [oh-my-tuios](https://github.com/chloe-codes1/oh-my-tuios).

## License

[MIT](LICENSE). Not affiliated with Apple, Anthropic, OpenAI, Ollama or Tailscale.
