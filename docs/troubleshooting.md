# Troubleshooting

Start with `oml doctor`. It names each problem and how to fix it.

## The first answer takes a minute

The server first loads the model, then reads the whole prompt. The next turns are faster, because Ollama keeps what it has read. `oml watch` in another terminal shows whether the GPU is working.

Two sessions at once take turns, so each waits for the other.

## A request hangs for minutes and then fails

Look for a `500` after several minutes in `oml status`. With Ollama 0.40, this happened when a prompt was longer than the context. Check that `context` in your config equals `OLLAMA_CONTEXT_LENGTH` on the server (`oml doctor` compares them), then start a new session.

## Codex does not see my skills

Codex leaves skill descriptions out when they take too much of the context, and says "Exceeded skills context budget". Name the skill in your prompt, or use `oml claude`.

## The server does not answer after a restart

With FileVault, a restarted Mac waits for a password before anything runs, Tailscale included. With macOS 26 or later and Remote Login on, `ssh` to it from your home network and type the password. Otherwise it needs a keyboard and a monitor.

## `oml status` works but `oml claude` does not

They use different ways in: `status` uses SSH, the agents use `url`. If `oml doctor` fails only at "Ollama from here", check that Tailscale is on and that `OLLAMA_HOST` on the server is not `127.0.0.1`.

## The server is slow for everything else

`oml free` unloads the model. The next request loads it again.
