#!/usr/bin/env bash
# Copia as configs do $HOME para este repositório (home/) e atualiza as listas de pacotes.
#   backup.sh             grava em orbit/
# Monta tudo num diretório temporário e só leva para orbit/ no fim, já sem o que é privado: orbit/ é de um repo
# público e o sync roda em segundo plano; ninguém pode ver (nem commitar) o meio do caminho.
#   backup.sh --dry-run   (-n) grava só num diretório temporário e mostra o que MUDARIA em orbit/; nada é alterado
# Depende da plataforma (scripts/platform.sh): o WSL é a fonte da verdade de windows/ (WezTerm + planos de fundo);
# o Arch nativo nunca apaga nada de windows/ (sobe só os .lua, que são compartilhados) e tem as listas de pacotes à parte.
set -euo pipefail
root="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
. "$root/scripts/platform.sh"
. "$root/scripts/private.sh"
DRY=0
for a in "$@"; do
  case "$a" in
    -n|--dry-run) DRY=1 ;;
    *) echo "uso: backup.sh [--dry-run]" >&2; exit 2 ;;
  esac
done
SRC="$root/orbit"
# pasta privada (scripts/private.sh): no modo seco também vai para um temporário
PRIV_OUT="$PRIVATE"
OUT=$(mktemp -d); PRIV_TMP=$(mktemp -d); trap 'rm -rf "$OUT" "$PRIV_TMP"' EXIT
cp -a "$SRC/." "$OUT/"
if [ "$DRY" = 1 ] && [ -n "$PRIVATE" ]; then PRIV_OUT="$PRIV_TMP"; fi
cd "$OUT"

# Só o que é de qualquer pessoa. O que é seu (projetos, trabalho, chaves) vai para a pasta privada, pela lista paths.txt dela.
FILES=(.zshrc .tmux.conf .nanorc .tool-versions .gitconfig workspace-lite.yaml)
DIRS=(.config/nvim .config/nvim.astronvim
  .config/btop .config/htop .config/lazygit .config/lazydocker .config/gitui
  .config/git .config/neofetch .config/thefuck .config/tmux .config/yay
  .config/psysh .config/systemd .config/cyber .config/theme)
# EXTRA: só arquivos soltos (pgcli sem history/log; toggle de transparência do WezTerm)
EXTRA=(.tmuxp/workspace.yaml .local/bin/atalhos .local/bin/wezterm-glass-toggle .local/bin/workspace .local/bin/theme-pick .local/bin/claude-pick .config/yt-dlp/config)

rm -rf home && mkdir -p home
for f in "${FILES[@]}" "${EXTRA[@]}"; do
  [ -e "$HOME/$f" ] && install -D "$HOME/$f" "home/$f"
done
for d in "${DIRS[@]}"; do
  [ -d "$HOME/$d" ] && mkdir -p "home/$d" && cp -a "$HOME/$d/." "home/$d/"
done
# linux/: configs do desktop do Arch nativo (niri, openbox, rofi). Só o nativo escreve aqui; o WSL nunca toca nesta pasta.
# Não entram: o que o `theme` gera (niri/theme.kdl, ~/.config/noctalia/*, rofi colors.rasi, spicetify color.ini) nem backups (*.bak*).
# spicetify: só o user.css do tema e o atalho do Spotify (flags de debug); o resto é `scripts/spicetify-setup.sh`.
# Também: terminal (alacritty), GTK/Qt/Kvantum (+ ~/.gtkrc-2.0 e o cursor em ~/.icons/default), dunst, flameshot, mimeapps e xdg (o que o niri usa e o `theme` não gera).
LINUX_FILES=(.config/niri/config.kdl .config/openbox/rc.xml .config/rofi/config.rasi .local/share/dbus-1/services/fr.emersion.mako.service .config/spicetify/Themes/regolith/user.css .local/share/applications/spotify.desktop
  .config/mimeapps.list .config/xdg-terminals.list .config/user-dirs.dirs .config/greenclip.toml .gtkrc-2.0 .icons/default/index.theme)
LINUX_DIRS=(.config/openbox/scripts .config/alacritty .config/gtk-3.0 .config/qt5ct .config/qt6ct .config/Kvantum .config/dunst .config/flameshot)
if [ "$IS_WSL" = 0 ]; then
  rm -rf linux && mkdir -p linux/home
  for f in "${LINUX_FILES[@]}"; do [ -e "$HOME/$f" ] && install -D "$HOME/$f" "linux/home/$f"; done
  for d in "${LINUX_DIRS[@]}"; do [ -d "$HOME/$d" ] && mkdir -p "linux/home/$d" && cp -a "$HOME/$d/." "linux/home/$d/"; done
  find linux -name '*.bak*' -delete
  # caminhos absolutos do home viram @HOME@ (o restore troca de volta pelo $HOME da máquina)
  grep -rlIF "$HOME/" linux/home 2>/dev/null | while read -r f; do sed -i "s|$HOME/|@HOME@/|g" "$f"; done
  # noctalia: as settings (switcher, lockscreen...) vão sem [theme]/[wallpaper*], que o `theme set` reescreve por máquina.
  # Ficam em linux/noctalia/, não em linux/home/: o restore faz merge em vez de copiar por cima (ver restore.sh)
  [ -r "$HOME/.local/state/noctalia/settings.toml" ] && python3 -I "$root/scripts/noctalia-settings.py" export "$HOME/.local/state/noctalia/settings.toml" linux/noctalia/settings.toml
  # sistema (precisa de root, o restore NÃO aplica): só referência do que está em /etc
  [ -r /etc/greetd/config.toml ] && install -D /etc/greetd/config.toml linux/system/etc/greetd/config.toml
fi

# WezTerm: a config (.lua) é compartilhada, o tema vem do sistema `theme`. windows/ é do WSL: lá ele é espelhado por
# inteiro (inclui os planos de fundo por tema, imagens prontas + arte de origem, regeneráveis com ./gen-backgrounds.sh).
# No nativo só os .lua sobem e nada é apagado: o nativo não tem o conjunto completo de imagens e o espelho as removeria.
# zebar/, shell/ e os scripts de windows/ não vêm do $HOME (são instalados por install-shell.sh): nunca são apagados aqui.
mkdir -p windows
[ "$IS_WSL" = 1 ] && rm -rf windows/.wezterm.lua windows/.wezterm_switcher.lua windows/.wezterm_bg
for f in .wezterm.lua .wezterm_switcher.lua; do [ -e "$WINHOME/$f" ] && cp -a "$WINHOME/$f" "windows/$f"; done
if [ "$IS_WSL" = 1 ] && [ -d "$WINHOME/.wezterm_bg" ]; then mkdir -p windows/.wezterm_bg && cp -a "$WINHOME/.wezterm_bg/." windows/.wezterm_bg/; fi

# Pasta privada: os caminhos de paths.txt (um por linha, relativos ao $HOME; # comenta) vão para home/ dela,
# os de chaves.txt para chaves/ (fora do git) e os perfis do Claude para claude/.
if [ -n "$PRIV_OUT" ]; then
  if [ -f "$PRIVATE/paths.txt" ]; then
    while IFS= read -r f; do
      f=${f%%#*}; f=$(echo "$f" | xargs); [ -n "$f" ] || continue
      [ -e "$HOME/$f" ] || continue
      mkdir -p "$PRIV_OUT/home/$(dirname "$f")"
      if [ -d "$HOME/$f" ]; then mkdir -p "$PRIV_OUT/home/$f" && cp -a "$HOME/$f/." "$PRIV_OUT/home/$f/"
      else
        rm -f "$PRIV_OUT/home/$f"
        # -L: o conteúdo, não o link da configuracoes/. Ativação do systemd (*.wants/) é link e continua link
        if [[ $f == *.wants/* ]]; then cp -a "$HOME/$f" "$PRIV_OUT/home/$f"; else cp -aL "$HOME/$f" "$PRIV_OUT/home/$f"; fi
      fi
    done < "$PRIVATE/paths.txt"
    find "$PRIV_OUT/home" \( -name '*.bak*' -o -name '*.log' -o -name 'log.txt' -o -name __pycache__ \) -prune -exec rm -rf {} + 2>/dev/null || true
    # o que é por máquina não sobe por cima do que já está no repo (senão as máquinas brigam a cada sync):
    # o settings.toml inteiro (só semente de máquina nova) e as partes que o `theme set` gera (theme-local.py)
    if [ -d "$PRIVATE/.git" ]; then
      for f in .config/regolith/settings.toml .config/wtf/config.yml .config/pgcli/config; do
        [ -f "$PRIV_OUT/home/$f" ] || continue
        repo=$(mktemp)
        if git -C "$PRIVATE" show "HEAD:home/$f" >"$repo" 2>/dev/null; then
          if [ "$f" = .config/regolith/settings.toml ]; then cp "$repo" "$PRIV_OUT/home/$f"
          else python3 -I "$root/scripts/theme-local.py" "$f" "$PRIV_OUT/home/$f" "$repo"; fi
        fi
        rm -f "$repo"
      done
    fi
  fi
  if [ -f "$PRIVATE/chaves.txt" ]; then
    while IFS= read -r f; do
      f=${f%%#*}; f=$(echo "$f" | xargs); [ -n "$f" ] || continue
      rm -f "$PRIV_OUT/home/$f"   # chave nunca fica em home/ (que vai para o git), mesmo dentro de uma pasta listada
      [ -f "$HOME/$f" ] || continue
      mkdir -p "$PRIV_OUT/chaves/$(dirname "$f")" && cp -a "$HOME/$f" "$PRIV_OUT/chaves/$f"
    done < "$PRIVATE/chaves.txt"
  fi
  # Claude Code (perfis empresa ~/.claude e pessoal ~/.claude-personal compartilham settings/scripts/agents/themes via symlink).
  # "autoMode" (contexto interno da empresa) sai do settings.json; credenciais/histórico nunca entram.
  # NÃO apagar claude/ inteiro: CLAUDE.md e output-styles são a origem dos symlinks de ~/.claude
  # o que é privado nunca fica na cópia pública (ex.: uma unidade do systemd dentro de .config/systemd)
  if [ -f "$PRIVATE/paths.txt" ]; then
    while IFS= read -r f; do f=${f%%#*}; f=$(echo "$f" | xargs); [ -n "$f" ] && rm -rf "home/$f"; done < "$PRIVATE/paths.txt"
  fi
  C="$PRIV_OUT/claude"
  mkdir -p "$C" && rm -rf "$C/settings.json" "$C/settings.local.json" "$C/scripts" "$C/agents" "$C/themes"
  if [ -f "$HOME/.claude/settings.json" ]; then
    python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); d.pop("autoMode",None); print(json.dumps(d,indent=2,ensure_ascii=False))' "$HOME/.claude/settings.json" > "$C/settings.json"
    [ -f "$HOME/.claude/settings.local.json" ] && cp -a "$HOME/.claude/settings.local.json" "$C/"
    for d in scripts agents themes; do [ -d "$HOME/.claude/$d" ] && cp -a "$HOME/.claude/$d" "$C/$d"; done
  fi
  # agy (antigravity-cli): scripts da statusline, GEMINI.md e preferências portáteis do settings.json.
  # NÃO apagar gemini/ inteiro: GEMINI.md pode ser a origem do symlink em ~/.gemini/GEMINI.md.
  # model, trustedWorkspaces, credenciais e histórico ficam na máquina.
  G="$PRIV_OUT/gemini"
  mkdir -p "$G" && rm -rf "$G/scripts" "$G/settings.json"
  AGY="$HOME/.gemini/antigravity-cli"
  if [ -f "$AGY/settings.json" ]; then
    [ -d "$AGY/scripts" ] && cp -a "$AGY/scripts" "$G/scripts"
    python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); keys=("statusLine","colorScheme","agentMode","editorMode","vimInsertFirst","altScreenMode","notifications"); print(json.dumps({k:d[k] for k in keys if k in d},indent=2,ensure_ascii=False))' "$AGY/settings.json" > "$G/settings.json"
  fi
  if [ -f "$HOME/.gemini/GEMINI.md" ] && [ ! -L "$HOME/.gemini/GEMINI.md" ]; then
    cp -a "$HOME/.gemini/GEMINI.md" "$G/GEMINI.md"
  fi
  # agent (Cursor CLI): só a statusline (script + chave statusLine do cli-config.json)
  CUR="$PRIV_OUT/cursor"
  rm -rf "$CUR"
  if [ -f "$HOME/.cursor/cli-config.json" ] && [ -f "$HOME/.cursor/scripts/statusline-cursor.sh" ]; then
    mkdir -p "$CUR/scripts"
    cp -a "$HOME/.cursor/scripts/statusline-cursor.sh" "$CUR/scripts/"
    python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); print(json.dumps({k:d[k] for k in ("statusLine",) if k in d},indent=2,ensure_ascii=False))' "$HOME/.cursor/cli-config.json" > "$CUR/settings.json"
  fi
  # codex (Codex CLI): só o script da statusline (o provider MCP e o tema entram no config.toml pelo restore/theme set)
  COD="$PRIV_OUT/codex"
  rm -rf "$COD"
  if [ -f "$HOME/.codex/scripts/statusline-codex.py" ]; then
    mkdir -p "$COD/scripts"
    cp -a "$HOME/.codex/scripts/statusline-codex.py" "$COD/scripts/"
  fi
fi

# exporta cada tema do nvim como pacote independente (themes/<nome>.nvim) — nunca perde o tema
for p in "$HOME"/.config/theme/palettes/*.toml; do
  n=$(basename "$p" .toml); [ "$n" = classic ] && continue
  "$HOME/.local/bin/theme" export nvim "$n" "$PWD/themes/$n.nvim" >/dev/null
done

# unidades do systemd com segredo (OPENCLAW_GATEWAY_TOKEN): ficam só na máquina, nunca no repo
rm -f home/.config/systemd/user/openclaw-gateway.service home/.config/systemd/user/default.target.wants/openclaw-gateway.service

# nunca versionar estes (build é regenerado pelo `theme`)
rm -rf home/.config/theme/build home/.config/theme/exports
# gerados por inteiro pelo `theme set` (install.rs regrava o arquivo): seguem o tema ativo de cada máquina, versionar só gera briga
rm -f home/.config/btop/themes/theme.theme home/.config/lazydocker/config.yml
find home -name __pycache__ -prune -exec rm -rf {} + 2>/dev/null || true
find home -name .git -prune -exec rm -rf {} + 2>/dev/null || true
find home -name '*.log' -delete
find home linux -type d -empty -delete 2>/dev/null || true   # git não versiona pasta vazia (ex.: o que o `theme` gera e acabou de ser removido)
# wtf: backups do config (config.yml.bak-*, loader.patch.bak) ficam só na máquina
find home/.config/wtf -name '*.bak*' -delete 2>/dev/null || true

# listas por máquina: o WSL escreve em packages/, o nativo em packages/native/ (nunca sobrescreve as do WSL)
PKG=packages; [ "$IS_WSL" = 1 ] || PKG=packages/native
mkdir -p "$PKG"
{ pacman -Qqen > "$PKG/pacman-explicit.txt"; pacman -Qqem > "$PKG/aur-explicit.txt"; } 2>/dev/null || true
npm ls -g --depth=0 --parseable 2>/dev/null | tail -n +2 | xargs -n1 basename > "$PKG/npm-global.txt" 2>/dev/null || true
pip list --user --format=freeze 2>/dev/null > "$PKG/pip-user.txt" || true
asdf plugin list 2>/dev/null > "$PKG/asdf-plugins.txt" || true

if [ "$DRY" = 1 ]; then
  echo "== modo seco (plataforma: $PLATFORM): nada foi gravado em orbit/ =="
  cd "$root"
  # diff -rq orbit/ <temporário>: classifica por área (primeira pasta) em novo / alterado / removido
  LC_ALL=C diff -rq "$SRC" "$OUT" 2>/dev/null | python3 -I "$root/scripts/orbit-diff.py" "$SRC" "$OUT" || true
  if [ -n "$PRIVATE" ]; then
    echo "== privado ($PRIVATE): o que mudaria =="
    out=$(LC_ALL=C diff -rq "$PRIVATE" "$PRIV_OUT" 2>/dev/null | grep -v "^Only in $PRIVATE" | sed "s|$PRIV_OUT/||g; s|$PRIVATE/||g" || true)
    echo "${out:-nada}"
  fi
else
  # espelha o resultado em orbit/: tira o que deixou de existir e copia o resto (--remove-destination: link vira
  # arquivo e vice-versa, sem escrever através do link)
  (cd "$SRC" && find . \( -type f -o -type l \) -print0) | while IFS= read -r -d '' f; do
    [ -e "$OUT/$f" ] || [ -L "$OUT/$f" ] || rm -f "$SRC/$f"
  done
  # só o que mudou é regravado: o resto nem é tocado
  (cd "$OUT" && find . \( -type f -o -type l \) -print0) | while IFS= read -r -d '' f; do
    new="$OUT/$f"; old="$SRC/$f"
    if [ -L "$new" ]; then
      [ -L "$old" ] && [ "$(readlink "$new")" = "$(readlink "$old")" ] && continue
    elif [ -f "$old" ] && [ ! -L "$old" ] && cmp -s "$new" "$old" && [ "$(stat -c %a "$new")" = "$(stat -c %a "$old")" ]; then
      continue
    fi
    mkdir -p "$(dirname "$old")" && cp -a --remove-destination "$new" "$old"
  done
  find "$SRC/home" "$SRC/linux" -type d -empty -delete 2>/dev/null || true
  echo "Backup atualizado."
fi
