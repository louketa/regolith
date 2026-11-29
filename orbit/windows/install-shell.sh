#!/usr/bin/env bash
# Instala o shell do Windows (Zebar + vigia) a partir do WSL: zebar/ -> %USERPROFILE%/.glzr/zebar/regolith/
# e shell/ -> %USERPROFILE%/.config/regolith/. Os caminhos absolutos do zpack.json e dos .html vêm com
# USUARIO no lugar do usuário do Windows; aqui ele é trocado pelo de verdade.
# Faz backup do que sobrescreve. O login chama o vigia pela chave RegolithShell em HKCU\...\Run (não é criada aqui).
set -euo pipefail
here="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
. "$here/../../scripts/platform.sh"
[ "$PLATFORM" = wsl ] || { echo "só no WSL" >&2; exit 1; }
user=$(basename "$WINHOME")
zdest="$WINHOME/.glzr/zebar/regolith"
sdest="$WINHOME/.config/regolith"
stamp=$(date +%Y%m%d-%H%M%S)
for d in "$zdest" "$sdest"; do
  [ -d "$d" ] && cp -a "$d" "$d.bak-$stamp"
  mkdir -p "$d"
done
cp -a "$here/zebar/." "$zdest/"
cp -a "$here/shell/." "$sdest/"
for f in "$zdest"/*.html "$zdest"/zpack.json; do
  sed -i "s/USUARIO/$user/g" "$f"
done
echo "zebar em $zdest e vigia em $sdest (backup: *.bak-$stamp)"
[ -e "$zdest/zebar-3.3.1.js" ] || echo "falta o zebar-3.3.1.js: rode $here/build-zebar-js.sh"
