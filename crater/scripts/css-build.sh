#!/usr/bin/env bash
# Gera gui/ui/css/app.css a partir de gui/styles/ (Tailwind). O gerado é versionado: quem só compila não precisa de node.
#   css-build.sh          compila uma vez
#   css-build.sh --watch  recompila a cada mudança (a janela lê o css direto de gui/ui: é só reabrir)
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/../gui"
if ! command -v npm >/dev/null; then
  export PATH="$(ls -d "$HOME"/.nvm/versions/node/v*/bin | sort -V | tail -1):$PATH"
fi
# pacotes públicos: ignora login/registro particular do npm desta máquina
[ -x node_modules/.bin/tailwindcss ] || npm ci --userconfig=/dev/null --registry=https://registry.npmjs.org/
npm run -s css -- "$@"
