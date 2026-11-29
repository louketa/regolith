#!/usr/bin/env bash
# GIFs do README (../docs/gifs/*.gif) com o mesmo ambiente de demonstração do tour.sh: nada do $HOME real aparece.
#   crater/scripts/gifs.sh [caminho/do/hub]
# Precisa de: tmux, git, python3, rsvg-convert, ffmpeg. NERD_FONT_DIR=<pasta com uma Nerd Font> para os ícones.
set -euo pipefail
command -v ffmpeg >/dev/null || { echo "faltando: ffmpeg" >&2; exit 1; }
. "$(dirname "$(readlink -f "$0")")/demo-env.sh"
GIFS="$(cd "$REPO/.." && pwd)/docs/gifs"; mkdir -p "$GIFS"
FPS=${FPS:-8}

# grava N quadros, um a cada 1/FPS s, enquanto a ação (função) roda em segundo plano
record() { local name=$1 n=$2 action=$3 i=0 dir="$DEMO/frames-$1"; mkdir -p "$dir"
  $action & local pid=$!
  while [ $i -lt "$n" ]; do
    tm capture-pane -t "$SESSION" -e -p -N | python3 "$REPO/scripts/ansi2svg.py" --cols $COLS --rows $ROWS --title "regolith" "$dir/$(printf %04d $i).svg"
    i=$((i+1)); sleep "$(python3 -c "print(1/$FPS)")"
  done
  wait $pid || true
  for s in "$dir"/*.svg; do rsvg-convert -z 1.2 "$s" -o "${s%.svg}.png"; done
  ffmpeg -loglevel error -y -framerate "$FPS" -i "$dir/%04d.png" \
    -vf "split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4" "$GIFS/$name.gif"
  echo "  $name.gif ($(du -h "$GIFS/$name.gif" | cut -f1))"; }

idle() { sleep 4; }
themes() { keys t; sleep 1.2; for _ in 1 2 3 4 5; do keys j; sleep .9; done; sleep .5; keys Escape; }
systems() { keys s; sleep 1; keys Enter; sleep .8; keys j Enter; sleep .8; keys j Enter; sleep 1.5; keys k; sleep .5; keys k; sleep 1; }
palette() { keys '/'; sleep .8; for c in s i s t; do keys "$c"; sleep .35; done; sleep 1; keys Escape; sleep .3; keys '/'; sleep .5; for c in t e m a; do keys "$c"; sleep .35; done; sleep 1.2; keys Escape; }

smith() { keys A; sleep 3; keys Enter; sleep 2.5; keys l; sleep 2.5; keys l; sleep 2.5; keys Escape; sleep 2; }

echo "tema: $MAIN_THEME"; use_theme "$MAIN_THEME"; seed_claude
start_hub; record inicio 32 idle
keys q; sleep .5; start_hub; record temas 64 themes
keys q; sleep .5; start_hub; record sistemas 64 systems
keys q; sleep .5; start_hub; record paleta 56 palette
keys q; sleep .5; start_hub; record smith 112 smith
keys q
echo "pronto: $GIFS"
