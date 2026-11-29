#!/usr/bin/env bash
# Teste de imagem inline (OSC 1337) no WezTerm, imitando o hub: posição fixa, nada impresso depois, imagem repetida.
#   gfx-test.sh [KB] [REPETICOES] [INTERVALO_S] [ARQUIVO.png] [COLSxLINHAS]     padrão: 59 KB, 1 vez, 0.4 s, 30x10
#   com ARQUIVO.png usa essa imagem (ex.: a captura do hub) no tamanho de células dado
# Dentro do tmux embrulha em passthrough, como o hub faz. Limpe a tela antes (clear).
set -eu
kb=${1:-59}; reps=${2:-1}; gap=${3:-0.4}; own=${4:-}; cells=${5:-30x10}
cols=${cells%x*}; rows=${cells#*x}
png=$(mktemp --suffix=.png)
if [ -d "$own" ]; then :; elif [ -n "$own" ]; then cp "$own" "$png"; else
python3 - "$png" "$kb" <<'PY'
import sys, zlib, struct, os
out, kb = sys.argv[1], int(sys.argv[2])
w, h = 400, 200
raw = b''
for y in range(h):
    row = bytearray(b'\0')
    for x in range(w):
        row += bytes((x * 255 // w, y * 255 // h, 160)) if (x // 20 + y // 20) % 2 else bytes((230, 80, 60))
    raw += bytes(row)
if kb > 20:
    raw = b''.join(b'\0' + os.urandom(w * 3) for _ in range(max(1, kb * 1024 // (w * 3 + 1))))
    h = len(raw) // (w * 3 + 1)
def chunk(t, d): return struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d) & 0xffffffff)
open(out, 'wb').write(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(raw, 1)) + chunk(b'IEND', b''))
PY
fi
mkseq() {
  local b64; b64=$(base64 -w0 "$1")
  local q; q=$(printf '\0337\033[3;2H\033]1337;File=inline=1;width=%s;height=%s;preserveAspectRatio=0:%s\a\0338' "$cols" "$rows" "$b64")
  if [ -n "${TMUX:-}" ]; then q=$(printf '\033Ptmux;%s\033\\' "$(printf '%s' "$q" | sed 's/\x1b/\x1b\x1b/g')"); fi
  printf '%s' "$q"
}
clear
# ARQUIVO pode ser uma pasta de PNGs: cada repetição manda o próximo quadro (quadros DIFERENTES, como o hub)
if [ -d "$own" ]; then
  files=("$own"/*.png); n=${#files[@]}
  for i in $(seq 0 $((reps - 1))); do mkseq "${files[$((i % n))]}"; sleep "$gap"; done
else
  for i in $(seq 1 "$reps"); do mkseq "$png"; sleep "$gap"; done
fi
sleep 3
