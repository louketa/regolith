# regolith

[Português](README.pt-BR.md)

A dashboard for running my dev day without leaving the keyboard: it starts and stops the services of each project,
shows what my Claude Code agents are up to, switches the theme of everything at once, and has a calculator, SSH and
a daily standup writer on the side.

It runs in the terminal (ratatui) and in a native window (wry, no Electron). Both sit on the same Rust backend, so
whatever exists in one exists in the other. The `$HOME` configs I use on WSL and on Arch come along with it.

The interface is in Portuguese, since it's built for me first.

![the window](docs/gifs/gui.gif)

<table>
<tr>
<td><img src="docs/gifs/inicio.gif" alt="TUI: start screen"></td>
<td><img src="docs/screenshots/gui-home.png" alt="GUI: home"></td>
</tr>
<tr><td align="center">terminal</td><td align="center">window</td></tr>
</table>

## Configure without editing files

The **Criar** tab (TUI and GUI) builds groups, systems, new tabs and SSH connections. Everything is stored as TOML in [`configuracoes/`](configuracoes/README.md), which git ignores; see `configuracoes/exemplos/`. The interface is in Portuguese.

## Systems

Each project is a folder with a `services.toml` that says how to start it, which port it uses and where the log goes.
In the terminal: `s` starts, `x` stops, `P`/`X` start or stop the whole project, `C` opens a bash in the service folder.
Anything one hub starts, any other hub (or the window) can see and stop.

![systems](docs/gifs/sistemas.gif)

![systems in the window](docs/screenshots/gui-systems.png)

## Mr Smith

The Claude Code agents that are running, one card per subject plus a small room drawn inside the terminal. Each desk
is a session: what was asked, which phase it's in (reading, editing, testing), how much context is used and whether
it's waiting on you. `h`/`l` switch sessions.

![mr smith in the window](docs/screenshots/gui-smith.png)

## Coding agents

`AGENTS.md` holds project instructions for Codex, Junie, Cursor CLI, and GitHub Copilot CLI; `GEMINI.md` imports the same content. Claude Code and other agents can also read a local `CLAUDE.md` when present. That local file may contain personal context and is not versioned.

Claude Code, Antigravity CLI, Cursor CLI, Codex CLI, and Copilot CLI have status lines for session and project information. The theme engine colors the terminal and agents with native integrations; the others inherit the terminal's ANSI colors. `restore.sh` selects the Regolith provider in Codex; restart the CLI after restoring. Junie CLI reads the shared instructions and inherits the terminal's ANSI colors, but does not provide a custom status line.

## Themes

46 palettes with live preview. Apply one and it all changes together: terminal, tmux, nvim, btop, lazygit, the
window, the Windows sidebar (Zebar), Spotify and, on Arch, niri and noctalia.

![themes](docs/gifs/temas.gif)

| | |
|---|---|
| ![dracula](docs/screenshots/tema-dracula.png) | ![nord](docs/screenshots/tema-nord.png) |
| ![gruvbox](docs/screenshots/tema-gruvbox-dark.png) | ![catppuccin](docs/screenshots/tema-catppuccin-mocha.png) |

## WTF

A dashboard laid out by a `wtf.toml`: calendar, CPU and memory, notes, URL checks, command output.
Without the file you get a default layout.

<table>
<tr>
<td><img src="docs/screenshots/home.png" alt="WTF in the terminal"></td>
<td><img src="docs/screenshots/gui-wtf.png" alt="WTF in the window"></td>
</tr>
</table>

## The rest

`/` (or `Ctrl+K` in the window) searches everything: screens, services, hosts, themes.

![palette](docs/gifs/paleta.gif)

<table>
<tr>
<td><img src="docs/screenshots/calc.png" alt="calculator"></td>
<td><img src="docs/screenshots/gui-calc.png" alt="calculator in the window"></td>
</tr>
<tr>
<td><img src="docs/screenshots/ssh.png" alt="ssh"></td>
<td><img src="docs/screenshots/gui-gpu.png" alt="gpu in the window"></td>
</tr>
<tr><td align="center">calculator and SSH</td><td align="center">calculator and GPU (WSL only, talks to a daemon on Windows)</td></tr>
</table>

Everything in these images is made up (`acme`, `example.com`). They come from scripts that run the hub with a fake
`$HOME`: `crater/scripts/tour.sh` and `gifs.sh` for the terminal, `gui-shots.sh` for the window (headless Chromium,
no window opens).

## Install

```bash
git clone https://github.com/oxid-moon/regolith.git ~/repo/regolith
~/repo/regolith/install.sh
```

`install.sh` shows what it's going to install and asks before any `sudo`: packages, Rust, oh-my-zsh, tmux and nvim
plugins. Then it builds `hub` and `theme`. Any file it overwrites is copied to `~/.orbit-backup-<date>` first.

Optional:

- `install.sh --gui` builds the window (on WSL it becomes an `.exe` with a desktop shortcut).
- `orbit/windows/install-shell.sh` installs the Zebar sidebar on Windows.
- `scripts/system-setup.sh` swaps the Arch login screen (greetd), with sudo and a confirmation.

Tested on Arch (native and WSL). On Debian/Ubuntu `deps.sh` gives it a try, no promises.

## Configuration

Everything lives in `~/.config/regolith/`:

| File | What for |
|---|---|
| `projects/<name>/services.toml` | the services of each project (there's an example in `crater/projects/exemplo`) |
| `wtf.toml` | dashboard layout |
| `ssh.toml` | hosts for the SSH tab |
| `settings.toml` | start screen, animations, hidden services and extra features |

Some features only show up if you turn them on, because they only make sense on my hardware:

```toml
# ~/.config/regolith/settings.toml
nome = "Ana"              # shown in the window's greeting
recursos = ["pstates"]    # GPU P-states tab
```

Bots show up on their own when there's a `bots.toml`.

### Private folder

What's only mine (work projects, keys, Claude Code profiles) isn't in this repo. It lives in a `regolith-private`
folder, which regolith looks for on the desktop or in `REGOLITH_PRIVATE`. If it exists, `restore.sh` applies it on
top of what's here. If it doesn't, everything works with the defaults.

```
regolith-private/
├── home/        on top of orbit/home (e.g. .zshrc.local, .gitconfig.local)
├── paths.txt    what the backup brings from $HOME into home/
├── chaves/      tokens, outside git; restored with mode 600
├── chaves.txt   which files are keys
├── projects/    becomes ~/.config/regolith/projects
└── claude/      Claude Code profiles
```

You can use the same setup: create the folder, put your files in it and run `scripts/restore.sh`.

## Across machines

| Command | What it does |
|---|---|
| `hub-sync` | pulls the repo (and the private folder), rebuilds if code changed, reapplies configs if they changed |
| `hub-sync push` | copies `$HOME` into the repo and the private folder, shows the diff and asks before committing |
| `hub-sync status` | what's ahead or behind on each side |

`push` refuses to delete files from the repo (machine out of date) and to commit anything that looks like a token.

## Native Arch

niri (scrolling columns of windows), noctalia (bar, launcher, notifications), greetd and alacritty.
The config is in `orbit/linux/` and only applies outside WSL. The theme reaches niri, noctalia and GTK through the
same `theme set`. After the first login, run `theme set $(theme current)` once.

## Layout

```
crater/
├── src/            the hub (terminal)
├── crates/
│   ├── core/       data and rules, no drawing (shared by terminal and window)
│   ├── gui-api/    regolith-api: the core as line-delimited JSON
│   ├── services/   start, stop and check services
│   ├── mod-gpu/    GPU tab (WSL + daemon on Windows)
│   └── theme/      the theme engine
├── gui/            the window (wry + HTML/CSS, no frontend build)
└── scripts/        window build, README gifs and screenshots
orbit/
├── home/           goes to $HOME
├── linux/          native Arch only
├── windows/        WezTerm, Zebar and the Windows watcher
└── themes/         each theme exported as an nvim plugin
scripts/            install, restore, backup, hub-sync
```

## License

GPL-3.0 (see `LICENSE`). The openbox scripts in `orbit/linux/home/.config/openbox/scripts` come from [Archcraft](https://github.com/archcraft-os), by adi1090x, and keep his copyright.
