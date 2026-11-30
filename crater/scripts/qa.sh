#!/usr/bin/env bash
# Backend of the QA tab (a user tab, see configuracoes/exemplos/tabs/qa.toml): runs the checks listed in
# qa.conf in the background and prints their state as TSV. Runs take longer than the tab timeout, so
# `run` only starts them.
#   qa.sh status          check, state, when, seconds, detail
#   qa.sh run [name]      all checks, or only one
#   qa.sh log <name>      the saved output of the last run of one check
# qa.conf (QA_CONF), one check per line: name|directory|command
set -u
CONF="${QA_CONF:-$HOME/.config/regolith/configuracoes/qa.conf}"
STATE="${XDG_STATE_HOME:-$HOME/.local/state}/regolith/qa"
export PATH="$HOME/.cargo/bin:$PATH"
mkdir -p "$STATE"

checks() { [ -f "$CONF" ] && grep -vE '^[[:space:]]*(#|$)' "$CONF"; }
slug() { printf '%s' "$1" | tr -c 'A-Za-z0-9' '_'; }
busy() { ! flock -n "$STATE/lock" true; }

status() {
  [ -f "$CONF" ] || { printf 'sem checagens\tcrie %s\t\t\t\n' "$CONF"; return; }
  checks | while IFS='|' read -r name _ _; do
    id=$(slug "$name"); state="nunca rodou" at=0 secs="" detail=""
    [ -f "$STATE/$id.status" ] && IFS=$'\t' read -r state at secs detail <"$STATE/$id.status"
    case "$state" in rodando | "na fila") busy || state="interrompido" ;; esac
    when=""; [ "$at" -gt 0 ] && when=$(date -d "@$at" '+%d/%m %H:%M')
    printf '%s\t%s\t%s\t%s\t%s\n' "$name" "$state" "$when" "${secs:+${secs}s}" "$detail"
  done
}

worker() {
  exec 9>"$STATE/lock"; flock -n 9 || exit 0
  list=$(checks | awk -F'|' -v only="$1" 'only == "" || $1 == only')
  while IFS='|' read -r name _ _; do printf 'na fila\t0\t\t\n' >"$STATE/$(slug "$name").status"; done <<<"$list"
  while IFS='|' read -r name dir cmd <&3; do
    id=$(slug "$name"); log="$STATE/$id.log"; start=$(date +%s)
    printf 'rodando\t%s\t\t\n' "$start" >"$STATE/$id.status"
    dir="${dir/#\~/$HOME}"
    if (cd "$dir" && bash -c "$cmd") >"$log" 2>&1 </dev/null 9>&-; then
      state=ok detail=""
    else
      state=FALHOU
      detail=$({ grep -m1 -E '^(FAIL|ERRO|error)|panicked|FAILED' "$log" || tail -n1 "$log"; } | tr '\t' ' ' | cut -c1-90)
      detail="${detail:-sem saída} ($log)"
    fi
    end=$(date +%s)
    printf '%s\t%s\t%s\t%s\n' "$state" "$end" "$((end - start))" "$detail" >"$STATE/$id.status"
  done 3<<<"$list"
}

case "${1:-status}" in
  status) status ;;
  run)
    checks >/dev/null || { echo "sem checagens em $CONF" >&2; exit 1; }
    busy && { echo "já está rodando" >&2; exit 1; }
    # detached and with no inherited pipes, so the tab gets its answer right away
    setsid -f "$(readlink -f "$0")" worker "${2:-}" >/dev/null 2>&1 </dev/null
    echo "rodando em segundo plano"
    ;;
  worker) worker "${2:-}" ;;
  log) tail -n 400 "$STATE/$(slug "${2:-}").log" 2>/dev/null || echo "ainda sem saída: rode a checagem" ;;
  *) echo "uso: qa.sh status | run [nome] | log <nome>" >&2; exit 2 ;;
esac
