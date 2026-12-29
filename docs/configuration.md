# Configuration

`oml` reads `~/.config/oh-my-llm/config.toml`. Set `OML_CONFIG` to use another file, for example for a second server. Start from [`config.example.toml`](../config.example.toml).

| Key | Meaning |
| --- | --- |
| `ssh` | SSH hosts of the server, tried in order. The first one that answers is used |
| `url` | Ollama's address as your laptop reaches it. The agents use it |
| `model` | The model for `oml claude` and `oml codex`, as `ollama list` prints it |
| `context` | `OLLAMA_CONTEXT_LENGTH` on the server. `oml doctor` checks that they match |
| `[services]` | The names you type and their launchd labels. `ollama` is required |

`ssh` and `[services]` go together. Leave out both to [use the model without SSH](#use-the-model-without-ssh).

An unknown key is an error, so a typing mistake does not pass in silence. Names may contain letters, digits and `._-@:/`.

## SSH hosts

`ssh` takes names from `~/.ssh/config`. Two of them make `oml` work at home without Tailscale, and away with it:

```text
Host llm-server
  HostName SERVER.local
  User YOU

Host llm-server-tailscale
  HostName SERVER.TAILNET.ts.net
  User YOU
```

`oml` never waits for a password while it reads, so both need your key. Connect once with plain `ssh` first, to accept the server's host key.

## Use the model without SSH

Someone who may use the model but has no account on the server needs three lines:

```toml
url = "http://SERVER.TAILNET.ts.net:11434"
model = "qwen3-coder:30b"
context = 65536
```

`oml claude`, `oml codex` and `oml doctor` work. The other commands need SSH and say so. `oml doctor` cannot check the model name and the context size here, so copy both from the owner of the server.

With Tailscale, [share the server](https://tailscale.com/docs/features/sharing) and allow only Ollama's port. Ollama has no login, so they can also delete and download models.

## More services

Any launchd daemon on the server can be listed. It then shows up in `oml status`, `oml logs` and `oml restart`:

```toml
[services]
ollama = "local.ollama"
chat = "local.open-webui"
```

## Environment

| Variable | Effect |
| --- | --- |
| `OML_CONFIG` | Path of the config file |
| `NO_COLOR` | No color |
| `SLASH_COMMAND_TOOL_CHAR_BUDGET` | How much room `oml claude` gives the list of skills. The default is 5000 characters |
