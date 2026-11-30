#!/usr/bin/env bash
# Compila e instala a GUI do regolith. Duas peças, as mesmas em qualquer máquina:
#   regolith-api  (backend, ~/.local/bin)     fala JSON por linha com a janela e reaproveita os crates do TUI
#   regolith-gui  (janela wry, sem Electron)  WSL: .exe do Windows em %LOCALAPPDATA%\regolith-gui (cross-compile);
#                                              Arch nativo: binário em ~/.local/bin + .desktop + ícone
# O TUI (`hub`) não é tocado. HUB_FORCE_NATIVE=1 força o modo nativo.
#
# Depois de rodar UMA vez, o resto é automático:
#   - interface (js/css/html): a janela lê `crater/gui/ui` do repositório (ui-dir.txt), então vale na próxima abertura;
#   - regolith-api: o lançador em ~/.local/bin recompila quando o código do repositório mudou, a cada abertura da janela;
#   - regolith-gui.exe só muda quando mexe em `gui/src` (rode este script; pode ficar com a janela aberta).
set -euo pipefail
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
cd "$(dirname "$(readlink -f "$0")")/.."

# WSL: a variável do ambiente some em shells não-interativos, então olha o kernel também
if { [ -n "${WSL_DISTRO_NAME:-}" ] || grep -qi microsoft /proc/version 2>/dev/null; } && [ "${HUB_FORCE_NATIVE:-0}" != 1 ]; then mode=wsl; else mode=native; fi

echo "==> regolith-api"
cargo build --release -p gui-api --quiet
repo=$(pwd)
install -d "$HOME/.local/bin" "$HOME/.local/share/regolith"
# cópia de segurança do binário (o lançador cai nela se a recompilação falhar) + o lançador no lugar de sempre
install -m755 target/release/regolith-api "$HOME/.local/share/regolith/regolith-api"
# gravar em arquivo novo + mv: o binário antigo pode estar rodando (a janela aberta), e aí "Text file busy"
cat > "$HOME/.local/bin/regolith-api.new" <<LAUNCHER
#!/bin/sh
# Gerado por crater/scripts/gui-build.sh. Sobe o regolith-api; se o código do repositório mudou, recompila antes.
# PATH completo: a janela do Windows chama isto por wsl.exe -e sh -c, sem shell de login.
export PATH="\$HOME/.local/bin:\$HOME/.cargo/bin:\$PATH"
repo="$repo"
if [ -d "\$repo" ] && command -v cargo >/dev/null 2>&1; then
  mkdir -p "\$HOME/.cache"
  if (cd "\$repo" && cargo build --release -p gui-api --quiet) >"\$HOME/.cache/regolith-api-build.log" 2>&1; then
    cp -f "\$repo/target/release/regolith-api" "\$HOME/.local/share/regolith/regolith-api" 2>/dev/null
  fi
fi
exec "\$HOME/.local/share/regolith/regolith-api"
LAUNCHER
chmod +x "$HOME/.local/bin/regolith-api.new"
mv -f "$HOME/.local/bin/regolith-api.new" "$HOME/.local/bin/regolith-api"

if [ "$mode" = wsl ]; then
  echo "==> regolith-gui.exe (Windows, cross-compile)"
  (cd gui && cargo build --release --quiet)
  target=gui/target/x86_64-pc-windows-gnu/release
  dll=$(find "$target/build" -path '*/out/x64/WebView2Loader.dll' | head -1)
  win=$(wslpath "$(/mnt/c/Windows/System32/cmd.exe /c 'echo %LOCALAPPDATA%' 2>/dev/null | tr -d '\r')")/regolith-gui
  mkdir -p "$win"
  # o Windows não deixa sobrescrever um exe aberto, mas deixa RENOMEAR: o novo vale na próxima abertura da janela
  swap() {
    rm -f "$2.old" 2>/dev/null || true # travado = é o exe de uma janela ainda aberta
    cp "$1" "$2" 2>/dev/null && return 0
    mv -f "$2" "$2.old" 2>/dev/null && cp "$1" "$2" 2>/dev/null && echo "(janela aberta: $(basename "$2") novo vale ao reabrir)" && return 0
    echo "AVISO: não consegui atualizar $(basename "$2")." >&2
  }
  swap "$target/regolith-gui.exe" "$win/regolith-gui.exe"
  cmp -s "$dll" "$win/WebView2Loader.dll" || swap "$dll" "$win/WebView2Loader.dll"
  # a interface vem direto do repositório (ver o cabeçalho): a janela lê este caminho a cada abertura
  printf '%s' "$(wslpath -w "$repo/gui/ui")" > "$win/ui-dir.txt"
  cp gui/assets/regolith.ico "$win/regolith.ico"

  # atalhos com o ícone: área de trabalho e Menu Iniciar (recriados a cada vez, é barato)
  winexe=$(/mnt/c/Windows/System32/cmd.exe /c 'echo %LOCALAPPDATA%\regolith-gui\regolith-gui.exe' 2>/dev/null | tr -d '\r')
  /mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe -NoProfile -Command "
    \$ws = New-Object -ComObject WScript.Shell
    \$dirs = @([Environment]::GetFolderPath('Desktop'), (Join-Path \$env:APPDATA 'Microsoft\\Windows\\Start Menu\\Programs'))
    foreach (\$d in \$dirs) {
      \$l = \$ws.CreateShortcut((Join-Path \$d 'Regolith.lnk'))
      \$l.TargetPath = '$winexe'
      \$l.WorkingDirectory = Split-Path '$winexe'
      \$l.IconLocation = (Join-Path (Split-Path '$winexe') 'regolith.ico') + ',0'
      \$l.Description = 'regolith (GUI)'
      \$l.Save()
    }" >/dev/null 2>&1 || echo "AVISO: não consegui criar os atalhos." >&2
  echo "pronto: $win/regolith-gui.exe (atalho 'Regolith' na área de trabalho)"
else
  echo "==> regolith-gui (Linux nativo; precisa de webkit2gtk-4.1 e gtk3)"
  (cd gui && cargo build --release --quiet --target x86_64-unknown-linux-gnu)
  install -m755 gui/target/x86_64-unknown-linux-gnu/release/regolith-gui "$HOME/.local/bin/regolith-gui"
  install -d "$HOME/.local/share/regolith-gui"
  printf '%s' "$repo/gui/ui" > "$HOME/.local/share/regolith-gui/ui-dir.txt"
  icons="$HOME/.local/share/icons/hicolor"
  install -Dm644 gui/assets/regolith-512.png "$icons/512x512/apps/regolith.png"
  install -Dm644 gui/assets/regolith.svg "$icons/scalable/apps/regolith.svg"
  install -d "$HOME/.local/share/applications"
  cat > "$HOME/.local/share/applications/regolith.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Regolith
GenericName=Painel de controle
Comment=regolith (GUI): sistemas, GPU, temas, bots e mais
Exec=$HOME/.local/bin/regolith-gui
Icon=regolith
Terminal=false
Categories=Utility;Development;
StartupWMClass=regolith-gui
EOF
  command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
  echo "pronto: ~/.local/bin/regolith-gui (e 'Regolith' no launcher de aplicativos)"
fi
