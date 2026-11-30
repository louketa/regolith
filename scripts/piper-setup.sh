#!/usr/bin/env bash
# Instala o Piper (voz local, roda no CPU) num venv próprio e baixa vozes em português. Pode rodar quantas vezes quiser.
# Uso: piper-setup.sh [voz...]   (padrão: pt_BR-faber-medium)
set -euo pipefail
base="${XDG_DATA_HOME:-$HOME/.local/share}/piper"
command -v uv >/dev/null || { echo "piper-setup: instale o uv antes" >&2; exit 1; }
[ -x "$base/venv/bin/python" ] || uv venv --quiet --python 3.12 "$base/venv"
[ -x "$base/venv/bin/piper" ] || uv pip install --quiet --python "$base/venv/bin/python" piper-tts
mkdir -p "$base/voices"
[ $# -gt 0 ] || set -- pt_BR-faber-medium
for voice in "$@"; do
  [ -s "$base/voices/$voice.onnx" ] && [ -s "$base/voices/$voice.onnx.json" ] && continue
  # roda de dentro da pasta das vozes: o python não carrega nada da pasta de onde o script foi chamado
  (cd "$base/voices" && "$base/venv/bin/python" -I -m piper.download_voices "$voice" --data-dir "$base/voices")
done
echo "piper: pronto em $base"
