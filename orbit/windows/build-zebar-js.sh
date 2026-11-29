#!/usr/bin/env bash
# Gera o zebar-3.3.1.js (cópia local do JS do Zebar) em %USERPROFILE%/.glzr/zebar/regolith/.
# Sem isso o sidebar.html/popup.html importariam o JS do esm.sh a cada abertura (barra em branco se a rede estiver lenta).
# Não versionamos o bundle (código de terceiros, ~160 KB): rode este script ao instalar ou ao trocar a versão do Zebar.
# Usa o registro público do npm de propósito (o npm padrão desta máquina aponta para um registro privado).
set -euo pipefail
VERSION="${1:-3.3.1}"
. "$(dirname "$(readlink -f "$0")")/../../scripts/platform.sh"
DEST="${ZEBAR_DEST:-$WINHOME/.glzr/zebar/regolith}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
cd "$TMP"
npm init -y >/dev/null
npm i "zebar@$VERSION" esbuild --userconfig /dev/null --registry=https://registry.npmjs.org/ >/dev/null
./node_modules/.bin/esbuild node_modules/zebar/dist/index.js --bundle --format=esm --target=es2022 --minify --outfile="$DEST/zebar-$VERSION.js"
echo "ok: $DEST/zebar-$VERSION.js"
