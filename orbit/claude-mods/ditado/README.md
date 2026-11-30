# ditado

Mod do Claude Code que organiza o que você dita com o `/voice` (ou digita) em tópicos:

| Você fala | Vira |
|---|---|
| tópico um | `1->` |
| subtópico a / item a / letra a | `1.A->` |
| novo tópico / próximo tópico | o próximo número |
| novo subtópico / próximo item | a próxima letra |
| breakline | quebra a linha dentro do tópico (entre aspas não vale) |
| home | tira a palavra e leva o cursor para o começo do texto |
| end | tira a palavra e leva o cursor para o fim do texto |

A pontuação entra sozinha: tópico com subtópicos termina em `:`, o resto em `.`.

O comando vale no começo do texto, depois de pontuação ou com inicial maiúscula ("subtópico" vale em qualquer lugar),
para não mexer em frases como "o tópico um do documento". `home` e `end` valem quando ditos sozinhos (depois de uma pausa ou pontuação) e reescrevem a caixa, o que encerra a
gravação. Fora isso, a caixa não é reescrita (isso
derruba o microfone no meio do ditado): a versão organizada aparece acima dela e é a que vai no envio.

As palavras estão em `ditado.json`; para trocar sem mexer no repo, crie
`~/.config/regolith/configuracoes/ditado.json` (exemplo em `configuracoes/exemplos/ditado.json`).

Testes: `claude plugin test orbit/claude-mods/ditado`.
