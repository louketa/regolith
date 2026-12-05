
# If you come from bash you might have to change your $PATH.
# export PATH=$HOME/bin:$HOME/.local/bin:/usr/local/bin:$PATH

export ZSH="$HOME/.oh-my-zsh"

# WSL: as ~75 entradas de /mnt/c no PATH (Java, CUDA, Razer...) passam pelo 9p e deixam o zsh-autocomplete e a
# abertura do shell lentos. Mantém só o C:\Windows (System32: curl/powershell/tasklist/nvidia-smi usados pelo hub).
if [[ -n $WSL_DISTRO_NAME ]]; then
  _p=(); for _d in $path; do [[ $_d != /mnt/c/* || ${_d:l} == /mnt/c/windows(|/*) ]] && _p+=$_d; done
  path=($_p); unset _p _d
  typeset -U path
  # ...e devolve só o VS Code (comando `code`)
  _vsc=(/mnt/c/Users/*/AppData/Local/Programs/"Microsoft VS Code"/bin(N/)); path+=($_vsc); unset _vsc
fi

# zsh-autocomplete: faz o zasync (baixado pelo plugin) carregar corretamente
fpath=(~/.cache/zsh/zasync $fpath)

plugins=(
  zsh-autocomplete
  git
  sudo
  #zsh-256color
  zsh-autosuggestions
  #fast-syntax-highlighting
  zsh-syntax-highlighting
)
 
export GOPATH=$HOME/go
export DISABLE_AUTO_TITLE='true'

# Tema do prompt vem do sistema de temas (`theme`): paleta gerada, ou suvash no clássico
ZSH_THEME="$(cat ~/.config/theme/build/current/zsh_theme 2>/dev/null || echo suvash)"

source $ZSH/oh-my-zsh.sh

# zsh-autocomplete: o compinit do oh-my-zsh roda antes do do plugin e não registra as funções
# auxiliares (#autoload) de Completions/, o que gera "command not found: _autocomplete__*"
autoload -Uz $ZSH/custom/plugins/zsh-autocomplete/Completions/_autocomplete__*(N:t)

# Cores e prompt do tema ativo (ls/eza, fzf, bat, lazygit, ripgrep, plugins): aplica agora e
# acompanha `theme set/toggle/next` a cada prompt, sem precisar de exec zsh
[[ -r ~/.config/theme/zsh-sync.zsh ]] && source ~/.config/theme/zsh-sync.zsh
 
# Set name of the theme to load --- if set to "random", it will
# load a random theme each time Oh My Zsh is loaded, in which case,
# to know which specific one was loaded, run: echo $RANDOM_THEME
# See https://github.com/ohmyzsh/ohmyzsh/wiki/Themes

# Set list of themes to pick from when loading at random
# Setting this variable when ZSH_THEME=random will cause zsh to load
# a theme from this variable instead of looking in $ZSH/themes/
# If set to an empty array, this variable will have no effect.
# ZSH_THEME_RANDOM_CANDIDATES=( "robbyrussell" "agnoster" )

# Uncomment the following line to use case-sensitive completion.
# CASE_SENSITIVE="true"

# Uncomment the following line to use hyphen-insensitive completion.
# Case-sensitive completion must be off. _ and - will be interchangeable.
# HYPHEN_INSENSITIVE="true"

# Uncomment one of the following lines to change the auto-update behavior
# zstyle ':omz:update' mode disabled  # disable automatic updates
# zstyle ':omz:update' mode auto      # update automatically without asking
# zstyle ':omz:update' mode reminder  # just remind me to update when it's time

# Uncomment the following line to change how often to auto-update (in days).
# zstyle ':omz:update' frequency 13

# Uncomment the following line if pasting URLs and other text is messed up.
# DISABLE_MAGIC_FUNCTIONS="true"

# Uncomment the following line to disable colors in ls.
# DISABLE_LS_COLORS="true"

# Uncomment the following line to disable auto-setting terminal title.
# DISABLE_AUTO_TITLE="true"

# Uncomment the following line to enable command auto-correction.
# ENABLE_CORRECTION="true"

# Uncomment the following line to display red dots whilst waiting for completion.
# You can also set it to another string to have that shown instead of the default red dots.
# e.g. COMPLETION_WAITING_DOTS="%F{yellow}waiting...%f"
# Caution: this setting can cause issues with multiline prompts in zsh < 5.7.1 (see #5765)
# COMPLETION_WAITING_DOTS="true"

# Uncomment the following line if you want to disable marking untracked files
# under VCS as dirty. This makes repository status check for large repositories
# much, much faster.
# DISABLE_UNTRACKED_FILES_DIRTY="true"

# Uncomment the following line if you want to change the command execution time
# stamp shown in the history command output.
# You can set one of the optional three formats:
# "mm/dd/yyyy"|"dd.mm.yyyy"|"yyyy-mm-dd"
# or set a custom format using the strftime function format specifications,
# see 'man strftime' for details.
# HIST_STAMPS="mm/dd/yyyy"

# Would you like to use another custom folder than $ZSH/custom?
# ZSH_CUSTOM=/path/to/new-custom-folder

# Which plugins would you like to load?
# Standard plugins can be found in $ZSH/plugins/
# Custom plugins may be added to $ZSH_CUSTOM/plugins/
# Example format: plugins=(rails git textmate ruby lighthouse)
# Add wisely, as too many plugins slow down shell startup.
# source $ZSH/oh-my-zsh.sh

# User configuration

# export MANPATH="/usr/local/man:$MANPATH"

# You may need to manually set your language environment
# export LANG=en_US.UTF-8

# Preferred editor for local and remote sessions
# if [[ -n $SSH_CONNECTION ]]; then
#   export EDITOR='vim'
# else
#   export EDITOR='mvim'
# fi

# Compilation flags
# export ARCHFLAGS="-arch $(uname -m)"

# if [ "$TMUX" = "" ]; then tmux; fi

# Configuração só desta pessoa/máquina (aliases, caminhos de trabalho, WORKSPACE_CODE): fica fora do repo
[[ -r ~/.zshrc.local ]] && source ~/.zshrc.local

# regolith: ao abrir o terminal, sincroniza os dois repos (público e privado) em segundo plano, no máximo a cada 10 min
# (`hub-sync auto`). O resultado aparece numa linha antes do próximo prompt, só quando algo mudou ou deu errado.
if [[ -o interactive ]] && (( $+commands[hub-sync] )); then
    hub-sync auto &>/dev/null &!
    _regolith_sync_news() {
        local f=${XDG_STATE_HOME:-$HOME/.local/state}/regolith/sync.news
        [[ -s $f ]] || return 0
        print -P "%F{244}$(<$f)%f"
        : >| $f
    }
    autoload -Uz add-zsh-hook
    add-zsh-hook precmd _regolith_sync_news
fi

# Workspace tmuxp: completa se a pasta de trabalho existe, senão a versão enxuta (portátil)
if [[ -n $WORKSPACE_CODE && -d $WORKSPACE_CODE && -r ~/workspace2.yaml ]]; then
    _workspace=~/workspace2.yaml
else
    _workspace=~/workspace-lite.yaml
fi
if [ -z "$TMUX" ] && command -v tmux >/dev/null && [ -x "$HOME/.local/bin/workspace" ]; then
    "$HOME/.local/bin/workspace"
fi

# Set personal aliases, overriding those provided by Oh My Zsh libs,
# plugins, and themes. Aliases can be placed here, though Oh My Zsh
# users are encouraged to define aliases within a top-level file in
# the $ZSH_CUSTOM folder, with .zsh extension. Examples:
# - $ZSH_CUSTOM/aliases.zsh
# - $ZSH_CUSTOM/macos.zsh
# For a full list of active aliases, run `alias`.
#
# Example aliases
# alias zshconfig="mate ~/.zshrc"
# alias ohmyzsh="mate ~/.oh-my-zsh"
command -v thefuck >/dev/null && eval $(thefuck --alias)
#source /usr/share/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh
#source /usr/share/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh

[[ -r $HOME/.asdf/asdf.sh ]] && . $HOME/.asdf/asdf.sh
[[ -r $HOME/.asdf/completions/asdf.bash ]] && . $HOME/.asdf/completions/asdf.bash

command -v zoxide >/dev/null && eval "$(zoxide init zsh)"

export NVM_DIR="$HOME/.nvm"
# nvm sob demanda (carregar o nvm.sh custa ~0,5 s a cada shell). Se o ~/.npmrc tem prefix/globalconfig
# (ex.: CodeArtifact), o nvm não consegue ativar versão: aí carrega sem ativar (--no-use) e o node do sistema vale.
# Enquanto o nvm não carrega, o node/npm do alias default já ficam no PATH; nvm/node/npm/npx/pnpm/yarn disparam o carregamento.
_nvm_args=()
grep -qE '^\s*(prefix|globalconfig)\s*=' ~/.npmrc 2>/dev/null && _nvm_args=(--no-use)
if [[ -z ${_nvm_args[*]} && -r $NVM_DIR/alias/default ]]; then
  _nvm_def=$(<$NVM_DIR/alias/default)
  _nvm_bin=($NVM_DIR/versions/node/v${_nvm_def#v}*(N/On[1]))
  [[ -n $_nvm_bin ]] && export PATH="${_nvm_bin[1]}/bin:$PATH"
  unset _nvm_def _nvm_bin
fi
# Cada wrapper se desfaz e carrega o nvm por conta própria (sem depender de outra função: shells que herdam só
# os wrappers não entram em recursão).
for _c in nvm node npm npx pnpm yarn corepack; do
  eval "$_c() {
    unset -f nvm node npm npx pnpm yarn corepack 2>/dev/null
    [ -s \"\$NVM_DIR/nvm.sh\" ] && \\. \"\$NVM_DIR/nvm.sh\" ${_nvm_args[*]}
    [ -s \"\$NVM_DIR/bash_completion\" ] && \\. \"\$NVM_DIR/bash_completion\"
    $_c \"\$@\"
  }"
done
unset _c
[[ -s "$HOME/.avn/bin/avn.sh" ]] && source "$HOME/.avn/bin/avn.sh" # load avn

export PHPENV_ROOT="$HOME/.phpenv"
export PATH="$PHPENV_ROOT/bin:$PATH"
command -v phpenv >/dev/null && eval "$(phpenv init -)"
export PATH="$HOME/.local/bin:$PATH"

alias dev="workspace"

# Gato ASCII animado o tempo todo no canto do terminal (`neko off`/`neko on`; desligue de vez: export NEKO_OFF=1).
# O gato antigo (animação de entrada) continua em ~/.config/cyber/neko.zsh. A previsão do tempo fica no hub
# (à mão: source ~/.config/cyber/wttr.zsh; wttr)
[[ -r ~/.config/cyber/neko-live.zsh ]] && source ~/.config/cyber/neko-live.zsh

# atalhos das telas do hub que só existem no WSL ('gpu' já é alias de git push upstream)
if [[ -n $WSL_DISTRO_NAME ]]; then
  alias mgpu='hub gpu'
  alias mqwen='hub qwen'
fi

# opencode: binário fica no lado Windows (usa a GPU de lá); chama o .exe direto (não o .cmd,
# que passa por cmd.exe e perde o cwd em caminho UNC do WSL, quebrando o merge do opencode.jsonc
# do projeto). Caminho via "C:\Program Files\nodejs", o link que o `nvm use` sempre aponta pra
# versão ativa - acompanha sozinho quando trocar de versão do node no Windows.
if [[ -n $WSL_DISTRO_NAME ]]; then
  opencode() {
    "/mnt/c/Program Files/nodejs/node_modules/opencode-ai/bin/opencode.exe" "$@"
  }
fi

# wtfutil (dashboard TUI), instalado via go install
alias wtf="$HOME/go/bin/wtf"

# lazysql (TUI de banco), instalado via go install; conexões em ~/.config/lazysql/config.toml
alias lz='$HOME/go/bin/lazysql'


# Added by Antigravity CLI installer
export PATH="/home/brazlucas/.local/bin:$PATH"
