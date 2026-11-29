# Gato ASCII rosa animado. É mostrado num popup do tmux ao anexar (veja o hook no tmux.conf).
# Qualquer tecla pula a animação. Para desligar: export NEKO_OFF=1

neko() {
  [[ -t 1 && -z $NEKO_OFF ]] || return 0

  # cores do tema ativo (gerado por `theme`)
  local NEKO_ENABLED=1 NEKO_BODY='255;110;199' NEKO_CAPTION='5;242;255' NEKO_DIM='107;95;168' NEKO_BG='8;11;16'
  [[ -r ~/.config/theme/build/current/neko.zsh ]] && source ~/.config/theme/build/current/neko.zsh
  (( NEKO_ENABLED )) || return 0

  local pink=$'\e[38;2;'${NEKO_BODY}'m' cyan=$'\e[38;2;'${NEKO_CAPTION}'m' dim=$'\e[38;2;'${NEKO_DIM}'m' off=$'\e[0m'

  # cada frame tem 6 linhas: olhos abertos/fechados + cauda balançando
  local -a f
  f[1]=$'    /\\_/\\\n   ( o.o )\n    > ^ <\n   /|   |\\\n  (_|   |_)  ~\n       \\___/'
  f[2]=$'    /\\_/\\\n   ( o.o )\n    > ^ <\n   /|   |\\\n  (_|   |_) ~\n       \\___/'
  f[3]=$'    /\\_/\\\n   ( -.- )\n    > ^ <\n   /|   |\\\n  (_|   |_)   ~\n       \\___/'
  f[4]=$'    /\\_/\\\n   ( ^.^ )  meow~\n    > ^ <\n   /|   |\\\n  (_|   |_) ~\n       \\___/'

  local order=(1 3 1 4 4) i k line drawn=0 skipped=0
  for i in $order; do
    (( drawn )) && printf '\e[6A'
    for line in "${(@f)f[$i]}"; do printf '\e[2K\r%s%s%s\n' $pink "$line" $off; done
    drawn=1
    read -rs -k1 -t 0.07 k && { skipped=1; break }
  done
  printf '\e[2K\r%s  ◢ neko@wsl%s %s// system online ◣%s\n' $cyan $off $dim $off
  (( skipped )) && return 0
  # fade-out só quando pedido (NEKO_FADE=1, o popup do tmux): ele mistura com um fundo sólido; num terminal com
  # degradê/imagem o último passo deixaria um gato cinza fantasma, então inline o gato fica com as cores do tema
  [[ -n $NEKO_FADE ]] || return 0

  # fade-out: mistura as cores com o fundo do popup (#080b10) em 6 passos
  sleep 0.2
  local -i steps=6 step r g b cr cg cb dr dg db
  local -a _b=(${(s:;:)NEKO_BODY}) _c=(${(s:;:)NEKO_CAPTION}) _d=(${(s:;:)NEKO_DIM}) _g=(${(s:;:)NEKO_BG})
  local pr=$_b[1] pg=$_b[2] pb=$_b[3] cyr=$_c[1] cyg=$_c[2] cyb=$_c[3] dmr=$_d[1] dmg=$_d[2] dmb=$_d[3] bgr=$_g[1] bgg=$_g[2] bgb=$_g[3]
  for (( step = 1; step <= steps; step++ )); do
    printf '\e[7A'
    r=$(( pr + (bgr - pr) * step / steps ));   g=$(( pg + (bgg - pg) * step / steps ));   b=$(( pb + (bgb - pb) * step / steps ))
    cr=$(( cyr + (bgr - cyr) * step / steps )); cg=$(( cyg + (bgg - cyg) * step / steps )); cb=$(( cyb + (bgb - cyb) * step / steps ))
    dr=$(( dmr + (bgr - dmr) * step / steps )); dg=$(( dmg + (bgg - dmg) * step / steps )); db=$(( dmb + (bgb - dmb) * step / steps ))
    for line in "${(@f)f[4]}"; do printf '\e[2K\r\e[38;2;%d;%d;%dm%s\e[0m\n' $r $g $b "$line"; done
    printf '\e[2K\r\e[38;2;%d;%d;%dm  ◢ neko@wsl\e[0m \e[38;2;%d;%d;%dm// system online ◣\e[0m\n' $cr $cg $cb $dr $dg $db
    sleep 0.04
  done
}
