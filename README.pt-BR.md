# regolith

[English](README.md)

Um painel pra tocar o dia de dev sem sair do teclado: sobe e derruba os serviços dos projetos, mostra o que os
agentes do Claude Code estão fazendo, troca o tema de tudo de uma vez e ainda tem calculadora, SSH e daily.

Roda no terminal (ratatui) e numa janela nativa (wry, sem Electron). As duas usam o mesmo backend em Rust,
então o que existe numa existe na outra. Junto vêm as configs do `$HOME` que eu uso no WSL e no Arch.

![a janela](docs/gifs/gui.gif)

<table>
<tr>
<td><img src="docs/gifs/inicio.gif" alt="TUI: tela inicial"></td>
<td><img src="docs/screenshots/gui-home.png" alt="GUI: início"></td>
</tr>
<tr><td align="center">terminal</td><td align="center">janela</td></tr>
</table>

## Configurar sem editar arquivo

A aba **Criar** (TUI e GUI) monta grupos, sistemas, abas novas e conexões SSH. Tudo vira TOML na pasta [`configuracoes/`](configuracoes/README.md), ignorada pelo git; há exemplos em `configuracoes/exemplos/`.

## Sistemas

Cada projeto é uma pasta com um `services.toml` dizendo como subir, qual porta e onde fica o log.
No terminal: `s` liga, `x` para, `P`/`X` liga ou para o projeto inteiro, `C` abre um bash na pasta do sistema.
O que um hub sobe, qualquer outro hub (ou a janela) enxerga e consegue parar.

![sistemas](docs/gifs/sistemas.gif)

![sistemas na janela](docs/screenshots/gui-systems.png)

## Mr Smith

Os agentes do Claude Code que estão rodando, um cartão por assunto e uma salinha desenhada no próprio terminal. Cada
mesa é uma sessão: o que pediram, em que fase está (lendo, editando, testando), quanto de contexto já foi e se está
esperando você. `h`/`l` trocam de sessão.

![mr smith na janela](docs/screenshots/gui-smith.png)

## Agentes de código

`AGENTS.md` concentra as instruções do projeto para Codex, Junie, Cursor CLI e Copilot CLI; `GEMINI.md` importa o mesmo conteúdo. Claude Code e os outros agentes também podem ler o `CLAUDE.md` local, quando ele existir. O arquivo local pode conter contexto pessoal e não é versionado.

Claude Code, Antigravity CLI, Cursor CLI, Codex CLI e Copilot CLI têm statuslines que mostram informações de sessão e do projeto. O motor de temas colore o terminal e os agentes que oferecem integração própria; os demais herdam as cores ANSI do terminal. No Codex, depois do `restore.sh`, reinicie o CLI e selecione **Regolith** em `/statusline` uma vez. Junie CLI lê as instruções compartilhadas e herda as cores ANSI do terminal, mas não oferece uma statusline customizada.

## Temas

46 paletas com prévia ao vivo. Aplicou, muda junto: terminal, tmux, nvim, btop, lazygit, a janela, a barra do
Windows (Zebar), o Spotify e, no Arch, o niri e o noctalia.

![temas](docs/gifs/temas.gif)

| | |
|---|---|
| ![dracula](docs/screenshots/tema-dracula.png) | ![nord](docs/screenshots/tema-nord.png) |
| ![gruvbox](docs/screenshots/tema-gruvbox-dark.png) | ![catppuccin](docs/screenshots/tema-catppuccin-mocha.png) |

## WTF

Dashboard montado por um `wtf.toml`: calendário, CPU e memória, notas, checagem de URLs, saída de comandos.
Sem o arquivo vale um layout padrão.

<table>
<tr>
<td><img src="docs/screenshots/home.png" alt="WTF no terminal"></td>
<td><img src="docs/screenshots/gui-wtf.png" alt="WTF na janela"></td>
</tr>
</table>

## O resto

`/` (ou `Ctrl+K` na janela) busca qualquer coisa: telas, sistemas, hosts, temas.

![paleta](docs/gifs/paleta.gif)

<table>
<tr>
<td><img src="docs/screenshots/calc.png" alt="calculadora"></td>
<td><img src="docs/screenshots/gui-calc.png" alt="calculadora na janela"></td>
</tr>
<tr>
<td><img src="docs/screenshots/ssh.png" alt="ssh"></td>
<td><img src="docs/screenshots/gui-gpu.png" alt="gpu na janela"></td>
</tr>
<tr><td align="center">calculadora e SSH</td><td align="center">calculadora e GPU (só no WSL, fala com um daemon no Windows)</td></tr>
</table>

Os dados das imagens são inventados (`acme`, `example.com`). Saem de scripts que rodam o hub num `$HOME` falso:
`crater/scripts/tour.sh` e `gifs.sh` pro terminal, `gui-shots.sh` pra janela (Chromium headless, nenhuma janela abre).

## Instalar

```bash
git clone https://github.com/louketa/regolith.git ~/repo/regolith
~/repo/regolith/install.sh
```

O `install.sh` mostra o que vai instalar e pergunta antes de qualquer `sudo`: pacotes, Rust, oh-my-zsh, plugins do
tmux e do nvim. Depois compila o `hub` e o `theme`. Arquivo que ele sobrescreve vai antes pra `~/.orbit-backup-<data>`.

Opcional:

- `install.sh --gui` compila a janela (no WSL vira um `.exe` com atalho na área de trabalho).
- `orbit/windows/install-shell.sh` instala a barra lateral do Zebar no Windows.
- `scripts/system-setup.sh` troca a tela de login do Arch (greetd), com sudo e confirmação.

Testado no Arch (nativo e WSL). Em Debian/Ubuntu o `deps.sh` tenta, mas sem promessa.

## Configuração

Tudo em `~/.config/regolith/`:

| Arquivo | Pra quê |
|---|---|
| `projects/<nome>/services.toml` | os sistemas de cada projeto (tem um exemplo em `crater/projects/exemplo`) |
| `wtf.toml` | layout do dashboard |
| `ssh.toml` | hosts da aba SSH |
| `settings.toml` | tela inicial, animações, sistemas ocultos e recursos extras |

Alguns recursos só aparecem se você ligar, porque só fazem sentido no meu hardware:

```toml
# ~/.config/regolith/settings.toml
nome = "Ana"              # aparece na saudação da janela
recursos = ["pstates"]    # aba P-states da GPU
```

Os Bots aparecem sozinhos quando existe um `bots.toml`.

### Pasta privada

O que é só meu (projetos do trabalho, chaves, perfis do Claude Code) não fica neste repo. Fica numa pasta
`regolith-private`, que o regolith procura na área de trabalho ou em `REGOLITH_PRIVATE`.
Se ela existir, o `restore.sh` aplica por cima do que está aqui. Se não existir, tudo funciona com os padrões.

```
regolith-private/
├── home/        por cima do orbit/home (ex.: .zshrc.local, .gitconfig.local)
├── paths.txt    o que o backup traz do $HOME pra home/
├── chaves/      tokens, fora do git; voltam com permissão 600
├── chaves.txt   quais arquivos são chaves
├── projects/    vira ~/.config/regolith/projects
└── claude/      perfis do Claude Code
```

Dá pra usar o mesmo esquema: crie a pasta, ponha seus arquivos e rode `scripts/restore.sh`.

## Entre máquinas

| Comando | O que faz |
|---|---|
| `hub-sync` | puxa o repo (e a pasta privada), recompila se mudou código, reaplica as configs se mudaram |
| `hub-sync push` | copia o `$HOME` pro repo e pra pasta privada, mostra o diff e pergunta antes de commitar |
| `hub-sync status` | o que está à frente ou atrás em cada lado |

O `push` se recusa a apagar arquivo do repo (máquina desatualizada) e a commitar algo com cara de token.

## Arch nativo

niri (janelas em colunas que rolam), noctalia (barra, launcher, notificações), greetd e alacritty.
A config fica em `orbit/linux/` e só é aplicada fora do WSL. O tema chega no niri, no noctalia e no GTK pelo mesmo
`theme set`. Depois do primeiro login, rode uma vez `theme set $(theme current)`.

## Estrutura

```
crater/
├── src/            o hub (terminal)
├── crates/
│   ├── core/       dados e regras, sem desenho (usado pelo terminal e pela janela)
│   ├── gui-api/    regolith-api: o core em JSON por linha
│   ├── services/   subir, parar e checar serviços
│   ├── mod-gpu/    aba de GPU (WSL + daemon no Windows)
│   └── theme/      o motor de temas
├── gui/            a janela (wry + HTML/CSS, sem build de front)
└── scripts/        build da janela, gifs e prints do README
orbit/
├── home/           vai pro $HOME
├── linux/          só no Arch nativo
├── windows/        WezTerm, Zebar e o vigia do Windows
└── themes/         cada tema exportado como plugin do nvim
scripts/            install, restore, backup, hub-sync
```

## Licença

GPL-3.0 (ver `LICENSE`). Os scripts do openbox em `orbit/linux/home/.config/openbox/scripts` vieram do [Archcraft](https://github.com/archcraft-os), do adi1090x, e mantêm o copyright dele.
