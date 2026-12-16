#!/usr/bin/env bash
# Restaura as configs deste repositório no $HOME e instala plugins do zsh/tmux.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/../orbit"

# Ambiente: WSL (WezTerm no Windows) ou Linux nativo (Arch), e WINHOME (home do Windows no WSL, o próprio $HOME no nativo).
# Opções: --packages instala os pacotes de packages/core.txt
. "$PWD/../scripts/platform.sh"
. "$PWD/../scripts/private.sh"
INSTALL_PACKAGES=0
for a in "$@"; do
  case "$a" in
    --packages) INSTALL_PACKAGES=1 ;;
    --no-packages) INSTALL_PACKAGES=0 ;;
    *) echo "uso: $0 [--packages|--no-packages]" >&2; exit 2 ;;
  esac
done
export WINHOME

if [ "$INSTALL_PACKAGES" = 1 ]; then
  "$PWD/../scripts/deps.sh"
fi

# Pastas de runtime do hub: hub-tui virou oxid-moon e oxid-moon virou regolith (ver docs/renomeacao-regolith.md).
# Migra ANTES de copiar home/: senão o regolith nasceria só com o wtf.toml e esconderia a pasta antiga (tokens, ssh.toml,
# daily.toml). Move só a pasta antiga REAL mais recente e deixa um link por nome antigo. Mesma regra do crate `paths` (o hub
# também migra). `.local/state` entra aqui porque os jobs de GPU do re-motion moram nele (o crate não cuida dessa).
for base in .config .cache .local/share .local/state; do
  [ -e "$HOME/$base/regolith" ] || [ -L "$HOME/$base/regolith" ] && continue
  for old in oxid-moon hub-tui; do
    if [ -d "$HOME/$base/$old" ] && [ ! -L "$HOME/$base/$old" ]; then
      mv "$HOME/$base/$old" "$HOME/$base/regolith"
      for name in oxid-moon hub-tui; do
        [ -e "$HOME/$base/$name" ] || [ -L "$HOME/$base/$name" ] || ln -s regolith "$HOME/$base/$name"
      done
      echo "migrado: ~/$base/$old -> ~/$base/regolith (os nomes antigos ficaram como link)"
      break
    fi
  done
done

stamp=$(date +%Y%m%d-%H%M%S)
(cd home && find . -type f) | while read -r f; do
  f=${f#./}
  if [ -e "$HOME/$f" ] && [ ! -L "$HOME/$f" ]; then
    mkdir -p "$HOME/.orbit-backup-$stamp/$(dirname "$f")"
    cp -a "$HOME/$f" "$HOME/.orbit-backup-$stamp/$f"
  fi
done
cp -a home/. "$HOME/"
# pasta privada (scripts/private.sh): home/ vai por cima do público, com o mesmo backup. O settings.toml é por máquina
# (sistemas ocultos, painel mini): só entra se ainda não existir. Chaves: só as que faltam, com permissão 600.
if [ -n "$PRIVATE" ]; then
  if [ -d "$PRIVATE/home" ]; then
    (cd "$PRIVATE/home" && find . \( -type f -o -type l \)) | while read -r f; do
      f=${f#./}
      [ "$f" = .config/regolith/settings.toml ] && [ -e "$HOME/$f" ] && continue
      if [ -e "$HOME/$f" ] && [ ! -L "$HOME/$f" ]; then
        mkdir -p "$HOME/.orbit-backup-$stamp/$(dirname "$f")"
        cp -a "$HOME/$f" "$HOME/.orbit-backup-$stamp/$f"
      fi
      mkdir -p "$HOME/$(dirname "$f")" && cp -P "$PRIVATE/home/$f" "$HOME/$f"
      [ -L "$HOME/$f" ] && continue
      # o tema ativo é desta máquina: a parte que o `theme set` gera volta a ser a de antes do restore
      [ -f "$HOME/.orbit-backup-$stamp/$f" ] && python3 -I ../scripts/theme-local.py "$f" "$HOME/$f" "$HOME/.orbit-backup-$stamp/$f"
      # a pasta pode estar no NTFS (tudo 777): script com shebang 755, configs do regolith e ssh 600, o resto 644
      case "$f" in
        .config/regolith/*|*ssh*) chmod 600 "$HOME/$f" ;;
        *) if head -c2 "$HOME/$f" 2>/dev/null | grep -q '#!'; then chmod 755 "$HOME/$f"; else chmod 644 "$HOME/$f"; fi ;;
      esac
    done
  fi
  if [ -d "$PRIVATE/chaves" ]; then
    (cd "$PRIVATE/chaves" && find . -type f) | while read -r f; do
      f=${f#./}
      [ -e "$HOME/$f" ] && continue
      mkdir -p "$HOME/$(dirname "$f")" && cp "$PRIVATE/chaves/$f" "$HOME/$f" && chmod 600 "$HOME/$f"
    done
  fi
  echo "privado: aplicado de $PRIVATE"
fi
# configurações do regolith: o repositório regolith-config (cai em configuracoes/ do clone sem ele); depois de aplicar
# o privado, para já trazer o que veio dele
"$PWD/../scripts/config-repo.sh"
# Arch nativo: configs do desktop (niri, openbox, rofi). No WSL nada disso se aplica. /etc/greetd fica só como referência
# (linux/system/), porque precisa de root: aplique à mão se precisar.
if [ "$IS_WSL" = 0 ] && [ -d linux/home ]; then
  (cd linux/home && find . -type f) | while read -r f; do
    f=${f#./}
    if [ -e "$HOME/$f" ] && [ ! -L "$HOME/$f" ]; then
      mkdir -p "$HOME/.orbit-backup-$stamp/$(dirname "$f")"
      cp -a "$HOME/$f" "$HOME/.orbit-backup-$stamp/$f"
    fi
  done
  cp -a linux/home/. "$HOME/"
  # @HOME@ nos arquivos versionados = o $HOME desta máquina
  (cd linux/home && grep -rlIF '@HOME@' . 2>/dev/null) | while read -r f; do sed -i "s|@HOME@|$HOME|g" "$HOME/${f#./}"; done
  # noctalia: aplica as settings versionadas e preserva [theme]/[wallpaper*] da máquina (o `theme set` é quem os escreve)
  if [ -f linux/noctalia/settings.toml ]; then
    ns="$HOME/.local/state/noctalia/settings.toml"
    if [ -e "$ns" ]; then mkdir -p "$HOME/.orbit-backup-$stamp/.local/state/noctalia" && cp -a "$ns" "$HOME/.orbit-backup-$stamp/.local/state/noctalia/settings.toml"; fi
    python3 -I "$PWD/../scripts/noctalia-settings.py" merge linux/noctalia/settings.toml "$ns"
    pgrep -x noctalia >/dev/null 2>&1 && noctalia msg config-reload >/dev/null 2>&1 || true
  fi
  echo "linux: configs do desktop restauradas (niri/noctalia/alacritty/gtk/qt...); /etc/greetd: sudo scripts/system-setup.sh"
fi

# WezTerm: no WSL copia para o home do usuário Windows; no Linux nativo ($WINHOME=$HOME) para o próprio home
if [ -d windows ] && [ -d "$WINHOME" ]; then
  [ -e "$WINHOME/.wezterm.lua" ] && cp -a "$WINHOME/.wezterm.lua" "$WINHOME/.wezterm.lua.bak-$stamp"
  cp -a windows/. "$WINHOME/"
fi

# Claude Code: perfil empresa (~/.claude) recebe os arquivos; o pessoal (~/.claude-personal) aponta por symlink para eles.
# O settings.json versionado não tem "autoMode" (dados internos da empresa): se já existir um local, ele é preservado.
CL="${PRIVATE:+$PRIVATE/claude}"
if [ -n "$CL" ] && [ -d "$CL" ]; then
  mkdir -p "$HOME/.claude" "$HOME/.claude-personal"
  if [ -f "$HOME/.claude/settings.json" ] && [ ! -L "$HOME/.claude/settings.json" ]; then
    cp -a "$HOME/.claude/settings.json" "$HOME/.claude/settings.json.bak-$stamp"
    python3 -I -c 'import json,sys; new=json.load(open(sys.argv[2])); old=json.load(open(sys.argv[1])); 
if "autoMode" in old: new["autoMode"]=old["autoMode"]
print(json.dumps(new,indent=2,ensure_ascii=False))' "$HOME/.claude/settings.json" "$CL/settings.json" > "$HOME/.claude/settings.json.new" && mv "$HOME/.claude/settings.json.new" "$HOME/.claude/settings.json"
  else
    cp -a "$CL/settings.json" "$HOME/.claude/settings.json"
  fi
  for f in settings.local.json scripts agents themes; do [ -e "$CL/$f" ] && cp -a "$CL/$f" "$HOME/.claude/"; done
  for f in settings.json settings.local.json agents themes; do
    [ -e "$HOME/.claude/$f" ] || continue
    if [ -e "$HOME/.claude-personal/$f" ] && [ ! -L "$HOME/.claude-personal/$f" ]; then mv "$HOME/.claude-personal/$f" "$HOME/.claude-personal/$f.bak-$stamp"; fi
    ln -sfn "$HOME/.claude/$f" "$HOME/.claude-personal/$f"
  done
  # CLAUDE.md global (personalidade): os dois perfis apontam direto para o arquivo da pasta privada
  for d in "$HOME/.claude" "$HOME/.claude-personal"; do
    if [ -e "$d/CLAUDE.md" ] && [ ! -L "$d/CLAUDE.md" ]; then mv "$d/CLAUDE.md" "$d/CLAUDE.md.bak-$stamp"; fi
    ln -sfn "$CL/CLAUDE.md" "$d/CLAUDE.md"
    # output-styles também aponta para o repo (refaz o link, senão um caminho antigo do clone fica quebrado)
    if [ -d "$CL/output-styles" ]; then
      if [ -e "$d/output-styles" ] && [ ! -L "$d/output-styles" ]; then mv "$d/output-styles" "$d/output-styles.bak-$stamp"; fi
      ln -sfn "$CL/output-styles" "$d/output-styles"
    fi
  done
  echo "claude: configs em ~/.claude (empresa) e ~/.claude-personal (pessoal); faça /login em cada perfil"
fi

# agy (antigravity-cli): scripts da statusline, GEMINI.md global e merge das preferências no settings.json (model e trustedWorkspaces ficam na máquina)
GM="${PRIVATE:+$PRIVATE/gemini}"
if [ -n "$GM" ] && [ -d "$GM" ]; then
  AGY="$HOME/.gemini/antigravity-cli"
  mkdir -p "$AGY"
  [ -d "$GM/scripts" ] && cp -a "$GM/scripts" "$AGY/"
  if [ -f "$GM/settings.json" ]; then
    [ -f "$AGY/settings.json" ] && cp -a "$AGY/settings.json" "$AGY/settings.json.bak-$stamp"
    python3 -I -c 'import json,os,sys
p=sys.argv[1]; new=json.load(open(sys.argv[2]))
try: old=json.load(open(p))
except (OSError,ValueError): old={}
old.update(new)
if "colorScheme" not in new: old["colorScheme"]="terminal"
json.dump(old,open(p,"w"),indent=2,ensure_ascii=False)' "$AGY/settings.json" "$GM/settings.json"
  fi
  if [ -f "$GM/GEMINI.md" ]; then
    if [ -e "$HOME/.gemini/GEMINI.md" ] && [ ! -L "$HOME/.gemini/GEMINI.md" ]; then mv "$HOME/.gemini/GEMINI.md" "$HOME/.gemini/GEMINI.md.bak-$stamp"; fi
    ln -sfn "$GM/GEMINI.md" "$HOME/.gemini/GEMINI.md"
  fi
  echo "agy: statusline e contexto em ~/.gemini/antigravity-cli (precisa do ~/.claude/scripts/statusline-dev.sh)"
fi

# agent (Cursor CLI): scripts da statusline + merge de statusLine no cli-config.json (o resto é da máquina)
CU="${PRIVATE:+$PRIVATE/cursor}"
if [ -n "$CU" ] && [ -f "$CU/settings.json" ]; then
  mkdir -p "$HOME/.cursor"
  [ -d "$CU/scripts" ] && cp -a "$CU/scripts" "$HOME/.cursor/"
  python3 -I -c 'import json,sys
p=sys.argv[1]; new=json.load(open(sys.argv[2]))
try: old=json.load(open(p))
except (OSError,ValueError): old={}
old.update(new)
json.dump(old,open(p,"w"),indent=2,ensure_ascii=False)' "$HOME/.cursor/cli-config.json" "$CU/settings.json"
  echo "agent: statusline em ~/.cursor (precisa do ~/.claude/scripts/statusline-dev.sh)"
fi

# codex (Codex CLI): script da statusline + provider MCP registrado no config.toml (o tema vem do `theme set`)
CX="${PRIVATE:+$PRIVATE/codex}"
if [ -n "$CX" ] && [ -f "$CX/scripts/statusline-codex.py" ]; then
  mkdir -p "$HOME/.codex/scripts"
  cp -a "$CX/scripts/statusline-codex.py" "$HOME/.codex/scripts/"
  if command -v codex >/dev/null 2>&1 && ! grep -q "mcp_servers.regolith-statusline" "$HOME/.codex/config.toml" 2>/dev/null; then
    codex mcp add regolith-statusline -- python3 -u "$HOME/.codex/scripts/statusline-codex.py" >/dev/null 2>&1 || true
  fi
  if command -v codex >/dev/null 2>&1; then
    codex features enable tui_extensions_statusline >/dev/null 2>&1 || true
    python3 -I "$PWD/../scripts/codex-statusline-config.py" "$HOME/.codex/config.toml"
  fi
  echo "codex: statusline Regolith selecionada em ~/.codex (reinicie o CLI; precisa do ~/.claude/scripts/statusline-dev.sh)"
fi

# GitHub Copilot CLI: usa a statusline do Regolith e preserva as demais preferências locais.
if command -v copilot >/dev/null 2>&1 || [ -d "$HOME/.copilot" ]; then
  CP="$HOME/.copilot"
  mkdir -p "$CP/scripts"
  cp -a "$PWD/../scripts/statusline-copilot.py" "$CP/scripts/"
  chmod 755 "$CP/scripts/statusline-copilot.py"
  if [ -f "$CP/settings.json" ]; then cp -a "$CP/settings.json" "$CP/settings.json.bak-$stamp"; fi
  python3 -I -c 'import json,os,shlex,sys
p,script=sys.argv[1:]
try: d=json.load(open(p))
except (OSError,ValueError): d={}
d["statusLine"]={"type":"command","command":"python3 -u "+shlex.quote(script),"refreshInterval":10}
with open(p,"w") as f: json.dump(d,f,indent=2,ensure_ascii=False); f.write("\n")' "$CP/settings.json" "$CP/scripts/statusline-copilot.py"
  chmod 600 "$CP/settings.json"
  echo "copilot: statusline do Regolith em ~/.copilot/settings.json"
fi

# atalhos do Claude Code: o arquivo é deste repo, os dois perfis só apontam para ele
for d in "$HOME/.claude" "$HOME/.claude-personal"; do
  mkdir -p "$d"
  if [ -f "$d/keybindings.json" ] && [ ! -L "$d/keybindings.json" ]; then mv "$d/keybindings.json" "$d/keybindings.json.bak-$stamp"; fi
  ln -sfn "$PWD/claude/keybindings.json" "$d/keybindings.json"
done

# mods do Claude Code deste repo: a pasta de skills carrega sozinha; o link faz o `git pull` já atualizar o mod
for mod in "$PWD"/claude-mods/*/; do
  mod=${mod%/}
  for d in "$HOME/.claude" "$HOME/.claude-personal"; do
    mkdir -p "$d/skills"
    dest="$d/skills/$(basename "$mod")"
    if [ -e "$dest" ] && [ ! -L "$dest" ]; then echo "claude: $dest já existe e não é link; mantido"; continue; fi
    ln -sfn "$mod" "$dest"
  done
done
[ -x "${XDG_DATA_HOME:-$HOME/.local/share}/piper/venv/bin/piper" ] || echo "claude: para o /falar, rode uma vez: $(dirname "$PWD")/scripts/piper-setup.sh"

# estado do tema cyberpunk (on/off) — usado por WezTerm, tmux e nvim
[ ! -d "$WINHOME" ] || [ -e "$WINHOME/.cyber_state" ] || printf 'on' > "$WINHOME/.cyber_state"

# oh-my-zsh + plugins
[ -d "$HOME/.oh-my-zsh" ] || sh -c "$(curl -fsSL https://raw.githubusercontent.com/ohmyzsh/ohmyzsh/master/tools/install.sh)" "" --unattended --keep-zshrc
cp -a home/.zshrc "$HOME/.zshrc"
C="$HOME/.oh-my-zsh/custom/plugins"
clone() { [ -d "$C/$2" ] || git clone --depth 1 "$1" "$C/$2"; }
clone https://github.com/zsh-users/zsh-autosuggestions zsh-autosuggestions
clone https://github.com/zsh-users/zsh-syntax-highlighting zsh-syntax-highlighting
clone https://github.com/marlonrichert/zsh-autocomplete zsh-autocomplete
# dependência do zsh-autocomplete (o .zshrc já aponta o fpath para ela)
[ -d "$HOME/.cache/zsh/zasync" ] || git clone --depth 1 https://github.com/marlonrichert/zasync "$HOME/.cache/zsh/zasync"

# tmux plugins (tpm instala os demais: sensible, yank...)
[ -d "$HOME/.tmux/plugins/tpm" ] || git clone --depth 1 https://github.com/tmux-plugins/tpm "$HOME/.tmux/plugins/tpm"
[ -d "$HOME/.tmux/plugins/tmux-resurrect" ] || git clone --depth 1 https://github.com/tmux-plugins/tmux-resurrect "$HOME/.tmux/plugins/tmux-resurrect"

# sistema de temas: o CLI `theme` é o binário Rust do crater (crates/theme); o motor Python original
# (home/.config/theme/bin/theme) fica só como reserva, no atalho `theme-py`. Nunca desfaz uma instalação Rust existente.
mkdir -p "$HOME/.local/bin"
chmod +x "$HOME/.config/theme/bin/theme"
ln -sfn "$HOME/.config/theme/bin/theme" "$HOME/.local/bin/theme-py"
HUB_DIR="${HUB_TUI_DIR:-$PWD/../crater}"
THEME_BIN="$HOME/.local/bin/theme"
install_rust_theme() {
  if [ -f "$HUB_DIR/Cargo.toml" ] && command -v cargo >/dev/null 2>&1; then
    (cd "$HUB_DIR" && cargo build --release -p theme-engine) || return 1
  fi
  [ -x "$HUB_DIR/target/release/theme" ] || return 1
  rm -f "$THEME_BIN" && install -m755 "$HUB_DIR/target/release/theme" "$THEME_BIN"
}
if [ -x "$THEME_BIN" ] && [ ! -L "$THEME_BIN" ] && [ -z "${THEME_REINSTALL:-}" ]; then
  echo "theme: binário Rust já instalado em $THEME_BIN (THEME_REINSTALL=1 para reinstalar)"
elif install_rust_theme; then
  echo "theme: binário Rust instalado a partir de $HUB_DIR"
else
  echo "AVISO: crater não encontrado em $HUB_DIR (git clone git@github.com:oxid-moon/regolith.git; cargo build --release -p theme-engine)." >&2
  echo "       Usando o motor Python de reserva por enquanto." >&2
  ln -sfn "$HOME/.config/theme/bin/theme" "$THEME_BIN"
fi
# projetos do hub: ~/.config/regolith/projects aponta para a pasta privada, ou para o exemplo de crater/projects
# (os links oxid-moon e hub-tui cobrem os nomes antigos)
proj="$(cd "$PWD/.." && pwd)/crater/projects"
[ -n "$PRIVATE" ] && [ -d "$PRIVATE/projects" ] && proj="$PRIVATE/projects"
. "$PWD/../scripts/config-path.sh"
[ -d "$CONFIG_REPO/comum/projects" ] && proj="$CONFIG_REPO/comum/projects"
mkdir -p "$HOME/.config/regolith" && ln -sfn "$proj" "$HOME/.config/regolith/projects"
# arquivos privados que vivem dentro do clone (repo/): link + .git/info/exclude, para nunca entrarem num commit
if [ -n "$PRIVATE" ] && [ -d "$PRIVATE/repo" ]; then
  top="$(cd "$PWD/.." && pwd)"
  # desce enquanto a pasta também existe de verdade no clone; o resto vira link
  link_private() {
    local rel=$1 e name
    for e in "$PRIVATE/repo/$rel"* "$PRIVATE/repo/$rel".[!.]*; do
      [ -e "$e" ] || continue
      name="$rel$(basename "$e")"
      if [ -d "$e" ] && [ -d "$top/$name" ] && [ ! -L "$top/$name" ]; then link_private "$name/"; continue; fi
      [ -e "$top/$name" ] && [ ! -L "$top/$name" ] && continue   # arquivo do repo público: nunca sobrescreve
      ln -sfn "$e" "$top/$name"
      grep -qxF "/$name" "$top/.git/info/exclude" 2>/dev/null || echo "/$name" >> "$top/.git/info/exclude"
    done
  }
  link_private ""
fi
# hub-sync (pull/push/status entre máquinas): executável de verdade no PATH, não alias; o script mora na raiz do regolith (scripts/)
ln -sfn "$(cd "$PWD/.." && pwd)/scripts/hub-sync" "$HOME/.local/bin/hub-sync"
# scripts do painel lateral (o tmux.conf chama o hub-mini)
install -m755 "$PWD/../crater/scripts/hub-open" "$PWD/../crater/scripts/hub-mini" "$HOME/.local/bin/"
"$THEME_BIN" set "$(cat "$WINHOME/.theme_state" 2>/dev/null || echo cyberpunk)"
echo "Utilitários do tema: sudo pacman -S --needed fzf eza bat git-delta   (depois: theme set <tema> para ativar as cores)"

echo "tmux: abra o tmux e aperte prefixo + I (ou rode ~/.tmux/plugins/tpm/bin/install_plugins dentro do tmux)"
echo "Pacotes: veja packages/ (ex.: sudo pacman -S --needed - < packages/pacman-explicit.txt)"
[ -n "$PRIVATE" ] && [ -x "$PRIVATE/restore.local.sh" ] && "$PRIVATE/restore.local.sh"
echo "Pronto. Abra um novo terminal. Backup dos arquivos antigos em ~/.orbit-backup-$stamp"
