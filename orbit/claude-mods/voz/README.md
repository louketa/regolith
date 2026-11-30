# voz

Mod do Claude Code que fala: no fim de cada resposta você ouve um resumo curto, em tom de colega.

- `/falar` liga e desliga (a escolha vale para as próximas sessões); `/quieto` corta a fala na hora.
- Mandar uma mensagem nova também corta a fala, e `Alt+S` também (atalho em `orbit/claude/keybindings.json`).
- Enquanto fala, aparece `🔊 falando` com barras animadas acima da caixa de texto (as barras são enfeite, não o volume).
- Com várias sessões abertas, uma fala de cada vez: as outras esperam a vez.
- Resposta curta é lida como está. Resposta longa é resumida por um modelo pequeno, o que gasta um pouco da cota.
- A voz é gerada no seu computador pelo Piper. Instale com `scripts/piper-setup.sh` (precisa do `uv`, `paplay`, `flock` e `pkill`).

## Ajustes
Os padrões estão em `voz.json`. Para mudar sem mexer no repo, crie `~/.config/regolith/configuracoes/voz.json` só com
o que quiser trocar (exemplo em `configuracoes/exemplos/voz.json`). `ritmo` menor que 1 fala mais rápido.
Outras vozes: `scripts/piper-setup.sh pt_BR-cadu-medium pt_BR-jeff-medium`.

Testes: `claude plugin test orbit/claude-mods/voz`.
