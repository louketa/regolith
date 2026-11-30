# Voz: plano

**Objetivo:** controlar todo o texto pela voz com a eficiência dos atalhos de teclado. Conversa em português, comandos em
inglês quando fizer sentido.

## Pronto
- Respostas faladas (`voz`), com indicador, fila entre abas e `Alt+S` para calar.
- Ditado em tópicos, quebras, pontuação, símbolos, apagar, desfazer, home/end e setas (`ditado`); `Alt+H` lista tudo.
- Protótipo na placa de vídeo (`ouvido`, só PC pessoal) e playground (`ouvido/treino.sh`).

## Agora: ligar o `ouvido` ao Claude Code
O comportamento do playground (`ouvido/treino.sh`) foi aprovado: a integração mantém exatamente o mesmo (`record`,
comandos agindo a cada pausa, `finish`).

## Passos
1. O mod inicia o `ouvido` e escreve na caixa; o microfone passa a ser nosso.
2. Sempre ouvindo, só no computador: `record` começa, `finish` envia; indicador visível e uma tecla para desligar.
3. Comandos agem na hora; o `ouvido` ignora a própria voz de resposta.

## Ideias na fila
- Mais teclas por voz: palavra à esquerda/direita, selecionar, copiar e colar.
- Pronunciar em inglês os termos em inglês na voz de resposta.
- Colega que conversa de ida e volta.

## Para estudar
- [Talon](https://talonvoice.com): controle do computador por voz; foco em inglês.
- [voiceio](https://pypi.org/project/python-voiceio/0.9.9/): Whisper local com comandos de pontuação.
