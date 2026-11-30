# Voz: plano

**Objetivo:** controlar todo o texto pela voz com a eficiência dos atalhos de teclado. Conversa em português, comandos em
inglês quando fizer sentido.

## Pronto
- Respostas faladas (`voz`), com indicador, fila entre abas e `Alt+S` para calar.
- Ditado em tópicos, quebras, pontuação, símbolos, apagar, desfazer, home/end e setas (`ditado`); `Alt+H` lista tudo.
- Protótipo na placa de vídeo (`ouvido`, só PC pessoal) e playground (`ouvido/treino.sh`).

- `/ouvir`: o microfone da placa escreve na caixa do Claude (`record` / `finish`), igual ao playground.
- `record on note`: anota num `.txt` e abre no Bloco de Notas, sem gastar token.
- Ajustes e palavras editáveis no hub (TUI e GUI): Criar > Voz e Palavras.

## Agora
- Usar no dia a dia e ajustar o que não pegar.
- Nota aparecendo ao vivo dentro do Bloco de Notas (hoje ele abre no fim: não recarrega sozinho).
- Uma palavra para desligar o microfone; um só ouvinte entre o Claude e o playground.

## Ideias na fila
- Mais teclas por voz: palavra à esquerda/direita, selecionar, copiar e colar.
- Pronunciar em inglês os termos em inglês na voz de resposta.
- Colega que conversa de ida e volta.

## Para estudar
- [Talon](https://talonvoice.com): controle do computador por voz; foco em inglês.
- [voiceio](https://pypi.org/project/python-voiceio/0.9.9/): Whisper local com comandos de pontuação.
