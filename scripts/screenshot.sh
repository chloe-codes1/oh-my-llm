#!/bin/bash
# Draws docs/images/status.png from made-up data, in a temporary home with its own tuios daemon.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
tuios=$(command -v tuios)
root=$(mktemp -d /tmp/oml-demo.XXXXXX)
stage() {
  env -i HOME="$root" USER=alex SHELL=/bin/zsh TERM=xterm-256color COLORTERM=truecolor LANG=en_US.UTF-8 TZ=UTC \
    PATH=/usr/bin:/bin TUIOS_ALLOW_NESTED=1 "$tuios" --server oml-demo "$@"
}
trap 'stage kill-server >/dev/null 2>&1 || true; rm -rf "$root"' EXIT

cargo build --quiet --release --manifest-path "$repo/Cargo.toml"
mkdir -p "$root/bin" "$root/.config/oh-my-llm" "$root/Library/Application Support/tuios"
ln -s "$HOME/Library/Fonts" "$root/Library/Fonts"
sed 's/^ollama = .*/&\nchat = "local.chat"/' "$repo/config.example.toml" > "$root/.config/oh-my-llm/config.toml"
tool() { printf '#!/bin/sh\n%s\n' "$2" > "$root/bin/$1"; chmod +x "$root/bin/$1"; }
tool ssh 'exec sh -s'
tool uptime "echo '14:05  up 12 days,  3:20, 1 user, load averages: 2.10 1.80 1.60'"
tool date "echo '14:05'"
tool memory_pressure "echo 'System-wide memory free percentage: 18%'"
tool sysctl 'case "$2" in vm.swapusage) echo "total = 1024.00M  used = 0.00M  free = 1024.00M" ;; *) echo 26624 ;; esac'
tool df "echo Filesystem; echo '/dev/disk1 482000000 1 301000000 38% /System/Volumes/Data'"
tool ioreg "echo '\"Device Utilization %\"=94,\"In use system memory\"=23600000000'"
tool curl 'case "$*" in
*api/ps) echo "{\"models\":[{\"name\":\"qwen3-coder:30b\",\"size\":22400000000,\"context_length\":65536,\"expires_at\":\"2026-01-02T14:35:00Z\"}]}" ;;
*api/tags) echo "{\"models\":[{\"name\":\"qwen3-coder:30b\",\"size\":18556700761},{\"name\":\"gpt-oss:20b\",\"size\":13793441244}]}" ;;
esac'
cat > "$root/ollama.log" <<'LOG'
[GIN] 2026/01/02 - 13:58:11 | 200 | 41.2s | 127.0.0.1 | POST "/v1/messages?beta=true"
[GIN] 2026/01/02 - 13:59:02 | 200 |  6.8s | 127.0.0.1 | POST "/v1/messages?beta=true"
[GIN] 2026/01/02 - 14:01:47 | 200 | 38.5s | 127.0.0.1 | POST "/v1/responses"
[GIN] 2026/01/02 - 14:04:20 | 200 |  5.1s | 127.0.0.1 | POST "/v1/messages?beta=true"
LOG
tool launchctl "printf '\tstate = running\n\tstdout path = $root/ollama.log\n\t\tOLLAMA_CONTEXT_LENGTH => 65536\n'"
cat > "$root/show" <<SH
#!/bin/sh
PATH="$root/bin:/usr/bin:/bin"
export PATH
clear
printf '\n'
"$repo/target/release/oml" status
printf '\033[?25l'
sleep 60
SH
chmod +x "$root/show"

cat > "$root/Library/Application Support/tuios/config.toml" <<'TOML'
[startup]
show_welcome = false
tiled = true
[appearance]
dockbar_position = "hidden"
border_style = "hidden"
window_title_position = "hidden"
[screenshot]
font_family = "JetBrainsMono Nerd Font Mono"
TOML
stage new demo --detach --cwd "$root" >/dev/null
(sleep 20 | script -q /dev/null /bin/sh -c "stty cols 112 rows 26; $(declare -f stage); root='$root' tuios='$tuios'; stage attach demo" >/dev/null 2>&1) &
sleep 2
shell=$(stage list-windows -s demo --json | /usr/bin/sed -nE 's/.*"window_id": *"([^"]+)".*/\1/p' | head -1)
stage new-window -s demo status -- /usr/bin/env HOME="$root" "$root/show" >/dev/null
stage close-window -s demo "$shell" >/dev/null
sleep 4
stage screenshot -s demo -w status --theme one_dark --no-copy --out "$repo/docs/images/status.png"
