# oh-my-llm

Turn your Mac into a private LLM server for Claude Code and Codex.

`oml` runs on your laptop. It shows what the server is doing, and starts your coding agents on the server's model instead of a cloud API.

> **Early version.** It works with a server that already runs. It does not set one up yet.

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
| `oml doctor` | Check the setup and say how to fix it |

`oml claude` and `oml codex` pass every argument on: `oml claude "fix the failing test"`, `oml codex exec "explain this repo"`.

## What you need

On the server, a Mac:

- [Ollama](https://ollama.com) as a launchd daemon that sets `OLLAMA_CONTEXT_LENGTH` and writes its log to a file
- Remote Login (SSH) with your key

On your laptop:

- SSH hosts for the server in `~/.ssh/config`
- Claude Code or Codex

To use it away from home, put both on [Tailscale](https://tailscale.com). **Ollama has no login.** Anyone who can reach its port can use it, so never open that port to the internet.

## Install

```sh
git clone https://github.com/chloe-codes1/oh-my-llm
cd oh-my-llm
cargo install --path .
mkdir -p ~/.config/oh-my-llm
cp config.example.toml ~/.config/oh-my-llm/config.toml   # then fill in your server
oml doctor
```

## For scripts and agents

- `oml status --json` and `oml doctor --json` print JSON. A value that could not be read is `null`, never zero.
- `oml free --dry-run` and `oml restart SERVICE --dry-run` print what would run on the server, and do nothing.
- Exit codes: `0` fine, `1` failed, `2` wrong usage or config, `3` server unreachable. `oml doctor` exits with `1` when any check fails.
- `oml` never asks for a password or token and never stores one. `oml restart` hands your terminal to `sudo` on the server.

## What `oml claude` changes

A home server reads a prompt far more slowly than a cloud API, so `oml claude` starts with a smaller one: six tools, no MCP servers, no auto memory, and a shorter list of skills. It also tells Claude Code the real context size, so that long sessions are compacted in time.

Your own settings cannot send these prompts to another provider: the server's address wins over the environment and your Claude Code settings files. Only settings that your organization manages, or a `--settings` you pass yourself, can change that.

It changes no settings in `~/.claude` or `~/.codex`. Plain `claude` and `codex` work as before.

## Tested on

One Mac Studio (M1 Max, 32 GB) with Ollama 0.40. Reports from other Macs are welcome.

## License

[MIT](LICENSE). Not affiliated with Apple, Anthropic, OpenAI or Ollama.
