#!/usr/bin/env bash
# Repositório de configurações (`regolith-config`, privado, ao lado deste com o nome trocado no remoto): é dele que o
# regolith lê e onde grava sistemas, abas, grupos, atalhos... O hub-sync sincroniza; nada passa pelo backup.sh.
#   comum/              o que as máquinas dividem (~/.config/regolith/configuracoes aponta para cá)
#   maquinas/<nome>/    o que é só desta máquina, hoje o settings.toml (~/.config/regolith/maquina aponta para cá)
# Primeira vez numa máquina: clona e traz para dentro dele o que estava em configuracoes/ e em ~/.config/regolith. Se o
# repo já tem um arquivo diferente, o do repo vale e o local fica guardado em ~/.config/regolith/conflitos-config/;
# com --local-vence é o contrário (o daqui sobe e o do repo fica guardado).
# Sem o repo (sem rede, sem acesso) cai no configuracoes.sh de antes. Não apaga nada; pode rodar quantas vezes quiser.
set -euo pipefail
root=$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)
. "$root/scripts/config-path.sh"
base="$HOME/.config/regolith"
host=$(uname -n)
SHARED=(grupos.toml modos.toml wtf.toml smith.toml daily.toml ssh.toml services.toml qa.conf megabrain.toml
  prospeccao.toml tabs projects)
MACHINE=(settings.toml)
local_wins=0
[ "${1:-}" = --local-vence ] && local_wins=1

if [ ! -d "$CONFIG_REPO/.git" ]; then
  url=$(git -C "$root" remote get-url origin 2>/dev/null | sed -E 's#/regolith(\.git)?$#/regolith-config.git#')
  if [ -z "$url" ] || ! GIT_TERMINAL_PROMPT=0 git clone -q "$url" "$CONFIG_REPO" 2>/dev/null; then
    echo "config: sem o repositório de configurações ($url); seguindo com configuracoes/ do clone"
    exec "$root/scripts/configuracoes.sh"
  fi
  echo "config: clonado em $CONFIG_REPO"
fi
mkdir -p "$CONFIG_REPO/comum" "$CONFIG_REPO/maquinas/$host" "$base"
# repositório recém-criado: branch main e os dois arquivos da raiz
git -C "$CONFIG_REPO" rev-parse -q --verify HEAD >/dev/null || git -C "$CONFIG_REPO" symbolic-ref HEAD refs/heads/main
[ -f "$CONFIG_REPO/.gitignore" ] || printf '%s\n' '*.bak*' '*.log' '*.pid' '*.token' '*.env' 'bots*.toml' >"$CONFIG_REPO/.gitignore"
[ -f "$CONFIG_REPO/README.md" ] || cat >"$CONFIG_REPO/README.md" <<'MD'
# regolith-config

Configurações do regolith (sistemas, abas, grupos, atalhos...). O regolith lê e grava direto aqui; o `hub-sync`
(e o `hub-sync auto` ao abrir o terminal) sincroniza entre as máquinas.

- `comum/`: o que todas as máquinas dividem (`~/.config/regolith/configuracoes` aponta para cá).
- `maquinas/<nome>/`: o que é de uma máquina só, como o `settings.toml` (`~/.config/regolith/maquina`). Um arquivo de
  `comum/` posto aqui vale só nesta máquina.

Tokens (`bots*.toml`, `*.token`) nunca entram. Montado pelo `scripts/config-repo.sh` do regolith.
MD

# de onde vem hoje cada nome (seguindo links), antes de religar
current() {
  local p
  for p in "$base/configuracoes/$1" "$base/$1"; do
    if [ -e "$p" ]; then readlink -f "$p"; return; fi
  done
}
stamp=$(date +%Y%m%d-%H%M%S)
adopt() { # nome destino
  local name=$1 dest=$2 src
  src=$(current "$name") || true
  [ -n "$src" ] || return 0
  [ "$src" = "$(readlink -f "$dest" 2>/dev/null)" ] && return 0
  case "$src" in "$CONFIG_REPO"/*) return 0 ;; esac
  if [ ! -e "$dest" ]; then
    if [ -d "$src" ]; then mkdir -p "$dest" && cp -aL "$src/." "$dest/"; else cp -aL "$src" "$dest"; fi
    echo "config: $name trazido para o repositório"
  elif ! diff -rq "$src" "$dest" >/dev/null 2>&1; then
    local keep="$base/conflitos-config/$stamp/$name"
    mkdir -p "$(dirname "$keep")"
    if [ "$local_wins" = 1 ]; then
      cp -a "$dest" "$keep" && rm -rf "$dest"
      if [ -d "$src" ]; then mkdir -p "$dest" && cp -aL "$src/." "$dest/"; else cp -aL "$src" "$dest"; fi
      echo "config: $name daqui foi para o repositório; o que estava nele ficou em $keep"
    else
      cp -aL "$src" "$keep"
      echo "config: AVISO: $name daqui é diferente do repositório; vale o do repositório, o daqui ficou em $keep"
    fi
  fi
}
for n in "${SHARED[@]}"; do adopt "$n" "$CONFIG_REPO/comum/$n"; done
for n in "${MACHINE[@]}"; do adopt "$n" "$CONFIG_REPO/maquinas/$host/$n"; done

# links: as duas pastas e, na base, um link por nome (scripts como o hub-mini leem ~/.config/regolith/settings.toml)
relink() { # link alvo
  local link=$1 target=$2
  [ "$(readlink "$link" 2>/dev/null)" = "$target" ] && return 0
  if [ -e "$link" ] && [ ! -L "$link" ]; then
    mkdir -p "$base/antes-do-config-repo/$stamp"
    mv "$link" "$base/antes-do-config-repo/$stamp/"
  fi
  ln -sfn "$target" "$link"
}
relink "$base/configuracoes" "$CONFIG_REPO/comum"
relink "$base/maquina" "$CONFIG_REPO/maquinas/$host"
for n in "${SHARED[@]}"; do [ -e "$CONFIG_REPO/comum/$n" ] && relink "$base/$n" "$CONFIG_REPO/comum/$n"; done
for n in "${MACHINE[@]}"; do [ -e "$CONFIG_REPO/maquinas/$host/$n" ] && relink "$base/$n" "$CONFIG_REPO/maquinas/$host/$n"; done
echo "config: $CONFIG_REPO (máquina: $host)"
