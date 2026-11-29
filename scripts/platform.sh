# Detecta onde o sync está rodando. Usado por backup.sh (e pode ser por restore.sh/hub-sync): `. scripts/platform.sh`
#   PLATFORM=wsl     WezTerm roda no Windows; o WSL é a fonte da verdade de windows/ (WezTerm + planos de fundo)
#   PLATFORM=native  Linux com desktop próprio (Arch + niri/openbox); só empurra o que é dele
# HUB_FORCE_NATIVE=1 força nativo (testes). WINHOME: home do Windows no WSL, o próprio $HOME no nativo.
IS_WSL=0
if [ -z "${HUB_FORCE_NATIVE:-}" ] && { [ -n "${WSL_DISTRO_NAME:-}" ] || grep -qi microsoft /proc/sys/kernel/osrelease 2>/dev/null; }; then IS_WSL=1; fi
if [ "$IS_WSL" = 1 ]; then PLATFORM=wsl; else PLATFORM=native; fi
# Perfil do Windows: mesmo nome do usuário Linux, senão o único perfil real, senão pergunta ao Windows (mesma regra do `theme`)
win_profile() {
  [ -d "/mnt/c/Users/${USER:-}" ] && { echo "/mnt/c/Users/$USER"; return; }
  local p=() d
  for d in /mnt/c/Users/*/; do
    case "$(basename "$d")" in Public|Default|"Default User"|"All Users") ;; *) p+=("${d%/}") ;; esac
  done
  [ "${#p[@]}" = 1 ] && { echo "${p[0]}"; return; }
  d=$(cd /mnt/c && cmd.exe /c 'echo %USERPROFILE%' 2>/dev/null | tr -d '\r')
  [ -n "$d" ] && wslpath "$d" 2>/dev/null || echo "$HOME"
}
if [ -z "${WINHOME:-}" ]; then
  if [ "$IS_WSL" = 1 ]; then WINHOME=$(win_profile); else WINHOME=$HOME; fi
fi
