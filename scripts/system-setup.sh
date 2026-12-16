#!/usr/bin/env bash
# Parte do sistema do Arch nativo que precisa de root (o restore.sh não aplica): tela de login (greetd + tuigreet) e swap
# comprimido na RAM (zram-generator).
#   sudo-prompt: scripts/system-setup.sh [-y]     -y não pergunta
# Fonte: orbit/linux/system/ (espelho de /etc). Faz backup do arquivo antigo (*.bak-<data>) e habilita o greetd, que
# TROCA o gerenciador de login atual: confirme antes se esta máquina já usa outro (sddm, gdm...).
set -euo pipefail
root="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
. "$root/scripts/platform.sh"
[ "$IS_WSL" = 1 ] && { echo "system-setup: só para o Arch nativo." >&2; exit 1; }
src="$root/orbit/linux/system/etc/greetd/config.toml"
[ -f "$src" ] || { echo "falta $src" >&2; exit 1; }
yes=0; [ "${1:-}" = -y ] && yes=1
echo "Vai instalar /etc/greetd/config.toml (tuigreet) e habilitar o greetd.service (substitui o gerenciador de login atual)."
echo "Também instala /etc/systemd/zram-generator.conf (swap zram de metade da RAM, zstd) e ativa o zram0."
if [ "$yes" = 0 ]; then
  read -r -p "continuar? [s/N] " r
  [[ $r =~ ^[sSyY]$ ]] || { echo "cancelado, nada foi alterado"; exit 1; }
fi
pacman -Qq greetd greetd-tuigreet zram-generator >/dev/null 2>&1 || { echo "instale antes: greetd greetd-tuigreet zram-generator (scripts/deps.sh)" >&2; exit 1; }
zsrc="$root/orbit/linux/system/etc/systemd/zram-generator.conf"
[ -f "$zsrc" ] || { echo "falta $zsrc" >&2; exit 1; }
sudo install -d /etc/greetd
[ -f /etc/greetd/config.toml ] && ! cmp -s "$src" /etc/greetd/config.toml && sudo cp -a /etc/greetd/config.toml "/etc/greetd/config.toml.bak-$(date +%Y%m%d-%H%M%S)"
sudo install -m644 "$src" /etc/greetd/config.toml
sudo systemctl enable greetd.service
sudo install -d /etc/systemd
[ -f /etc/systemd/zram-generator.conf ] && ! cmp -s "$zsrc" /etc/systemd/zram-generator.conf && sudo cp -a /etc/systemd/zram-generator.conf "/etc/systemd/zram-generator.conf.bak-$(date +%Y%m%d-%H%M%S)"
sudo install -m644 "$zsrc" /etc/systemd/zram-generator.conf
sudo systemctl daemon-reload
swapon --show=NAME | grep -q zram0 || sudo systemctl start systemd-zram-setup@zram0.service
echo "pronto: o login por greetd vale a partir do próximo boot; o zram já está ativo."
