#!/usr/bin/env bash
# Playground de voz: fale e veja o texto reagir. --texto para testar digitando.
exec node "$(dirname "$(readlink -f "$0")")/treino.mjs" "$@"
