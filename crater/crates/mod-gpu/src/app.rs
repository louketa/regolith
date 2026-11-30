use crate::gpu::{client, state::*};
use crate::pstates::{
    self,
    model::{Detail, Tracker},
};
use crate::qwen::{agent, server};
use crate::renders::{client as renders_client, state::RendersSnapshot};
use crate::ui::theme::{self, EngineTheme, Theme};
use crate::winpath;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

pub const WATT_HISTORY: usize = 60;
/// Leituras de VRAM guardadas para o gráfico da aba Renders (1 por segundo, como a potência).
pub const VRAM_HISTORY: usize = 60;
/// Sem resposta do daemon depois disso, o pedido é dado como perdido.
const REQUEST_TIMEOUT_SECS: i64 = 25;

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Gpu,
    Pstates,
    Qwen,
    Renders,
}

impl Tab {
    /// Ordem das seções na tela; `h`/`l` andam por ela.
    pub const ORDER: [Tab; 4] = [Tab::Gpu, Tab::Pstates, Tab::Qwen, Tab::Renders];

    pub fn index(self) -> usize {
        Tab::ORDER.iter().position(|t| *t == self).unwrap_or(0)
    }
}

/// Recurso opcional (`recursos` do `settings.toml`) que mostra a seção P-states; sem ele a seção não existe.
pub const PSTATES_FEATURE: &str = "pstates";

#[derive(Clone, Copy, PartialEq)]
pub enum Level {
    Info,
    Ok,
    Warn,
    Error,
}

#[derive(Clone)]
pub enum Action {
    Gpu(Request),
    QwenStart(&'static str),
    QwenStop,
    /// (escopo, índice do agente escolhido em `escopo.agents`).
    QwenAgent(agent::Scope, usize),
}

pub enum Popup {
    None,
    Help,
    Confirm {
        title: String,
        body: Vec<String>,
        action: Action,
    },
    /// Confirmação digitada (ações perigosas): só executa se `input == word`.
    TypeConfirm {
        title: String,
        body: Vec<String>,
        word: &'static str,
        input: String,
        action: Action,
    },
}

pub enum Msg {
    Gpu(GpuSnapshot),
    Qwen(server::QwenSnapshot),
    Renders(RendersSnapshot),
    /// Leitura detalhada de P-states (só chega com a seção aberta).
    Pstate(Option<Detail>),
    /// Fim do log do job aberto no detalhe (id, linhas). Descartada se já não é o job aberto.
    RenderLog(String, Vec<String>),
    /// Processos do job aberto (id, grupos com % de CPU já calculada).
    RenderProcs(String, Vec<ProcRow>),
    Status(String, Level),
}

/// Linha do painel Processos: grupo de processos de mesmo nome.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcRow {
    pub name: String,
    pub count: usize,
    pub cpu_pct: f64,
    pub rss_mb: u64,
}

#[derive(Default)]
pub struct Shared {
    pub qwen_visible: AtomicBool,
    pub qwen_kick: AtomicBool,
    pub renders_visible: AtomicBool,
    pub pstates_visible: AtomicBool,
    /// Job aberto no detalhe: o worker lê o log dele a cada ciclo curto.
    pub renders_watch: std::sync::Mutex<Option<(String, i64)>>,
}

pub struct App {
    pub tab: Tab,
    /// Sections on screen, in `Tab::ORDER` order (optional ones can be hidden: `hide_section`).
    pub sections: Vec<Tab>,
    pub quit: bool,
    pub popup: Popup,
    pub status: (String, Level),

    pub gpu: Option<GpuSnapshot>,
    pub watt_history: VecDeque<f64>,
    pub gpu_focus: usize,
    pub pstates_focus: usize,
    /// Tempo em cada P-state desde que o app abriu (alimentado pelas leituras do `Msg::Gpu`).
    pub tracker: Tracker,
    pub pstate_detail: Option<Detail>,
    pub mode_sel: usize,
    pub prot_sel: usize,
    pub pending: Option<(String, i64)>,
    last_tdr_alert: Option<String>,

    pub qwen: Option<server::QwenSnapshot>,
    pub qwen_focus: usize,
    pub profile_sel: usize,
    /// Projeto observado no painel "Agente opencode" (quem teve a chamada da `/local-agent` mais
    /// recente) — puro display, o usuário não escolhe; vem pronto de `QwenSnapshot.watched` a cada
    /// poll. `None` até alguém rodar a skill pela primeira vez em algum projeto.
    pub watched: Option<server::Watched>,

    pub renders: Option<RendersSnapshot>,
    pub renders_focus: usize,
    /// Item selecionado no histórico de jobs (painel 2).
    pub renders_sel: usize,
    /// Item selecionado entre os jobs ativos (painel 1).
    pub renders_active_sel: usize,
    /// Id do job aberto na vista de detalhe (Enter); `None` = lista.
    pub renders_detail: Option<String>,
    pub renders_log: Vec<String>,
    pub renders_procs: Vec<ProcRow>,
    /// Linhas rolando para trás a partir do fim do log; 0 = acompanhando ao vivo.
    pub renders_scroll: usize,
    pub vram_history: VecDeque<i32>,

    /// Tema do motor `theme` (None = tema embutido, ex.: classic ou motor ausente).
    pub engine: Option<EngineTheme>,
    theme_marker: Option<String>,
    theme_polled: Instant,

    /// False outside WSL: no workers, no reads, every action is a no-op with a message.
    wsl: bool,
    /// How GPU requests reach the daemon (`client::send_request`; swapped in tests).
    send: fn(&Request) -> anyhow::Result<String>,
    /// False while the host shows another tab, so the QWEN poll stays slow.
    host_visible: bool,

    tx: Sender<Msg>,
    shared: Arc<Shared>,
}

pub const GPU_PANELS: usize = 4;
/// Agora, Degraus, Gerenciamento e Trocas: só leitura.
pub const PSTATES_PANELS: usize = 4;
/// Servidor e Perfis são focáveis; "Agente opencode" é só display (acompanha sozinho o projeto com
/// atividade mais recente), não entra no ciclo de foco.
pub const QWEN_PANELS: usize = 2;
/// Ativos e Histórico. Só o Histórico tem seleção (para ler o detalhe de um job); nada aqui executa ação.
pub const RENDERS_PANELS: usize = 2;
pub const MODES: [(&str, i32, &str, &str); 2] = [
    (
        "ECONOMIA",
        MEM_ECONOMY,
        "~28 W",
        "núcleo 800-2100 / memória 810 fixa\nmemória fixa vale em jogo - não jogue neste modo",
    ),
    (
        "DESEMPENHO",
        MEM_PERFORMANCE,
        "~85 W",
        "núcleo 800-2100 / memória 9501 fixa\nbanda de memória cheia - use para jogar",
    ),
];

impl App {
    pub fn new(tab: Tab, tx: Sender<Msg>, shared: Arc<Shared>, wsl: bool) -> Self {
        let saved = if wsl {
            server::read_saved_profile()
        } else {
            String::new()
        };
        let profile_sel = server::PROFILES
            .iter()
            .position(|p| p.id == saved)
            .unwrap_or(0);
        shared
            .qwen_visible
            .store(tab == Tab::Qwen, Ordering::Relaxed);
        shared
            .renders_visible
            .store(tab == Tab::Renders, Ordering::Relaxed);
        shared
            .pstates_visible
            .store(tab == Tab::Pstates, Ordering::Relaxed);
        let mut app = App {
            tab,
            sections: Tab::ORDER.to_vec(),
            quit: false,
            popup: Popup::None,
            status: ("Pronto. ? para ajuda.".into(), Level::Info),
            gpu: None,
            watt_history: VecDeque::new(),
            gpu_focus: 1,
            pstates_focus: 0,
            tracker: Tracker::default(),
            pstate_detail: None,
            mode_sel: 0,
            prot_sel: 0,
            pending: None,
            last_tdr_alert: None,
            qwen: None,
            qwen_focus: 1,
            profile_sel,
            watched: None,
            renders: None,
            renders_focus: 1,
            renders_sel: 0,
            renders_active_sel: 0,
            renders_detail: None,
            renders_log: Vec::new(),
            renders_procs: Vec::new(),
            renders_scroll: 0,
            vram_history: VecDeque::new(),
            engine: None,
            theme_marker: None,
            theme_polled: Instant::now() - Duration::from_secs(10),
            wsl,
            send: client::send_request,
            host_visible: true,
            tx,
            shared,
        };
        app.poll_theme();
        app
    }

    pub fn theme(&self) -> Theme {
        self.theme_for(self.tab)
    }

    /// Theme of one section (the screen paints both section bars, each in its own colors).
    pub fn theme_for(&self, tab: Tab) -> Theme {
        match (&self.engine, tab) {
            (Some(e), tab) => e.for_tab(tab == Tab::Qwen),
            (None, Tab::Gpu | Tab::Pstates | Tab::Renders) => Theme::GPU,
            (None, Tab::Qwen) => Theme::QWEN,
        }
    }

    /// Acompanha o motor de temas: quando `build/.active` muda, relê `build/current/modo.toml` (ao vivo).
    pub fn poll_theme(&mut self) {
        if self.theme_polled.elapsed() < Duration::from_millis(500) {
            return;
        }
        self.theme_polled = Instant::now();
        let Some(build) = theme::engine_build_dir() else {
            return;
        };
        let marker = theme::read_marker(&build);
        if marker == self.theme_marker {
            return;
        }
        let first = self.theme_marker.is_none() && self.engine.is_none();
        self.theme_marker = marker;
        self.engine = theme::load_engine(&build);
        if !first {
            let name = self
                .engine
                .as_ref()
                .map(|e| e.name.as_str())
                .unwrap_or("padrão");
            self.set_status(format!("Tema: {name}"), Level::Info);
        }
    }

    /// Relatório da seção P-states (o mesmo que a GUI recebe do `regolith-api`).
    pub fn pstate_report(&self) -> pstates::model::Report {
        let g = self.gpu.as_ref();
        pstates::model::build_report(
            &self.tracker,
            g.and_then(|g| g.sample.as_ref()),
            self.pstate_detail.as_ref(),
            g.and_then(|g| g.daemon.as_ref()),
            winpath::epoch_now(),
        )
    }

    pub fn daemon_status(&self) -> DaemonStatus {
        daemon_status(
            self.gpu.as_ref().and_then(|g| g.daemon.as_ref()),
            winpath::epoch_now(),
        )
    }

    fn set_status(&mut self, text: impl Into<String>, level: Level) {
        self.status = (text.into(), level);
    }

    // ---------- dados vindos dos workers ----------
    pub fn on_msg(&mut self, msg: Msg) {
        match msg {
            Msg::Status(t, l) => self.set_status(t, l),
            Msg::Gpu(snap) => self.on_gpu(snap),
            Msg::Pstate(d) => self.pstate_detail = d,
            Msg::Renders(snap) => {
                let history = snap.history().len();
                self.renders_sel = self.renders_sel.min(history.saturating_sub(1));
                self.renders_active_sel = self
                    .renders_active_sel
                    .min(snap.active().count().saturating_sub(1));
                self.renders = Some(snap);
            }
            Msg::RenderProcs(id, rows) => {
                if self.renders_detail.as_deref() == Some(id.as_str()) {
                    self.renders_procs = rows;
                }
            }
            Msg::RenderLog(id, lines) => {
                if self.renders_detail.as_deref() == Some(id.as_str()) {
                    self.renders_log = lines;
                }
            }
            Msg::Qwen(snap) => {
                if self.status.0.starts_with("Carregando") && snap.server.phase == server::Phase::Up
                {
                    let name = snap.server.active_profile.unwrap_or("?");
                    self.set_status(
                        format!("Perfil {name} no ar. Pode usar o opencode."),
                        Level::Ok,
                    );
                }
                self.watched = snap.watched.clone();
                self.qwen = Some(snap);
            }
        }
    }

    fn on_gpu(&mut self, snap: GpuSnapshot) {
        if let Some(s) = &snap.sample {
            self.tracker.observe(winpath::epoch_now(), s);
            self.watt_history.push_back(s.watts);
            while self.watt_history.len() > WATT_HISTORY {
                self.watt_history.pop_front();
            }
            self.vram_history.push_back(s.vram_used_mb);
            while self.vram_history.len() > VRAM_HISTORY {
                self.vram_history.pop_front();
            }
        }
        if let Some(d) = &snap.daemon {
            if d.tdr_alert.is_some() && d.tdr_alert != self.last_tdr_alert {
                if self.last_tdr_alert.is_some() || self.gpu.is_some() {
                    self.set_status("TDR detectado: a GPU travou e se recuperou!", Level::Error);
                }
                self.last_tdr_alert = d.tdr_alert.clone();
            }
            if let (Some((id, _)), Some(r)) = (&self.pending, &d.last_result) {
                if &r.id == id {
                    let level = if r.ok { Level::Ok } else { Level::Error };
                    let msg = r.msg.clone();
                    self.pending = None;
                    self.set_status(msg, level);
                }
            }
        }
        if let Some((_, at)) = &self.pending {
            if winpath::epoch_now() - at > REQUEST_TIMEOUT_SECS {
                self.pending = None;
                self.set_status(
                    "Sem resposta do daemon ao pedido - confira o nvlock.log.",
                    Level::Error,
                );
            }
        }
        self.gpu = Some(snap);
    }

    // ---------- teclado ----------
    pub fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        if !matches!(self.popup, Popup::None) {
            self.on_popup_key(key);
            return;
        }
        if self.tab == Tab::Renders && self.renders_detail.is_some() {
            match key.code {
                KeyCode::Esc | KeyCode::Backspace => {
                    self.close_renders_detail();
                    return;
                }
                KeyCode::End | KeyCode::Char('G') => {
                    self.renders_scroll = 0;
                    return;
                }
                KeyCode::PageUp => {
                    self.renders_scroll =
                        (self.renders_scroll + 10).min(self.renders_log.len().saturating_sub(1));
                    return;
                }
                KeyCode::PageDown => {
                    self.renders_scroll = self.renders_scroll.saturating_sub(10);
                    return;
                }
                _ => {}
            }
        }
        match key.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('?') => self.popup = Popup::Help,
            KeyCode::Char('h') | KeyCode::Left => self.step_tab(-1),
            KeyCode::Char('l') | KeyCode::Right => self.step_tab(1),
            KeyCode::Tab => self.cycle_focus(1),
            KeyCode::BackTab => self.cycle_focus(-1),
            KeyCode::Char(c @ '1'..='4') => self.focus_panel(c as usize - '1' as usize),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Enter | KeyCode::Char(' ') => self.activate(),
            _ => match self.tab {
                Tab::Gpu => self.gpu_key(key),
                Tab::Qwen => self.qwen_key(key),
                // somente leitura: nenhuma ação, nem tecla própria
                Tab::Pstates | Tab::Renders => {}
            },
        }
    }

    fn on_popup_key(&mut self, key: KeyEvent) {
        let popup = std::mem::replace(&mut self.popup, Popup::None);
        match popup {
            Popup::None => {}
            Popup::Help => {
                // qualquer tecla fecha
            }
            Popup::Confirm {
                title,
                body,
                action,
            } => match key.code {
                KeyCode::Char('y') | KeyCode::Char('s') | KeyCode::Enter => self.run(action),
                KeyCode::Esc | KeyCode::Char('n') => self.set_status("Cancelado.", Level::Info),
                _ => {
                    self.popup = Popup::Confirm {
                        title,
                        body,
                        action,
                    }
                }
            },
            Popup::TypeConfirm {
                title,
                body,
                word,
                mut input,
                action,
            } => match key.code {
                KeyCode::Esc => self.set_status("Cancelado.", Level::Info),
                KeyCode::Enter => {
                    if input == word {
                        self.run(action);
                    } else {
                        self.set_status("Confirmação incorreta - nada foi alterado.", Level::Warn);
                    }
                }
                KeyCode::Backspace => {
                    input.pop();
                    self.popup = Popup::TypeConfirm {
                        title,
                        body,
                        word,
                        input,
                        action,
                    };
                }
                KeyCode::Char(c) => {
                    input.push(c);
                    self.popup = Popup::TypeConfirm {
                        title,
                        body,
                        word,
                        input,
                        action,
                    };
                }
                _ => {
                    self.popup = Popup::TypeConfirm {
                        title,
                        body,
                        word,
                        input,
                        action,
                    }
                }
            },
        }
    }

    /// Switches the open section (GPU, QWEN or RENDERS).
    pub fn set_tab(&mut self, tab: Tab) {
        if !self.sections.contains(&tab) {
            return;
        }
        self.tab = tab;
        self.sync_visibility();
    }

    /// `h`/`l`: the previous/next visible section (stops at the ends, no wrap-around).
    fn step_tab(&mut self, d: i32) {
        let last = self.sections.len() as i32 - 1;
        let next = (self.pos(self.tab) as i32 + d).clamp(0, last.max(0)) as usize;
        if let Some(t) = self.sections.get(next).copied() {
            self.set_tab(t);
        }
    }

    /// Position of `t` among the visible sections.
    pub fn pos(&self, t: Tab) -> usize {
        self.sections.iter().position(|s| *s == t).unwrap_or(0)
    }

    /// Removes a section from the screen (an optional feature that is off). If it was open, the first one opens.
    pub fn hide_section(&mut self, t: Tab) {
        self.sections.retain(|s| *s != t);
        if self.tab == t
            && let Some(first) = self.sections.first().copied()
        {
            self.set_tab(first);
        }
    }

    /// The host tells whether the modo tab is the one on screen.
    pub fn set_visible(&mut self, visible: bool) {
        self.host_visible = visible;
        self.sync_visibility();
    }

    fn sync_visibility(&self) {
        self.shared.qwen_visible.store(
            self.host_visible && self.tab == Tab::Qwen,
            Ordering::Relaxed,
        );
        self.shared.qwen_kick.store(true, Ordering::Relaxed);
        self.shared.renders_visible.store(
            self.host_visible && self.tab == Tab::Renders,
            Ordering::Relaxed,
        );
        self.shared.pstates_visible.store(
            self.host_visible && self.tab == Tab::Pstates,
            Ordering::Relaxed,
        );
    }

    fn panel_count(&self) -> usize {
        match self.tab {
            Tab::Gpu => GPU_PANELS,
            Tab::Pstates => PSTATES_PANELS,
            Tab::Qwen => QWEN_PANELS,
            Tab::Renders => RENDERS_PANELS,
        }
    }

    fn focus_mut(&mut self) -> &mut usize {
        match self.tab {
            Tab::Gpu => &mut self.gpu_focus,
            Tab::Pstates => &mut self.pstates_focus,
            Tab::Qwen => &mut self.qwen_focus,
            Tab::Renders => &mut self.renders_focus,
        }
    }

    fn cycle_focus(&mut self, d: i32) {
        let n = self.panel_count() as i32;
        let f = self.focus_mut();
        *f = ((*f as i32 + d).rem_euclid(n)) as usize;
    }

    fn focus_panel(&mut self, i: usize) {
        if i < self.panel_count() {
            *self.focus_mut() = i;
        }
    }

    fn move_selection(&mut self, d: i32) {
        let history = self.renders.as_ref().map_or(0, |r| r.history().len());
        if self.tab == Tab::Renders && self.renders_detail.is_some() {
            // no detalhe, as setas rolam o log (para cima = mais antigo)
            let max = self.renders_log.len().saturating_sub(1);
            self.renders_scroll = (self.renders_scroll as i32 - d).clamp(0, max as i32) as usize;
            return;
        }
        let active = self.renders.as_ref().map_or(0, |r| r.active().count());
        let (sel, len) = match (
            self.tab,
            self.gpu_focus,
            self.qwen_focus,
            self.renders_focus,
        ) {
            (Tab::Gpu, 1, _, _) => (&mut self.mode_sel, MODES.len()),
            (Tab::Gpu, 2, _, _) => (&mut self.prot_sel, 4),
            (Tab::Qwen, _, 1, _) => (&mut self.profile_sel, server::PROFILES.len()),
            (Tab::Renders, _, _, 0) => (&mut self.renders_active_sel, active),
            (Tab::Renders, _, _, 1) => (&mut self.renders_sel, history),
            _ => return,
        };
        if len == 0 {
            return;
        }
        *sel = ((*sel as i32 + d).rem_euclid(len as i32)) as usize;
    }

    fn activate(&mut self) {
        match self.tab {
            Tab::Gpu => match self.gpu_focus {
                1 => {
                    let (name, mem, _, _) = MODES[self.mode_sel];
                    let current = self
                        .gpu
                        .as_ref()
                        .and_then(|g| g.daemon.as_ref())
                        .map(|d| d.mem_target);
                    if current == Some(mem) {
                        self.set_status(format!("{name} já está ativo."), Level::Info);
                    } else {
                        self.run(Action::Gpu(Request::ApplyMode { mem }));
                    }
                }
                2 => match self.prot_sel {
                    0 => self.toggle_auto(),
                    1 => self.run(Action::Gpu(Request::ToggleResume)),
                    2 => self.toggle_deepmode(),
                    _ => self.ask_disable_protection(),
                },
                _ => {}
            },
            Tab::Pstates => {}
            Tab::Renders => self.toggle_renders_detail(),
            Tab::Qwen => {
                if self.qwen_focus == 1 {
                    let p = server::PROFILES[self.profile_sel];
                    self.popup = Popup::Confirm {
                        title: format!("Iniciar perfil {}", p.name),
                        body: vec![
                            p.desc.to_string(),
                            String::new(),
                            "Reinicia o servidor - a sessão do opencode é perdida.".into(),
                            String::new(),
                            "[y/Enter] confirmar   [n/Esc] cancelar".into(),
                        ],
                        action: Action::QwenStart(p.id),
                    };
                }
            }
        }
    }

    /// Enter na aba Renders: abre o detalhe do job selecionado (ou fecha, se já está aberto). Só leitura.
    fn toggle_renders_detail(&mut self) {
        if self.renders_detail.is_some() {
            self.close_renders_detail();
            return;
        }
        let Some(snap) = &self.renders else { return };
        let id = if self.renders_focus == 0 {
            snap.active().nth(self.renders_active_sel)
        } else {
            snap.history().get(self.renders_sel).copied()
        }
        .map(|v| (v.job.id.clone(), v.job.pid));
        let Some((id, pid)) = id else { return };
        self.renders_log = crate::renders::client::log_tail(&id);
        self.renders_scroll = 0;
        if let Ok(mut w) = self.shared.renders_watch.lock() {
            *w = Some((id.clone(), pid));
        }
        self.renders_detail = Some(id);
    }

    /// Job que o worker está acompanhando (log ao vivo); só os testes precisam ler.
    #[cfg(test)]
    pub fn renders_watching(&self) -> Option<String> {
        self.shared
            .renders_watch
            .lock()
            .unwrap()
            .clone()
            .map(|(id, _)| id)
    }

    fn close_renders_detail(&mut self) {
        self.renders_detail = None;
        self.renders_log.clear();
        self.renders_procs.clear();
        self.renders_scroll = 0;
        if let Ok(mut w) = self.shared.renders_watch.lock() {
            *w = None;
        }
    }

    fn toggle_auto(&mut self) {
        let on = self
            .gpu
            .as_ref()
            .and_then(|g| g.daemon.as_ref())
            .map(|d| d.auto)
            .unwrap_or(false);
        self.run(Action::Gpu(Request::SetAuto { on: !on }));
    }

    /// MODO JOGO (profundo): só escreve/apaga o arquivo-switch; não depende do daemon nem passa por `run`.
    fn toggle_deepmode(&mut self) {
        if !self.wsl {
            self.set_status("Modo jogo só funciona no WSL: nada foi feito.", Level::Warn);
            return;
        }
        let on = !winpath::deepmode_enabled();
        match winpath::set_deepmode(on) {
            Ok(()) => self.set_status(
                if on {
                    "Modo jogo LIGADO: ao abrir um jogo, fecha navegador, Spotify e apps de fundo e desliga o WSL."
                } else {
                    "Modo jogo desligado: o sentinela só fecha o Zebar."
                },
                Level::Info,
            ),
            Err(e) => self.set_status(format!("Modo jogo: {e}"), Level::Error),
        }
    }

    fn ask_disable_protection(&mut self) {
        self.popup = Popup::TypeConfirm {
            title: "DESLIGAR PROTEÇÃO".into(),
            body: vec![
                "Isso remove TODA a proteção:".into(),
                "  - desativa as tarefas agendadas".into(),
                "  - libera os clocks (-rgc / -rmc)".into(),
                "  - remove as chaves PowerMizer".into(),
                String::new(),
                "A placa volta a poder cair no P8 defeituoso, que travou".into(),
                "em 2-3 min de ociosidade nos testes.".into(),
                String::new(),
            ],
            word: "DESLIGAR",
            input: String::new(),
            action: Action::Gpu(Request::DisableProtection {
                confirm: "DESLIGAR".into(),
            }),
        };
    }

    /// Teto do núcleo que o daemon publicou; `None` = daemon antigo (sem `set_gpumax`) ou offline.
    fn gpu_cap(&self) -> Option<i32> {
        self.gpu
            .as_ref()
            .and_then(|g| g.daemon.as_ref())
            .and_then(|d| d.gpu_max)
    }

    /// Pede um novo teto de núcleo (undervolt por teto de clock). Só o teto muda: o piso, a
    /// memória e a proteção continuam sendo do daemon, que ainda revalida a faixa.
    fn set_cap(&mut self, mhz: i32) {
        let Some(current) = self.gpu_cap() else {
            self.set_status(
                "Daemon sem suporte a teto de núcleo: instale mod-gpu/daemon/install.ps1.",
                Level::Warn,
            );
            return;
        };
        let mhz = mhz.clamp(GPUMAX_FLOOR, GPUMAX_STOCK);
        if mhz == current {
            self.set_status(format!("Teto já está em {mhz} MHz."), Level::Info);
            return;
        }
        self.run(Action::Gpu(Request::SetGpuMax { mhz }));
    }

    /// `u`: alterna entre o teto de fábrica e o preset de undervolt, com confirmação.
    fn ask_undervolt_toggle(&mut self) {
        let Some(current) = self.gpu_cap() else {
            self.set_cap(GPUMAX_UNDERVOLT);
            return;
        };
        let (title, target, note) = if current < GPUMAX_STOCK {
            (
                "Voltar ao teto de fábrica",
                GPUMAX_STOCK,
                "Volta ao teto de 2100 MHz (mais tensão e calor).",
            )
        } else {
            (
                "Undervolt por teto de clock",
                GPUMAX_UNDERVOLT,
                "Menos tensão, menos calor, ~2-3% de clock a menos em carga.",
            )
        };
        self.popup = Popup::Confirm {
            title: title.into(),
            body: vec![
                format!("Teto do núcleo: {current} -> {target} MHz"),
                note.into(),
                "Piso, memória e proteção não mudam.".into(),
                String::new(),
                "[y/Enter] confirmar   [n/Esc] cancelar".into(),
            ],
            action: Action::Gpu(Request::SetGpuMax { mhz: target }),
        };
    }

    fn gpu_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('u') => self.ask_undervolt_toggle(),
            KeyCode::Char('-') => {
                let c = self.gpu_cap().unwrap_or(GPUMAX_STOCK);
                self.set_cap(c - GPUMAX_STEP);
            }
            KeyCode::Char('+') | KeyCode::Char('=') => {
                let c = self.gpu_cap().unwrap_or(GPUMAX_STOCK);
                self.set_cap(c + GPUMAX_STEP);
            }
            KeyCode::Char('a') => self.toggle_auto(),
            KeyCode::Char('r') => self.run(Action::Gpu(Request::ToggleResume)),
            KeyCode::Char('g') => self.toggle_deepmode(),
            KeyCode::Char('X') => self.ask_disable_protection(),
            _ => {}
        }
    }

    fn qwen_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('i') => {
                let id = server::read_saved_profile();
                if let Some(p) = server::PROFILES.iter().find(|p| p.id == id) {
                    self.run(Action::QwenStart(p.id));
                }
            }
            KeyCode::Char('x') => self.run(Action::QwenStop),
            KeyCode::Char('d') => self.run(Action::QwenAgent(agent::global_scope(), 0)),
            KeyCode::Char('t') => self.run(Action::QwenAgent(agent::global_scope(), 1)),
            _ => {}
        }
    }

    // ---------- execução das ações ----------
    fn run(&mut self, action: Action) {
        if !self.wsl {
            self.set_status(
                "Modo GPU/QWEN só funciona no WSL: nada foi feito.",
                Level::Warn,
            );
            return;
        }
        match action {
            Action::Gpu(req) => {
                match self.daemon_status() {
                    DaemonStatus::Online => {}
                    DaemonStatus::ObserveOnly => {
                        self.set_status(
                            "Daemon em modo observador: ações de GPU desativadas.",
                            Level::Warn,
                        );
                        return;
                    }
                    DaemonStatus::Offline => {
                        self.set_status(
                            "Daemon offline: ação bloqueada (a trava de boot continua ativa).",
                            Level::Error,
                        );
                        return;
                    }
                }
                if self.pending.is_some() {
                    self.set_status("Aguarde o pedido anterior terminar.", Level::Warn);
                    return;
                }
                match (self.send)(&req) {
                    Ok(id) => {
                        self.pending = Some((id, winpath::epoch_now()));
                        self.set_status("Aplicando...", Level::Warn);
                    }
                    Err(e) => self.set_status(format!("Falha ao enviar pedido: {e}"), Level::Error),
                }
            }
            Action::QwenStart(id) => {
                self.set_status(
                    format!("Carregando perfil {id}... leva ~15 s com o arquivo em cache."),
                    Level::Info,
                );
                self.spawn_background(move || server::start_server(id), None);
            }
            Action::QwenStop => {
                self.set_status("Parando servidor...", Level::Warn);
                self.spawn_background(
                    server::stop_server,
                    Some(("Servidor parado. VRAM e RAM liberadas.".into(), Level::Ok)),
                );
            }
            Action::QwenAgent(scope, idx) => {
                let Some((id, label)) = scope.agents.get(idx).cloned() else {
                    return;
                };
                match agent::set_agent_for(&scope, &id) {
                    Ok(()) => {
                        self.set_status(
                            format!(
                                "Agente padrão ({}): {label}. Vale para o próximo 'opencode' aberto nesse diretório.",
                                scope.label
                            ),
                            Level::Ok,
                        );
                        self.shared.qwen_kick.store(true, Ordering::Relaxed);
                    }
                    Err(e) => self.set_status(format!("Falha ao trocar agente: {e}"), Level::Error),
                }
            }
        }
    }

    fn spawn_background(&self, job: impl FnOnce() + Send + 'static, done: Option<(String, Level)>) {
        let tx = self.tx.clone();
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            job();
            if let Some((t, l)) = done {
                let _ = tx.send(Msg::Status(t, l));
            }
            shared.qwen_kick.store(true, Ordering::Relaxed);
        });
    }
}

/// Workers de I/O: nunca bloqueiam a UI. Terminam quando o canal fecha.
pub fn spawn_workers(tx: Sender<Msg>, shared: Arc<Shared>) {
    if !winpath::is_wsl() {
        return;
    }
    let tx_gpu = tx.clone();
    std::thread::spawn(move || {
        loop {
            if tx_gpu.send(Msg::Gpu(client::snapshot())).is_err() {
                return;
            }
            std::thread::sleep(Duration::from_millis(1000));
        }
    });
    let tx_pstate = tx.clone();
    let shared_pstate = shared.clone();
    std::thread::spawn(move || {
        loop {
            // só lê quando a seção está aberta: é mais um nvidia-smi por segundo
            if shared_pstate.pstates_visible.load(Ordering::Relaxed)
                && tx_pstate
                    .send(Msg::Pstate(pstates::model::read_detail()))
                    .is_err()
            {
                return;
            }
            std::thread::sleep(Duration::from_millis(1000));
        }
    });
    let tx_renders = tx.clone();
    let shared_renders = shared.clone();
    std::thread::spawn(move || {
        let mut idle_ms = u64::MAX / 2; // vencido: a primeira leitura sai logo, sem esperar o intervalo
        let mut log_ms = 0u64;
        let mut prev_ticks: std::collections::HashMap<String, u64> =
            std::collections::HashMap::new();
        loop {
            let visible = shared_renders.renders_visible.load(Ordering::Relaxed);
            // com o detalhe aberto o painel segue o job de perto
            let watch = if visible {
                shared_renders
                    .renders_watch
                    .lock()
                    .ok()
                    .and_then(|w| w.clone())
            } else {
                None
            };
            let watch_none = watch.is_none();
            let due = if watch.is_some() {
                1000
            } else if visible {
                2000
            } else {
                10000
            };
            if idle_ms >= due {
                idle_ms = 0;
                if tx_renders
                    .send(Msg::Renders(renders_client::snapshot()))
                    .is_err()
                {
                    return;
                }
            }
            if let Some((id, pid)) = watch.filter(|_| log_ms >= 500) {
                let lines = renders_client::log_tail(&id);
                if tx_renders.send(Msg::RenderLog(id.clone(), lines)).is_err() {
                    return;
                }
                // % de CPU = variação dos ticks (1/100 s) entre duas leituras
                let groups = renders_client::proc_groups(pid);
                let dt = log_ms.max(1) as f64 / 1000.0;
                let rows: Vec<ProcRow> = groups
                    .iter()
                    .map(|g| ProcRow {
                        name: g.name.clone(),
                        count: g.count,
                        cpu_pct: prev_ticks
                            .get(&g.name)
                            .map_or(0.0, |p| g.ticks.saturating_sub(*p) as f64 / dt),
                        rss_mb: g.rss_mb,
                    })
                    .collect();
                prev_ticks = groups.into_iter().map(|g| (g.name, g.ticks)).collect();
                log_ms = 0;
                if tx_renders.send(Msg::RenderProcs(id, rows)).is_err() {
                    return;
                }
            } else if watch_none {
                prev_ticks.clear();
            }
            std::thread::sleep(Duration::from_millis(250));
            idle_ms += 250;
            log_ms += 250;
        }
    });
    std::thread::spawn(move || {
        let mut idle_ms = 0u64;
        loop {
            let visible = shared.qwen_visible.load(Ordering::Relaxed);
            let kicked = shared.qwen_kick.swap(false, Ordering::Relaxed);
            let due = if visible { 3000 } else { 12000 };
            if kicked || idle_ms >= due {
                idle_ms = 0;
                if tx.send(Msg::Qwen(server::snapshot())).is_err() {
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(250));
            idle_ms += 250;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::state::parse_state;
    use ratatui::crossterm::event::KeyEvent;
    use std::cell::RefCell;
    use std::sync::mpsc;

    thread_local! {
        static SENT: RefCell<Vec<serde_json::Value>> = const { RefCell::new(Vec::new()) };
    }

    fn fake_send(req: &Request) -> anyhow::Result<String> {
        SENT.with(|s| s.borrow_mut().push(serde_json::to_value(req).unwrap()));
        Ok("tui-test".into())
    }

    fn sent() -> Vec<serde_json::Value> {
        SENT.with(|s| s.borrow().clone())
    }

    #[test]
    fn a_hidden_section_is_skipped_and_cannot_be_opened() {
        let (tx, _rx) = mpsc::channel();
        let mut a = App::new(Tab::Pstates, tx, Arc::new(Shared::default()), false);
        a.hide_section(Tab::Pstates);
        assert!(a.tab == Tab::Gpu, "a seção aberta some e a primeira abre");
        assert!(a.sections == [Tab::Gpu, Tab::Qwen, Tab::Renders]);
        a.set_tab(Tab::Pstates);
        assert!(a.tab == Tab::Gpu);
        a.step_tab(1);
        assert!(a.tab == Tab::Qwen, "l pula a seção escondida");
        assert_eq!(a.pos(Tab::Renders), 2);
    }

    /// App with a recording sender; `heartbeat_age` None = daemon never published a state.
    fn app(wsl: bool, heartbeat_age: Option<i64>) -> App {
        let (tx, _rx) = mpsc::channel();
        let mut app = App::new(Tab::Gpu, tx, Arc::new(Shared::default()), wsl);
        app.send = fake_send;
        let daemon = heartbeat_age.and_then(|age| {
            parse_state(&format!(
                r#"{{"mode":"active","heartbeat":{},"mem_target":810,"auto":false,"protected":true,"resume":false}}"#,
                winpath::epoch_now() - age
            ))
        });
        app.on_msg(Msg::Gpu(GpuSnapshot {
            sample: None,
            daemon,
            log_tail: Vec::new(),
        }));
        app
    }

    fn key(c: char) -> KeyEvent {
        KeyEvent::from(KeyCode::Char(c))
    }

    fn press(app: &mut App, code: KeyCode) {
        app.on_key(KeyEvent::from(code));
    }

    #[test]
    fn inside_wsl_actions_serialize_the_same_requests() {
        let mut a = app(true, Some(1));
        a.gpu_focus = 1;
        a.mode_sel = 1; // DESEMPENHO: 9501 differs from the daemon's 810
        press(&mut a, KeyCode::Enter);
        assert_eq!(
            sent(),
            [serde_json::json!({"action": "apply_mode", "mem": 9501})]
        );
        assert!(a.pending.is_some());

        a.pending = None;
        a.on_key(key('a'));
        a.pending = None;
        a.on_key(key('r'));
        assert_eq!(
            sent()[1..],
            [
                serde_json::json!({"action": "set_auto", "on": true}),
                serde_json::json!({"action": "toggle_resume"})
            ]
        );
    }

    fn with_cap(a: &mut App, mhz: Option<i32>) {
        a.gpu.as_mut().unwrap().daemon.as_mut().unwrap().gpu_max = mhz;
    }

    #[test]
    fn undervolt_key_confirms_then_sends_only_the_cap() {
        let mut a = app(true, Some(1));
        with_cap(&mut a, Some(2100));
        a.on_key(key('u'));
        assert!(matches!(a.popup, Popup::Confirm { .. }));
        assert!(sent().is_empty(), "opening the popup sends nothing");
        press(&mut a, KeyCode::Esc);
        assert!(sent().is_empty());
        a.on_key(key('u'));
        press(&mut a, KeyCode::Enter);
        assert_eq!(
            sent(),
            [serde_json::json!({"action": "set_gpumax", "mhz": 1800})]
        );

        // already undervolted: `u` offers the way back to the stock ceiling
        a.pending = None;
        with_cap(&mut a, Some(1800));
        a.on_key(key('u'));
        press(&mut a, KeyCode::Enter);
        assert_eq!(
            sent().last().unwrap(),
            &serde_json::json!({"action": "set_gpumax", "mhz": 2100})
        );
    }

    #[test]
    fn minus_plus_step_the_cap_and_never_leave_the_daemon_range() {
        let mut a = app(true, Some(1));
        with_cap(&mut a, Some(1800));
        a.on_key(key('-'));
        assert_eq!(
            sent().last().unwrap(),
            &serde_json::json!({"action": "set_gpumax", "mhz": 1770})
        );
        a.pending = None;
        with_cap(&mut a, Some(1500));
        let n = sent().len();
        a.on_key(key('-')); // already at the floor: nothing sent
        assert_eq!(sent().len(), n);
        with_cap(&mut a, Some(2100));
        a.on_key(key('+')); // already at the stock ceiling
        assert_eq!(sent().len(), n);
        with_cap(&mut a, Some(2090));
        a.on_key(key('+')); // clamped to 2100, never above
        assert_eq!(
            sent().last().unwrap(),
            &serde_json::json!({"action": "set_gpumax", "mhz": 2100})
        );
    }

    #[test]
    fn cap_keys_do_nothing_with_an_old_daemon_or_outside_wsl() {
        let mut a = app(true, Some(1)); // no gpu_max in the state = old daemon
        let n = sent().len();
        for c in ['-', '+', 'u'] {
            a.on_key(key(c));
        }
        assert_eq!(sent().len(), n);
        assert!(a.status.0.contains("sem suporte"), "{}", a.status.0);

        let mut a = app(false, Some(1));
        with_cap(&mut a, Some(2100));
        a.on_key(key('-'));
        assert_eq!(sent().len(), n);
        assert!(a.status.0.contains("WSL"), "{}", a.status.0);
    }

    #[test]
    fn disabling_the_protection_needs_the_typed_word() {
        let mut a = app(true, Some(1));
        a.on_key(key('X'));
        let Popup::TypeConfirm { word, action, .. } = &a.popup else {
            panic!("X must ask for confirmation")
        };
        assert_eq!(*word, "DESLIGAR");
        assert!(
            matches!(action, Action::Gpu(Request::DisableProtection { confirm }) if confirm == "DESLIGAR")
        );
        assert!(sent().is_empty(), "opening the popup sends nothing");

        // Enter on an empty or wrong word, and Esc, never reach the daemon
        press(&mut a, KeyCode::Enter);
        assert!(a.status.0.contains("nada foi alterado") && a.pending.is_none());
        a.on_key(key('X'));
        for c in "desligar".chars() {
            a.on_key(key(c));
        }
        press(&mut a, KeyCode::Enter);
        a.on_key(key('X'));
        press(&mut a, KeyCode::Esc);
        assert!(sent().is_empty() && a.pending.is_none());

        // y/Enter shortcuts of the plain confirm must not exist here: 'y' is just a typed letter
        a.on_key(key('X'));
        a.on_key(key('y'));
        assert!(matches!(a.popup, Popup::TypeConfirm { .. }) && sent().is_empty());
        press(&mut a, KeyCode::Esc);

        // the real word goes through
        a.on_key(key('X'));
        for c in "DESLIGAR".chars() {
            a.on_key(key(c));
        }
        press(&mut a, KeyCode::Enter);
        assert_eq!(
            sent(),
            [serde_json::json!({"action": "disable_protection", "confirm": "DESLIGAR"})]
        );
    }

    #[test]
    fn a_missing_or_stale_daemon_is_offline_never_protected_and_blocks_actions() {
        for age in [None, Some(600)] {
            let mut a = app(true, age);
            assert_eq!(a.daemon_status(), DaemonStatus::Offline);
            a.on_key(key('r'));
            a.on_key(key('X'));
            for c in "DESLIGAR".chars() {
                a.on_key(key(c));
            }
            press(&mut a, KeyCode::Enter);
            assert!(a.status.0.contains("offline"), "{}", a.status.0);
            assert!(sent().is_empty() && a.pending.is_none());
        }
    }

    #[test]
    fn outside_wsl_every_action_is_a_noop_with_a_message() {
        // even with a fresh, active daemon state in memory nothing is sent or spawned
        let mut a = app(false, Some(1));
        a.gpu_focus = 1;
        a.mode_sel = 1;
        press(&mut a, KeyCode::Enter);
        for c in ['a', 'r'] {
            a.on_key(key(c));
        }
        a.on_key(key('X'));
        for c in "DESLIGAR".chars() {
            a.on_key(key(c));
        }
        press(&mut a, KeyCode::Enter);
        assert!(sent().is_empty() && a.pending.is_none());
        assert!(a.status.0.contains("WSL"), "{}", a.status.0);

        a.tab = Tab::Qwen;
        a.qwen_focus = 1;
        press(&mut a, KeyCode::Enter); // opens the start confirmation...
        press(&mut a, KeyCode::Enter); // ...whose action is refused
        for c in ['i', 'x', 'd', 't'] {
            a.on_key(key(c));
        }
        assert!(a.status.0.contains("WSL") && a.pending.is_none());
        // the start/stop/agent actions never got to run: no "Carregando"/"Parando" status, no background kick
        for action in [
            Action::QwenStart("jailbreak"),
            Action::QwenStop,
            Action::QwenAgent(agent::global_scope(), 0),
        ] {
            a.run(action);
            assert!(a.status.0.contains("só funciona no WSL"), "{}", a.status.0);
            assert!(!a.shared.qwen_kick.load(Ordering::Relaxed));
        }
    }
}
