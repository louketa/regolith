# Gato ASCII animado o tempo todo, no canto superior direito do terminal.
#
# Como funciona: um processo em background redesenha o gato ~7x por segundo na posição absoluta do canto
# (salva/restaura o cursor, então não atrapalha o que você digita). Ciclo de ~18s: acorda, fica de bobeira
# (pisca, mexe orelha/bigode/rabo), boceja, fica feliz, mia, cochila e dorme (zZz).
#
# Estilos: `real` (padrão, maior e mais detalhado), `cute` (o pequenininho) e `gif` (um GIF convertido em
# braille/ASCII). `neko real` / `neko cute` / `neko gif arquivo.gif [opções]` / `neko gif nome` / `neko gifs`.
# O estilo escolhido fica salvo em ~/.local/state/regolith/neko-style (por máquina, fora do espelho do orbit) e vale
# nas próximas abas (NEKO_STYLE sobrepõe). Os GIFs convertidos ficam em ~/.config/cyber/gifs/ (esses sobem no sync).
# Opções de conversão (largura, fps, --invert, --mode ascii...): `neko gif --help`.
#
# Regras de convivência:
#   - só anima enquanto você está no prompt; ao rodar um comando o gato some (vim, claude, logs etc. ficam limpos)
#   - só aparece se a tela ainda não rolou (cursor longe do fim) e se o terminal for largo o bastante
#   - controle: `neko off` / `neko on` / `neko` (alterna). Desligar de vez: export NEKO_OFF=1
#   - tema: usa as cores do tema ativo (~/.config/theme/build/current/neko.zsh)

[[ -o interactive && -t 1 && -z $NEKO_OFF && -z $CLAUDECODE && $TERM != dumb ]] || return 0

zmodload zsh/zselect 2>/dev/null || return 0
autoload -Uz add-zsh-hook

typeset -g  _NEKO_PID=0 _NEKO_ON=1 _NEKO_CFG=~/.config/cyber _NEKO_STYLE=${NEKO_STYLE:-}
typeset -g  _NEKO_STATE=${XDG_STATE_HOME:-~/.local/state}/regolith/neko-style
[[ -n $_NEKO_STYLE ]] || { [[ -r $_NEKO_STATE ]] && _NEKO_STYLE=$(<$_NEKO_STATE); }
[[ -n $_NEKO_STYLE ]] || _NEKO_STYLE=real
typeset -gi _NEKO_DW=0 _NEKO_DH=0 _NEKO_MINCOLS=100 _NEKO_MINROWS=16

# ---------------------------------------------------------------- poses (cada uma preenche o array _nf, uma string por linha)

# gato "real": sentado de frente, 7 linhas x 28 colunas
_neko_pose_real() {   # tick corpo balão rabo
  local -i tick=$1 ph=$(( $1 % 120 )) tp
  local body=$2 cap=$3 dim=$4
  local el=o er=o wl='==' wr='==' earl='/\' earr='/\' m='    v    ' b2='' b3=''
  local -i inh=0 step
  local -a seq=( 1 2 3 4 3 2 )
  local -a t4=( ''  ''    ''     '   ,' )
  local -a t5=( ''  ''    '   ,' '  /'  )
  local -a t6=( ''  '  ,' '  /'  '  |'  )
  local -a t7=( '~~~' "~~'" "~~'" "~~'" )

  (( tick % 37 < 2 )) && earr='/|'                                   # orelha direita tremendo
  (( tick % 53 > 50 )) && earl='|\'                                  # e, mais raramente, a esquerda
  (( tick % 23 < 2 )) && wr='=-'                                     # bigode mexendo
  if (( ph < 3 )); then                                              # acorda assustado
    el=O; er=O
  elif (( ph < 48 )); then                                           # acordado: pisca de vez em quando
    (( ph % 29 == 10 )) && { el=-; er=- }
  elif (( ph < 60 )); then                                           # boceja
    el=-; er=-; m='   (O)   '
  elif (( ph < 72 )); then                                           # feliz
    el='^'; er='^'; m='   \_/   '
    (( ph % 4 < 2 )) && b2='♥' || b2='♥ ♥'
  elif (( ph < 84 )); then                                           # mia
    m='    o    '; b2='meow~'
  elif (( ph < 100 )); then                                          # sonolento
    el=-; er=-
  else                                                               # dormindo
    el=_; er=_
    case $(( (ph / 3) % 4 )) in 0) b3='z';; 1) b3='zZ';; 2) b2='z'; b3='zZz';; esac
  fi
  # respiração (mais lenta dormindo) e rabo (rápido acordado, devagar dormindo)
  if   (( ph >= 100 )); then inh=$(( (tick / 8) % 2 )); step=$(( tick / 6 ))
  elif (( ph >= 84 ));  then inh=$(( (tick / 6) % 2 )); step=$(( tick / 4 ))
  else                       inh=$(( (tick / 5) % 2 )); step=$(( tick / 2 )); fi
  tp=$seq[$(( step % 6 + 1 ))]

  local blank=${(r:10:)} chest='   (           )'
  (( inh )) && chest='  (             )'
  _nf=(
    "${body}${(r:18:)${:-     ${earl}_____${earr}}}${blank}"
    "${body}    /  ${cap}${el}${body}   ${cap}${er}${body}  \\${(r:3:)}${cap}${(r:10:)b2}"
    "${body}${(r:18:)${:-   ( ${wl}  ^  ${wr} )}}${cap}${(r:10:)b3}"
    "${body}${(r:18:)${:-    )${m}(}}${dim}${(r:10:)t4[tp]}"
    "${body}${(r:18:)chest}${dim}${(r:10:)t5[tp]}"
    "${body}${(r:18:)${:-  ( (  )   (  ) )}}${dim}${(r:10:)t6[tp]}"
    "${body}${(r:18:)${:- (__(__)___(__)__)}}${dim}${(r:10:)t7[tp]}"
  )
}

# gato "cute": o pequenininho, 5 linhas x 19 colunas
_neko_pose_cute() {   # tick corpo balão rabo
  local -i tick=$1 ph=$(( $1 % 120 )) tp
  local body=$2 cap=$3 dim=$4
  local ear='/\_/\' eyes='o.o' mouth='^' b1='' b2=''
  local -a tail4=( '' ''   ','  ')' ','  ''   )
  local -a tail5=( '~' '~~' '~'  ''  '~'  '~~' )
  local -a zb1=( ''  ''   'z'   ''  )
  local -a zb2=( 'z' 'zZ' 'zZz' ''  )
  (( tick % 37 < 2 )) && ear='/\_/|'
  if (( ph < 3 )); then eyes='O.O'
  elif (( ph < 60 )); then (( ph % 29 == 10 )) && eyes='-.-'
  elif (( ph < 72 )); then eyes='^.^'; mouth='w'; (( ph % 4 < 2 )) && b2='♥' || b2='♥ ♥'
  elif (( ph < 84 )); then mouth='o'; b2='meow~'
  elif (( ph < 100 )); then eyes='-.-'; (( ph > 92 )) && eyes='u.u'
  else eyes='u.u'; b1=$zb1[$(( (ph / 3) % 4 + 1 ))]; b2=$zb2[$(( (ph / 3) % 4 + 1 ))]
  fi
  if   (( ph >= 100 )); then tp=$(( (tick / 6) % 6 + 1 ))
  elif (( ph >= 84 ));  then tp=$(( (tick / 4) % 6 + 1 ))
  else                       tp=$(( (tick / 2) % 6 + 1 )); fi
  _nf=(
    "${body}${(r:10:)${:-   ${ear}}}${cap}${(r:9:)b1}"
    "${body}${(r:10:)${:-  ( ${eyes} )}}${cap}${(r:9:)b2}"
    "${body}${(r:19:)${:-   > ${mouth} <}}"
    "${body}${(r:10:)${:-  /|   |\\}}${dim}${(r:9:)tail4[tp]}"
    "${body}${(r:10:)${:- (_|   |_)}}${dim}${(r:9:)tail5[tp]}"
  )
}

# apaga a área do gato: colunas a partir de $1, largura $2, altura $3
_neko_blank() {
  local -i c=$1 w=$2 h=$3 i
  (( c >= 1 )) || return 0
  printf '\e7'
  for (( i = 1; i <= h; i++ )); do printf '\e[%d;%dH%*s' $i $c $w ''; done
  printf '\e8'
}

# ---------------------------------------------------------------- loop de animação (roda em background)
# args: pid-do-shell colunas linhas estilo cor-corpo cor-balão cor-rabo [arquivo.neko]
_neko_loop() {
  local parent=$1 cols=$2 rows=$3 style=$4 body=$5 cap=$6 dim=$7 gfile=$8
  local e=$'\e' off=$'\e[0m' out data
  local -i tick=0 fd c i W H delay=14 N=0
  local -a _nf _s gf
  case $style in
    cute) W=19 H=5 ;;
    gif)  data=$(<$gfile) || exit 0                      # 1ª linha: "W H centisegundos"; quadros separados por form-feed
          _s=( ${=data%%$'\n'*} ); W=$_s[1] H=$_s[2] delay=$(( _s[3] < 8 ? 8 : _s[3] ))
          gf=( "${(@ps:\f:)${data#*$'\n'}}" ); N=$#gf; (( N )) || exit 0 ;;
    *)    W=28 H=7 ;;
  esac

  exec {fd}>/dev/tty 2>/dev/null || exit 0
  trap '' INT QUIT TSTP
  trap 'exit 0' TERM HUP
  # redimensionou: apaga o gato da posição antiga e relê o tamanho
  trap '_neko_blank $(( cols - W + 1 )) $W $H >&$fd
        _s=( ${(z)$(stty size </dev/tty 2>/dev/null)} ); (( $#_s == 2 )) && { rows=$_s[1]; cols=$_s[2] }' USR1

  while kill -0 $parent 2>/dev/null; do
    if (( cols >= _NEKO_MINCOLS && rows >= _NEKO_MINROWS )); then
      if [[ $style == gif ]]; then _nf=( ${body}${^${(f)gf[tick % N + 1]}} )
      else _neko_pose_$style $tick $body $cap $dim; fi
      c=$(( cols - W + 1 ))
      out="${e}[?2026h${e}7"
      for (( i = 1; i <= H; i++ )); do out+="${e}[${i};${c}H${_nf[i]}"; done
      out+="${off}${e}8${e}[?2026l"
      print -rn -u $fd -- $out
    fi
    (( tick++ ))
    zselect -t $delay
  done
}

# ---------------------------------------------------------------- controle (shell principal)
_neko_stop() {                       # $1 = erase: também apaga o gato da tela
  (( _NEKO_PID > 0 )) || return 0
  local -i pid=$_NEKO_PID
  _NEKO_PID=0
  kill $pid 2>/dev/null
  if [[ $1 == erase ]]; then
    zselect -t 3                     # deixa o processo morrer antes de apagar (evita um último quadro tardio)
    _neko_blank $(( COLUMNS - _NEKO_DW + 1 )) $_NEKO_DW $_NEKO_DH
  fi
}

_neko_start() {
  setopt local_options no_notify no_monitor
  local NEKO_BODY='187;154;247' NEKO_CAPTION='125;207;255' NEKO_DIM='86;95;137' NEKO_ENABLED=1
  [[ -r ~/.config/theme/build/current/neko.zsh ]] && source ~/.config/theme/build/current/neko.zsh
  (( NEKO_ENABLED )) || return 0
  local style=$_NEKO_STYLE gfile= hdr
  if [[ $style == gif:* ]]; then
    gfile=$_NEKO_CFG/gifs/${style#gif:}.neko
    if [[ -r $gfile ]]; then style=gif; else style=real; gfile=; fi
  fi
  [[ $style == (real|cute|gif) ]] || style=real
  case $style in
    cute) _NEKO_DW=19 _NEKO_DH=5 ;;
    gif)  read -r hdr < $gfile; _NEKO_DW=${${(s: :)hdr}[1]} _NEKO_DH=${${(s: :)hdr}[2]} ;;
    *)    _NEKO_DW=28 _NEKO_DH=7 ;;
  esac
  ( _neko_loop $$ $COLUMNS $LINES $style $'\e[38;2;'${NEKO_BODY}'m' $'\e[38;2;'${NEKO_CAPTION}'m' $'\e[38;2;'${NEKO_DIM}'m' $gfile ) &!
  _NEKO_PID=$!
}

# antes de cada prompt: (re)inicia o gato se couber e se a tela ainda não rolou
_neko_precmd() {
  _neko_stop
  (( _NEKO_ON )) || return 0
  (( COLUMNS >= _NEKO_MINCOLS && LINES >= _NEKO_MINROWS )) || return 0
  # posição do cursor (ESC[6n): se já está perto do fim, a tela rolou e o canto tem saída antiga: não desenha
  local c buf=
  printf '\e[6n'
  while read -rs -k1 -t 0.3 c; do buf+=$c; [[ $c == R ]] && break; done
  if [[ $buf =~ $'\e\\[([0-9]+);([0-9]+)R' ]]; then
    local pre=${buf%%$'\e'*}
    [[ -n $pre ]] && print -z -- $pre            # devolve o que você digitou antes da resposta
    (( match[1] <= LINES - 4 )) || return 0
  elif [[ -n $buf ]]; then
    print -z -- $buf
  fi
  _neko_start
}

_neko_preexec() { _neko_stop erase }
_neko_zshexit() { _neko_stop }

# janela redimensionada: avisa o processo do gato (ele relê o tamanho)
if (( ! $+functions[TRAPWINCH] )); then
  TRAPWINCH() { (( _NEKO_PID > 0 )) && kill -USR1 $_NEKO_PID 2>/dev/null; return 0 }
fi

# troca o estilo (apaga o atual, salva a escolha para as próximas abas e redesenha)
_neko_set_style() {
  _neko_stop erase
  _NEKO_STYLE=$1; _NEKO_ON=1
  mkdir -p ${_NEKO_STATE:h} 2>/dev/null; print -r -- $1 >| $_NEKO_STATE 2>/dev/null
  _neko_precmd
}

neko() {
  case ${1:-toggle} in
    on)        _NEKO_ON=1; _neko_precmd ;;
    off)       _NEKO_ON=0; _neko_stop erase ;;
    real|cute) _neko_set_style $1 ;;
    gifs)      local f; for f in $_NEKO_CFG/gifs/*.neko(N); do print -r -- ${${f:t}%.neko}; done ;;
    gif)
      shift
      local arg=$1 name
      if [[ -z $arg ]]; then
        print -u2 'uso: neko gif arquivo.gif [opções]  |  neko gif nome (já convertido)  |  neko gifs  |  neko gif --help'; return 1
      elif [[ $arg == (-h|--help) ]]; then
        python3 -I $_NEKO_CFG/neko-gif.py --help; return
      elif [[ -r $arg && $arg == *.[gG][iI][fF] ]]; then      # converte na hora (o resto dos argumentos vai pro conversor)
        name=${${arg:t}%.*}; name=${name//[^A-Za-z0-9_-]/_}
        python3 -I $_NEKO_CFG/neko-gif.py "$arg" -o $_NEKO_CFG/gifs/$name.neko "${@:2}" || return 1
      else
        name=${arg%.neko}
        [[ -r $_NEKO_CFG/gifs/$name.neko ]] || { print -u2 "neko: '$arg' não é um .gif nem um gif convertido (veja: neko gifs)"; return 1 }
      fi
      _neko_set_style gif:$name ;;
    *)         (( _NEKO_ON )) && neko off || neko on ;;
  esac
}

add-zsh-hook precmd   _neko_precmd
add-zsh-hook preexec  _neko_preexec
add-zsh-hook zshexit  _neko_zshexit
