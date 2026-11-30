# ouvido (protótipo)

Transcrição na placa de vídeo, no seu computador. **Só no PC pessoal (WSL com Nvidia).** No notebook da empresa e em
qualquer outra máquina continua o `/voice` do Claude, com a voz de saída no processador.

```sh
scripts/ouvido-setup.sh --pc-pessoal
orbit/claude-mods/ditado/ouvido/ouvido.sh          # fala, faz uma pausa, a frase aparece
```

## No Claude Code
**Sempre ligado:** Configurações > Microfone (TUI e GUI). Com ele, a primeira sessão interativa abre o microfone
sozinha; `/ouvir` silencia aquela sessão. Sem nenhum Claude aberto, nada ouve. Enquanto ligado, o modelo ocupa
cerca de 1,2 GB da placa.

`/ouvir` (ou `Alt+R`) abre o microfone: `record` dita na caixa, `finish` envia.
`record on note` (falado com o microfone aberto) ou `/record-on-note` anota num `.txt` em `Documentos/Notas de voz`
(troque em `pastaNotas`) e abre no Bloco de Notas quando você diz `finish`. Não gasta token: nada vai para o Claude.

## Treino
`orbit/claude-mods/ditado/ouvido/treino.sh` abre um playground: diga `record`, dite e dê comandos vendo o texto reagir na
hora, e `finish` "envia" (nada sai dali). O que foi ouvido e o que foi feito ficam em `~/.local/share/ouvido/treino.log`
(só texto, nunca áudio), para ajustarmos o que não pegou.

Ainda não está ligado ao Claude Code: serve para medir atraso e acerto. Ajustes em `ouvido.json`
(`silencioDesliga` é quanto tempo calado até desligar; `exemplo` é uma frase no seu jeito de falar, com os seus termos,
que ajuda o modelo a acertar).

O plano está em [`../PLANO.md`](../PLANO.md).
