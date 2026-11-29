# Ambiente de demonstração do hub (HOME falso, repos e projetos fictícios, tmux isolado), usado por tour.sh e gifs.sh:
#   . "$(dirname "$0")/demo-env.sh"   -> use_theme <tema>, start_hub, keys ..., shot <nome> <título> [espera]
# Nada do $HOME real aparece: repos, hosts e projetos são inventados.
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HUB="${1:-$REPO/target/release/hub}"; [ -x "$HUB" ] || HUB="$(command -v hub)"
OUT="$(cd "$REPO/.." && pwd)/docs/screenshots"
DEMO="$(mktemp -d)"; FAKE="$DEMO/home"; SESSION=hubtour
COLS=${COLS:-120} ROWS=${ROWS:-34}
REAL_HOME="$HOME"; MAIN_THEME="${MAIN_THEME:-mono-indigo}"
THEMES_SRC="$REAL_HOME/.config/theme/build"
for t in tmux git python3 rsvg-convert; do command -v "$t" >/dev/null || { echo "faltando: $t" >&2; exit 1; }; done
[ -d "$THEMES_SRC/$MAIN_THEME" ] || { echo "tema $MAIN_THEME não existe em $THEMES_SRC" >&2; exit 1; }
# servidor tmux próprio (-L): nunca encosta no tmux de quem roda o script
tm() { tmux -L regolith-demo -f /dev/null "$@"; }
cleanup() { tm kill-server 2>/dev/null || true; rm -rf "$DEMO"; }
trap cleanup EXIT
mkdir -p "$OUT" "$DEMO/run" "$DEMO/tmux-none"
if [ -n "${NERD_FONT_DIR:-}" ]; then
  printf '<?xml version="1.0"?><fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>%s</dir></fontconfig>' "$NERD_FONT_DIR" >"$DEMO/fonts.conf"
  export FONTCONFIG_FILE="$DEMO/fonts.conf"
fi

export GIT_AUTHOR_NAME=Demo GIT_AUTHOR_EMAIL=demo@example.com GIT_COMMITTER_NAME=Demo GIT_COMMITTER_EMAIL=demo@example.com
mkrepo() { local dir="$DEMO/$1" i=0; mkdir -p "$dir"; git -C "$dir" init -q -b main
  IFS='|' read -ra msgs <<<"$3"
  for m in "${msgs[@]}"; do i=$((i+1)); echo "# step $i" >>"$dir/app.py"; git -C "$dir" add -A; git -C "$dir" commit -q -m "$m"; done
  [ "$2" = main ] || git -C "$dir" switch -q -c "$2"; }
mkrepo acme-api feature/orders "feat: bootstrap api|feat: add health endpoint|fix: handle empty payload"
mkrepo acme-web main "feat: landing page|style: dark mode|fix: broken cart link"
mkrepo acme-worker fix/retry-backoff "feat: queue consumer|fix: retry with backoff"
echo "def orders(): ..." >>"$DEMO/acme-api/app.py"; echo "notes" >"$DEMO/acme-api/notes.md"

P="$DEMO/projects"; mkdir -p "$P/acme/tabs" "$P/acme-prod"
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
cat >"$P/acme/tabs/20-git.toml" <<EOF
name = "GIT"
description = "branch e arquivos alterados de cada repo"
cwd = "$DEMO"
source = '''
for d in acme-api acme-web acme-worker; do
  printf '%s\t%s\t%s\n' "\$d" "\$(git -C "\$d" branch --show-current)" "\$(git -C "\$d" status --porcelain | wc -l)"
done
'''
refresh = 5
format = "tsv"
view = "table"
columns = ["repo", "branch", "alterados"]
EOF

# sessões do Claude inventadas para o Mr Smith: os arquivos que os hooks gravariam em $XDG_RUNTIME_DIR/claude-sl
seed_claude() { python3 - "$DEMO/run/claude-sl" "$DEMO" <<'PY'
import json, os, sys, time
d, demo = sys.argv[1], sys.argv[2]; os.makedirs(d, exist_ok=True); now = time.time()
agents = [
  ("1", "TRABALHO", "working", "Edit", "acme-api", "feature/orders", 3, 41, "Opus",
   "adiciona paginação no endpoint de pedidos e cobre com teste",
   [("explore", "Read", "app.py"), ("explore", "Grep", "def orders"), ("implement", "Edit", "app.py"), ("test", "Bash", "pytest -q")]),
  ("2", "PESSOAL", "attention", "Bash", "acme-web", "main", 1, 18, "Sonnet",
   "o carrinho quebra quando o cupom expira, investiga",
   [("explore", "Read", "cart.js"), ("shell", "Bash", "npm test")]),
  ("3", "PESSOAL", "idle", "", "acme-worker", "fix/retry-backoff", 0, 63, "Opus",
   "revisa o backoff exponencial do worker",
   [("explore", "Read", "worker.py"), ("implement", "Edit", "worker.py"), ("commit", "Bash", "git commit")]),
]
for i, (pane, prof, state, tool, repo, branch, dirty, ctx, model, req, steps) in enumerate(agents):
  sid = f"00000000-0000-4000-8000-00000000000{pane}"; cwd = f"/home/ana/repo/{repo}"
  json.dump({"state": state, "ts": now - 5 - i, "sid": sid, "tool": tool, "cwd": cwd, "subagents": 1 if i == 0 else 0, "profile": prof}, open(f"{d}/pane-{pane}.state", "w"))
  json.dump({"profile": prof, "ts": now, "cwd": cwd, "repo": repo, "branch": branch, "dirty": dirty, "commits": i, "stack": ["python"] if repo != "acme-web" else ["node"],
             "added": 0, "modified": dirty, "removed": 0, "ins": 12 * dirty, "del": 3 * dirty, "ctx_pct": ctx, "ctx_used": ctx * 2000, "ctx_size": 200000, "model": model, "version": "2"}, open(f"{d}/pane-{pane}.snap.json", "w"))
  t = now - 240
  ev = [{"kind": "request", "text": req, "ts": t}]
  for j, (ph, tl, tx) in enumerate(steps):
    ev.append({"kind": "tool", "phase": ph, "tool": tl, "text": tx, "failed": False, "ts": t + 30 * (j + 1)})
  if state == "attention": ev.append({"kind": "attention", "text": "pode rodar npm install?", "ts": now - 8})
  open(f"{d}/{sid}.events.jsonl", "w").write("".join(json.dumps(e) + "\n" for e in ev))
PY
}

use_theme() { local name="$1" b="$FAKE/.config/theme/build"
  rm -rf "$FAKE/.config"; mkdir -p "$b" "$FAKE/.config/regolith" "$FAKE/win"
  cp -r "$THEMES_SRC/$name" "$b/$name"
  cp -r "$REAL_HOME/.config/theme/palettes" "$REAL_HOME/.config/theme/templates" "$FAKE/.config/theme/"
  echo -n "$name" >"$FAKE/win/.theme_state"; ln -s "$name" "$b/current"; echo -n "$name" >"$b/.active"
  printf '# Notas (demo)\n- revisar PR da API de pedidos\n- subir o worker em produção\n- atualizar o README do regolith\n- backup semanal dos dotfiles\n' >"$FAKE/notes.md"
  printf '# Agenda (demo)\n- seg  daily 9h30\n- ter  revisão de PRs\n- qua  deploy do worker\n- qui  planning\n- sex  retro + backup dos dotfiles\n' >"$FAKE/agenda.md"
  cat >"$FAKE/.config/regolith/wtf.toml" <<EOF
[[page]]
name = "home"
[page.grid]
columns = [0, 0, 0]
rows = [11, 7, 0]
[[page.panel]]
kind = "calendar"
top = 0
left = 0
[[page.panel]]
kind = "resources"
top = 0
left = 1
[[page.panel]]
kind = "notes"
title = "Notas"
file = "$FAKE/notes.md"
top = 0
left = 2
[[page.panel]]
kind = "urlcheck"
title = "Serviços"
urls = ["http://localhost:18101", "http://localhost:18102", "http://localhost:18103"]
top = 1
left = 0
width = 3
[[page.panel]]
kind = "notes"
title = "Agenda"
file = "$FAKE/agenda.md"
top = 2
left = 0
width = 3
EOF
  cat >"$FAKE/.config/regolith/ssh.toml" <<EOF
[staging]
name = "Staging"
description = "app-staging.example.com"
args = ["deploy@app-staging.example.com"]

[producao]
name = "Produção"
description = "app.example.com (via bastion)"
args = ["-J", "bastion.example.com", "deploy@app.example.com"]

[raspberry]
name = "Raspberry Pi"
description = "rpi.lan"
args = ["pi@rpi.lan"]
EOF
}
start_hub() { tm kill-session -t "$SESSION" 2>/dev/null || true
  tm new-session -d -s "$SESSION" -x $COLS -y $ROWS \
    "env XDG_RUNTIME_DIR=$DEMO/run TMUX_TMPDIR=$DEMO/tmux-none TMUX= HOME=$FAKE WINHOME=$FAKE/win THEME_NO_RELOAD=1 THEME_TMUX_SOCKET=$DEMO/no-socket HUB_TUI_PROJECTS=$P $HUB"
  sleep 1.5; }
keys() { tm send-keys -t "$SESSION" "$@"; }
shot() { sleep "${3:-1}"
  tm capture-pane -t "$SESSION" -e -p -N | python3 "$REPO/scripts/ansi2svg.py" --cols $COLS --rows $ROWS --title "$2" "$DEMO/$1.svg"
  rsvg-convert -z 1.5 "$DEMO/$1.svg" -o "$OUT/$1.png"; echo "  $1.png"; }

