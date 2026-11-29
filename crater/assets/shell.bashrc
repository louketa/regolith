# Rcfile of the hub's bash popup (`C` in Systems): your ~/.bashrc first, then a prompt with git info.
# Written to the cache dir by the hub on every open; edit crater/assets/shell.bashrc, not the copy.
[ -f "$HOME/.bashrc" ] && . "$HOME/.bashrc"

# " (branch*)" with * for any change, ↑N ahead / ↓N behind; nothing outside a repo.
__hub_git() {
  local out line head="" a="" b="" dirty=""
  out=$(git status --porcelain=v2 --branch 2>/dev/null) || return 0
  while IFS= read -r line; do
    case $line in
      "# branch.head "*) head=${line#"# branch.head "} ;;
      "# branch.ab "*) read -r _ _ a b <<<"$line" ;;
      "#"*) ;;
      *) dirty="*" ;;
    esac
  done <<<"$out"
  [ "$head" = "(detached)" ] && head=$(git rev-parse --short HEAD 2>/dev/null)
  [ -n "$head" ] || return 0
  local s=" ($head$dirty"
  [ -n "$a" ] && [ "$a" != "+0" ] && s+=" ↑${a#+}"
  [ -n "$b" ] && [ "$b" != "-0" ] && s+=" ↓${b#-}"
  printf '%s)' "$s"
}

__hub_prompt() {
  local g
  g=$(__hub_git)
  # a branch name is text, never something the prompt may expand
  g=${g//\\/\\\\}; g=${g//\$/\\\$}; g=${g//\`/\\\`}
  PS1="\[\e[36m\]\W\[\e[0m\]\[\e[35m\]${g}\[\e[0m\] \[\e[32m\]\\\$\[\e[0m\] "
}
PROMPT_COMMAND=__hub_prompt
