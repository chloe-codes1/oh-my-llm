# Set up the server

`oml` does not do this for you yet. These are the steps behind the server it is developed on, a Mac Studio with 32 GB. Run them **on the server**.

## 1. Let yourself in

Turn on **System Settings > General > Sharing > Remote Login**. Then, on your laptop:

```sh
ssh-copy-id YOU@SERVER.local
```

Give the server a name in `~/.ssh/config`, as in [Configuration](configuration.md#ssh-hosts).

## 2. Keep it awake

```sh
sudo pmset -a sleep 0 autorestart 1
```

With FileVault on, a restarted Mac waits for a password before anything runs. Turning FileVault off avoids that, but then anyone who takes the Mac can read its disk. With it on and Remote Login enabled, macOS 26 or later lets you unlock it over the network: `ssh` to the server from your home network after a restart and type the password there. Try this once before you put the monitor away.

## 3. Install Ollama and a model

```sh
brew install ollama
```

Do not use `brew services`. It starts Ollama without the context length that agents need. Write a launchd job instead:

```sh
cat > /tmp/local.ollama.plist <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key><string>local.ollama</string>
	<key>UserName</key><string>$USER</string>
	<key>ProgramArguments</key>
	<array><string>$(brew --prefix ollama)/bin/ollama</string><string>serve</string></array>
	<key>EnvironmentVariables</key>
	<dict>
		<key>HOME</key><string>$HOME</string>
		<key>OLLAMA_HOST</key><string>0.0.0.0:11434</string>
		<key>OLLAMA_CONTEXT_LENGTH</key><string>65536</string>
		<key>OLLAMA_KEEP_ALIVE</key><string>30m</string>
		<key>OLLAMA_MAX_LOADED_MODELS</key><string>1</string>
		<key>OLLAMA_FLASH_ATTENTION</key><string>1</string>
		<key>OLLAMA_KV_CACHE_TYPE</key><string>q8_0</string>
	</dict>
	<key>RunAtLoad</key><true/>
	<key>KeepAlive</key><true/>
	<key>StandardOutPath</key><string>$HOME/Library/Logs/ollama.log</string>
	<key>StandardErrorPath</key><string>$HOME/Library/Logs/ollama.log</string>
</dict>
</plist>
PLIST
plutil -lint /tmp/local.ollama.plist
sudo install -m 644 -o root -g wheel /tmp/local.ollama.plist /Library/LaunchDaemons/
sudo launchctl bootstrap system /Library/LaunchDaemons/local.ollama.plist
ollama pull qwen3-coder:30b
```

**`0.0.0.0` lets every device on the network use Ollama, and delete its models, without a login.** Do this only for a Mac that stays on a home network you trust, not on an office or shared one.

| Setting | Why |
| --- | --- |
| `OLLAMA_CONTEXT_LENGTH` | Agents send long prompts. It must be the same number as `context` in your config |
| `OLLAMA_KEEP_ALIVE` | Loading a large model takes a while. This keeps it for 30 minutes after the last request |
| `OLLAMA_MAX_LOADED_MODELS` | Two large models do not fit in 32 GB |
| `OLLAMA_KV_CACHE_TYPE` | A smaller cache, so that a long context fits. It needs flash attention |

## 4. Give the GPU more memory (optional)

macOS keeps part of the memory from the GPU. If a model with a long context does not fit, raise the limit. This value left about 6 GB for macOS on a 32 GB Mac:

```sh
sudo sysctl iogpu.wired_limit_mb=26624
```

It is gone after a restart. If macOS becomes slow, set it back to `0`, the default.

## 5. Reach it from anywhere (optional)

Install [Tailscale](https://tailscale.com/download) on the server and the laptop, and sign in to the same account. Use the server's `ts.net` name for `url` in your config. Do not use Tailscale Funnel for Ollama: Funnel is public.

## 6. Check

On your laptop, [install `oml`](../README.md#quick-start) and run `oml doctor`.
