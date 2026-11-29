#!/usr/bin/env bash
# Regenerates docs/screenshots/*.png from a throwaway demo environment (fake repos, fake projects,
# a two-container compose stack). Needs: tmux, lazygit, lazydocker, docker, python3, rsvg-convert.
#
#   scripts/screenshots.sh [path/to/hub]      # default: target/release/hub, then `hub` from PATH
#
# Nothing of the real HOME or the real projects is touched: the hub runs with a fake HOME and
# HUB_TUI_PROJECTS pointing at the demo. Only the demo compose project (globex-stack) is started
# and, at the end, removed.
set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HUB="${1:-$REPO/target/release/hub}"
[ -x "$HUB" ] || HUB="$(command -v hub)"
OUT="$REPO/docs/screenshots"
DEMO=/tmp/crater-demo
FAKE="$DEMO/home"
SESSION=hubdemo
COLS=112 ROWS=32
REAL_HOME="$HOME"
THEMES_SRC="$REAL_HOME/.config/theme/build"
MAIN_THEME="${MAIN_THEME:-tokyo-night}"

for tool in tmux lazygit lazydocker docker python3 rsvg-convert; do
  command -v "$tool" >/dev/null || { echo "faltando: $tool" >&2; exit 1; }
done
[ -d "$THEMES_SRC/$MAIN_THEME" ] || { echo "tema $MAIN_THEME não existe em $THEMES_SRC" >&2; exit 1; }

cleanup() {
  tmux kill-session -t "$SESSION" 2>/dev/null || true
  [ -f "$DEMO/globex-stack/docker-compose.yml" ] && docker compose -f "$DEMO/globex-stack/docker-compose.yml" down -v >/dev/null 2>&1 || true
  rm -rf "$DEMO"
}
trap cleanup EXIT
cleanup
mkdir -p "$DEMO" "$OUT"

# ---------- demo repos ----------
git_env() { export GIT_AUTHOR_NAME=Demo GIT_AUTHOR_EMAIL=demo@example.com GIT_COMMITTER_NAME=Demo GIT_COMMITTER_EMAIL=demo@example.com; }
git_env
mkrepo() { # name branch "msg1|msg2|..."
  local dir="$DEMO/$1" i=0
  mkdir -p "$dir" && git -C "$dir" init -q -b main
  IFS='|' read -ra msgs <<<"$3"
  for m in "${msgs[@]}"; do
    i=$((i + 1)); echo "# step $i" >>"$dir/app.py"; echo "line $i" >>"$dir/README.md"
    git -C "$dir" add -A && git -C "$dir" commit -q -m "$m"
  done
  [ "$2" = main ] || git -C "$dir" switch -q -c "$2"
}
mkrepo acme-api feature/orders "feat: bootstrap api|feat: add health endpoint|fix: handle empty payload|chore: bump dependencies"
mkrepo acme-web main "feat: landing page|style: dark mode|fix: broken cart link"
mkrepo acme-worker fix/retry-backoff "feat: queue consumer|fix: retry with backoff"
mkrepo globex-stack main "feat: nginx + redis stack|docs: how to run"
echo "def orders(): ..." >>"$DEMO/acme-api/app.py"; echo "notes" >"$DEMO/acme-api/notes.md"
echo "<h1>cart</h1>" >>"$DEMO/acme-web/app.py"
cat >"$DEMO/globex-stack/docker-compose.yml" <<'EOF'
services:
  web:
    image: nginx:alpine
    ports: ["18211:80"]
  cache:
    image: redis:alpine
EOF
git -C "$DEMO/globex-stack" add -A && git -C "$DEMO/globex-stack" commit -q -m "feat: compose stack"

# ---------- demo projects ----------
P="$DEMO/projects"; mkdir -p "$P/acme/tabs" "$P/globex/tabs"
py() { echo "exec python3 -m http.server $1 --bind 127.0.0.1"; }
cat >"$P/acme/services.toml" <<EOF
[api]
name = "Acme — API"
description = "Orders API (demo)."
url = "http://localhost:18101"
ports = [18101]
cwd = "$DEMO/acme-api"
start = "$(py 18101)"

[web]
name = "Acme — Web"
description = "Storefront (demo)."
url = "http://localhost:18102"
ports = [18102]
cwd = "$DEMO/acme-web"
start = "$(py 18102)"

[worker]
name = "Acme — Worker"
description = "Queue consumer (demo)."
ports = [18103]
cwd = "$DEMO/acme-worker"
start = "$(py 18103)"
EOF
cat >"$P/globex/services.toml" <<EOF
[stack]
name = "Globex — Stack"
description = "nginx + redis in Docker (demo)."
url = "http://localhost:18211"
ports = [18211]
cwd = "$DEMO/globex-stack"
pre = ["docker compose up -d"]
stop = ["docker compose down"]

[docs]
name = "Globex — Docs"
description = "Static docs (demo)."
url = "http://localhost:18104"
ports = [18104]
cwd = "$DEMO/globex-stack"
start = "$(py 18104)"
EOF
git_tab() { # project repos...
  local repos="$*"
  cat <<EOF
name = "GIT"
description = "branch e arquivos alterados de cada repo"
cwd = "$DEMO"
source = '''
for d in $repos; do
  printf '%s\t%s\t%s\n' "\$d" "\$(git -C "\$d" branch --show-current)" "\$(git -C "\$d" status --porcelain | wc -l)"
done
'''
refresh = 5
format = "tsv"
view = "table"
columns = ["repo", "branch", "alterados"]
EOF
}
git_tab acme-api acme-web acme-worker >"$P/acme/tabs/20-git.toml"
git_tab globex-stack >"$P/globex/tabs/20-git.toml"
cat >"$P/globex/tabs/10-docker.toml" <<EOF
name = "DOCKER"
description = "compose do globex-stack"
cwd = "$DEMO/globex-stack"
source = "docker compose ps -a --format json"
refresh = 5
format = "json"
view = "table"
columns = ["Service", "State", "Status", "Image"]

[[actions]]
key = "R"
label = "reiniciar"
run = 'docker compose restart "\$FIELD_SERVICE"'
confirm = true
EOF

# ---------- fake HOME with the chosen theme ----------
use_theme() {
  local name="$1" b="$FAKE/.config/theme/build"
  rm -rf "$FAKE/.config"; mkdir -p "$b" "$FAKE/.config/lazydocker"
  cp -r "$THEMES_SRC/$name" "$b/$name"
  # the TEMAS tab needs the palettes/templates of the engine and a (fake) active-theme state
  cp -r "$REAL_HOME/.config/theme/palettes" "$REAL_HOME/.config/theme/templates" "$FAKE/.config/theme/"
  mkdir -p "$FAKE/win"; echo -n "$name" >"$FAKE/win/.theme_state"
  ln -s "$name" "$b/current"; echo -n "$name" >"$b/.active"
  cp "$b/$name/lazydocker.yml" "$FAKE/.config/lazydocker/config.yml" 2>/dev/null || true
  echo "disableStartupPopups: true" >"$FAKE/lazygit-demo.yml"   # no first-run welcome in the fake HOME
}

start_hub() {
  tmux kill-session -t "$SESSION" 2>/dev/null || true
  tmux new-session -d -s "$SESSION" -x $COLS -y $ROWS \
    "env HOME=$FAKE WINHOME=$FAKE/win THEME_NO_RELOAD=1 THEME_TMUX_SOCKET=$DEMO/no-socket DOCKER_CONFIG=$REAL_HOME/.docker HUB_TUI_PROJECTS=$P LG_CONFIG_FILE=$FAKE/lazygit-demo.yml,$FAKE/.config/theme/build/current/lazygit.yml $HUB"
  sleep 1.5
}
keys() { tmux send-keys -t "$SESSION" "$@"; }
shot() { # name title
  sleep "${3:-0.8}"
  tmux capture-pane -t "$SESSION" -e -p -N | python3 "$REPO/scripts/ansi2svg.py" --cols $COLS --rows $ROWS --title "$2" "$DEMO/$1.svg"
  rsvg-convert -z 1.5 "$DEMO/$1.svg" -o "$OUT/$1.png"
  echo "  $1.png"
}
wait_port() { for _ in $(seq 1 "${2:-60}"); do (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null && return 0; sleep 1; done; echo "porta $1 não subiu" >&2; return 1; }

echo "tema principal: $MAIN_THEME"
use_theme "$MAIN_THEME"
start_hub

# start api, web, the docker stack; leave worker and docs stopped
keys Enter j Enter j j Enter
wait_port 18101 20; wait_port 18102 20; wait_port 18211 90
keys k k k; sleep 1.5   # cursor back on the API
shot systems "hub — aba Sistemas (projetos agrupados)" 1.5

keys j j j m; shot menu "hub — m: abrir em… (lazygit / lazydocker)"   # on the compose stack: both available
keys Escape; sleep .4; keys k k k; sleep .4
keys g; shot lazygit "hub — lazygit embutido no repo do sistema" 3.5
keys C-'\' s; sleep .6
keys j j j d; shot lazydocker "hub — lazydocker restrito ao compose do projeto" 4
keys C-'\' s; sleep .6

keys ']'; shot gpu "hub — Modo GPU" 2
keys ']'
# the QWEN tab shows the real model profiles/agents of this machine: opt-in only
[ "${INCLUDE_QWEN:-0}" = 1 ] && shot qwen "hub — Modo QWEN" 1.5
keys ']'; keys k k k; sleep 1   # TEMAS: preview three themes up the list
shot themes "hub — TEMAS: prévia ao vivo (k/j), ⏎ aplica, Esc volta" 1
keys ']'; shot tab-git "hub — GIT: uma aba, uma seção por projeto" 3.5
keys ']'; shot tab-docker "hub — DOCKER" 3.5
keys '['; keys '['; keys '['; keys '['; keys '['; sleep .6   # DOCKER -> ... -> SISTEMAS (TEMAS restores its preview on the way)
keys q; sleep 1.5

# theme gallery: same screen, other palettes
for t in dracula gruvbox-dark nord catppuccin-mocha; do
  [ -d "$THEMES_SRC/$t" ] || continue
  use_theme "$t"; start_hub
  keys Enter j Enter; wait_port 18101 20; wait_port 18102 20; keys k; sleep 1.2
  shot "theme-$t" "hub — tema $t" 1
  keys q; sleep 1
done
echo "pronto: $OUT"
