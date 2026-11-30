use crate::bots_tab::{self, BotsTab};
use crate::calc_tab::{CalcTab, Out as CalcOut};
use crate::daily_tab::{self, DailyTab};
use crate::dyn_tab::{self, DynMsg, DynTab};
use crate::home_cfg;
use crate::home_tab::{self, HomeTab};
use crate::inspect::{self, Launch, Tool};
use crate::palette::{self, Action, Catalog, Outcome, Palette, PanelInfo};
use crate::palette_src;
use crate::session::Session;
use crate::shell::Shell;
use crate::ssh_tab::SshTab;
use crate::themes::Themes;
use bot_worker::http::{Curl, CurlFetch};
use dynamic::{LoadError, Manifest};
use mod_gpu::{Msg, Popup, Shared, Tab as ModoTab};
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use regolith_core::groups::Groups;
use services::{Service, State, Status};
use std::collections::HashSet;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// An answer of the palette's `AB#` / `@` search: the query it was for, and the entries or why it failed.
type PaletteReply = (palette::Query, Result<Vec<palette::Entry>, String>);

/// How often the bots panel asks the API while it is just on screen (focused, it uses `bots_tab::REFRESH`).
const BOTS_REFRESH_IDLE: Duration = Duration::from_secs(30);
const REFRESH_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    /// Launcher screen (logo + menu): the first tab.
    Start,
    /// Native wtf dashboard (`wtf.toml`): the second tab.
    Home,
    /// Mega Brain: o microfone que age como atalho do computador.
    Brain,
    Systems,
    /// MODO GPU / MODO QWEN as two sections of one tab.
    Modos,
    /// Not in the tab strip: opened with `t` from Systems, `t`/`q` go back.
    Themes,
    /// Mr Smith: the Claude Code agents dashboard (a second `HomeTab`).
    Smith,
    /// Connections of `ssh.toml`; Enter opens one in an embedded session.
    Ssh,
    /// Leads, aprovação e disparo (recurso `prospeccao`).
    Prospect,
    /// The daily: commits and work items since the last workday, written up by `claude -p`.
    Daily,
    /// Not in the tab strip: opened with `K`, owns every key (letters are the expression), `Esc` goes back to Início.
    Calc,
    /// Not in the tab strip: opened with `,`; `Esc`/`q`/`,` go back (the settings shared with the GUI).
    Settings,
    /// Editor de configuração (grupos, sistemas, abas, SSH, arquivos).
    Studio,
    /// Index into `App::dyn_tabs`.
    Dynamic(usize),
    /// Index into `App::sessions` (an embedded lazygit/lazydocker).
    Session(usize),
}

/// The tools of the "open in…" menu (`m` on a system) and the key of each, also used on the Início.
pub const MENU_TOOLS: [(Tool, char); 7] = [
    (Tool::Lazygit, 'g'),
    (Tool::Lazydocker, 'd'),
    (Tool::Nvim, 'n'),
    (Tool::Pgcli, 'c'),
    (Tool::Lazysql, 'l'),
    (Tool::Atac, 'i'),
    (Tool::Whatsapp, 'z'),
];

/// "Open in..." popup for the selected system.
pub struct Menu {
    pub service: usize,
    pub selected: usize,
    pub items: Vec<(Tool, Result<Launch, String>)>,
    pub opened: Instant,
}

/// One visible line of the Systems list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// Project header; holds the index of the project's first system.
    Header(usize),
    Service(usize),
}

/// Sub-tab of the Systems list: index into the groups of `modos.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group(pub usize);

/// The two groups of the default registry (no `modos.toml`).
#[cfg(test)]
#[allow(non_upper_case_globals)]
impl Group {
    pub const Prod: Group = Group(0);
    pub const Local: Group = Group(1);
}

#[cfg(test)]
pub fn group_of(project: &str) -> Group {
    Group(Groups::default().of(project, ""))
}

#[cfg(test)]
pub fn rows(projects: &[&str], collapsed: &HashSet<String>, group: Group) -> Vec<Row> {
    let shown: Vec<usize> = (0..projects.len())
        .filter(|&i| group_of(projects[i]) == group)
        .collect();
    let mine: Vec<&str> = shown.iter().map(|&i| projects[i]).collect();
    rows_of(&mine, collapsed)
        .into_iter()
        .map(|r| match r {
            Row::Header(i) => Row::Header(shown[i]),
            Row::Service(i) => Row::Service(shown[i]),
        })
        .collect()
}

/// Visible rows of the systems on screen, grouped by project (in order); collapsed projects keep only their header.
pub fn rows_of(projects: &[&str], collapsed: &HashSet<String>) -> Vec<Row> {
    let mut out = Vec::new();
    let mut last = None;
    for (i, p) in projects.iter().enumerate() {
        if last != Some(*p) {
            last = Some(*p);
            out.push(Row::Header(i));
        }
        if !collapsed.contains(*p) {
            out.push(Row::Service(i));
        }
    }
    out
}

/// Which panel of the Systems tab has the keyboard: the systems list, or the bots panel under it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Focus {
    Systems,
    Bots,
}

impl Focus {
    pub fn other(self) -> Self {
        match self {
            Focus::Systems => Focus::Bots,
            Focus::Bots => Focus::Systems,
        }
    }
}

pub struct App {
    pub tab: Tab,
    pub focus: Focus,
    pub modo: mod_gpu::App,
    /// Running inside WSL: the only place the GPU/QWEN daemon exists.
    pub wsl: bool,
    /// Running inside tmux: Claude, nvim and spotatui then open in a new tmux window instead of an embedded
    /// session. Only `new` turns it on (from `$TMUX`), so tests never touch the real tmux.
    pub in_tmux: bool,
    /// The original message of the MODOS 404 card (native Linux) is expanded.
    pub modo_error_open: bool,
    modo_rx: Receiver<Msg>,
    pub tabs: Vec<Tab>,
    pub dyn_tabs: Vec<DynTab>,
    pub sessions: Vec<Session>,
    pub themes: Themes,
    pub bots: BotsTab,
    pub ssh: SshTab,
    pub prospect: crate::prospect_ui::ProspectTab,
    pub brain_tab: crate::brain_ui::BrainTab,
    pub daily: DailyTab,
    pub calc: CalcTab,
    /// Command palette (`/`, Ctrl+P) while it is open.
    pub palette: Option<Palette>,
    palette_tx: Sender<PaletteReply>,
    palette_rx: Receiver<PaletteReply>,
    palette_tokens: Arc<palette_src::Tokens>,
    /// What the palette would open or copy, recorded instead of done so the tests never open a browser.
    #[cfg(test)]
    pub effects: Vec<String>,
    daily_fetch: Arc<CurlFetch>,
    daily_tx: Sender<daily_tab::Msg>,
    daily_rx: Receiver<daily_tab::Msg>,
    pub home: HomeTab,
    pub smith: HomeTab,
    home_fetch: Arc<CurlFetch>,
    home_tx: Sender<home_tab::Msg>,
    home_rx: Receiver<home_tab::Msg>,
    smith_tx: Sender<home_tab::Msg>,
    smith_rx: Receiver<home_tab::Msg>,
    /// Tab to return to when the themes screen closes.
    themes_from: Tab,
    /// Shared with the GUI (`regolith-core::settings`); `main` loads the real file, tests keep the defaults.
    pub settings: regolith_core::settings::Settings,
    /// Where the settings are saved; `None` = do not write (tests).
    pub settings_file: Option<std::path::PathBuf>,
    /// Home onde procurar as marcas do microfone; `None` (testes) esconde a linha.
    pub mic_home: Option<std::path::PathBuf>,
    pub settings_sel: usize,
    /// Zebar (sidebar do Windows), when it exists on this machine: `(ligado, rodando agora)`. Read when CONFIG opens.
    pub settings_zebar: Option<(bool, bool)>,
    /// Microfone sempre ligado; `None` onde o motor na placa não foi instalado.
    pub settings_mic: Option<bool>,
    pub settings_status: Option<(String, bool)>,
    /// Opened by `hub config`: leaving CONFIG leaves the hub.
    quit_on_settings_close: bool,
    settings_from: Tab,
    /// Help overlay (`?`) is on screen.
    pub help: bool,
    bots_envs: bots_tab::Envs,
    /// Some `bots*.toml` exists (read once): without it, and without `bots` in `recursos`, the panel is not drawn.
    bots_configured: bool,
    bots_api: Option<Arc<Curl>>,
    bots_tx: Sender<bots_tab::Msg>,
    // replaced on an environment switch, so replies of the old one are dropped
    bots_rx: Receiver<bots_tab::Msg>,
    pub menu: Option<Menu>,
    /// The bash popup (`C` in Systems), open over the screen while it is `Some`.
    pub shell: Option<Shell>,
    /// Terminal size (cols, rows) from the run loop; sessions fill all but the strip and help rows.
    term_size: (u16, u16),
    theme_marker: Option<String>,
    theme_polled: Instant,
    dyn_tx: Sender<DynMsg>,
    dyn_rx: Receiver<DynMsg>,
    pub services: Vec<Arc<Service>>,
    pub selected: usize,
    /// The cursor sits on the header of `services[selected]`'s project instead of on the system.
    pub on_header: bool,
    /// Sub-tab of the Systems list in view; the cursor never rests on a system of the other one.
    pub group: Group,
    /// Sub-tabs of Sistemas (`modos.toml`).
    pub groups: Groups,
    /// Rereads the registry from disk (set by `main`); the editor calls it after saving.
    pub reloader: Option<Box<dyn Fn() -> anyhow::Result<crate::projects::Loaded>>>,
    pub studio: crate::studio::Studio,
    /// Projects folded in the Systems list.
    pub collapsed: HashSet<String>,
    /// Project awaiting a y/n before all of its systems are stopped.
    pub confirm_stop: Option<String>,
    /// One-line feedback for the Systems tab; cleared on the next key.
    pub notice: Option<String>,
    /// Selected row of the Início menu.
    pub start_sel: usize,
    /// Claude account popup of the Início (index into `start_ui::CLAUDE_MODES`); `None` = closed.
    pub claude_menu: Option<usize>,
    pub quit: bool,
    statuses: Arc<Mutex<Vec<Status>>>,
    refreshing: Arc<Mutex<bool>>,
    last_refresh: Instant,
}

impl Menu {
    const GROW: Duration = Duration::from_millis(180);

    /// 0..=1 while the popup is still growing open (eased out), 1 once settled.
    pub fn grow(&self) -> f32 {
        let t = (self.opened.elapsed().as_secs_f32() / Self::GROW.as_secs_f32()).min(1.0);
        1.0 - (1.0 - t).powi(3)
    }

    pub fn animating(&self) -> bool {
        self.opened.elapsed() < Self::GROW
    }
}

impl App {
    pub fn new(
        services: Vec<Arc<Service>>,
        tab: Tab,
        manifests: Vec<(String, Result<Manifest, LoadError>)>,
    ) -> Self {
        let mut app = Self::with_env(services, tab, manifests, theme_engine::env::is_wsl());
        app.in_tmux = std::env::var_os("TMUX").is_some();
        app
    }

    /// `wsl` is injected so tests do not depend on the machine they run on.
    pub fn with_env(
        services: Vec<Arc<Service>>,
        tab: Tab,
        manifests: Vec<(String, Result<Manifest, LoadError>)>,
        wsl: bool,
    ) -> Self {
        let (home, config_error) = match home_cfg::load(&home_cfg::config_path()) {
            Ok(cfg) => (cfg, None),
            Err(e) => (home_cfg::Config::default(), Some(e.to_string())),
        };
        let mut app = Self::with_home(
            services,
            tab,
            manifests,
            wsl,
            HomeTab::new(home, config_error),
        );
        app.smith = smith_tab(&home_cfg::smith_config_path());
        app
    }

    /// Like `with_env` with the Home already built, so tests do not read the user's `wtf.toml`.
    pub fn with_home(
        services: Vec<Arc<Service>>,
        tab: Tab,
        manifests: Vec<(String, Result<Manifest, LoadError>)>,
        wsl: bool,
        home: HomeTab,
    ) -> Self {
        let mut services = services;
        services::sort_by_group(
            &mut services,
            &regolith_core::products::registered(&home_dir()),
        );
        // probing ports blocks (300 ms each when nothing answers): the first frame shows placeholders
        // and the first refresh, due right away, fills them in off the UI thread
        let statuses = services.iter().map(|s| s.pending_status()).collect();
        let (tx, modo_rx) = mpsc::channel();
        let shared = Arc::new(Shared::default());
        let modo = mod_gpu::App::new(ModoTab::Gpu, tx.clone(), shared.clone(), wsl);
        if wsl {
            mod_gpu::spawn_workers(tx, shared);
        }
        let dyn_tabs: Vec<DynTab> = dyn_tab::group(manifests);
        let tabs = Vec::new();
        let (dyn_tx, dyn_rx) = mpsc::channel();
        let (bots_tx, bots_rx) = mpsc::channel();
        let bots_envs = bots_tab::Envs::discover();
        let (bots, bots_api) = bots_envs.open();
        let (smith_tx, smith_rx) = mpsc::channel();
        let (home_tx, home_rx) = mpsc::channel();
        let (daily_tx, daily_rx) = mpsc::channel();
        let (palette_tx, palette_rx) = mpsc::channel();
        let mut app = Self {
            in_tmux: false,
            tab: Tab::Systems,
            modo,
            wsl,
            modo_error_open: false,
            modo_rx,
            tabs,
            dyn_tabs,
            sessions: Vec::new(),
            themes: Themes::new(),
            bots,
            ssh: SshTab::default(),
            prospect: Default::default(),
            brain_tab: Default::default(),
            daily: DailyTab::default(),
            calc: CalcTab::default(),
            palette: None,
            palette_tx,
            palette_rx,
            palette_tokens: Arc::new(palette_src::Tokens::default()),
            #[cfg(test)]
            effects: Vec::new(),
            daily_fetch: Arc::new(CurlFetch::default()),
            daily_tx,
            daily_rx,
            home,
            home_fetch: Arc::new(CurlFetch::default()),
            home_tx,
            home_rx,
            smith: HomeTab::new(home_cfg::Config::smith(), None),
            smith_tx,
            smith_rx,
            themes_from: Tab::Start,
            settings: Default::default(),
            settings_file: None,
            mic_home: None,
            settings_sel: 0,
            settings_zebar: None,
            settings_mic: None,
            settings_status: None,
            quit_on_settings_close: false,
            settings_from: Tab::Start,
            help: false,
            bots_configured: bots_envs.list.iter().any(|e| e.path.exists()),
            bots_envs,
            bots_api: bots_api.map(Arc::new),
            bots_tx,
            bots_rx,
            menu: None,
            shell: None,
            term_size: (100, 30),
            theme_marker: theme_marker(),
            theme_polled: Instant::now(),
            dyn_tx,
            dyn_rx,
            services,
            selected: 0,
            on_header: false,
            groups: Groups::default(),
            reloader: None,
            studio: Default::default(),
            group: Group(Groups::default().rest()),
            collapsed: HashSet::new(),
            confirm_stop: None,
            focus: Focus::Systems,
            notice: None,
            start_sel: 0,
            claude_menu: None,
            quit: false,
            statuses: Arc::new(Mutex::new(statuses)),
            refreshing: Arc::new(Mutex::new(false)),
            last_refresh: Instant::now() - REFRESH_EVERY,
        };
        app.rebuild_tabs();
        app.select_start_group();
        app.set_tab(tab);
        app
    }

    /// The group of system `i`.
    pub fn group_at(&self, i: usize) -> Option<Group> {
        let s = self.services.get(i)?;
        Some(Group(self.groups.of_mode(s.project(), s.id(), s.mode())))
    }

    /// Opens on the catch-all group (Local), or on the first one with systems when it is empty.
    pub fn select_start_group(&mut self) {
        let has = |g: usize| (0..self.services.len()).any(|i| self.group_at(i) == Some(Group(g)));
        let rest = self.groups.rest();
        let group = if has(rest) {
            rest
        } else {
            (0..self.groups.len()).find(|&g| has(g)).unwrap_or(rest)
        };
        self.select_group(Group(group));
    }

    /// The next sub-tab, wrapping.
    fn next_group(&self, step: usize) -> Group {
        Group((self.group.0 + step) % self.groups.len().max(1))
    }

    /// After the editor changes files: groups, systems, tabs, SSH and the WTF are read again.
    pub fn reload_config(&mut self) -> anyhow::Result<()> {
        let home = home_dir();
        self.groups = Groups::load(&home);
        self.ssh.reload();
        if let Some(load) = &self.reloader {
            let loaded = load()?;
            self.services = services::merge(&self.services, loaded.services);
            services::sort_by_group(
                &mut self.services,
                &regolith_core::products::registered(&home),
            );
            *self.statuses.lock().unwrap_or_else(|e| e.into_inner()) =
                self.services.iter().map(|s| s.pending_status()).collect();
            // a probe still running holds the old list: its answer goes to the old mutex
            let fresh = self.services.iter().map(|s| s.pending_status()).collect();
            self.statuses = Arc::new(Mutex::new(fresh));
            self.refreshing = Arc::new(Mutex::new(false));
            self.dyn_tabs = dyn_tab::group(loaded.manifests);
            (self.dyn_tx, self.dyn_rx) = mpsc::channel();
        }
        self.menu = None;
        self.confirm_stop = None;
        self.collapsed.clear();
        (self.selected, self.on_header) = (0, false);
        self.rebuild_tabs();
        self.select_start_group();
        self.refresh_soon();
        Ok(())
    }

    fn rebuild_tabs(&mut self) {
        // MODOS is always listed; outside WSL it only shows the 404 card (no daemon there)
        // the themes screen is a shortcut (`t`), Início is hidden (`H` goes back to it) and the calculator is a
        // shortcut too (`K`; it owns `[` and `]`, so it could not be left through the cycle): none of them is a tab
        let mut fixed = vec![
            (Tab::Home, "wtf"),
            (Tab::Brain, "megabrain"),
            (Tab::Systems, "sistemas"),
            (Tab::Daily, "daily"),
            (Tab::Smith, "smith"),
            (Tab::Modos, "gpu"),
            (Tab::Ssh, "ssh"),
        ];
        if self.settings.has(regolith_core::prospect::FEATURE) {
            fixed.push((Tab::Prospect, "prospeccao"));
        }
        fixed.push((Tab::Studio, "criar"));
        // abas escondidas saem da faixa; a ordem escolhida (se houver) vence a padrão
        fixed.retain(|(_, k)| !self.settings.tab_hidden(k));
        if !self.settings.abas_ordem.is_empty() {
            let order = self.settings.tab_order();
            fixed.sort_by_key(|(_, k)| order.iter().position(|o| o == k));
        }
        self.tabs = fixed
            .into_iter()
            .map(|(t, _)| t)
            .chain((0..self.dyn_tabs.len()).map(Tab::Dynamic))
            .chain((0..self.sessions.len()).map(Tab::Session))
            .collect();
    }

    /// Output counter of the embedded program on screen (0 when the current tab is not a session);
    /// the run loop redraws as soon as it changes.
    pub fn visible_session_generation(&self) -> u64 {
        if let Some(sh) = &self.shell {
            return sh.term.generation();
        }
        match self.tab {
            Tab::Session(i) => self.sessions[i].term.as_ref().map_or(0, |t| t.generation()),
            _ => 0,
        }
    }

    /// The cursor shape (DECSCUSR number) the real terminal should have: the one the visible program asked for
    /// (nvim: a bar in insert mode), and the user's default everywhere else, even while the "opening…" card shows.
    pub fn visible_cursor_style(&self) -> u8 {
        if let Some(sh) = &self.shell {
            return sh.term.cursor_style();
        }
        match self.tab {
            Tab::Session(i) => {
                let s = &self.sessions[i];
                match &s.term {
                    Some(t) if !t.is_finished() && !s.splash_visible() => t.cursor_style(),
                    _ => 0,
                }
            }
            _ => 0,
        }
    }

    /// The Bots panel (under the systems list) has the keyboard.
    /// The Bots panel exists: there is a bots config, or the `bots` feature is on.
    pub fn bots_on(&self) -> bool {
        !self.settings.tab_hidden("bots") && (self.bots_configured || self.settings.has("bots"))
    }

    pub fn in_bots(&self) -> bool {
        self.tab == Tab::Systems && self.focus == Focus::Bots
    }

    /// The visible session is still showing its "opening…" card.
    pub fn splash_visible(&self) -> bool {
        matches!(self.tab, Tab::Session(i) if self.sessions[i].splash_visible())
    }

    pub fn tab_label(&self, tab: Tab) -> String {
        match tab {
            Tab::Start => "INÍCIO".into(),
            Tab::Home => "WTF".into(),
            Tab::Brain => "MEGA BRAIN".into(),
            Tab::Systems => "SISTEMAS".into(),
            Tab::Modos => "MODOS".into(),
            Tab::Themes => "TEMAS".into(),
            Tab::Smith => "MR SMITH".into(),
            Tab::Ssh => "SSH".into(),
            Tab::Prospect => "PROSPECÇÃO".into(),
            Tab::Daily => "DAILY".into(),
            Tab::Calc => "CALC".into(),
            Tab::Studio => "CRIAR".into(),
            Tab::Settings => "CONFIG".into(),
            Tab::Dynamic(i) => self.dyn_tabs[i].title.clone(),
            Tab::Session(i) => self.sessions[i].launch.label.clone(),
        }
    }

    /// Rows/cols left for an embedded program: everything except the tab strip and the help line. nvim has its
    /// own status line, so it keeps the help line's row too (the hub only draws over it while a command is pending).
    fn session_size(&self, tool: Tool) -> (u16, u16) {
        let reserved = if tool == Tool::Nvim { 1 } else { 2 };
        (self.term_size.1.saturating_sub(reserved), self.term_size.0)
    }

    fn set_tab(&mut self, tab: Tab) {
        if self.tab == Tab::Themes && tab != Tab::Themes {
            self.themes.restore(); // an unapplied preview must not outlive the tab
        }
        if tab == Tab::Themes && self.tab != Tab::Themes {
            self.themes.refresh();
        }
        if self.tab == Tab::Brain && tab != Tab::Brain {
            self.brain_tab.leave();
        }
        self.tab = tab;
        self.notice = None;
        if tab == Tab::Brain {
            self.brain_tab.enter(home_dir());
        }
        if tab == Tab::Studio {
            self.studio.open(home_dir());
        }
        if tab == Tab::Prospect {
            self.prospect.reload(home_dir());
        }
        self.dyn_tabs.iter_mut().for_each(|t| t.confirm = None);
        self.bots.confirm = None;
        // away from the modo tab the QWEN poll goes back to slow
        self.modo.set_visible(tab == Tab::Modos);
    }

    /// Opens the modo tab on one of its sections (`hub gpu` / `hub qwen`).
    pub fn open_modo(&mut self, section: ModoTab) {
        self.modo.set_tab(section);
        self.set_tab(Tab::Modos);
    }

    fn open_themes(&mut self) {
        if self.tab != Tab::Themes {
            self.themes_from = self.tab;
            self.set_tab(Tab::Themes);
        }
    }

    fn close_themes(&mut self) {
        self.set_tab(self.themes_from);
    }

    fn open_settings(&mut self) {
        if self.tab != Tab::Settings {
            self.settings_from = self.tab;
            // the GUI may have changed the file since the hub opened
            if let Some(file) = &self.settings_file {
                self.settings = regolith_core::settings::Settings::load(file);
            }
            self.settings_status = None;
            self.settings_sel = 0;
            self.settings_mic = self
                .mic_home
                .as_deref()
                .and_then(regolith_core::voz_conf::mic);
            self.settings_zebar = mod_gpu::winpath::zebar_installed().then(|| {
                (
                    mod_gpu::winpath::zebar_enabled(),
                    mod_gpu::winpath::zebar_running(),
                )
            });
            self.set_tab(Tab::Settings);
        }
    }

    pub fn settings_rows(&self) -> Vec<crate::settings_ui::Row> {
        crate::settings_ui::rows(self.settings_zebar.is_some(), self.settings_mic.is_some())
    }

    pub fn open_settings_only(&mut self) {
        self.open_settings();
        self.quit_on_settings_close = true;
    }

    fn studio_key(&mut self, key: KeyEvent) {
        if self.studio.on_key(key)
            && let Err(e) = self.reload_config()
        {
            self.studio.status = Some((format!("salvo, mas não recarregou: {e:#}"), false));
        }
    }

    /// Keys of the CONFIG screen: it owns every key, like the calculator.
    fn settings_key(&mut self, key: KeyEvent) {
        let ctrl_c =
            key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c');
        let tabs_at = self.settings_rows().len() + self.hide_targets().len();
        let n = tabs_at + regolith_core::settings::TABS.len();
        let mut step = 0i32;
        match key.code {
            _ if ctrl_c => self.quit = true,
            KeyCode::Esc | KeyCode::Char('q' | ',' | 'O') => {
                self.set_tab(self.settings_from);
                self.apply_hidden();
                self.rebuild_tabs();
                self.quit |= self.quit_on_settings_close;
            }
            // J/K sobem e descem a aba sob o cursor
            KeyCode::Char(c @ ('J' | 'K')) if self.settings_sel >= tabs_at => {
                let delta: isize = if c == 'J' { 1 } else { -1 };
                let key = self.settings.tab_order()[self.settings_sel - tabs_at];
                self.settings.move_tab(key, delta);
                let now = self.settings.tab_order().iter().position(|k| *k == key);
                self.settings_sel = tabs_at + now.unwrap_or(0);
                self.save_settings();
            }
            KeyCode::Char('j') | KeyCode::Down => self.settings_sel = (self.settings_sel + 1) % n,
            KeyCode::Char('k') | KeyCode::Up => self.settings_sel = (self.settings_sel + n - 1) % n,
            KeyCode::Char('h') | KeyCode::Left => step = -1,
            KeyCode::Enter | KeyCode::Char(' ' | 'l') | KeyCode::Right => step = 1,
            _ => {}
        }
        if step != 0 {
            self.change_setting(step);
        }
    }

    fn save_settings(&mut self) {
        if let Some(file) = &self.settings_file {
            self.settings_status = Some(match self.settings.save(file) {
                Ok(()) => ("salvo".into(), true),
                Err(e) => (format!("não consegui salvar: {e:#}"), false),
            });
        }
    }

    /// Changes the highlighted setting and saves the file (a broken disk shows on the status line, nothing else breaks).
    fn change_setting(&mut self, step: i32) {
        use crate::settings_ui::Row;
        let row = self.settings_rows().get(self.settings_sel).copied();
        if row == Some(Row::Microfone) {
            // vale na hora: o mod do Claude confere a marca a cada poucos segundos
            let on = self.settings_mic != Some(true);
            let result = self
                .mic_home
                .clone()
                .ok_or_else(|| anyhow::anyhow!("sem pasta pessoal"))
                .and_then(|home| {
                    regolith_core::voz_conf::set_mic(&home, on)?;
                    self.settings_mic = regolith_core::voz_conf::mic(&home);
                    Ok(())
                });
            self.settings_status = Some(match result {
                Ok(()) => (
                    if on {
                        "Microfone sempre ligado"
                    } else {
                        "Microfone só com /ouvir"
                    }
                    .into(),
                    true,
                ),
                Err(e) => (format!("Microfone: {e:#}"), false),
            });
            return;
        }
        if row == Some(Row::Zebar) {
            // Zebar: acts on Windows right away (no settings.toml involved)
            let on = !self.settings_zebar.is_some_and(|(on, _)| on);
            self.settings_status = Some(match mod_gpu::winpath::set_zebar(on) {
                Ok(()) => (
                    if on {
                        "Zebar ligado"
                    } else {
                        "Zebar desligado"
                    }
                    .into(),
                    true,
                ),
                Err(e) => (format!("Zebar: {e}"), false),
            });
            self.settings_zebar = Some((
                mod_gpu::winpath::zebar_enabled(),
                on && mod_gpu::winpath::zebar_enabled(),
            ));
            return;
        }
        let base = self.settings_rows().len();
        let tabs_at = base + self.hide_targets().len();
        match self.settings_sel {
            i if i >= tabs_at => {
                let key = self.settings.tab_order()[i - tabs_at];
                self.settings.toggle_tab(key);
            }
            _ if row == Some(Row::Animacoes) => self.settings.animacoes = !self.settings.animacoes,
            _ if row == Some(Row::Inicio) => self.settings.cycle_inicio(step),
            _ if row == Some(Row::Mini) => self.settings.mini = !self.settings.mini,
            i => {
                let Some((target, _)) = self.hide_targets().into_iter().nth(i - base) else {
                    return;
                };
                let hidden = !self.settings.ocultos.contains(&target);
                self.settings.set_hidden(&target, hidden);
            }
        }
        if let Some(file) = &self.settings_file {
            self.settings_status = Some(match self.settings.save(file) {
                Ok(()) => ("salvo".into(), true),
                Err(e) => (format!("não consegui salvar: {e:#}"), false),
            });
            // painel mini: salvo, liga/desliga já no tmux aberto
            let saved = self.settings_status.as_ref().is_some_and(|s| s.1);
            if row == Some(Row::Mini) && saved {
                let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
                let res = home
                    .ok_or_else(|| anyhow::anyhow!("sem HOME"))
                    .and_then(|h| regolith_core::settings::apply_mini(&h, self.settings.mini));
                self.settings_status = Some(match res {
                    Ok(msg) => (msg, true),
                    Err(e) => (format!("painel mini: {e:#}"), false),
                });
            }
        }
    }

    /// Tab navigation keys: `[`/`]` everywhere; in WSL also `p` (previous) and `ç` (next), the
    /// ABNT2 keys at the same spot, for keyboards whose right bracket is unusable (`´`/`~` are
    /// dead keys and never reach the terminal alone).
    fn tab_step(&self, c: char) -> Option<usize> {
        match c {
            ']' => Some(1),
            '[' => Some(self.tabs.len() - 1),
            'ç' if self.wsl => Some(1),
            'p' if self.wsl => Some(self.tabs.len() - 1),
            _ => None,
        }
    }

    /// Label of the tab navigation keys for the hint bars.
    pub fn tab_keys(&self) -> &'static str {
        if self.wsl { "p ç" } else { "[ ]" }
    }

    fn cycle_tab(&mut self, step: usize) {
        // from a screen outside the strip (Início, Temas) `]` enters at the first tab and `[` at the last
        let next = match self.tabs.iter().position(|t| *t == self.tab) {
            Some(i) => (i + step) % self.tabs.len(),
            None if step == 1 => 0,
            None => self.tabs.len() - 1,
        };
        self.set_tab(self.tabs[next]);
    }

    /// Pumps background results and the live theme into the modo screens.
    pub fn tick(&mut self, size: (u16, u16)) {
        self.term_size = size;
        self.modo.poll_theme();
        self.poll_theme_for_sessions();
        self.themes.poll();
        let sizes: Vec<_> = self
            .sessions
            .iter()
            .map(|s| self.session_size(s.launch.tool))
            .collect();
        self.sessions
            .iter_mut()
            .zip(sizes)
            .for_each(|(s, (rows, cols))| s.tick(rows, cols));
        self.close_finished_sessions();
        self.tick_shell();
        self.calc.tick(Instant::now());
        if self.tab == Tab::Brain {
            self.brain_tab.tick();
        }
        while let Ok(msg) = self.modo_rx.try_recv() {
            self.modo.on_msg(msg);
        }
        while let Ok(msg) = self.dyn_rx.try_recv() {
            let idx = match &msg {
                DynMsg::Fetched(i, ..) | DynMsg::Action(i, _) => *i,
            };
            if let Some(tab) = self.dyn_tabs.get_mut(idx) {
                tab.apply(msg);
            }
        }
        if let Tab::Dynamic(i) = self.tab {
            self.dyn_tabs[i].tick(i, &self.dyn_tx);
        }
        while let Ok(msg) = self.bots_rx.try_recv() {
            self.bots.apply(msg);
        }
        if self.tab == Tab::Systems
            && self.bots_on()
            && let Some(cmd) = self.bots.tick_with(if self.focus == Focus::Bots {
                crate::bots_tab::REFRESH
            } else {
                BOTS_REFRESH_IDLE
            })
        {
            self.run_bots(cmd);
        }
        while let Ok((query, result)) = self.palette_rx.try_recv() {
            if let Some(p) = &mut self.palette {
                p.apply_remote(query, result);
            }
        }
        if let Some(query) = self
            .palette
            .as_mut()
            .and_then(|p| p.take_due(Instant::now()))
        {
            self.run_palette_query(query);
        }
        while let Ok(msg) = self.daily_rx.try_recv() {
            self.daily.apply(msg);
        }
        if self.tab == Tab::Daily {
            for cmd in self.daily.tick() {
                self.run_daily(cmd);
            }
        }
        while let Ok(msg) = self.smith_rx.try_recv() {
            if let Some(cmd) = self.smith.apply(msg) {
                self.run_smith(cmd);
            }
        }
        for cmd in self.smith.tick(Instant::now(), self.tab == Tab::Smith) {
            self.run_smith(cmd);
        }
        while let Ok(msg) = self.home_rx.try_recv() {
            if let Some(cmd) = self.home.apply(msg) {
                self.run_home(cmd);
            }
        }
        // off the tab the panels still refresh, but slowly (see `home_tab::IDLE_REFRESH`)
        for cmd in self.home.tick(Instant::now(), self.tab == Tab::Home) {
            self.run_home(cmd);
        }
        self.refresh_if_due();
    }

    fn poll_theme_for_sessions(&mut self) {
        if self.theme_polled.elapsed() < Duration::from_millis(500) {
            return;
        }
        self.theme_polled = Instant::now();
        let marker = theme_marker();
        if marker != self.theme_marker {
            self.theme_marker = marker;
            self.sessions.iter_mut().for_each(Session::theme_changed);
        }
    }

    fn open_menu(&mut self) {
        let Some(svc) = self.current() else { return };
        let home = home_dir();
        let items = MENU_TOOLS
            .into_iter()
            .map(|(tool, _)| {
                let plan = match tool {
                    // the database comes from the system's own `db = "alias"`; without one there is nothing to connect to
                    Tool::Pgcli => match svc.db() {
                        Some(alias) => inspect::pgcli(Some(alias), &inspect::find_in_path, &home),
                        None => {
                            Err("este sistema não tem `db = \"alias\"` no services.toml".into())
                        }
                    },
                    // straight into the system's database when it has a `db`, the connection picker otherwise
                    Tool::Lazysql => lazysql_launch(svc.db()),
                    _ => inspect::plan(tool, svc.cwd(), &inspect::find_in_path, &home),
                };
                (tool, plan)
            })
            .collect();
        self.menu = Some(Menu {
            service: self.selected,
            selected: 0,
            items,
            opened: Instant::now(),
        });
    }

    fn menu_key(&mut self, key: KeyEvent) {
        let Some(menu) = &mut self.menu else { return };
        let n = menu.items.len();
        let pick = match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                self.menu = None;
                return;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                menu.selected = (menu.selected + 1) % n;
                return;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                menu.selected = (menu.selected + n - 1) % n;
                return;
            }
            KeyCode::Char(c) if MENU_TOOLS.iter().any(|(_, k)| *k == c) => {
                MENU_TOOLS.iter().position(|(_, k)| *k == c).unwrap_or(0)
            }
            KeyCode::Enter => menu.selected,
            _ => return,
        };
        let chosen = menu.items[pick].1.clone();
        self.menu = None;
        self.open_launch(chosen);
    }

    /// Opens `plan`: nvim and spotatui go to a tmux window (reusing the one already running the same thing) when
    /// the hub is inside tmux; everything else, and those two outside tmux, is an embedded session.
    fn open_launch(&mut self, plan: Result<Launch, String>) {
        match plan {
            Ok(l) if self.in_tmux && opens_in_tmux_window(l.tool) => {
                self.notice = inspect::open_in_tmux(&l, true).err()
            }
            other => self.open_embedded(other),
        }
    }

    /// Opens (or focuses, if already open) the embedded session for `plan`.
    fn open_embedded(&mut self, plan: Result<Launch, String>) {
        let launch = match plan {
            Ok(l) => l,
            Err(reason) => {
                self.notice = Some(reason);
                return;
            }
        };
        let existing = self.sessions.iter().position(|s| {
            s.launch.tool == launch.tool
                && s.launch.cwd == launch.cwd
                && s.launch.args == launch.args
                && s.launch.label == launch.label
        });
        let idx = existing.unwrap_or_else(|| {
            let (rows, cols) = self.session_size(launch.tool);
            self.sessions.push(Session::start(launch, rows, cols));
            self.rebuild_tabs();
            self.sessions.len() - 1
        });
        // closing the tool returns to the tab that opened it, not to a fixed one
        if !matches!(self.tab, Tab::Session(_)) {
            self.sessions[idx].from = Some(self.tab);
        }
        self.set_tab(Tab::Session(idx));
    }

    /// `C`: a bash popup in the folder of the selected system.
    fn open_shell(&mut self) {
        let Some(svc) = self.current() else { return };
        let (label, cwd) = (svc.id().to_string(), svc.cwd().to_path_buf());
        if !cwd.is_dir() {
            self.notice = Some(format!("A pasta {} não existe.", cwd.display()));
            return;
        }
        let Some(bash) = inspect::find_in_path("bash") else {
            self.notice = Some("bash não encontrado no PATH.".into());
            return;
        };
        let area = ratatui::layout::Rect::new(0, 0, self.term_size.0, self.term_size.1);
        match Shell::start(&bash, &label, &cwd, area) {
            Ok(sh) => self.shell = Some(sh),
            Err(e) => self.notice = Some(format!("bash: {e:#}")),
        }
    }

    /// With the focus every key goes to bash, except `Esc` (drops the focus) and Ctrl+\\ (closes, killing whatever runs).
    /// Without it: `q`/`Esc` close, `Enter`/`Insert` take the focus back, the rest is ignored.
    fn shell_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let Some(sh) = &mut self.shell else { return };
        if ctrl && matches!(key.code, KeyCode::Char('\\') | KeyCode::Char('4')) {
            self.shell = None;
        } else if sh.focused {
            match key.code {
                KeyCode::Esc => sh.focused = false,
                _ => sh.term.send_key(key),
            }
        } else {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => self.shell = None,
                KeyCode::Enter | KeyCode::Insert => sh.focused = true,
                _ => {}
            }
        }
    }

    fn tick_shell(&mut self) {
        let area = ratatui::layout::Rect::new(0, 0, self.term_size.0, self.term_size.1);
        if let Some(sh) = &mut self.shell {
            sh.resize(area);
        }
        if self.shell.as_ref().is_some_and(Shell::finished) {
            self.shell = None;
        }
    }

    fn open_tool(&mut self, tool: Tool) {
        // btop, wtf and spotify are not about a system: they work even with none selected
        let cwd = match (tool, self.current()) {
            // atac keeps its collections in the cwd: per project when a system is selected
            (Tool::Atac, Some(svc)) => svc.cwd().to_path_buf(),
            (Tool::Atac, None) => home_dir(),
            (
                Tool::Btop
                | Tool::Wtf
                | Tool::Spotify
                | Tool::Lazysql
                | Tool::Whatsapp
                | Tool::YtDlp,
                _,
            ) => home_dir(),
            (_, Some(svc)) => svc.cwd().to_path_buf(),
            (_, None) => return,
        };
        let plan = inspect::plan(tool, &cwd, &inspect::find_in_path, &home_dir());
        self.open_launch(plan);
    }

    /// A program that ended cleanly (e.g. `q` in lazygit/btop) takes its tab with it;
    /// one that failed stays, so its output and the restart prompt remain readable.
    fn close_finished_sessions(&mut self) {
        while let Some(i) = self.sessions.iter_mut().position(Session::exited_ok) {
            let back = self.sessions.remove(i).from.unwrap_or(Tab::Start);
            self.rebuild_tabs();
            self.tab = match self.tab {
                Tab::Session(j) if j == i => back,
                Tab::Session(j) if j > i => Tab::Session(j - 1),
                other => other,
            };
        }
    }

    fn close_session(&mut self, i: usize) {
        let back = self.sessions.remove(i).from.unwrap_or(Tab::Start);
        self.rebuild_tabs();
        self.set_tab(back);
    }

    fn session_key(&mut self, i: usize, key: KeyEvent) {
        let (rows, cols) = self.session_size(self.sessions[i].launch.tool);
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alive = self.sessions[i].alive();
        let is_prefix = ctrl && matches!(key.code, KeyCode::Char('\\') | KeyCode::Char('4'));
        if self.sessions[i].prefix {
            self.sessions[i].prefix = false;
            match key.code {
                KeyCode::Char(c) if self.tab_step(c).is_some() => {
                    self.cycle_tab(self.tab_step(c).unwrap_or(1))
                }
                KeyCode::Char('s') => self.set_tab(Tab::Systems),
                KeyCode::Char('H') => self.set_tab(Tab::Start),
                KeyCode::Char('/') => self.open_palette(),
                KeyCode::Char('x') => self.close_session(i),
                KeyCode::Char('r') => self.sessions[i].restart(rows, cols),
                KeyCode::Char('q') => self.quit = true,
                KeyCode::Char('\\') if alive => {
                    if let Some(t) = &mut self.sessions[i].term {
                        t.send_bytes(&[0x1c]);
                    }
                }
                _ => {}
            }
            return;
        }
        if is_prefix {
            self.sessions[i].prefix = true;
        } else if alive {
            if let Some(t) = &mut self.sessions[i].term {
                t.send_key(key);
            }
        } else {
            // program ended (or never started): the hub takes the keys back
            match key.code {
                KeyCode::Enter => self.sessions[i].restart(rows, cols),
                KeyCode::Char('x') | KeyCode::Char('q') | KeyCode::Esc => self.close_session(i),
                KeyCode::Char('H') => self.set_tab(Tab::Start),
                KeyCode::Char(c) if self.tab_step(c).is_some() => {
                    self.cycle_tab(self.tab_step(c).unwrap_or(1))
                }
                _ => {}
            }
        }
    }

    fn run_bots(&self, cmd: bots_tab::Cmd) {
        let Some(api) = self.bots_api.clone() else {
            return;
        };
        let tx = self.bots_tx.clone();
        thread::spawn(move || {
            let _ = tx.send(bots_tab::exec(&*api, cmd));
        });
    }

    fn run_daily(&self, cmd: daily_tab::Cmd) {
        let env = daily_tab::Env {
            home: home_dir(),
            dirs: self
                .services
                .iter()
                .map(|s| s.cwd().to_path_buf())
                .collect(),
            fetch: self.daily_fetch.clone(),
        };
        let tx = self.daily_tx.clone();
        thread::spawn(move || {
            let _ = tx.send(daily_tab::exec(&env, cmd));
        });
    }

    fn run_smith(&self, cmd: home_tab::Cmd) {
        let (fetch, tx) = (self.home_fetch.clone(), self.smith_tx.clone());
        thread::spawn(move || {
            let _ = tx.send(home_tab::exec_safe(&*fetch, cmd));
        });
    }

    fn run_home(&self, cmd: home_tab::Cmd) {
        let (fetch, tx) = (self.home_fetch.clone(), self.home_tx.clone());
        thread::spawn(move || {
            let _ = tx.send(home_tab::exec_safe(&*fetch, cmd));
        });
    }

    fn start_key(&mut self, key: KeyEvent) {
        self.notice = None;
        let ctrl_c =
            key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c');
        if let Some(sel) = self.claude_menu {
            self.claude_menu_key(key, sel, ctrl_c);
            return;
        }
        match key.code {
            _ if ctrl_c => self.quit = true,
            KeyCode::Enter => self.help = true,
            KeyCode::Char(c) if crate::start_ui::ITEMS.iter().any(|item| item.2 == c) => {
                self.start_run(c)
            }
            _ => {}
        }
    }

    /// Keys of the Início shortcuts popup: `j`/`k` + `Enter` or the app's key open it, a tab key goes to the tab,
    /// `Esc`/`q`/`?` close.
    fn start_menu_key(&mut self, key: KeyEvent, ctrl_c: bool) {
        let n = crate::start_ui::ITEMS.len();
        match key.code {
            _ if ctrl_c => self.quit = true,
            KeyCode::Char('j') | KeyCode::Down => self.start_sel = (self.start_sel + 1) % n,
            KeyCode::Char('k') | KeyCode::Up => self.start_sel = (self.start_sel + n - 1) % n,
            KeyCode::Esc | KeyCode::Char('q' | '?') => self.help = false,
            KeyCode::Enter => {
                self.help = false;
                self.start_run(crate::start_ui::ITEMS[self.start_sel].2);
            }
            KeyCode::Char(c) if crate::start_ui::ITEMS.iter().any(|item| item.2 == c) => {
                self.help = false;
                self.start_run(c);
            }
            // everything else (tab jumps, `/`, tab cycling) works as with the popup closed
            _ => {
                self.help = false;
                self.on_key(key);
            }
        }
    }

    /// Keys of the Claude account popup: `w`/`p` pick directly, `Esc`/`q` close it.
    fn claude_menu_key(&mut self, key: KeyEvent, sel: usize, ctrl_c: bool) {
        let n = crate::start_ui::CLAUDE_MODES.len();
        match key.code {
            _ if ctrl_c => self.quit = true,
            KeyCode::Char('j') | KeyCode::Down => self.claude_menu = Some((sel + 1) % n),
            KeyCode::Char('k') | KeyCode::Up => self.claude_menu = Some((sel + n - 1) % n),
            KeyCode::Esc | KeyCode::Char('q') => self.claude_menu = None,
            KeyCode::Enter => self.open_claude(sel),
            KeyCode::Char(c) => {
                if let Some(i) = crate::start_ui::CLAUDE_MODES.iter().position(|m| m.1 == c) {
                    self.open_claude(i);
                }
            }
            _ => {}
        }
    }

    /// Claude on account `mode` (index into `CLAUDE_MODES`), in the folder of the system selected in Systems, or `$HOME`.
    /// Inside tmux it goes to a new tmux window; elsewhere it falls back to an embedded session.
    fn open_claude(&mut self, mode: usize) {
        self.claude_menu = None;
        let cwd = self
            .current()
            .map_or_else(home_dir, |s| s.cwd().to_path_buf());
        let launch = inspect::claude(mode == 1, &cwd, &inspect::find_in_path, &home_dir());
        match launch {
            Ok(l) if self.in_tmux => self.notice = inspect::open_in_tmux(&l, false).err(),
            other => self.open_embedded(other),
        }
    }

    /// Runs the Início menu entry bound to `key`.
    fn start_run(&mut self, key: char) {
        match key {
            's' => self.set_tab(Tab::Systems),
            'w' => self.set_tab(Tab::Home),
            'r' => self.set_tab(Tab::Ssh),
            'a' => self.claude_menu = Some(0),
            't' => self.open_themes(),
            'o' => self.open_settings(),
            'q' => self.quit = true,
            'g' | 'd' => {
                if self.current().is_none() {
                    self.notice = Some(
                        "Escolha um sistema em Sistemas (s) para abrir o lazygit/lazydocker."
                            .into(),
                    );
                } else {
                    self.open_tool(if key == 'g' {
                        Tool::Lazygit
                    } else {
                        Tool::Lazydocker
                    });
                }
            }
            // the database of the system selected in Systems (pgcli alias); without one, pgcli's own default
            'c' => {
                let launch = inspect::pgcli(
                    self.current().and_then(|s| s.db()),
                    &inspect::find_in_path,
                    &home_dir(),
                );
                self.open_launch(launch);
            }
            // the database of the system selected in Systems, or lazysql's own connection picker without one
            'l' => {
                let launch = lazysql_launch(self.current().and_then(|s| s.db()));
                self.open_launch(launch);
            }
            // nvim is not about a system here: it always opens in the folder that holds the projects
            'n' => self.open_launch(inspect::plan(
                Tool::Nvim,
                &repo_dir(),
                &inspect::find_in_path,
                &home_dir(),
            )),
            // not in `global_tool`: `v` already means "detail" in the WTF panels
            'v' => self.open_tool(Tool::YtDlp),
            c => {
                if let Some(tool) = global_tool(KeyCode::Char(c)) {
                    self.open_tool(tool);
                }
            }
        }
    }

    /// The grid that owns the keys on the current tab: Mr Smith or the WTF.
    fn grid_mut(&mut self) -> &mut HomeTab {
        if self.tab == Tab::Smith {
            &mut self.smith
        } else {
            &mut self.home
        }
    }

    fn home_key(&mut self, key: KeyEvent) {
        // an agent in focus in the 3D room: Esc (or q, or Enter again) flies the camera back out
        if self.tab == Tab::Smith
            && crate::home_ui::office_focused()
            && matches!(key.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q'))
        {
            crate::home_ui::office_unfocus();
            return;
        }
        let ctrl_c =
            key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c');
        match key.code {
            KeyCode::Char('q') => self.quit = true,
            _ if ctrl_c => self.quit = true,
            KeyCode::Char('t') => self.open_themes(),
            KeyCode::Char(',') => self.open_settings(),
            _ => {
                if let Some(tool) = global_tool(key.code) {
                    self.open_tool(tool);
                } else if let Some(url) = self.grid_mut().on_key(key) {
                    open_url(&url);
                }
            }
        }
    }

    /// `s` jumps to Systems from the tabs where it has no other job (a dynamic tab's own `s` action wins).
    fn s_goes_to_systems(&self) -> bool {
        match self.tab {
            Tab::Start | Tab::Home | Tab::Smith | Tab::Ssh | Tab::Daily | Tab::Studio => true,
            Tab::Dynamic(i) => self.dyn_free_key(i, 's'),
            // no Mega Brain `s` só confirma quando há algo esperando
            Tab::Brain => !self.brain_tab.waiting_yes(),
            _ => false,
        }
    }

    /// A dynamic tab leaves `key` to the hub: no pending confirmation and no action of its own on it.
    fn dyn_free_key(&self, i: usize, key: char) -> bool {
        let tab = &self.dyn_tabs[i];
        let own = tab
            .sections
            .iter()
            .filter_map(|s| s.manifest.as_ref())
            .any(|m| m.actions.iter().any(|a| a.key == key));
        tab.confirm.is_none() && !own
    }

    /// `H` returns to Início from any other tab, unless the tab is busy with the key (text capture is handled earlier).
    fn h_goes_to_start(&self) -> bool {
        self.tab != Tab::Start && self.jump_keys_free('H')
    }

    /// A capital-letter key that only navigates (`H`, `W S A G Q`) works from every screen that is not busy with it:
    /// not inside an embedded program, not on Temas, and not while a popup, a confirmation or a text field waits.
    fn jump_keys_free(&self, key: char) -> bool {
        match self.tab {
            Tab::Themes | Tab::Session(_) | Tab::Calc | Tab::Settings => false,
            Tab::Start | Tab::Home | Tab::Smith | Tab::Ssh | Tab::Daily | Tab::Studio => true,
            Tab::Brain => true,
            Tab::Prospect => !self.prospect.picking(),
            Tab::Modos => matches!(self.modo.popup, Popup::None),
            Tab::Dynamic(i) => self.dyn_free_key(i, key),
            // the Bots setup card is not a reason to hold the keys back: it ignores every key
            Tab::Systems => self.confirm_stop.is_none() && self.bots.confirm.is_none(),
        }
    }

    /// `W` WTF, `S` Sistemas, `D` Daily, `K` Calculadora, `A` Mr Smith, `G` GPU, `Q` QWEN (those two are sections of the Modos tab), `R` SSH (Remoto).
    fn jump(&mut self, key: char) {
        match key {
            'W' => self.set_tab(Tab::Home),
            'M' => self.set_tab(Tab::Brain),
            'S' => self.set_tab(Tab::Systems),
            'A' => self.set_tab(Tab::Smith),
            'R' => self.set_tab(Tab::Ssh),
            'D' => self.set_tab(Tab::Daily),
            'K' => self.set_tab(Tab::Calc),
            'O' => self.open_settings(),
            'G' => self.open_modo(ModoTab::Gpu),
            _ => self.open_modo(ModoTab::Qwen),
        }
    }

    /// Enter opens the selected connection as an embedded `ssh` session (the remote shell runs inside the hub).
    fn ssh_key(&mut self, key: KeyEvent) {
        self.notice = None;
        if matches!(key.code, KeyCode::Char('q'))
            || (key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c'))
        {
            self.quit = true;
        } else if let Some(i) = self.ssh.on_key(key) {
            let e = &self.ssh.entries[i];
            let launch = inspect::ssh(
                &e.id,
                &e.description,
                &e.args,
                &inspect::find_in_path,
                &home_dir(),
            );
            self.open_launch(launch);
        }
    }

    /// The palette opens from every screen that is not busy with the key (the capital-letter rule), and not over
    /// the Claude account popup.
    fn palette_free(&self) -> bool {
        self.claude_menu.is_none() && self.menu.is_none() && self.jump_keys_free('/')
    }

    fn open_palette(&mut self) {
        let systems: Vec<(String, String)> = self
            .services
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let name = if self.is_hidden(i) {
                    String::new()
                } else {
                    s.pending_status().name
                };
                (s.project().to_string(), name)
            })
            .collect();
        let ssh: Vec<String> = self.ssh.entries.iter().map(|e| e.name.clone()).collect();
        let tabs: Vec<String> = self.dyn_tabs.iter().map(|t| t.title.clone()).collect();
        let many_pages = self.home.cfg.pages.len() > 1;
        let panels: Vec<PanelInfo> = self
            .home
            .cfg
            .pages
            .iter()
            .enumerate()
            .flat_map(|(page, pg)| {
                pg.panels
                    .iter()
                    .enumerate()
                    .map(move |(index, p)| PanelInfo {
                        page,
                        index,
                        page_name: if many_pages {
                            pg.name.clone()
                        } else {
                            String::new()
                        },
                        title: p.title.clone(),
                        aliases: palette::panel_aliases(&p.kind),
                    })
            })
            .collect();
        let groups: Vec<String> = self.groups.list().iter().map(|g| g.nome.clone()).collect();
        let mut entries = palette::entries(&Catalog {
            systems: &systems,
            ssh: &ssh,
            tabs: &tabs,
            panels: &panels,
            groups: &groups,
        });
        if !self.bots_on() {
            entries.retain(|e| !matches!(e.action, Action::Bots));
        }
        self.palette = Some(Palette::new(entries));
    }

    fn palette_key(&mut self, key: KeyEvent) {
        let Some(p) = &mut self.palette else { return };
        match p.on_key(key) {
            Outcome::Nothing => {}
            Outcome::Close => self.palette = None,
            Outcome::Quit => self.quit = true,
            Outcome::Open(url) => {
                self.palette = None;
                self.open_link(&url);
            }
            Outcome::Copy(text) => {
                let note = self.copy_text(&text);
                if let Some(p) = &mut self.palette {
                    p.note = Some(note);
                }
            }
            Outcome::Run(action) => {
                self.palette = None;
                self.notice = None;
                self.palette_run(action);
            }
        }
    }

    /// Does what the chosen entry says, through the same paths as the keys it stands for.
    fn palette_run(&mut self, action: Action) {
        match action {
            Action::Home => self.set_tab(Tab::Start),
            Action::Jump(c) => self.jump(c),
            Action::Start(c) => self.start_run(c),
            Action::Claude(mode) => self.open_claude(mode),
            Action::Ssh(i) => {
                if let Some(e) = self.ssh.entries.get(i) {
                    let launch = inspect::ssh(
                        &e.id,
                        &e.description,
                        &e.args,
                        &inspect::find_in_path,
                        &home_dir(),
                    );
                    self.open_launch(launch);
                }
            }
            Action::System(i) => self.show_system(i),
            Action::Dyn(i) if i < self.dyn_tabs.len() => self.set_tab(Tab::Dynamic(i)),
            Action::Dyn(_) => {}
            Action::Daily(c) => {
                self.set_tab(Tab::Daily);
                self.daily_key(KeyEvent::from(KeyCode::Char(c)));
            }
            Action::Panel(page, index) => {
                if self.home.show_panel(page, index) {
                    self.set_tab(Tab::Home);
                }
            }
            Action::Group(i) => {
                self.select_group(Group(i));
                self.focus = Focus::Systems;
                self.set_tab(Tab::Systems);
            }
            Action::Bots => {
                if self.bots_on() {
                    self.focus = Focus::Bots;
                }
                self.set_tab(Tab::Systems);
            }
            // remote results are opened by their link (see `palette_key`), never run
            Action::Link => {}
            Action::Help => self.help = true,
            Action::Quit => self.quit = true,
        }
    }

    /// Asks the network for a palette query (`AB#` work items, `@` pull requests) on a worker thread; the answer comes
    /// back through `palette_rx` and `tick` hands it to the palette.
    fn run_palette_query(&self, query: palette::Query) {
        let sources = palette_src::Sources::from_config(&self.home.cfg);
        let (tokens, fetch, tx) = (
            self.palette_tokens.clone(),
            self.home_fetch.clone(),
            self.palette_tx.clone(),
        );
        thread::spawn(move || {
            let result = palette_src::run(&query, &sources, &tokens, &*fetch);
            let _ = tx.send((query, result));
        });
    }

    /// The palette is waiting for a remote answer, so the screen keeps animating its spinner.
    pub fn palette_loading(&self) -> bool {
        self.palette.as_ref().is_some_and(Palette::loading)
    }

    #[cfg(not(test))]
    fn open_link(&mut self, url: &str) {
        open_url(url);
    }

    #[cfg(test)]
    fn open_link(&mut self, url: &str) {
        self.effects.push(format!("open:{url}"));
    }

    /// Copies `text` to the clipboard; the footer of the palette says how it went.
    #[cfg(not(test))]
    fn copy_text(&mut self, text: &str) -> (String, bool) {
        match crate::daily_src::copy(text) {
            Ok(_) => (format!("Copiado: {text}"), true),
            Err(e) => (e, false),
        }
    }

    #[cfg(test)]
    fn copy_text(&mut self, text: &str) -> (String, bool) {
        self.effects.push(format!("copy:{text}"));
        (format!("Copiado: {text}"), true)
    }

    /// Puts the cursor on system `i` in Sistemas: its sub-tab, its project unfolded.
    fn show_system(&mut self, i: usize) {
        let Some(project) = self.services.get(i).map(|s| s.group_name().to_string()) else {
            return;
        };
        self.collapsed.remove(&project);
        self.group = self.group_at(i).unwrap_or(self.group);
        (self.selected, self.on_header, self.focus) = (i, false, Focus::Systems);
        self.set_tab(Tab::Systems);
    }

    /// `Ctrl+C` quits; everything else goes to the calculator, which asks to leave (`Esc`/`q` in the keys mode) or to
    /// copy the last result (`Ctrl+Y`).
    fn calc_key(&mut self, key: KeyEvent) {
        self.notice = None;
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        match self.calc.on_key(key) {
            CalcOut::Nothing => {}
            CalcOut::Leave => self.set_tab(Tab::Start),
            CalcOut::Copy(text) => {
                let note = self.copy_text(&text);
                self.calc.copied(note);
            }
        }
    }

    fn daily_key(&mut self, key: KeyEvent) {
        if matches!(key.code, KeyCode::Char('q'))
            || (key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c'))
        {
            self.quit = true;
        } else if let Some(cmd) = self.daily.on_key(key) {
            self.run_daily(cmd);
        }
    }

    /// `E` on the BOTS tab: next environment, config reloaded, selection and lists cleared.
    pub fn switch_bots_env(&mut self) {
        if self.bots_envs.list.len() < 2 {
            self.bots.status = Some((
                "Só há um ambiente (crie ~/.config/regolith/bots-<nome>.toml para outro).".into(),
                false,
            ));
            return;
        }
        let (bots, api) = self.bots_envs.cycle();
        (self.bots, self.bots_api) = (bots, api.map(Arc::new));
        (self.bots_tx, self.bots_rx) = mpsc::channel();
    }

    fn bots_key(&mut self, key: KeyEvent) {
        let free = self.bots.confirm.is_none() && self.bots.setup.is_none();
        // the panel is the bottom of the same column as the systems list: `k` off its top goes back up
        if free && matches!(key.code, KeyCode::Char('k') | KeyCode::Up) && self.bots.at_top() {
            self.focus = Focus::Systems;
            return;
        }
        // the shortcuts that do not depend on a system keep working from here
        if free {
            if let Some(tool) = global_tool(key.code) {
                return self.open_tool(tool);
            }
            if key.code == KeyCode::Char('t') {
                return self.open_themes();
            }
            if key.code == KeyCode::Char(',') {
                return self.open_settings();
            }
        }
        if matches!(key.code, KeyCode::Char('q'))
            || (key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c'))
        {
            self.quit = true;
        } else if key.code == KeyCode::Char('E') && self.bots.confirm.is_none() {
            self.switch_bots_env();
        } else if let Some(cmd) = self.bots.on_key(key) {
            self.run_bots(cmd);
        }
    }

    fn dyn_key(&mut self, i: usize, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let tab = &mut self.dyn_tabs[i];
        if let Some((section, action)) = tab.confirm.take() {
            if matches!(key.code, KeyCode::Char('y') | KeyCode::Enter) {
                tab.run_action(i, section, action, &self.dyn_tx);
            } else {
                tab.status = Some(("Cancelado.".into(), true));
            }
            return;
        }
        match key.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('c') if ctrl => self.quit = true,
            KeyCode::Char('j') | KeyCode::Down => tab.move_selection(1),
            KeyCode::Char('k') | KeyCode::Up => tab.move_selection(-1),
            KeyCode::Char('r') => tab.invalidate(),
            KeyCode::Char(c) => {
                // the action belongs to the section under the cursor
                let found = tab.active_section().and_then(|sec| {
                    let m = tab.sections[sec].manifest.as_ref()?;
                    let n = m.actions.iter().position(|a| a.key == c)?;
                    Some((sec, n, m.actions[n].confirm))
                });
                match found {
                    Some((sec, n, true)) => tab.confirm = Some((sec, n)),
                    Some((sec, n, false)) => tab.run_action(i, sec, n, &self.dyn_tx),
                    None => {}
                }
            }
            _ => {}
        }
    }

    pub fn statuses(&self) -> Vec<Status> {
        self.statuses
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// The selected system; none while the cursor is on a project header.
    pub fn current(&self) -> Option<&Arc<Service>> {
        if self.on_header {
            None
        } else {
            self.selected_in_view()
        }
    }

    /// Hidden in CONFIG: left out of the lists, never stopped or removed.
    pub fn is_hidden(&self, i: usize) -> bool {
        self.services
            .get(i)
            .is_some_and(|s| self.settings.hides(s.project(), s.id()))
    }

    /// Optional features (`recursos` of the settings) that are off leave the screen.
    pub fn apply_features(&mut self) {
        self.rebuild_tabs();
        if !self.settings.has(mod_gpu::app::PSTATES_FEATURE) {
            self.modo.hide_section(ModoTab::Pstates);
        }
    }

    /// After the hidden systems change: never leave the cursor, or the sub-tab, on something not shown.
    pub fn apply_hidden(&mut self) {
        let start = self.group;
        for step in 0..self.groups.len() {
            self.group = Group((start.0 + step) % self.groups.len());
            if !self.rows().is_empty() {
                break;
            }
            self.group = start;
        }
        if self.selected_in_view().is_none() {
            self.select_group(self.group);
        }
        self.refresh_soon();
    }

    /// Lines of the systems section of CONFIG: each project, then its systems, as `(hide key, label)`.
    pub fn hide_targets(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut last = None;
        for s in &self.services {
            let project = s.project();
            // a registry without a project label cannot be named in the file
            if project.is_empty() {
                continue;
            }
            if last != Some(project) {
                last = Some(project);
                let mode = self
                    .groups
                    .label(self.groups.of_mode(project, s.id(), s.mode()));
                out.push((project.to_string(), format!("{} · {mode}", s.group_name())));
            }
            out.push((format!("{project}/{}", s.id()), s.pending_status().name));
        }
        out
    }

    /// `services[selected]`, unless it is hidden or in the sub-tab that is not on screen (empty group).
    fn selected_in_view(&self) -> Option<&Arc<Service>> {
        self.services.get(self.selected).filter(|_| {
            self.group_at(self.selected) == Some(self.group) && !self.is_hidden(self.selected)
        })
    }

    fn current_project(&self) -> Option<String> {
        self.selected_in_view().map(|s| s.group_name().to_string())
    }

    pub fn rows(&self) -> Vec<Row> {
        let shown: Vec<usize> = (0..self.services.len())
            .filter(|&i| !self.is_hidden(i) && self.group_at(i) == Some(self.group))
            .collect();
        let projects: Vec<&str> = shown
            .iter()
            .map(|&i| self.services[i].group_name())
            .collect();
        rows_of(&projects, &self.collapsed)
            .into_iter()
            .map(|r| match r {
                Row::Header(i) => Row::Header(shown[i]),
                Row::Service(i) => Row::Service(shown[i]),
            })
            .collect()
    }

    /// Shows `group` and puts the cursor on its first system (or its first header when all are folded).
    pub fn select_group(&mut self, group: Group) {
        self.group = group;
        let rows = self.rows();
        match rows
            .iter()
            .find(|r| matches!(r, Row::Service(_)))
            .or(rows.first())
        {
            Some(Row::Header(i)) => (self.selected, self.on_header) = (*i, true),
            Some(Row::Service(i)) => (self.selected, self.on_header) = (*i, false),
            None => self.on_header = false,
        }
    }

    /// Index in `rows()` of the cursor.
    pub fn cursor_row(&self, rows: &[Row]) -> usize {
        let project = self.services.get(self.selected).map(|s| s.group_name());
        rows.iter()
            .position(|r| match *r {
                Row::Header(i) => {
                    self.on_header && self.services.get(i).map(|s| s.group_name()) == project
                }
                Row::Service(i) => !self.on_header && i == self.selected,
            })
            .unwrap_or(0)
    }

    fn move_cursor(&mut self, delta: isize) {
        let rows = self.rows();
        if rows.is_empty() {
            return;
        }
        let to = (self.cursor_row(&rows) as isize + delta).clamp(0, rows.len() as isize - 1);
        match rows.get(to as usize) {
            Some(Row::Header(i)) => (self.selected, self.on_header) = (*i, true),
            Some(Row::Service(i)) => (self.selected, self.on_header) = (*i, false),
            None => {}
        }
    }

    /// Folds (`Some(true)`), unfolds (`Some(false)`) or flips (`None`) the project under the cursor.
    fn fold(&mut self, want: Option<bool>) {
        let Some(project) = self.current_project() else {
            return;
        };
        let folded = self.collapsed.contains(&project);
        if want.is_some_and(|w| w == folded) {
            return;
        }
        if folded {
            self.collapsed.remove(&project);
        } else {
            self.collapsed.insert(project.clone());
            // the system under the cursor is gone: land on the header
            self.on_header = true;
            self.selected = (0..self.services.len())
                .find(|&i| {
                    self.services[i].group_name() == project
                        && self.group_at(i) == Some(self.group)
                        && !self.is_hidden(i)
                })
                .unwrap_or(0);
        }
    }

    /// True while some system waits on start/stop/ssh, so the screen keeps animating.
    pub fn syncing(&self) -> bool {
        self.statuses
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|s| s.activity.is_some())
    }

    /// Port probes can block, so they run off the UI thread.
    pub fn refresh_if_due(&mut self) {
        if self.last_refresh.elapsed() < REFRESH_EVERY {
            return;
        }
        self.last_refresh = Instant::now();
        if self.tab == Tab::Prospect {
            self.prospect.reload(home_dir());
        }
        {
            let mut busy = self.refreshing.lock().unwrap_or_else(|e| e.into_inner());
            if *busy {
                return;
            }
            *busy = true;
        }
        let (services, statuses, flag) = (
            self.services.clone(),
            self.statuses.clone(),
            self.refreshing.clone(),
        );
        // a hidden system is not probed (production checks go over ssh)
        let hidden: Vec<bool> = (0..services.len()).map(|i| self.is_hidden(i)).collect();
        thread::spawn(move || {
            // one thread per system: closed ports time out, and in a row they added up to seconds
            let fresh: Vec<Status> = thread::scope(|scope| {
                let probes: Vec<_> = services
                    .iter()
                    .zip(&hidden)
                    .map(|(s, &skip)| (!skip).then(|| scope.spawn(|| s.status())))
                    .collect();
                probes
                    .into_iter()
                    .zip(&services)
                    .map(|(probe, s)| {
                        let idle = || Status {
                            activity: None,
                            ..s.pending_status()
                        };
                        probe.and_then(|p| p.join().ok()).unwrap_or_else(idle)
                    })
                    .collect()
            });
            *statuses.lock().unwrap_or_else(|e| e.into_inner()) = fresh;
            *flag.lock().unwrap_or_else(|e| e.into_inner()) = false;
        });
    }

    /// Force the next frame to re-probe, so an action shows up without waiting a full second.
    fn refresh_soon(&mut self) {
        self.last_refresh = Instant::now() - REFRESH_EVERY;
    }

    /// The mouse is only read on Mr Smith: a click on an agent's desk in the 3D room puts the camera on it.
    pub fn on_mouse(&mut self, m: MouseEvent) {
        if self.tab != Tab::Smith
            || self.help
            || self.palette.is_some()
            || self.shell.is_some()
            || self.menu.is_some()
            || !matches!(m.kind, MouseEventKind::Down(MouseButton::Left))
            || crate::home_ui::office_focused()
        {
            return;
        }
        if let Some(idx) = crate::home_ui::office_hit(m.column, m.row) {
            self.smith.claude_sel = Some(idx);
            crate::home_ui::office_focus(idx);
        }
    }

    /// Whether the terminal should report mouse clicks to the hub right now.
    pub fn wants_mouse(&self) -> bool {
        self.tab == Tab::Smith
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        // the palette owns every key while open: letters are the query, even the ones the hub binds
        if self.palette.is_some() {
            self.palette_key(key);
            return;
        }
        if self.shell.is_some() {
            self.shell_key(key);
            return;
        }
        if self.menu.is_some() {
            self.menu_key(key);
            return;
        }
        if let Tab::Session(i) = self.tab {
            self.session_key(i, key);
            return;
        }
        // typing a Todoist task: the panel takes every key (`q`, `s`, `[`, `?` are text here)
        if self.tab == Tab::Home && !self.help && self.home.capturing() {
            if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                self.quit = true;
            } else {
                self.home.on_key(key);
            }
            return;
        }
        let ctrl_c =
            key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c');
        if self.help && self.tab == Tab::Start {
            self.start_menu_key(key, ctrl_c);
            return;
        }
        if self.help {
            // any key closes the overlay
            self.help = false;
            self.quit = ctrl_c;
            return;
        }
        if key.code == KeyCode::Char('?') && matches!(self.modo.popup, Popup::None) {
            self.help = true;
            return;
        }
        if self.tab == Tab::Prospect && self.prospect.picking() {
            self.prospect.on_key(key);
            return;
        }
        if self.tab == Tab::Settings {
            self.settings_key(key);
            return;
        }
        // dentro do editor as letras são texto
        if self.tab == Tab::Studio && self.studio.capturing() {
            if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                self.quit = true;
            } else {
                self.studio_key(key);
            }
            return;
        }
        // the calculator takes every other key: `q`, `s`, `/`, `[` are part of an expression
        if self.tab == Tab::Calc {
            self.calc_key(key);
            return;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ((key.code == KeyCode::Char('/') && !ctrl) || (ctrl && key.code == KeyCode::Char('p')))
            && self.palette_free()
        {
            self.open_palette();
            return;
        }
        if key.code == KeyCode::Char('H') && self.h_goes_to_start() {
            self.set_tab(Tab::Start);
            return;
        }
        if let KeyCode::Char(c @ ('M' | 'W' | 'S' | 'A' | 'G' | 'Q' | 'R' | 'D' | 'K' | 'O')) =
            key.code
            && self.jump_keys_free(c)
        {
            self.jump(c);
            return;
        }
        let step = match key.code {
            KeyCode::Char(c) if self.tab != Tab::Themes => self.tab_step(c),
            _ => None,
        };
        if let (Some(step), Popup::None) = (step, &self.modo.popup) {
            self.cycle_tab(step);
            return;
        }
        if key.code == KeyCode::Char('s') && self.s_goes_to_systems() {
            self.set_tab(Tab::Systems);
            return;
        }
        // Tab moves the focus between the systems list and the bots panel (not mid-confirmation)
        if matches!(key.code, KeyCode::Tab | KeyCode::BackTab)
            && self.tab == Tab::Systems
            && self.bots_on()
            && self.confirm_stop.is_none()
            && self.bots.confirm.is_none()
        {
            self.focus = self.focus.other();
            return;
        }
        if self.tab == Tab::Themes {
            let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            match key.code {
                KeyCode::Char('q') | KeyCode::Char('t') => self.close_themes(),
                KeyCode::Char('c') if ctrl => self.quit = true,
                _ => {
                    self.themes.on_key(key);
                }
            }
            return;
        }
        if self.in_bots() {
            self.bots_key(key);
            return;
        }
        if self.tab == Tab::Start {
            self.start_key(key);
            return;
        }
        if matches!(self.tab, Tab::Home | Tab::Smith) {
            self.home_key(key);
            return;
        }
        if self.tab == Tab::Ssh {
            self.ssh_key(key);
            return;
        }
        if self.tab == Tab::Brain {
            if key.code == KeyCode::Char('q') || ctrl_c {
                self.quit = true;
            } else if self.brain_tab.on_key(key) {
                self.set_tab(Tab::Studio);
            }
            return;
        }
        if self.tab == Tab::Studio {
            if key.code == KeyCode::Char('q') || ctrl_c {
                self.quit = true;
            } else {
                self.studio_key(key);
            }
            return;
        }
        if self.tab == Tab::Daily {
            self.daily_key(key);
            return;
        }
        if self.tab == Tab::Prospect {
            if key.code == KeyCode::Char('q') || ctrl_c {
                self.quit = true;
            } else {
                self.prospect.on_key(key);
            }
            return;
        }
        if let Tab::Dynamic(i) = self.tab {
            self.dyn_key(i, key);
            return;
        }
        if self.tab == Tab::Modos && !self.wsl {
            // the 404 card: nothing reaches the GPU/QWEN screens outside WSL
            match key.code {
                KeyCode::Char('q') => self.quit = true,
                _ if ctrl_c => self.quit = true,
                KeyCode::Enter | KeyCode::Char(' ') => self.modo_error_open = !self.modo_error_open,
                _ => {}
            }
            return;
        }
        if self.tab != Tab::Systems {
            self.modo.on_key(key);
            self.quit = self.modo.quit;
            return;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        self.notice = None;
        if let Some(project) = self.confirm_stop.take() {
            if matches!(key.code, KeyCode::Char('y') | KeyCode::Enter) {
                self.stop_project(&project);
            } else {
                self.notice = Some("Cancelado.".into());
            }
            return;
        }
        if let Some(tool) = global_tool(key.code) {
            return self.open_tool(tool);
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Char('c') if ctrl => self.quit = true,
            KeyCode::Char('j') | KeyCode::Down if self.at_last_row() && self.bots_on() => {
                self.focus = Focus::Bots
            }
            KeyCode::Char('j') | KeyCode::Down => self.move_cursor(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_cursor(-1),
            KeyCode::Char('h') | KeyCode::Left => self.fold(Some(true)),
            KeyCode::Char('l') | KeyCode::Right => self.fold(Some(false)),
            KeyCode::Char(c @ '1'..='9') if (c as usize - '1' as usize) < self.groups.len() => {
                self.select_group(Group(c as usize - '1' as usize))
            }
            KeyCode::Char('.') => self.select_group(self.next_group(1)),
            KeyCode::Char(',') => {
                self.select_group(self.next_group(self.groups.len().saturating_sub(1)))
            }
            KeyCode::Char('s') => self.start_selected(),
            KeyCode::Char('x') => self.stop_selected(),
            // on a project header Enter/Space fold it; on a system they flip it on/off
            KeyCode::Enter | KeyCode::Char(' ') if self.on_header => self.fold(None),
            KeyCode::Enter | KeyCode::Char(' ') => {
                let running = self
                    .statuses()
                    .get(self.selected)
                    .is_some_and(|s| !matches!(s.state, State::Stopped | State::Unreachable));
                if running {
                    self.stop_selected()
                } else {
                    self.start_selected()
                }
            }
            KeyCode::Char('m') => self.open_menu(),
            KeyCode::Char('g') => self.open_tool(Tool::Lazygit),
            KeyCode::Char('d') => self.open_tool(Tool::Lazydocker),
            KeyCode::Char('C') => self.open_shell(),
            KeyCode::Char('t') => self.open_themes(),
            KeyCode::Char('P') => self.start_project(),
            KeyCode::Char('X') => self.confirm_stop = self.current_project(),
            KeyCode::Char('o') => {
                if let Some(svc) = self.current() {
                    open_url(svc.url());
                }
            }
            _ => {}
        }
    }

    /// The cursor is on the last row of the systems list: one more `j` goes down to the bots panel.
    fn at_last_row(&self) -> bool {
        let rows = self.rows();
        self.cursor_row(&rows) + 1 >= rows.len()
    }

    fn start_selected(&mut self) {
        if let Some(svc) = self.current() {
            if svc.read_only() {
                self.notice = Some("Somente leitura: o hub só acompanha este sistema.".into());
                return;
            }
            svc.start();
            self.refresh_soon();
        }
    }

    fn stop_selected(&mut self) {
        if let Some(svc) = self.current() {
            if svc.read_only() {
                self.notice = Some("Somente leitura: o hub só acompanha este sistema.".into());
                return;
            }
            svc.stop_in_background();
            self.refresh_soon();
        }
    }

    fn project_services(&self, project: &str) -> Vec<Arc<Service>> {
        (0..self.services.len())
            // só o modo na tela: parar o `acme` local não pode derrubar a produção
            .filter(|&i| {
                self.services[i].group_name() == project
                    && self.group_at(i) == Some(self.group)
                    && !self.is_hidden(i)
            })
            .map(|i| Arc::clone(&self.services[i]))
            .collect()
    }

    /// Starts every system of the selected row's project.
    fn start_project(&mut self) {
        let Some(project) = self.current_project() else {
            return;
        };
        // progress shows as the spinner (see `syncing`), not as a notice
        self.project_services(&project)
            .iter()
            .for_each(|s| s.start());
        self.refresh_soon();
    }

    fn stop_project(&mut self, project: &str) {
        let all = self.project_services(project);
        all.iter().for_each(|s| s.stop_in_background());
        self.refresh_soon();
    }

    pub fn shutdown(&mut self) {
        self.sessions.clear(); // kills the embedded programs
        self.shell = None;
        self.themes.shutdown();
        for svc in &self.services {
            svc.kill_managed();
        }
    }
}

/// A DECSCUSR number (what a program asks for with `CSI n SP q`) as a command for the real terminal.
pub fn host_cursor_style(code: u8) -> ratatui::crossterm::cursor::SetCursorStyle {
    use ratatui::crossterm::cursor::SetCursorStyle::*;
    match code {
        1 => BlinkingBlock,
        2 => SteadyBlock,
        3 => BlinkingUnderScore,
        4 => SteadyUnderScore,
        5 => BlinkingBar,
        6 => SteadyBar,
        _ => DefaultUserShape,
    }
}

/// Tools that are not about a system (no `cwd` needed), so any tab can open them with the same key.
/// Tools that run in their own tmux window when the hub is inside tmux (Claude has its own path, `open_claude`).
fn opens_in_tmux_window(tool: Tool) -> bool {
    matches!(tool, Tool::Nvim | Tool::Spotify)
}

fn global_tool(key: KeyCode) -> Option<Tool> {
    match key {
        KeyCode::Char('b') => Some(Tool::Btop),
        KeyCode::Char('f') => Some(Tool::Spotify),
        KeyCode::Char('i') => Some(Tool::Atac),
        KeyCode::Char('z') => Some(Tool::Whatsapp),
        _ => None,
    }
}

/// lazysql on a system's database (its `db` alias, read from the pgcli config), or on its own picker without one.
fn lazysql_launch(alias: Option<&str>) -> Result<Launch, String> {
    let home = home_dir();
    let config = match alias {
        Some(_) => std::fs::read_to_string(home.join(".config/pgcli/config")).map_err(|_| {
            "não achei ~/.config/pgcli/config, de onde vem o alias do banco".to_string()
        })?,
        None => String::new(),
    };
    inspect::lazysql(alias, &inspect::find_in_path, &home, &config)
}

/// Where `n` on the Início opens nvim: `~/repo`, or `$HOME` on a machine that has no such folder.
fn repo_dir() -> std::path::PathBuf {
    let dir = home_dir().join("repo");
    if dir.is_dir() { dir } else { home_dir() }
}

/// Mr Smith grid from `smith.toml`, or the built-in layout (also when the file is broken, with the error shown).
pub fn smith_tab(path: &std::path::Path) -> HomeTab {
    match home_cfg::load_smith(path) {
        Ok(cfg) => HomeTab::new(cfg, None),
        Err(e) => HomeTab::new(home_cfg::Config::smith(), Some(e.to_string())),
    }
}

fn home_dir() -> std::path::PathBuf {
    std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default()
}

/// Content of the theme engine's `.active` marker; changes when the theme does.
fn theme_marker() -> Option<String> {
    std::fs::read_to_string(home_dir().join(".config/theme/build/.active"))
        .ok()
        .map(|s| s.trim().to_string())
}

pub fn project_label(project: &str) -> &str {
    if project.is_empty() {
        "sem projeto"
    } else {
        project
    }
}

/// Only plain web links are opened: links come from remote feeds/APIs, and `file://`, `smb://`,
/// a Windows path (`explorer.exe` would run it) or a leading `-` (an `xdg-open` option) must not get through.
fn is_openable(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    rest.is_some_and(|r| !r.is_empty() && !url.chars().any(|c| c.is_control() || c.is_whitespace()))
}

pub(crate) fn open_url(url: &str) {
    if !is_openable(url) {
        return;
    }
    let spawn = |prog: &str, args: &[&str]| {
        Command::new(prog)
            .args(args)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
    };
    // WSL first (the browser lives on Windows), then regular Linux. `explorer.exe <url>` falls back
    // to File Explorer with long URLs (`?a=b&c=d`, `%2F`); the URL protocol handler always uses the browser.
    let _ = spawn(
        "/mnt/c/Windows/System32/rundll32.exe",
        &["url.dll,FileProtocolHandler"],
    ) || spawn("xdg-open", &[]);
}

#[cfg(test)]
mod tests;
