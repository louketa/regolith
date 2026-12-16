# orbit (WSL + WezTerm)

Backup das configs do meu ambiente: zsh (oh-my-zsh + plugins), tmux/tmuxp, nvim (LazyVim), WezTerm (Windows), btop, htop, lazygit, git, etc.

- `scripts/backup.sh` (na raiz do regolith)  copia as configs atuais (WSL em `home/`, WezTerm do Windows em `windows/`), exporta os temas do nvim e atualiza `packages/`
- `scripts/restore.sh` (na raiz do regolith) restaura tudo (faz backup dos arquivos antigos), clona os plugins, instala o CLI `theme` (binário Rust do [crater](https://github.com/oxid-moon/regolith)) e ativa o tema salvo

Segredos (tokens do ngrok, `.git-credentials`, `.ssh`, `.aws`, `.npmrc`, históricos) **não** são versionados.

## Claude Code
Os perfis do Claude Code (`settings.json`, `CLAUDE.md`, agents, statusline e hooks) ficam na pasta privada
(`regolith-private/claude/`, ver o README da raiz): o `restore.sh` copia de lá e o `backup.sh` devolve para lá.

Os mods (plugins que mudam a tela do Claude Code) são públicos e ficam em `claude-mods/`; o `restore.sh` liga cada um na
pasta de skills dos dois perfis. Hoje: [`cores`](claude-mods/cores/README.md), que colore respostas e o texto digitado, e
[`voz`](claude-mods/voz/README.md), que fala um resumo de cada resposta (voz local: `scripts/piper-setup.sh`), e [`ditado`](claude-mods/ditado/README.md), que organiza o texto ditado em tópicos.

Numa máquina nova: `hub-sync`, `scripts/deps.sh`, `scripts/piper-setup.sh` e um Claude Code atualizado. O ditado usa
`/voice tap` com `Ctrl+Q` (os atalhos ficam em `claude/keybindings.json`; os
ajustes de voz vêm da pasta privada, com os perfis). A transcrição na placa de vídeo é só do PC pessoal:
[`ditado/ouvido`](claude-mods/ditado/ouvido/README.md).

## Sistema de temas (`theme`)
Um tema é **só um arquivo de paleta** (`home/.config/theme/palettes/<nome>.toml`). O CLI `theme` gera a config de todas as ferramentas a partir dela.

> **O motor é um binário Rust**, o crate `crates/theme` do repo [crater](https://github.com/oxid-moon/regolith) (instalado em `~/.local/bin/theme`). O motor Python original continua em `home/.config/theme/bin/theme` só como **reserva**: `theme-py` roda ele, e `ln -sf ~/.config/theme/bin/theme ~/.local/bin/theme` volta a usá-lo. Paletas e templates (aqui) são os mesmos para os dois. A saída do Rust é idêntica à do Python (`scripts/theme-golden.sh` no crater).

O que é gerado:

| ferramenta | o que é gerado |
|---|---|
| WezTerm | esquema de cores, moldura/abas, vidro, fonte (`C:\Users\<user>\.wezterm_theme.lua`) |
| tmux | barra, bordas, mensagens, popup do gato |
| nvim | colorscheme `theme` (transparente, derivado da paleta) |
| zsh | prompt de duas linhas, `LS_COLORS`/`eza`, `fzf`, cores do autosuggestions e syntax-highlighting |
| Claude Code | usa `dark-ansi` (herda a paleta ANSI do WezTerm: acompanha o tema ao vivo e na prévia do seletor) |
| bat · delta · lazygit · btop · ripgrep · pgcli | tema/estilo equivalente |
| crater (`hub`, `mgpu`/`mqwen`) | `modo.toml` gerado por tema; o TUI recarrega ao vivo quando o tema muda |

**Temas (40 + o original):** os claros são `light-catppuccin-latte` e `light-rose-pine-dawn` (o prefixo `light-` os deixa lado a lado na rotação, que é alfabética; `kind = "light"`, vidro suave (`opacity = 0.82`) — nunca `glass = false`, que desliga a barra de abas, `claude = "light-ansi"`); os demais: `cyberpunk` (padrão), `tokyo-night`, `catppuccin-mocha`, `dracula`, `gruvbox-dark`, `nord`, `one-dark`, `rose-pine`, `kanagawa`, `everforest`, `solarized-dark`, `synthwave-84`, `matrix` (o verde original) e os monocromáticos, todos com o prefixo `mono-` (um matiz só sobre preto, gerados a partir do `matrix` girando o matiz): `mono-amber`, `mono-azure`, `mono-coral`, `mono-cyan`, `mono-indigo`, `mono-lime`, `mono-magenta`, `mono-noir` (cinza), `mono-orange`, `mono-rose`, `mono-sepia`, `mono-teal` e `mono-violet`, `ayu-mirage`, `github-dark`, `night-owl`, `palenight`, `oxocarbon`, `nightfox`, `monokai-pro`, `horizon`, `poimandres`, `everblush` e os originais `acid-jungle` (lima/amarelo/ciano) e `blade-runner` (laranja-néon/ciano). `classic` é o visual de antes de tudo isso: fica **fora** do ciclo `next/prev` e do seletor `Ctrl+Alt+T`, e é separado também na aba TEMAS do hub (tecla `o`); `theme toggle` / `theme set classic` levam até ele.

```sh
theme list              # lista e marca o ativo
theme set tokyo-night   # troca tudo; WezTerm, tmux, nvim e os shells abertos (zsh) acompanham sozinhos
theme toggle            # ativa/desativa (último tema <-> classic)
theme next | prev       # cicla
theme export nvim <t>   # colorscheme do nvim autocontido (pasta themes/<t>.nvim)
theme repair            # limpa estado acumulado do tmux e redesenha os clientes (se algo ficar estranho)
```
**Atalhos:** WezTerm `Ctrl+Alt+G` (liga/desliga) · tmux `prefixo + T` · nvim `<leader>uz`.

**Seletor estilo Alt+Tab (`Ctrl+Alt+T` / `Ctrl+Alt+Shift+T`):** um toque cicla para o próximo tema; segurando `Ctrl+Alt` e batendo `T` você avança vendo a **prévia ao vivo** (o WezTerm se recolore e uma faixa mostra anterior · atual · seguinte) e ao **soltar** o tema é aplicado em tudo. `Esc` cancela, `Enter` confirma, setas navegam. Segurar só o `T` avança em ritmo controlado.

**Busca de tema (`Ctrl+Alt+S`):** abre a barrinha de busca fuzzy do WezTerm (`InputSelector`) com os temas; digite parte do nome, `Enter` aplica (mesmo `theme set` do seletor), `Esc` cancela. O tema ativo vem marcado com `●` (no `Ctrl+Alt+S`) ou `*` (no popup do tmux). Os atalhos de ciclo continuam iguais. Dentro do tmux, **`prefixo` + `-`** (`Ctrl+Espaço`, depois `-`) abre a mesma busca num popup com fzf (`~/.local/bin/theme-pick`): já abre com o cursor no tema ativo, cada item destacado vira **prévia ao vivo** (`theme preview <nome> --live`: recolore WezTerm por override, sem reescrever o arquivo dele, mais tmux e shells, sem mudar o estado; o próximo aviso só sai depois que o WezTerm confirma o anterior; a prévia vale ao navegar com setas, não ao digitar no filtro), `Enter` aplica com `theme set` e `Esc` volta ao tema original. O `-` substitui o `delete-buffer` padrão do tmux (que ninguém usa); `prefixo`+`s` é a lista de sessões e `prefixo`+`T` é o `theme toggle`.
Ajustes em `windows/.wezterm_switcher.lua` (`confirm_mode = 'release'|'timeout'`, `step_min_interval`, `debug`). Os dados vêm de `theme sync` (`C:\Users\<user>\.wezterm_themes\`). Testes: `nvim -l home/.config/theme/tests/switcher_test.lua` (seletor) e, no crater, `cargo test` + `scripts/theme-golden.sh` (motor).

**Fundo (vidro):** o WezTerm usa só a cor do tema com a transparência da janela, sem imagem de fundo. No WSL/Windows a janela mantém o Acrylic do Windows (vidro de verdade); no Arch nativo ela fica opaca (o picom do Archcraft usa o backend `xrender`, sem blur real). As imagens antigas continuam em `windows/.wezterm_bg/` (e os scripts `gen-backgrounds.sh` / `gen-ascii-backgrounds.py`), mas o `.wezterm.lua` não as usa mais.
- **`Ctrl+Alt+B`** percorre 3 níveis de transparência: `opaque` (pouca transparência, quase sólido: opacidade mínima 0,95) → `none` (transparente: a opacidade do tema, em geral 0,80) → `clear` (muito transparente: opacidade máxima 0,25). O estado fica em `~/.local/state/wezterm_bgstyle`; valor ausente ou antigo (`ascii`/`art`) vale `none`. Os limites são `OPAQUE_MIN` e `CLEAR_MAX` no `.wezterm.lua`.
- **Desktop (Arch/X11, feito pelo motor `theme`):** `theme set` dispara em segundo plano `theme _desktop <tema>` (o `set` continua voltando em ~40 ms) que (1) faz **transição suave** do papel de parede (~0,3 s, 12 frames direto no X11; as imagens `home/.config/theme/wallpapers/<tema>.jpg` saem do `gen-backgrounds.sh`), (2) reescreve as cores da **polybar** (`colors.ini`, translúcida) e a reinicia, e (3) gera o tema da dock **Plank**. `classic` devolve o original (guardado na primeira vez em `build/.desktop-orig`; backup da polybar em `colors.ini.theme-orig`). Não roda no WSL/Windows nem sem `$DISPLAY` (`THEME_NO_DESKTOP=1` desliga). Para o vidro da polybar e da dock, veja `docs/picom-glass.md`. A transição é só do papel de parede (visível também através do terminal em vidro): o WezTerm não anima troca de paleta, e polybar/dock trocam de uma vez.

**Transições no tmux:** ao trocar de janela, a aba da janela atual acende e assenta na cor do tema (~0,2 s, 8 quadros); ao trocar de painel, a borda do painel ativo faz o mesmo. É o `home/.config/cyber/tmux-anim`, disparado pelos hooks `session-window-changed` e `window-pane-changed` do tema (`tmux.conf.tmpl`); cada troca cancela a animação anterior e sempre termina na cor de repouso. Desligue com `tmux set -g @anim_off 1`; ajuste com `FRAMES`, `STEP` e `FLASH` no script. O tema `classic` não tem os hooks. O WezTerm em si não anima trocas de aba/janela (só o cursor, via `cursor_blink_ease_*`).

**Gato animado no terminal:** `home/.config/cyber/neko-live.zsh` (carregado pelo `.zshrc`) desenha um gato ASCII animado no canto superior direito enquanto você está no prompt; ele some ao rodar um comando, não aparece se a tela já rolou nem em terminal com menos de 100 colunas, e usa as cores do tema ativo (`NEKO_*` em `theme/build/current/neko.zsh`). Estilos: `neko real` (padrão), `neko cute` e `neko gif <arquivo.gif|nome>`, que converte um GIF em braille/ASCII com `neko-gif.py` (precisa de `python-pillow` e `python-numpy`, já no `core.txt`; opções em `neko gif --help`). Os convertidos ficam em `home/.config/cyber/gifs/` (sobem no sync); o estilo escolhido é por máquina e fica em `~/.local/state/regolith/neko-style`, fora do espelho. `neko off`/`neko on` ligam e desligam; `NEKO_OFF=1` desliga de vez.

### Criar um tema novo
1. Copie uma paleta: `cp home/.config/theme/palettes/dracula.toml home/.config/theme/palettes/meu-tema.toml`
2. Edite as cores (`[colors]`, `[diff]`, `[tabbar]`, `[mascot]`) e as opções de `[features]` (vidro, opacidade, borda neon, estilo do tmux...).
3. `theme set meu-tema`. Pronto — nada mais precisa ser tocado.

Estado em `C:\Users\<user>\.theme_state`. Saída gerada fica em `~/.config/theme/build/<tema>/` (não versionada).
Utilitários usados pelo tema: `sudo pacman -S --needed fzf eza bat git-delta`.

## Tema do nvim exportado
`themes/<tema>.nvim/` — colorschemes independentes (sem depender do `theme`), regenerados a cada `backup.sh`. Veja `themes/cyberpunk.nvim/README.md`.

## wtf (dashboard de terminal)

`home/.config/wtf/` tem o dashboard aberto pelo `hub` (tecla `w`): relógios, clima, IPInfo ao vivo (reage a VPN), repos do GitHub, notícias, Hacker News, Azure DevOps e o painel Sistema. As cores seguem o `theme` (o bloco entre `# theme:begin` e `# theme:end` do `config.yml` é gerado pelo motor; o resto é seu).

Depois do `restore.sh`, o wtf precisa ser construído (usa um patch com loader "carregando…", recarga suave do config, cores legíveis nos temas claros e o módulo `linklist`):

```bash
# requisitos: go, patch, gh (token do GitHub) e, para o painel Azure DevOps, az logado (az login)
~/.config/wtf/loader/build.sh      # instala ~/go/bin/wtf-bin e o wrapper ~/go/bin/wtf
```

O wrapper `~/go/bin/wtf` pega o token do `gh auth token` na hora de abrir (nada de segredo em arquivo). O alias `wtf` já vem no `.zshrc`. O template `wtf.colors.yml.tmpl` e o `gen_extra.py` em `home/.config/theme/` fazem o motor de temas gerar o bloco de cores do wtf.

## Arch nativo (notebook) — mesma estrutura, sem WSL

O mesmo repositório serve ao WSL (WezTerm no Windows) e ao Linux nativo. `restore.sh` detecta o ambiente (`WSL_DISTRO_NAME` ou `microsoft` em `/proc/sys/kernel/osrelease`; `HUB_FORCE_NATIVE=1` força o modo nativo para testes):

| | WSL | Arch nativo |
|---|---|---|
| `WINHOME` (WezTerm + estado do tema) | perfil do Windows (detectado) | `$HOME` |
| WezTerm | `.wezterm.lua` copiado para o Windows (abre `wsl.exe`) | `~/.wezterm.lua` (shell de login, sem Acrylic) |
| crater | abas Sistemas / GPU / QWEN / Temas | Sistemas / Temas / projetos |
| desktop | Windows (Zebar) | **niri + noctalia** (Wayland), ver o [README da raiz](../README.md#arch-nativo-niri--noctalia); configs em `linux/` |
| workspace tmux | `.local/bin/workspace` | sobe a sessão `workspace` em tmux puro ao abrir o shell (sem tmuxp) (alias `dev` chama o mesmo script); `workspace2.yaml`/`workspace-lite.yaml` são só referência do layout antigo do tmuxp |

Passo a passo no notebook:

```sh
git clone git@github.com:oxid-moon/regolith.git ~/repo/regolith
cd ~/repo/regolith && ./install.sh     # pacman (inclui desktop-arch.txt: niri, noctalia), rustup, plugins, theme e orbit
scripts/system-setup.sh   # login por greetd (pede sudo)
# depois, dentro do niri: theme set $(theme current)
```

`packages/desktop-arch.txt` e `desktop-aur.txt` são curadas à mão (desktop niri + noctalia); `native/pacman-explicit.txt` é só referência. Não é instalado automaticamente: docker (`usermod -aG docker`), asdf/phpenv/nvm — o `.zshrc` ignora o que não existir.
