# Security

Please report a vulnerability through **Security > Report a vulnerability** on GitHub, not in a public issue.

## What to know before you use it

- **Ollama has no login.** Anyone who can reach its port can use your models, and can also delete them. Keep the port on your home network and Tailscale. Never forward it from your router.
- **Agents run commands on your laptop.** `oml claude` and `oml codex` start the agent you already have, with its own permission settings. A local model can be easier to mislead than a large one, so read what it asks to run.
- **Prompts travel to the address in your config.** With `http://` they are encrypted only when that address goes through Tailscale.
- **`oml` runs commands on your server over SSH.** It uses your own SSH keys. Names from the config are limited to safe characters before they reach a shell.
- **`oml` never asks for a password or token and never stores one.** `oml restart` hands your terminal to `sudo` on the server.
- **No telemetry.** `oml` contacts only your server. The agents it starts have their own network traffic.
