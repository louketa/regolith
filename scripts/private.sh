# Pasta privada (opcional): configs, projetos, perfis do Claude e chaves que não entram no repo público.
# Uso: `. scripts/platform.sh; . scripts/private.sh` -> PRIVATE (vazio = sem pasta; tudo roda com os padrões públicos).
# REGOLITH_PRIVATE manda; senão procura `regolith-private` na Área de Trabalho e em ~/regolith-private.
#
# Formato (todos opcionais):
#   home/      vai por cima de orbit/home no $HOME (mesmas regras de backup do restore)
#   paths.txt  caminhos do $HOME (um por linha) que o backup.sh traz de volta para home/
#   claude/    perfis do Claude Code (CLAUDE.md, settings, agents, output-styles, scripts, themes)
#   projects/  projetos da aba Sistemas (~/.config/regolith/projects aponta para cá)
#   repo/      arquivos que aparecem dentro do clone por link (ficam no .git/info/exclude)
#   chaves/    tokens; vão para ~/.config/regolith com permissão 600 (nunca entram no git: .gitignore)
#   restore.local.sh  roda no fim do restore.sh
find_private() {
  local c d
  if [ -n "${REGOLITH_PRIVATE:-}" ]; then echo "$REGOLITH_PRIVATE"; return; fi
  d=$(xdg-user-dir DESKTOP 2>/dev/null || true)
  for c in "${WINHOME:-$HOME}/Desktop" "$d" "$HOME/Desktop" "$HOME/Área de Trabalho" "$HOME"; do
    [ -n "$c" ] && [ -d "$c/regolith-private" ] && { echo "$c/regolith-private"; return; }
  done
}
PRIVATE=$(find_private)
