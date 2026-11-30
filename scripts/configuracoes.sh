#!/usr/bin/env bash
# Liga ~/.config/regolith/configuracoes à pasta configuracoes/ do clone. Arquivos que já existiam em ~/.config/regolith
# passam a morar nela (fica um link no lugar antigo); o que já era link (ex.: projects da pasta privada) só ganha um
# link aqui. Não apaga nada; pode rodar quantas vezes quiser.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
base="$HOME/.config/regolith"
confs="$repo/configuracoes"
mkdir -p "$base"
if [ ! -e "$base/configuracoes" ] && [ ! -L "$base/configuracoes" ]; then
  ln -s "$confs" "$base/configuracoes"
elif [ "$(readlink -f "$base/configuracoes")" != "$confs" ]; then
  echo "configuracoes: $base/configuracoes aponta para outro lugar; mantido"
  exit 0
fi
for name in settings.toml grupos.toml modos.toml wtf.toml smith.toml daily.toml ssh.toml services.toml qa.conf megabrain.toml projects tabs; do
  old="$base/$name"
  new="$confs/$name"
  [ -e "$old" ] || continue
  if [ -L "$old" ]; then
    [ -e "$new" ] || [ -L "$new" ] || ln -s "$old" "$new"
    continue
  fi
  # um link nosso de uma versão anterior deste script dá lugar ao arquivo
  [ -L "$new" ] && [ "$(readlink "$new")" = "$old" ] && rm "$new"
  if [ ! -e "$new" ]; then
    mv "$old" "$new"
    ln -s "$new" "$old"
  fi
done
# estes nascem já em configuracoes/ (criados pela tela): o link na base é o que o sync da pasta privada lê
for name in qa.conf megabrain.toml; do
  if [ -f "$confs/$name" ] && [ ! -e "$base/$name" ]; then ln -sfn "$confs/$name" "$base/$name"; fi
done
