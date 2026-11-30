# ditado

Mod do Claude Code que organiza o que você dita com o `/voice` (ou digita) em tópicos:

| Você fala | Vira |
|---|---|
| tópico um | `1->` |
| subtópico a / item a / letra a | `1.A->` |
| novo tópico / próximo tópico | o próximo número |
| novo subtópico / próximo item | a próxima letra |
| breakline | quebra a linha dentro do tópico (entre aspas não vale) |
| entre aspas / parênteses / colchetes · destacado | envolve o que vem até a próxima pontuação |
| ponto de interrogação / exclamação · vírgula | `?` / `!` · `,` |
| arrow left / arrow right (ou seta para a esquerda / direita) | cursor um caractere |
| home | tira a palavra e leva o cursor para o começo do texto |
| end | tira a palavra e leva o cursor para o fim do texto |
| delete word | apaga a última palavra |
| delete line | apaga a última linha, frase ou tópico |
| delete all | limpa a caixa |
| undo | desfaz o último comando |

A pontuação entra sozinha: tópico com subtópicos termina em `:`, o resto em `.`.

O comando vale no começo do texto, depois de pontuação ou com inicial maiúscula ("subtópico" vale em qualquer lugar),
para não mexer em frases como "o tópico um do documento". Palavra reservada logo depois de um artigo ("o breakline") é assunto, não comando. O motor (texto entra, texto sai) está
em `hooks/engine.ts`; a ligação com o Claude Code, em `hooks/register.tsx`.

`espera` (segundos) é quanto a caixa precisa ficar parada para um comando agir: escrever nela encerra a gravação do
`/voice`. O atalho `Alt+H` abre o dicionário.

`/atalhos` lista todas as palavras e mostra como o último ditado chegou.

Comandos de duas palavras valem em qualquer lugar. Os de uma (`home`, `end`, `undo`) valem quando ditos sozinhos (depois de uma pausa ou pontuação) e reescrevem a caixa, o que encerra a
gravação. Fora isso, a caixa não é reescrita (isso
derruba o microfone no meio do ditado): a versão organizada aparece acima dela e é a que vai no envio.

As palavras estão em `ditado.json`; para trocar sem mexer no repo, crie
`~/.config/regolith/configuracoes/ditado.json` (exemplo em `configuracoes/exemplos/ditado.json`).

Testes: `claude plugin test orbit/claude-mods/ditado`.
