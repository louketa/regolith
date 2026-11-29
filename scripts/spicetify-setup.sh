#!/usr/bin/env bash
# Instala e configura o spicetify (tema `regolith`) no Arch nativo e no Spotify do Windows (via WSL). Idempotente.
# Pré-requisito: Spotify instalado e `sudo chmod a+wr /opt/spotify && sudo chmod -R a+wr /opt/spotify/Apps` (uma vez).
# O que vem do orbit (restore.sh): Themes/regolith/user.css e o atalho do Spotify com os flags de debug.
# O que NÃO é versionado: Themes/regolith/color.ini (o `theme set` gera a cada troca) e o config-xpui.ini (tem estado
# da máquina). O `theme set` repinta o Spotify aberto sem reiniciar, pela porta de debug local 9222.
set -euo pipefail
root="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
. "$root/scripts/platform.sh"
FLAGS='--remote-debugging-port=9222|--remote-allow-origins=http://127.0.0.1:9222'
if [ "$IS_WSL" = 1 ]; then
  # Spotify do Windows (WSL não tem o PATH do Windows: caminhos absolutos). Pré-requisito: spicetify.exe instalado
  # (iwr -useb https://raw.githubusercontent.com/spicetify/cli/main/install.ps1 | iex) e o Spotify aberto ao menos uma vez.
  W="$WINHOME/AppData/Roaming/spicetify"; EXE="$WINHOME/AppData/Local/spicetify/spicetify.exe"
  [ -x "$EXE" ] || { echo "falta o spicetify.exe do Windows ($EXE)" >&2; exit 1; }
  mkdir -p "$W/Themes/regolith"
  cp "$root/orbit/linux/home/.config/spicetify/Themes/regolith/user.css" "$W/Themes/regolith/user.css"
  "$EXE" config current_theme regolith color_scheme regolith >/dev/null
  sed -i "s|^spotify_launch_flags .*|spotify_launch_flags   = $FLAGS\r|" "$W/config-xpui.ini"
  theme set "$(theme current)" >/dev/null 2>&1 || true   # gera o color.ini e aplica
  echo "pronto (Windows). Se o Spotify atualizou: spicetify.exe restore backup apply. O atalho do Spotify precisa dos flags de debug para o repaint ao vivo."
  exit 0
fi
VER=2.46.7
DIR="$HOME/.local/share/spicetify-cli"
INI="$HOME/.config/spicetify/config-xpui.ini"

if ! command -v spicetify >/dev/null 2>&1; then
  # release oficial pré-compilado: o pacote do AUR builda com pnpm e quebra com registro npm privado no ~/.npmrc
  mkdir -p "$DIR" "$HOME/.local/bin"
  curl -fsSL "https://github.com/spicetify/cli/releases/download/v$VER/spicetify-$VER-linux-amd64.tar.gz" | tar -xz -C "$DIR"
  ln -sf "$DIR/spicetify" "$HOME/.local/bin/spicetify"
fi
[ -w /opt/spotify ] || { echo "rode antes: sudo chmod a+wr /opt/spotify && sudo chmod -R a+wr /opt/spotify/Apps" >&2; exit 1; }
[ -f "$INI" ] || spicetify >/dev/null 2>&1 || true   # gera o config-xpui.ini padrão
spicetify config current_theme regolith color_scheme regolith >/dev/null
# `spicetify config spotify_launch_flags --x` ignora o valor (parece flag): edita o ini direto
sed -i "s|^spotify_launch_flags .*|spotify_launch_flags   = $FLAGS|" "$INI"
[ -f "$HOME/.config/spicetify/Themes/regolith/user.css" ] || { echo "falta Themes/regolith/user.css: rode o restore.sh" >&2; exit 1; }
theme set "$(theme current)" >/dev/null 2>&1 || true   # gera o color.ini do tema ativo
echo "pronto. Feche o Spotify e rode: spicetify backup apply   (só na primeira vez; depois o theme set repinta ao vivo)"
