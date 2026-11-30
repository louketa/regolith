#!/usr/bin/env bash
# SÓ PARA O PC PESSOAL (WSL com placa Nvidia). Motor de transcrição local (protótipo): faster-whisper num venv próprio.
# Exige --pc-pessoal e deixa uma marca local (~/.config/regolith/ouvido.on) que nenhum sync leva para outra máquina.
# Nas outras máquinas continua o /voice do Claude. Baixa alguns GB; o modelo (~2 GB) vem na primeira execução.
set -euo pipefail
[ "${1:-}" = --pc-pessoal ] || { echo "uso: ouvido-setup.sh --pc-pessoal  (nunca no notebook da empresa)" >&2; exit 2; }
grep -qi microsoft /proc/sys/kernel/osrelease || { echo "ouvido-setup: só no WSL" >&2; exit 1; }
[ -x /usr/lib/wsl/lib/nvidia-smi ] || { echo "ouvido-setup: sem placa Nvidia; use o /voice" >&2; exit 1; }
base="${XDG_DATA_HOME:-$HOME/.local/share}/ouvido"
export PATH="$HOME/.local/bin:$PATH"
missing=()
for c in uv parec ffmpeg; do command -v "$c" >/dev/null || missing+=("$c"); done
[ ${#missing[@]} = 0 ] || { echo "ouvido-setup: falta ${missing[*]} (rode scripts/deps.sh)" >&2; exit 1; }
[ -x "$base/venv/bin/python" ] || uv venv --quiet --python 3.12 "$base/venv"
uv pip install --quiet --python "$base/venv/bin/python" faster-whisper numpy nvidia-cublas-cu12 'nvidia-cudnn-cu12==9.*'
mkdir -p "$HOME/.config/regolith"
touch "$HOME/.config/regolith/ouvido.on"
echo "ouvido: pronto; rode orbit/claude-mods/ditado/ouvido/ouvido.sh"
