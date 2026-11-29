#!/usr/bin/env bash
# Golden test: the Rust `theme` must produce exactly what the Python one does.
#
# Two throwaway worlds (fake HOME + fake WINHOME, no reload, no tmux) get the same palettes/templates;
# one runs the Python engine, the other the Rust binary. Same commands, then `diff -r` of everything.
# The real environment is never touched.
#
#   scripts/theme-golden.sh                 # all palettes
#   scripts/theme-golden.sh dracula nord    # only these
#   THEME_SRC=<dir>  RUST_THEME=<bin>       # override the Python source / Rust binary
set -uo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SRC="${THEME_SRC:-$HOME/repo/regolith/orbit/home/.config/theme}"
NVIM_COLORS="${NVIM_COLORS:-$HOME/repo/regolith/orbit/home/.config/nvim/colors/theme.lua}"
RUST="${RUST_THEME:-$REPO/target/release/theme}"
[ -x "$RUST" ] || RUST="$REPO/target/debug/theme"
[ -x "$RUST" ] || { echo "compile primeiro: cargo build --release -p theme-engine" >&2; exit 2; }
[ -x "$SRC/bin/theme" ] || { echo "motor Python não encontrado em $SRC" >&2; exit 2; }

W="$(mktemp -d /tmp/theme-golden.XXXXXX)"
trap '[ -n "${KEEP:-}" ] || rm -rf "$W"' EXIT
fail=0

make_world() { # name
  local h="$W/$1"
  mkdir -p "$h/.config/theme" "$h/.config/btop" "$h/.config/htop" "$h/.config/pgcli" "$h/.config/nvim/colors" "$h/.claude" "$W/$1-win"
  cp -a "$SRC/." "$h/.config/theme/"; rm -rf "$h/.config/theme/build" "$h/.config/theme/bin/__pycache__"
  cp "$NVIM_COLORS" "$h/.config/nvim/colors/theme.lua" 2>/dev/null || true
  printf 'color_theme = "Default"\ntruecolor = False\nother = 1\n' >"$h/.config/btop/btop.conf"
  printf 'fields=0 1\ncolor_scheme=0\nhide=1\n' >"$h/.config/htop/htoprc"
  printf '[main]\nsyntax_style = default\nx = 2\n' >"$h/.config/pgcli/config"
  printf '[user]\n\tname = Golden\n' >"$h/.gitconfig"
  printf '{\n  "model": "x",\n  "theme": "dark",\n  "other": true\n}\n' >"$h/.claude/settings.json"
}
make_world py; make_world rs

# env shared by both runs; the engine is addressed by absolute path inside each world
run() { # world cmd...
  local w="$1"; shift
  local bin
  if [ "$w" = py ]; then bin="$W/py/.config/theme/bin/theme"; else bin="$RUST"; fi
  HOME="$W/$w" WINHOME="$W/$w-win" THEME_NO_RELOAD=1 THEME_TMUX_SOCKET="$W/no-such-socket" "$bin" "$@" 2>&1
}

compare_trees() { # label
  # .active holds a timestamp; .cache is bat's; bin/ differs by design; settings backups are compared too
  local out
  out="$(diff -r -x .active -x .cache -x __pycache__ -x bin -x shells "$W/py" "$W/rs" \
        | sed "s|$W/py|PY|g; s|$W/rs|RS|g")"
  if [ -n "$out" ]; then
    echo "FALHA [$1]"; echo "$out" | head -${DIFF_LINES:-25}; fail=1
  fi
}

compare_out() { # label cmd...
  local label="$1"; shift
  local a b
  a="$(run py "$@" | sed "s|$W/py|WORLD|g")"; b="$(run rs "$@" | sed "s|$W/rs|WORLD|g")"
  if [ "$a" != "$b" ]; then echo "FALHA [$label] saída difere:"; diff <(echo "$a") <(echo "$b") | head -10; fail=1; fi
}

names=("$@")
[ ${#names[@]} -gt 0 ] || mapfile -t names < <(ls "$SRC/palettes" | sed 's/\.toml$//')

echo "== build (${#names[@]} paletas)"
for n in "${names[@]}"; do
  run py build "$n" >/dev/null; run rs build "$n" >/dev/null
  compare_trees "build $n"
done

echo "== set / toggle / next / prev / preview / sync / export"
for n in "${names[@]}"; do
  compare_out "set $n" set "$n"
  sleep 1.3   # the Claude theme is applied ~0.9 s later, in the background
  compare_trees "set $n"
done
for cmd in toggle toggle next next prev preview:dracula; do
  if [[ "$cmd" == preview:* ]]; then c=(preview "${cmd#preview:}"); else c=("$cmd"); fi
  compare_out "${c[*]}" "${c[@]}"; sleep 1.3; compare_trees "${c[*]}"
done
compare_out sync sync; compare_trees sync
compare_out list list; compare_out current current
for n in "${names[@]}"; do
  [ "$n" = classic ] && continue
  run py export nvim "$n" "$W/py/exp/$n.nvim" >/dev/null; run rs export nvim "$n" "$W/rs/exp/$n.nvim" >/dev/null
done
compare_trees export
compare_out repair repair

if [ "$fail" = 0 ]; then echo "OK: Rust == Python em todos os casos"; else echo "DIFERENÇAS ENCONTRADAS"; fi
exit "$fail"
