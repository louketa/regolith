#!/usr/bin/env bash
# Prints e GIF da GUI para o README (../docs/screenshots/gui-*.png, ../docs/gifs/gui.gif), num Chromium headless:
# nenhuma janela abre na tela. Usa o mesmo ambiente de demonstração do tour.sh (HOME falso, projetos inventados).
#   PLAYWRIGHT_DIR=<node_modules/playwright> crater/scripts/gui-shots.sh
# Precisa de: node, ffmpeg, o pacote playwright com o chromium baixado (`npx playwright install chromium`).
# ONLY=shots|gif limita o que é gerado.
set -euo pipefail
command -v node >/dev/null || { echo "faltando: node" >&2; exit 1; }
. "$(dirname "$(readlink -f "$0")")/demo-env.sh"
API="${API:-$REPO/target/release/regolith-api}"
[ -x "$API" ] || { echo "faltando: $API (cargo build --release --bin regolith-api)" >&2; exit 1; }
GIFS="$(cd "$REPO/.." && pwd)/docs/gifs"; mkdir -p "$GIFS"
echo "tema: $MAIN_THEME"; use_theme "$MAIN_THEME"
# o theme_set do gif grava no HOME falso; todos os temas precisam estar lá
for t in "$THEMES_SRC"/*/; do t=$(basename "$t"); [ -e "$FAKE/.config/theme/build/$t" ] || cp -r "$THEMES_SRC/$t" "$FAKE/.config/theme/build/$t"; done
printf 'nome = "Ana"\n' >"$FAKE/.config/regolith/settings.toml"
seed_claude
env XDG_RUNTIME_DIR="$DEMO/run" TMUX_TMPDIR="$DEMO/tmux-none" TMUX= PLAYWRIGHT_BROWSERS_PATH="${PLAYWRIGHT_BROWSERS_PATH:-$REAL_HOME/.cache/ms-playwright}" HOME="$FAKE" WINHOME="$FAKE/win" THEME_NO_RELOAD=1 THEME_TMUX_SOCKET="$DEMO/no-socket" HUB_TUI_PROJECTS="$P" \
  node "$REPO/scripts/gui-shots.mjs" "$REPO/gui/ui" "$API" "$OUT" "$GIFS"
echo "pronto"
