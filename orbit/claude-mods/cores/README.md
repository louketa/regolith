# cores

Mod do Claude Code que colore as respostas e o texto digitado: tópicos, PRs, arquivos, números, status e jargões.
As cores são as do tema do Claude Code; com `dark-ansi`, vêm da paleta do terminal e acompanham o `theme set`.

O `scripts/restore.sh` liga esta pasta em `~/.claude/skills/cores`; vale a partir da próxima sessão.

## Palavras
As listas ficam em `palavras.json`. Para somar palavras suas sem mexer no repo, crie
`~/.config/regolith/configuracoes/cores.json` no mesmo formato (exemplo em `configuracoes/exemplos/cores.json`).
`tech` diferencia maiúsculas; `jargao` não, e aceita plural com "s".

Testes: `claude plugin test orbit/claude-mods/cores`.
