#!/usr/bin/env bash
# Máquina nova (WSL ou Linux nativo/Arch): git clone deste repositório e UM comando: ./install.sh [-y] [--no-deps]
# Faz tudo, pedindo permissão antes do que usa sudo: pacotes, Rust, zsh como shell padrão, orbit, tema,
# plugins do zsh/tmux/nvim, compila e instala hub/theme e o symlink do hub-sync. -y aceita sem perguntar.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"

deps=1; gui=0; dargs=()
for a in "$@"; do case "$a" in --no-deps) deps=0 ;; --gui) gui=1 ;; -y) dargs+=(-y) ;; *) echo "uso: install.sh [-y] [--no-deps] [--gui]" >&2; exit 2 ;; esac; done

[ "$deps" = 1 ] && scripts/deps.sh "${dargs[@]}"
scripts/restore.sh
scripts/hub-sync build
# GUI (opcional): regolith-api + janela. WSL: .exe do Windows (precisa de mingw-w64-gcc e `rustup target add x86_64-pc-windows-gnu`); Arch nativo: precisa de webkit2gtk-4.1 e gtk3
[ "$gui" = 1 ] && crater/scripts/gui-build.sh || true
[ -x "$HOME/.tmux/plugins/tpm/bin/install_plugins" ] && "$HOME/.tmux/plugins/tpm/bin/install_plugins" >/dev/null 2>&1 || true
if command -v nvim >/dev/null 2>&1; then
  echo "==> nvim: baixando plugins (LazyVim)"
  timeout 300 nvim --headless "+Lazy! sync" +qa >/dev/null 2>&1 || echo "AVISO: sync do nvim não terminou; abra o nvim uma vez para concluir." >&2
fi

# Arch nativo: Spotify no tema ativo (spicetify). Precisa do Spotify instalado (AUR, vem do desktop-aur.txt) e de escrita em /opt/spotify.
if [ -z "${WSL_DISTRO_NAME:-}" ] && [ -d /opt/spotify ]; then
  echo "==> spicetify (Spotify no tema)"
  if [ ! -w /opt/spotify ]; then sudo chmod a+wr /opt/spotify && sudo chmod -R a+wr /opt/spotify/Apps; fi
  if scripts/spicetify-setup.sh; then
    if pgrep -x spotify >/dev/null 2>&1; then echo "Spotify aberto: feche e rode 'spicetify backup apply' (só na primeira vez)." >&2
    else spicetify backup apply >/dev/null 2>&1 || echo "AVISO: 'spicetify backup apply' falhou; rode à mão com o Spotify fechado." >&2; fi
  fi
fi

echo
echo "Pronto. Abra um terminal novo. Dali em diante: hub-sync (traz), hub-sync push (leva)."
if [ -z "${WSL_DISTRO_NAME:-}" ]; then
  echo "Arch nativo: (1) tela de login: scripts/system-setup.sh (pede sudo e confirmação)."
  echo "             (2) entre no niri e rode UMA vez: theme set \$(theme current)  (o noctalia só recebe o tema com o shell rodando)."
fi
if [ -n "${WSL_DISTRO_NAME:-}" ]; then echo "WSL: instale a fonte JetBrainsMono Nerd e o WezTerm no Windows (o restore já copia a config do WezTerm)."; fi
