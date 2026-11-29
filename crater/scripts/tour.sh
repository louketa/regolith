#!/usr/bin/env bash
# Snapshots do hub (tela inicial, abas, paleta, temas) para o README da raiz: ../docs/screenshots/*.png
# Roda o hub com HOME falso e dados de demonstração: nada do $HOME real (repos, hosts, work items) aparece.
#   crater/scripts/tour.sh [caminho/do/hub]     # padrão: crater/target/release/hub, depois `hub` do PATH
# Precisa de: tmux, git, python3, rsvg-convert. Tema: MAIN_THEME (padrão mono-indigo).
# Ícones do menu são glifos Nerd Font: sem a fonte instalada viram quadrados. NERD_FONT_DIR=<pasta com SymbolsNerdFontMono-Regular.ttf>
# usa essa pasta só neste script (fontconfig temporário), sem instalar nada no sistema.
set -euo pipefail

. "$(dirname "$(readlink -f "$0")")/demo-env.sh"

echo "tema: $MAIN_THEME"; use_theme "$MAIN_THEME"; seed_claude; start_hub
shot inicio "regolith — tela inicial" 2.5
keys s; sleep .8; keys Enter; sleep .4; keys j Enter; sleep .4; keys j Enter; sleep 2
keys k k; shot sistemas "regolith — Sistemas" 1.2
keys H; sleep .5; keys w; shot home "regolith — WTF (dashboard)" 7
keys A; shot smith "regolith — Mr Smith (agentes do Claude Code)" 3
keys H; sleep .5; keys r; shot ssh "regolith — SSH" 1
keys H; sleep .5; keys K; sleep .6
for l in '2^10 + sqrt(144)' 'x = 42' 'x * 1.5' '0xff + 0b1010'; do keys -l "$l"; keys Enter; sleep .3; done
shot calc "regolith — Calc" 1
keys C-c; sleep 1; start_hub
keys t; sleep 1; keys j j; shot temas "regolith — Temas com prévia ao vivo" 1.5
keys Escape; sleep .5; keys t; sleep .6; keys H; sleep .5; keys '/'; sleep .6; keys 's' 'i' 's'; shot paleta "regolith — paleta de comandos (/)" 1
keys Escape; sleep .3; keys q; sleep 1
for t in dracula nord gruvbox-dark catppuccin-mocha; do
  [ -d "$THEMES_SRC/$t" ] || continue
  use_theme "$t"; start_hub; shot "tema-$t" "regolith — tema $t" 2.5; keys q; sleep .8
done
echo "pronto: $OUT"
