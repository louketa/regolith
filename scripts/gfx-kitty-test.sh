#!/usr/bin/env bash
# Teste do modo arquivo (kitty t=f) no WezTerm/WSL: mostra um quadro do hub só com o caminho.
#   gfx-kitty-test.sh [tmux]     rode no WezTerm direto e depois com `tmux`; a imagem deve aparecer no canto
# Precisa de um quadro: abra o hub antes com HUB_GFX=kitty (grava em /tmp/regolith-gfx/).
set -eu
src=$(ls -t /tmp/regolith-gfx/*-[0-9].png 2>/dev/null | head -1)
[ -n "$src" ] || { echo "sem quadro: abra o hub com HUB_GFX=kitty primeiro"; exit 1; }
cp "$src" /tmp/regolith-gfx/test-frame.png
root=$(wslpath -w / | sed 's/\\$//')
p="$root"'\tmp\regolith-gfx\test-frame.png'
q=$(printf '\0337\033[3;2H\033_Ga=T,f=100,t=f,c=60,r=20,q=2,C=1;%s\033\\\0338' "$(printf '%s' "$p" | base64 -w0)")
if [ "${1:-}" = tmux ]; then q=$(printf '\033Ptmux;%s\033\\' "$(printf '%s' "$q" | sed 's/\x1b/\x1b\x1b/g')"); fi
clear; printf '%s' "$q"; echo; echo "modo=$1 path=$p"; sleep 25
