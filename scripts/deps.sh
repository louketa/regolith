#!/usr/bin/env bash
# Instala as dependências da máquina (pacotes, Rust, zsh como shell padrão), PEDINDO PERMISSÃO antes.
#   scripts/deps.sh            mostra o que falta e pergunta antes de instalar (precisa de sudo)
#   scripts/deps.sh --dry-run  só mostra o que faria
#   scripts/deps.sh -y         não pergunta
# Fonte da lista: orbit/packages/core.txt (CLI, nomes do Arch) e desktop.txt (só fora do WSL). Arch nativo (pacman, fora do
# WSL) também lê desktop-arch.txt (niri/noctalia, repos oficiais) e desktop-aur.txt (AUR, via yay/paru).
# Gerenciadores: pacman (testado) e apt (melhor esforço, nomes mapeados abaixo; neovim do apt pode ser velho para o LazyVim).
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"

yes=0; dry=0
for a in "$@"; do
  case "$a" in -y) yes=1 ;; --dry-run) dry=1 ;; *) echo "uso: deps.sh [--dry-run] [-y]" >&2; exit 2 ;; esac
done

wsl=0  # mesma convenção do restore.sh: HUB_FORCE_NATIVE=1 trata como Linux nativo
if [ -z "${HUB_FORCE_NATIVE:-}" ] && { [ -n "${WSL_DISTRO_NAME:-}" ] || grep -qi microsoft /proc/sys/kernel/osrelease 2>/dev/null; }; then wsl=1; fi
list() { grep -vE '^\s*(#|$)' "$1" 2>/dev/null || true; }

# nomes do Arch -> apt ("-" = não existe no apt: instale por outro meio)
declare -A APT=([base-devel]=build-essential [fd]=fd-find [rustup]=- [lazygit]=- [tmuxp]=tmuxp [git-delta]=git-delta
  [ttf-jetbrains-mono-nerd]=- [wezterm]=- [libpulse]=pulseaudio-utils [procps-ng]=procps [uv]=- [wl-clipboard]=wl-clipboard [xdg-utils]=xdg-utils [python-pillow]=python3-pil [python-numpy]=python3-numpy)

if command -v pacman >/dev/null 2>&1; then pm=pacman
elif command -v apt-get >/dev/null 2>&1; then pm=apt
else pm=none; fi

wanted=$(list orbit/packages/core.txt; if [ "$wsl" = 0 ]; then list orbit/packages/desktop.txt; fi
         if [ "$wsl" = 0 ] && [ "$pm" = pacman ]; then list orbit/packages/desktop-arch.txt; fi)
missing=(); manual=(); aur_missing=()
if [ "$wsl" = 0 ] && [ "$pm" = pacman ]; then
  for p in $(list orbit/packages/desktop-aur.txt); do pacman -Qq "$p" >/dev/null 2>&1 || aur_missing+=("$p"); done
fi
aur_helper=""; for h in yay paru; do command -v "$h" >/dev/null 2>&1 && { aur_helper=$h; break; }; done
for p in $wanted; do
  # rustup já coberto por um cargo existente (ex.: instalado pelo rustup.rs)
  [ "$p" = rustup ] && command -v cargo >/dev/null 2>&1 && continue
  [ "$p" = uv ] && command -v uv >/dev/null 2>&1 && continue
  case $pm in
    pacman) pacman -Qq "$p" >/dev/null 2>&1 || missing+=("$p") ;;
    apt) n=${APT[$p]:-$p}
         if [ "$n" = - ]; then [ "$p" = rustup ] || manual+=("$p"); continue; fi
         dpkg -s "$n" >/dev/null 2>&1 || missing+=("$n") ;;
    none) missing+=("$p") ;;
  esac
done

need_rust=0; command -v cargo >/dev/null 2>&1 || need_rust=1
need_zsh_shell=0; command -v zsh >/dev/null 2>&1 && [ "$(basename "${SHELL:-}")" != zsh ] && need_zsh_shell=1
# zsh ainda não instalado: vira shell padrão depois da instalação
[ "$need_zsh_shell" = 0 ] && ! command -v zsh >/dev/null 2>&1 && [ "$(basename "${SHELL:-}")" != zsh ] && need_zsh_shell=1

echo "Gerenciador de pacotes: $pm$([ "$wsl" = 1 ] && echo ' (WSL: pulando pacotes de desktop; a fonte Nerd e o WezTerm ficam no Windows)')"
[ ${#missing[@]} -gt 0 ] && echo "Pacotes a instalar (sudo): ${missing[*]}"
[ ${#aur_missing[@]} -gt 0 ] && echo "Pacotes a instalar do AUR (${aur_helper:-yay-bin será instalado antes}): ${aur_missing[*]}"
[ ${#manual[@]} -gt 0 ] && echo "Sem pacote no $pm, instale à mão: ${manual[*]}"
[ "$need_rust" = 1 ] && echo "Rust: instalar$([ "$pm" = pacman ] && echo ' via rustup (pacote) + rustup default stable' || echo ' via rustup.rs (curl | sh, perfil mínimo)')"
[ "$need_zsh_shell" = 1 ] && echo "Shell padrão: trocar para zsh (chsh, pede sua senha)"
if [ ${#missing[@]} -eq 0 ] && [ ${#aur_missing[@]} -eq 0 ] && [ "$need_rust" = 0 ] && [ "$need_zsh_shell" = 0 ]; then echo "Nada a fazer: dependências em dia."; exit 0; fi
[ "$pm" = none ] && { echo "Nenhum gerenciador suportado (pacman/apt): instale os itens acima à mão." >&2; exit 1; }
[ "$dry" = 1 ] && exit 0

if [ "$yes" = 0 ]; then
  [ -t 0 ] || { echo "sem terminal: rode com -y para aceitar" >&2; exit 1; }
  read -r -p "Instalar tudo isso? [s/N] " r
  [[ $r =~ ^[sSyY]$ ]] || { echo "cancelado, nada foi instalado"; exit 1; }
fi

if [ ${#missing[@]} -gt 0 ]; then
  case $pm in
    pacman) sudo pacman -S --needed --noconfirm "${missing[@]}" ;;
    apt) sudo apt-get update -qq && sudo apt-get install -y "${missing[@]}" ;;
  esac
fi
if [ ${#aur_missing[@]} -gt 0 ]; then
  if [ -z "$aur_helper" ]; then
    # yay-bin é pré-compilado: não exige Go. Clone em diretório novo; makepkg não roda como root
    tmp=$(mktemp -d); git clone --depth 1 https://aur.archlinux.org/yay-bin.git "$tmp/yay-bin"
    (cd "$tmp/yay-bin" && makepkg -si --noconfirm); rm -rf "$tmp"; aur_helper=yay
  fi
  "$aur_helper" -S --needed --noconfirm "${aur_missing[@]}"
fi
if [ "$need_rust" = 1 ]; then
  if command -v rustup >/dev/null 2>&1; then rustup default stable
  else curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal; fi
fi
if [ "$need_zsh_shell" = 1 ] && command -v zsh >/dev/null 2>&1; then chsh -s "$(command -v zsh)" || echo "AVISO: chsh falhou; rode: chsh -s $(command -v zsh)" >&2; fi
echo "Dependências ok."
