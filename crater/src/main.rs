// FUTURO(mr-smith): local-agent sources, tested but not wired to any tab yet (see the header of the module)
#[allow(dead_code)]
mod app;
mod bots_login;
mod bots_ui;
mod brain_ui;
mod calc_pad;
mod calc_tab;
mod calc_ui;
mod daily_tab;
mod daily_ui;
mod dyn_tab;
mod gfx;
mod home_tab;
mod home_ui;
mod mini;
mod palette;
mod palette_src;
mod palette_ui;
mod projects;
mod prospect_ui;
mod session;
mod settings_ui;
mod shell;
mod shell_ui;
mod slide;
mod ssh_ui;
mod start_ui;
mod studio;
mod studio_ui;
mod themes;
mod transition;
mod ui;
mod zoom;

// módulos de dados compartilhados com a GUI: continuam acessíveis como `crate::home_src` etc.
pub(crate) use regolith_core::{
    bots_tab, calc_src, daily_src, home_cfg, home_src, inspect, ssh_tab,
};

use anyhow::Context;
use app::{App, Tab, host_cursor_style};
use ratatui::DefaultTerminal;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind,
};
use ratatui::layout::Rect;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use transition::Transition;

const HELP: &str = "uso: hub [home|wtf|sistemas|daily|calc|agentes|smith|ssh|gpu|qwen] [--project <nome>] [--config <services.toml>] [--root <pasta>]\n\
  --project projeto em $HUB_TUI_PROJECTS (padrão ~/.config/regolith/projects)/<nome>/ (repetível; sem --project, carrega todos)\n\
  aba     aba inicial (padrão: início (tela de início); wtf abre o dashboard nativo configurado em ~/.config/regolith/wtf.toml; s abre os sistemas; daily abre a daily (commits e work items do último dia útil, escrita pelo claude); gpu/qwen abrem a aba MODOS na seção; fora do WSL ela só mostra um aviso); [ e ] alternam as abas, ? mostra a ajuda, / ou Ctrl+P buscam qualquer tela, ferramenta ou sistema, t abre os temas\n\
  --config  registro dos sistemas (padrão: $HUB_TUI_CONFIG ou ~/.config/regolith/services.toml)\n\
  --root    base dos 'cwd' relativos (padrão: pasta atual)\n\
  --tabs    pasta com os manifestos *.toml das abas dinâmicas (padrão: $HUB_TUI_TABS ou ~/.config/regolith/tabs)\n\
  config  só a tela de configurações; fechar sai\n\
  mini  painel compacto (hardware, sistemas locais, atalhos); o `hub-mini on` o mantém em cada janela do tmux\n\
  bots-login [ambiente]  gera o admin_token da aba BOTS (padrão: prod; arquivo ~/.config/regolith/bots-<ambiente>.toml)\n\
  teclas: j/k mover, s iniciar, x parar, o abrir, q sair";

fn home() -> anyhow::Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .context("HOME não definido")
}

/// The tab (and Modos section) a `settings.toml` start screen key opens; same keys the command line takes.
fn start_screen(key: &str) -> (Tab, Option<mod_gpu::Tab>) {
    match key {
        "wtf" => (Tab::Home, None),
        "smith" => (Tab::Smith, None),
        "sistemas" => (Tab::Systems, None),
        "gpu" => (Tab::Modos, Some(mod_gpu::Tab::Gpu)),
        "daily" => (Tab::Daily, None),
        "ssh" => (Tab::Ssh, None),
        "prospeccao" => (Tab::Prospect, None),
        "megabrain" => (Tab::Brain, None),
        "calc" => (Tab::Calc, None),
        "criar" => (Tab::Studio, None),
        _ => (Tab::Start, None),
    }
}

fn main() -> anyhow::Result<()> {
    // first run after the renames hub-tui -> oxid-moon -> regolith: moves the runtime folders (see the `paths` crate)
    if let Ok(h) = home() {
        paths::migrate(&h);
    }
    let mut tab = Tab::Start;
    let mut tab_given = false;
    let mut only_config = false;
    let mut modo_section = None;
    let mut config = std::env::var_os("HUB_TUI_CONFIG").map(PathBuf::from);
    let mut explicit_config = config.is_some();
    let mut tabs_dir = std::env::var_os("HUB_TUI_TABS").map(PathBuf::from);
    let mut wanted: Vec<String> = Vec::new();
    let mut root = std::env::current_dir()?;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "home" => (tab, tab_given) = (Tab::Start, true),
            "wtf" => (tab, tab_given) = (Tab::Home, true),
            "sistemas" => (tab, tab_given) = (Tab::Systems, true),
            "agentes" | "agents" | "smith" => (tab, tab_given) = (Tab::Smith, true),
            "ssh" => (tab, tab_given) = (Tab::Ssh, true),
            "prospeccao" => (tab, tab_given) = (Tab::Prospect, true),
            "megabrain" => (tab, tab_given) = (Tab::Brain, true),
            "daily" => (tab, tab_given) = (Tab::Daily, true),
            "calc" | "calculadora" => (tab, tab_given) = (Tab::Calc, true),
            "criar" => (tab, tab_given) = (Tab::Studio, true),
            "gpu" => (tab, modo_section, tab_given) = (Tab::Modos, Some(mod_gpu::Tab::Gpu), true),
            "pstates" | "p-states" => {
                (tab, modo_section, tab_given) = (Tab::Modos, Some(mod_gpu::Tab::Pstates), true)
            }
            "qwen" => (tab, modo_section, tab_given) = (Tab::Modos, Some(mod_gpu::Tab::Qwen), true),
            "--config" => {
                config = Some(args.next().context("--config pede um caminho")?.into());
                explicit_config = true;
            }
            "--project" => wanted.push(args.next().context("--project pede um nome")?),
            "--tabs" => tabs_dir = Some(args.next().context("--tabs pede um caminho")?.into()),
            "--root" => root = args.next().context("--root pede um caminho")?.into(),
            "mini" => return mini::run(&home()?),
            "config" => (only_config, tab_given) = (true, true),
            "bots-login" => {
                let env = args.next();
                return bots_login::run(env.as_deref());
            }
            "-h" | "--help" => return Ok(println!("{HELP}")),
            other => anyhow::bail!("argumento desconhecido: {other}\n{HELP}"),
        }
    }
    let home = home()?;
    // settings shared with the GUI; a screen named on the command line wins over the configured start screen
    let settings_file = regolith_core::settings::path(&home);
    let settings = regolith_core::settings::Settings::load(&settings_file);
    if !tab_given {
        (tab, modo_section) = start_screen(&settings.inicio);
    }
    let log_dir = paths::cache_dir(&home);
    let projects_dir = std::env::var_os("HUB_TUI_PROJECTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| paths::conf_file(&home, "projects"));
    let explicit = config.is_some() || tabs_dir.is_some();
    // A registry/tabs folder of one's own (flags, env or the config folder) joins without a project label.
    let config = config.unwrap_or_else(|| paths::conf_file(&home, "services.toml"));
    let tabs_dir = tabs_dir.unwrap_or_else(|| paths::conf_file(&home, "tabs"));
    // the editor calls this again after saving
    let load = move || -> anyhow::Result<projects::Loaded> {
        let mut loaded = projects::Loaded::default();
        // Bare `hub` shows every project; naming projects or giving a registry narrows it.
        let names = if wanted.is_empty() && !explicit {
            projects::list(&projects_dir)
        } else {
            wanted.clone()
        };
        for name in &names {
            loaded.add_project(&projects_dir, name, &root, &log_dir)?;
        }
        // an explicit --config must exist; the default one is optional (`hub gpu` works without any registry)
        let config_ok = config.exists() || explicit_config;
        loaded.add(
            "",
            config_ok.then_some(config.as_path()),
            &tabs_dir,
            &root,
            &log_dir,
        )?;
        Ok(loaded)
    };
    let loaded = load()?;

    let mut app = App::new(loaded.services, tab, loaded.manifests);
    app.settings = settings;
    app.settings_file = Some(settings_file);
    app.mic_home = Some(home.clone());
    app.groups = regolith_core::groups::Groups::load(&home);
    app.reloader = Some(Box::new(load));
    app.select_start_group();
    app.apply_hidden();
    app.apply_features();
    if only_config {
        app.open_settings_only();
    }
    app.ssh = ssh_tab::SshTab::load(&ssh_tab::config_path(&home), &home);
    if let Some(section) = modo_section {
        app.open_modo(section);
    }
    let mut terminal = ratatui::init();
    let result = run(&mut terminal, &mut app);
    let _ = ratatui::crossterm::execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    // a program killed mid-way (nvim in insert mode) cannot put the user's cursor shape back
    let _ = ratatui::crossterm::execute!(std::io::stdout(), host_cursor_style(0));
    // Same contract as the old web hub: what we started dies with us, containers stay up.
    app.shutdown();
    result
}

/// Redraw at least this often even when nothing happened (status probes, clocks, logs).
const IDLE_REDRAW: Duration = Duration::from_millis(200);
/// The Início logo shader animates, so that tab redraws faster.
const START_REDRAW: Duration = Duration::from_millis(90);
/// Spinner pace on the "opening…" card (the loop itself polls much faster in a session tab).
const SPLASH_REDRAW: Duration = Duration::from_millis(60);
/// How long to wait for input while an embedded program is on screen: short, so its output shows up
/// right after a key press instead of at the next idle redraw.
const SESSION_POLL: Duration = Duration::from_millis(4);

fn run(terminal: &mut DefaultTerminal, app: &mut App) -> anyhow::Result<()> {
    let mut last_draw = Instant::now() - IDLE_REDRAW;
    let mut last_generation = u64::MAX;
    let mut dirty = true;
    // HUB_NO_ANIM stays as the override; the CONFIG screen toggles `settings.animacoes` while running
    let anim_env = std::env::var_os("HUB_NO_ANIM").is_none();
    let mut animate = anim_env && app.settings.animacoes;
    let (mut shown_tab, mut last_frame, mut slide) = (app.tab, None::<Buffer>, None::<Transition>);
    // the hub opens with the same zoom as entering a tool, growing out of a blank screen
    if animate {
        let size = terminal.size()?;
        slide = Some(Transition::opening(
            Rect::new(0, 0, size.width, size.height),
            app.modo.theme().accent,
        ));
    }
    let mut was_splash = false;
    let mut cursor_style = 0u8;
    // clicks are only reported on Mr Smith, so every other tab keeps the terminal's own text selection
    let mut mouse_on = false;
    while !app.quit {
        animate = anim_env && app.settings.animacoes;
        if app.wants_mouse() != mouse_on {
            mouse_on = app.wants_mouse();
            let out = &mut std::io::stdout();
            let _ = if mouse_on {
                ratatui::crossterm::execute!(out, EnableMouseCapture)
            } else {
                ratatui::crossterm::execute!(out, DisableMouseCapture)
            };
        }
        let size = terminal.size()?;
        // a lit calculator key needs a frame when it lights up and another when it goes out
        let was_lit = app.calc.lit().is_some();
        app.tick((size.width, size.height));
        dirty |= was_lit || app.calc.lit().is_some();
        if app.tab != shown_tab {
            let accent = app.modo.theme().accent;
            slide = last_frame
                .clone()
                .filter(|_| animate)
                .map(|from| Transition::between(&app.tabs, shown_tab, app.tab, from, accent));
            shown_tab = app.tab;
            dirty = true;
        }
        if slide.as_ref().is_some_and(Transition::done) {
            slide = None;
            dirty = true;
        }
        // the "opening…" card gives way to the app it was waiting for: the app zooms in over it
        let splash = app.splash_visible();
        if was_splash && !splash && slide.is_none() {
            let accent = app.modo.theme().accent;
            slide = last_frame
                .clone()
                .filter(|_| animate)
                .map(|from| Transition::zoom_in(from, accent));
            dirty = true;
        }
        was_splash = splash;
        let menu_growing = app.menu.as_ref().is_some_and(|m| m.animating());
        let spinning = (app.tab == app::Tab::Systems && app.syncing())
            || (app.tab == app::Tab::Home && app.home.loading())
            || app.palette_loading();
        dirty |= slide.is_some()
            || menu_growing
            || spinning
            || (splash && last_draw.elapsed() >= SPLASH_REDRAW);
        let idle = if app.tab == app::Tab::Start {
            START_REDRAW
        } else if app.tab == app::Tab::Smith && home_ui::office_animating() {
            Duration::from_millis(50)
        } else if gfx::active() {
            Duration::from_millis(gfx::frame_ms())
        } else {
            IDLE_REDRAW
        };
        let generation = app.visible_session_generation();
        if dirty || generation != last_generation || last_draw.elapsed() >= idle {
            let frame = terminal.draw(|f| {
                ui::draw(f, app);
                if let Some(s) = &slide {
                    s.apply(f.buffer_mut());
                }
            })?;
            last_frame = Some(frame.buffer.clone());
            (last_draw, last_generation, dirty) = (Instant::now(), generation, false);
            // pictures a card asked for go over its blank cells; one that went away needs a full repaint
            if gfx::enabled() && gfx::flush(&mut std::io::stdout())? {
                terminal.clear()?;
                dirty = true;
            }
        }
        // the program on screen picks its cursor shape (nvim: a bar in insert mode); the hub passes it on
        let wanted = app.visible_cursor_style();
        if wanted != cursor_style {
            ratatui::crossterm::execute!(std::io::stdout(), host_cursor_style(wanted))?;
            cursor_style = wanted;
        }
        let wait = if slide.is_some() || menu_growing {
            Duration::from_millis(8)
        } else if matches!(app.tab, app::Tab::Session(_)) || app.shell.is_some() {
            SESSION_POLL
        } else {
            Duration::from_millis(50)
        };
        // take every pending event before drawing again, so held keys do not queue up behind frames
        let mut ready = event::poll(wait)?;
        while ready && !app.quit {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => app.on_key(key),
                Event::Mouse(m) => app.on_mouse(m),
                _ => {}
            }
            dirty = true;
            ready = event::poll(Duration::ZERO)?;
        }
    }
    Ok(())
}
