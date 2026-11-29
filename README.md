# regolith

Meu ambiente de trabalho num repo só: um painel em Rust que roda no terminal (e numa janela, quando bate a vontade),
as configs do `$HOME` e um motor de temas que troca a cor de tudo de uma vez.

Foi feito pros meus dois PCs (WSL no Windows e Arch com niri), então tem coisa bem específica aqui.
Se servir pra você também, fica à vontade.

![início](docs/gifs/inicio.gif)

## O que tem

- `crater/`: o painel (`hub`), em Rust com ratatui. Sobe e derruba os serviços dos meus projetos, mostra log,
  tem dashboard, SSH, daily, calculadora e paleta de comandos. Também tem uma GUI (wry) que usa o mesmo backend.
- `orbit/`: zsh, tmux, nvim, WezTerm, niri e tudo que mora no `$HOME`.
- `scripts/`: instalação, backup e o `hub-sync`, que mantém as duas máquinas iguais.

### Sistemas

Cada projeto é uma pasta com um `services.toml`: como subir, qual porta, onde fica o log.
`s` liga, `x` para, `P`/`X` liga ou para o projeto inteiro.

![sistemas](docs/gifs/sistemas.gif)

### Temas

São 40 e poucos. A prévia é ao vivo e, quando aplica, o tema vai pro terminal, tmux, nvim, btop, lazygit, Zebar
e Spotify juntos.

![temas](docs/gifs/temas.gif)

| | |
|---|---|
| ![dracula](docs/screenshots/tema-dracula.png) | ![nord](docs/screenshots/tema-nord.png) |
| ![gruvbox](docs/screenshots/tema-gruvbox-dark.png) | ![catppuccin](docs/screenshots/tema-catppuccin-mocha.png) |

### Paleta

`/` ou `Ctrl+P` busca qualquer coisa que o hub abre: abas, sistemas, hosts de SSH, painéis.

![paleta](docs/gifs/paleta.gif)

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
| `wtf.toml` | layout do dashboard; sem ele vale um padrão embutido |
| `ssh.toml` | hosts da aba SSH |
| `settings.toml` | tela inicial, animações, sistemas ocultos e recursos extras |

Alguns recursos só aparecem se você ligar, porque fazem sentido só no meu hardware:

```toml
# ~/.config/regolith/settings.toml
nome = "Ana"              # aparece na saudação da GUI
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
├── src/            o hub (TUI)
├── crates/
│   ├── core/       dados e regras, sem desenho (usado pelo TUI e pela GUI)
│   ├── gui-api/    regolith-api: o core em JSON por linha
│   ├── services/   subir, parar e checar serviços
│   ├── mod-gpu/    aba de GPU (WSL + daemon no Windows)
│   └── theme/      o motor de temas
├── gui/            a janela (wry + HTML/CSS)
└── scripts/        build da GUI, gifs e prints do README
orbit/
├── home/           vai pro $HOME
├── linux/          só no Arch nativo
├── windows/        WezTerm, Zebar e o vigia do Windows
└── themes/         cada tema exportado como plugin do nvim
scripts/            install, restore, backup, hub-sync
```

Os gifs e prints saem de `crater/scripts/gifs.sh` e `crater/scripts/tour.sh`, com dados inventados.

## Licença

GPL-3.0 (ver `LICENSE`). Os scripts do openbox em `orbit/linux/home/.config/openbox/scripts` vieram do [Archcraft](https://github.com/archcraft-os), do adi1090x, e mantêm o copyright dele.
