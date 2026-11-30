# voz

Mod do Claude Code que fala: no fim de cada resposta você ouve um resumo curto, em tom de colega.

- `/falar` liga e desliga (a escolha vale para as próximas sessões); `/quieto` corta a fala na hora.
- Mandar uma mensagem nova também corta a fala.
- Resposta curta é lida como está. Resposta longa é resumida por um modelo pequeno, o que gasta um pouco da cota.
- A voz é gerada no seu computador pelo Piper. Instale com `scripts/piper-setup.sh` (precisa do `uv` e do `paplay`).

## Ajustes
Os padrões estão em `voz.json`. Para mudar sem mexer no repo, crie `~/.config/regolith/configuracoes/voz.json` só com
o que quiser trocar (exemplo em `configuracoes/exemplos/voz.json`). `ritmo` menor que 1 fala mais rápido.
Outras vozes: `scripts/piper-setup.sh pt_BR-cadu-medium pt_BR-jeff-medium`.

Testes: `claude plugin test orbit/claude-mods/voz`.
