//! Aba PROSPECÇÃO: estado, teclas e desenho. Dados e ações vêm de `regolith_core::prospect`.

use crate::app::App;
use crate::ui::{key_hints, panel, strip};
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};
use regolith_core::prospect::{self, Lead, MODES, RAMOS, State};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// Sem acentos e em minúsculas, para o filtro.
fn plain(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

use regolith_core::locations::{self, State as State_};

struct Picker {
    states: bool,
    /// `(valor, rótulo)`.
    items: Vec<(String, String)>,
    filter: String,
    selected: usize,
}

impl Picker {
    fn matches(&self) -> Vec<&(String, String)> {
        let filter = plain(&self.filter);
        self.items
            .iter()
            .filter(|i| plain(&i.1).contains(&filter))
            .collect()
    }
}

const STATUSES: [&str; 5] = ["novo", "aprovado", "aberto", "recusado", "falhou"];

pub struct ProspectTab {
    home: PathBuf,
    pub state: State,
    log: Vec<String>,
    mode: usize,
    status: usize,
    ramo: usize,
    /// Onde buscar (estado e cidade do IBGE) e a lista aberta para escolher.
    estado: State_,
    cidade: String,
    picker: Option<Picker>,
    selected: usize,
    marked: BTreeSet<String>,
    expanded: bool,
    /// `L` recolhe o log do bot (os leads ficam com o espaço).
    hide_log: bool,
    email: bool,
    interval: u32,
    notice: String,
}

impl Default for ProspectTab {
    fn default() -> Self {
        Self {
            home: PathBuf::new(),
            state: State::default(),
            log: Vec::new(),
            mode: 1,
            status: 0,
            ramo: 0,
            estado: Default::default(),
            cidade: String::new(),
            picker: None,
            selected: 0,
            marked: BTreeSet::new(),
            expanded: false,
            hide_log: false,
            email: false,
            interval: 3,
            notice: String::new(),
        }
    }
}

impl ProspectTab {
    pub fn reload(&mut self, home: PathBuf) {
        self.state = prospect::load(&home);
        self.log = prospect::log_tail(&home, 40);
        // o estado vazio é "ainda não li o arquivo": cidade vazia quer dizer estado inteiro
        if self.estado.uf.is_empty() {
            let place = prospect::place(&home);
            self.estado = State_ {
                uf: place.estado,
                name: String::new(),
            };
            self.cidade = place.cidade;
        }
        self.home = home;
        self.selected = self.selected.min(self.visible().len().saturating_sub(1));
    }

    fn visible(&self) -> Vec<&Lead> {
        self.state
            .leads
            .iter()
            .filter(|l| l.mode == MODES[self.mode].0 && l.status == STATUSES[self.status])
            .collect()
    }

    /// Há uma lista aberta: ela fica com todas as teclas.
    pub fn picking(&self) -> bool {
        self.picker.is_some()
    }

    fn open_picker(&mut self, states: bool) {
        let list = if states {
            locations::states(&self.home).map(|l| l.into_iter().map(|s| (s.uf, s.name)).collect())
        } else {
            locations::cities(&self.home, &self.estado.uf).map(|l| {
                let whole = (String::new(), "Estado inteiro".to_string());
                std::iter::once(whole)
                    .chain(l.into_iter().map(|c| (c.clone(), c)))
                    .collect::<Vec<_>>()
            })
        };
        match list {
            Ok(items) => {
                self.picker = Some(Picker {
                    states,
                    items,
                    filter: String::new(),
                    selected: 0,
                })
            }
            Err(e) => self.notice = format!("{e:#}"),
        }
    }

    fn pick_key(&mut self, key: KeyEvent) {
        let Some(p) = &mut self.picker else { return };
        let n = p.matches().len();
        match key.code {
            KeyCode::Esc => self.picker = None,
            KeyCode::Down if n > 0 => p.selected = (p.selected + 1) % n,
            KeyCode::Up if n > 0 => p.selected = (p.selected + n - 1) % n,
            KeyCode::Backspace => {
                p.filter.pop();
                p.selected = 0;
            }
            KeyCode::Char(c) => {
                p.filter.push(c);
                p.selected = 0;
            }
            KeyCode::Enter => {
                let chosen = p
                    .matches()
                    .get(p.selected)
                    .map(|i| (i.0.clone(), i.1.clone()));
                let states = p.states;
                self.picker = None;
                match chosen {
                    Some((uf, name)) if states => {
                        self.estado = State_ { uf, name };
                        // outro estado: a cidade anterior não vale mais
                        self.cidade.clear();
                        self.open_picker(false);
                    }
                    Some((_, city)) => self.cidade = city,
                    None => {}
                }
            }
            _ => {}
        }
    }

    fn group_name(&self) -> String {
        let channel = if self.email { "email" } else { "whatsapp" };
        format!("{}-{channel}", MODES[self.mode].0)
    }

    /// Os marcados ou, sem marca nenhuma, o que está sob o cursor.
    fn targets(&self) -> Vec<String> {
        if !self.marked.is_empty() {
            return self.marked.iter().cloned().collect();
        }
        self.visible()
            .get(self.selected)
            .map(|l| vec![l.id.clone()])
            .unwrap_or_default()
    }

    fn run(&mut self, args: Vec<String>, done: &str) {
        self.notice = match prospect::command(&self.home, &args) {
            Ok(()) => done.into(),
            Err(e) => format!("{e:#}"),
        };
        self.reload(self.home.clone());
    }

    fn set_status(&mut self, value: &str) {
        let ids = self.targets();
        if ids.is_empty() {
            return;
        }
        let mut args = vec!["status".into(), value.into()];
        let n = ids.len();
        args.extend(ids);
        self.marked.clear();
        self.run(args, &format!("{n} lead(s): {value}"));
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        if self.picker.is_some() {
            return self.pick_key(key);
        }
        let n = self.visible().len();
        match key.code {
            KeyCode::Char(c @ '1'..='3') => {
                self.mode = c as usize - '1' as usize;
                self.selected = 0;
                self.marked.clear();
            }
            KeyCode::Char('j') | KeyCode::Down if n > 0 => self.selected = (self.selected + 1) % n,
            KeyCode::Char('k') | KeyCode::Up if n > 0 => {
                self.selected = (self.selected + n - 1) % n
            }
            KeyCode::Enter => self.expanded = !self.expanded,
            KeyCode::Char('L') => self.hide_log = !self.hide_log,
            KeyCode::Char(' ') => {
                if let Some(id) = self.visible().get(self.selected).map(|l| l.id.clone())
                    && !self.marked.remove(&id)
                {
                    self.marked.insert(id);
                }
            }
            KeyCode::Char('*') => {
                let all: BTreeSet<String> = self.visible().iter().map(|l| l.id.clone()).collect();
                self.marked = if self.marked == all {
                    BTreeSet::new()
                } else {
                    all
                };
            }
            KeyCode::Char('v') => {
                self.status = (self.status + 1) % STATUSES.len();
                self.selected = 0;
                self.marked.clear();
            }
            KeyCode::Char('f') => self.ramo = (self.ramo + 1) % RAMOS.len(),
            KeyCode::Char('e') => self.open_picker(true),
            KeyCode::Char('c') => self.open_picker(false),
            KeyCode::Char('b') => {
                // o nome do estado desfaz cidades homônimas na busca
                if self.estado.name.is_empty()
                    && let Ok(list) = locations::states(&self.home)
                    && let Some(s) = list.into_iter().find(|s| s.uf == self.estado.uf)
                {
                    self.estado = s;
                }
                let args = [
                    "search",
                    "--mode",
                    MODES[self.mode].0,
                    "--ramo",
                    RAMOS[self.ramo],
                    "--cidade",
                    &self.cidade,
                    "--estado",
                    &self.estado.name,
                    "--uf",
                    &self.estado.uf,
                ]
                .map(String::from);
                self.run(args.to_vec(), "busca iniciada: acompanhe no log");
            }
            KeyCode::Char('a') => self.set_status("aprovado"),
            KeyCode::Char('x') => self.set_status("recusado"),
            KeyCode::Char('w') => self.email = !self.email,
            KeyCode::Char('+' | '=') => self.interval = (self.interval + 1).min(120),
            KeyCode::Char('-') => self.interval = self.interval.saturating_sub(1).max(1),
            KeyCode::Char('g') => {
                let ids = self.targets();
                if ids.is_empty() {
                    return;
                }
                let channel = if self.email { "email" } else { "whatsapp" };
                let mut args: Vec<String> = vec![
                    "group".into(),
                    self.group_name(),
                    "--channel".into(),
                    channel.into(),
                    "--interval".into(),
                    self.interval.to_string(),
                ];
                let done = format!("{} no grupo {}", ids.len(), self.group_name());
                args.extend(ids);
                self.marked.clear();
                self.run(args, &done);
            }
            KeyCode::Char('i') => {
                let name = self.group_name();
                match self.state.groups.get(&name).map(|g| g.running) {
                    Some(true) => self.run(vec!["stop".into(), name], "disparo parando"),
                    Some(false) => self.run(vec!["run".into(), name], "disparo iniciado"),
                    None => self.notice = format!("grupo {name} vazio: use g para adicionar"),
                }
            }
            _ => {}
        }
    }
}

fn detail(l: &Lead) -> String {
    format!(
        "{}\n{}\nTelefone: {}\nE-mail: {}\nSite: {}\nEndereço: {}\nMapa: {}\nStatus: {} · achado em {}",
        l.name, l.description, l.phone, l.email, l.site, l.address, l.map, l.status, l.found
    )
}

pub fn draw(f: &mut Frame, app: &App, th: &Theme) {
    let t = &app.prospect;
    let [strip_area, head, body, log_area, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(2),
        Constraint::Min(5),
        Constraint::Length(if t.hide_log { 0 } else { 9 }),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    f.render_widget(Paragraph::new(strip(app, th)), strip_area);

    let modes: Vec<Span> = MODES
        .iter()
        .enumerate()
        .map(|(i, (_, label))| {
            let style = if i == t.mode {
                th.selected()
            } else {
                th.muted()
            };
            Span::styled(format!(" {} {label} ", i + 1), style)
        })
        .collect();
    let group = t.group_name();
    let group_info = t.state.groups.get(&group).map_or("vazio".into(), |g| {
        format!(
            "{} leads, a cada {} min{}",
            g.ids.len(),
            g.interval,
            if g.running { ", RODANDO" } else { "" }
        )
    });
    let filters = format!(
        " status: {} · ramo: {} · local: {}/{} · grupo {group} ({group_info}) · novo intervalo: {} min",
        STATUSES[t.status],
        RAMOS[t.ramo],
        if t.cidade.is_empty() {
            "estado inteiro"
        } else {
            &t.cidade
        },
        t.estado.uf,
        t.interval
    );
    f.render_widget(
        Paragraph::new(vec![
            Line::from(modes),
            Line::from(Span::styled(filters, th.muted())),
        ]),
        head,
    );

    let leads = t.visible();
    if let Some(p) = &t.picker {
        let items: Vec<ListItem> = p
            .matches()
            .iter()
            .map(|i| ListItem::new(i.1.clone()))
            .collect();
        let mut state = ListState::default().with_selected(Some(p.selected));
        let title = format!(
            "{}: {}_  (digite para filtrar, ⏎ escolhe, Esc fecha)",
            if p.states { "ESTADO" } else { "CIDADE" },
            p.filter
        );
        f.render_stateful_widget(
            List::new(items)
                .block(panel(&title, th))
                .highlight_style(th.selected()),
            body,
            &mut state,
        );
    } else if t.expanded
        && let Some(l) = leads.get(t.selected)
    {
        f.render_widget(
            Paragraph::new(detail(l))
                .wrap(Wrap { trim: false })
                .block(panel("LEAD", th)),
            body,
        );
    } else {
        let items: Vec<ListItem> = leads
            .iter()
            .map(|l| {
                let mark = if t.marked.contains(&l.id) {
                    "[x] "
                } else {
                    "[ ] "
                };
                ListItem::new(Line::from(vec![
                    Span::styled(mark, th.bold(th.accent2)),
                    Span::raw(format!("{:<34.34} ", l.name)),
                    Span::styled(
                        format!("{:<14} {:<30.30} {}", l.phone, l.email, l.kind),
                        th.muted(),
                    ),
                ]))
            })
            .collect();
        let mut state = ListState::default().with_selected(Some(t.selected));
        f.render_stateful_widget(
            List::new(items)
                .block(panel("LEADS", th))
                .highlight_style(th.selected()),
            body,
            &mut state,
        );
    }

    let rows = usize::from(log_area.height.saturating_sub(2));
    let log = t.log[t.log.len().saturating_sub(rows)..].join("\n");
    f.render_widget(
        Paragraph::new(log).block(panel("O QUE O BOT ESTÁ FAZENDO", th)),
        log_area,
    );
    f.render_widget(
        Paragraph::new(format!(
            " {} lead(s) · {} marcado(s) · {}",
            leads.len(),
            t.marked.len(),
            t.notice
        ))
        .style(Style::default().fg(th.warn)),
        status,
    );
    f.render_widget(
        Paragraph::new(key_hints(
            &[
                ("b", "buscar"),
                ("f e c", "ramo/estado/cidade"),
                ("v", "status"),
                ("espaço *", "marcar"),
                ("a/x", "aprovar/recusar"),
                ("w +-", "canal/intervalo"),
                ("g", "pôr no grupo"),
                ("i", "disparar/parar"),
                ("⏎", "detalhes"),
            ],
            th,
        )),
        help,
    );
}
