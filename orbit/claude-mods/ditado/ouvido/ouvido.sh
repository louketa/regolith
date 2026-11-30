#!/usr/bin/env bash
# Roda o protótipo com as bibliotecas da Nvidia do venv. Uso: ouvido.sh [--arquivo audio.wav]
set -euo pipefail
here=$(dirname "$(readlink -f "$0")")
base="${XDG_DATA_HOME:-$HOME/.local/share}/ouvido"
[ -e "$HOME/.config/regolith/ouvido.on" ] || { echo "ouvido é só do PC pessoal e não está ligado nesta máquina; use o /voice" >&2; exit 1; }
[ -x "$base/venv/bin/python" ] || { echo "rode scripts/ouvido-setup.sh antes" >&2; exit 1; }
libs=$(find "$base"/venv/lib/python*/site-packages/nvidia -maxdepth 2 -name lib -type d 2>/dev/null | tr '\n' ':')
export LD_LIBRARY_PATH="${libs}/usr/lib/wsl/lib:${LD_LIBRARY_PATH:-}"
exec "$base/venv/bin/python" -I "$here/ouvido.py" "$@"
