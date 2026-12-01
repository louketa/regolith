//! Command palette (`/` or Ctrl+P): one search box over everything the hub can open or go to. This file is the
//! pure part: the catalog of entries, the matcher and the keys. `App::palette_run` does what an `Action` says and
//! `palette_ui` draws it. Starting and stopping systems is left out on purpose: a stray Enter must not touch prod.

use crate::home_cfg::Kind;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// Longest query; more is never a real search.
const MAX_INPUT: usize = 64;
/// Rows a PageUp/PageDown moves.
const PAGE: usize = 8;

/// What an entry does, in terms `App::palette_run` already has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// The Início screen.
    Home,
    /// A capital-letter jump (`W S D K A R G Q`).
    Jump(char),
    /// An Início menu entry, by its key (lazygit, btop, themes, ...): the same code the menu runs.
    Start(char),
    /// Claude on account `n` (index into `start_ui::CLAUDE_MODES`).
    Claude(usize),
    /// The SSH connection `n` of `ssh.toml`.
    Ssh(usize),
    /// Select system `n` (index into the services) and show it in Sistemas.
    System(usize),
    /// A dynamic tab, by index.
    Dyn(usize),
    /// Go to DAILY and press this key there.
    Daily(char),
    /// A WTF panel: page index, then panel index inside that page.
    Panel(usize, usize),
    /// The Produção (`true`) or Local (`false`) sub-tab of Sistemas.
    /// Sub-tab of Sistemas (index into the groups).
    Group(usize),
    /// The Bots panel under the Sistemas list.
    Bots,
    /// A result from outside the hub (a work item, a pull request): it carries a `Link`, see `Entry::link`.
    Link,
    Help,
    Quit,
}

/// Where a remote result leads: Enter opens `url`, Ctrl+Y copies `copy` ("AB#15103", a PR address).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub url: String,
    pub copy: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub label: String,
    pub group: String,
    /// The key that does the same without the palette ("W", "g"); empty when there is none.
    pub hint: String,
    /// Extra words that find the entry ("banco" finds pgcli) without showing.
    pub aliases: String,
    pub action: Action,
    /// Set on remote results only.
    pub link: Option<Link>,
}

impl Entry {
    /// A result that lives outside the hub (a work item, a pull request).
    pub fn remote(
        label: String,
        group: String,
        aliases: String,
        url: String,
        copy: String,
    ) -> Entry {
        Entry {
            label,
            group,
            hint: String::new(),
            aliases,
            action: Action::Link,
            link: Some(Link { url, copy }),
        }
    }
}

fn entry(label: &str, group: &'static str, hint: &str, aliases: &str, action: Action) -> Entry {
    Entry {
        label: label.into(),
        group: group.into(),
        hint: hint.into(),
        aliases: aliases.into(),
        action,
        link: None,
    }
}

/// One panel of the WTF dashboard, as the palette needs it to jump there.
pub struct PanelInfo {
    pub page: usize,
    pub index: usize,
    /// Empty when the dashboard has a single page (then the label leaves it out).
    pub page_name: String,
    pub title: String,
    /// What finds the panel besides its title, see `panel_aliases`.
    pub aliases: String,
}

/// What varies with the running hub: its systems as (project, name), SSH connection names, dynamic tab titles
/// and the panels of the WTF dashboard.
pub struct Catalog<'a> {
    /// Names of the Sistemas sub-tabs.
    pub groups: &'a [String],
    pub systems: &'a [(String, String)],
    pub ssh: &'a [String],
    pub tabs: &'a [String],
    pub panels: &'a [PanelInfo],
}

/// Words that find a WTF panel by what it shows, plus the data it is configured with (the repos of a GitHub panel,
/// the org of Azure DevOps, the city of the weather), so "crater" leads to the panel that lists that repo.
pub fn panel_aliases(kind: &Kind) -> String {
    match kind {
        Kind::Calendar => "calendario agenda data hoje mes dia".into(),
        Kind::Weather { city } => format!("clima tempo previsao chuva temperatura {city}"),
        Kind::System { .. } => "maquina uptime hostname".into(),
        Kind::HackerNews => "hacker news hn noticias tech".into(),
        Kind::Resources => "recursos cpu memoria ram disco uso".into(),
        Kind::Notes { .. } => "notas anotacoes notes bloco lembretes".into(),
        Kind::Github { user, repos } => format!(
            "github git prs pull requests issues repositorios {user} {}",
            repos.join(" ")
        ),
        Kind::AzDo { org, project } => {
            format!("azure devops boards work items tarefas builds pipelines {org} {project}")
        }
        Kind::Feed { .. } => "feed rss noticias artigos".into(),
        Kind::IpInfo => "ip rede publico internet".into(),
        Kind::UrlCheck { .. } => "urls sites servicos status ping online no ar".into(),
        Kind::Todoist { .. } => "todoist tarefas tasks todo pendencias".into(),
        Kind::Claude { .. } => {
            "claude code agente agent smith sessao session map contexto git commits mudancas".into()
        }
    }
}

/// Every entry, in the order shown when the search is empty.
pub fn entries(c: &Catalog) -> Vec<Entry> {
    use Action::*;
    let mut out = vec![
        entry(
            "Início",
            "Ir para",
            "H",
            "home tela inicial menu logo",
            Home,
        ),
        entry(
            "WTF · dashboard",
            "Ir para",
            "W",
            "wtf dashboard home painel",
            Jump('W'),
        ),
        entry(
            "Mega Brain · microfone",
            "Ir para",
            "M",
            "mega brain microfone voz falar atalhos agente nota chrome email",
            Jump('M'),
        ),
        entry(
            "Sistemas",
            "Ir para",
            "S",
            "sistemas servicos ligar desligar projetos bots producao local",
            Jump('S'),
        ),
        entry(
            "Daily",
            "Ir para",
            "D",
            "daily standup relatorio commits resumo",
            Jump('D'),
        ),
        entry(
            "Calculadora",
            "Ir para",
            "K",
            "calculadora calc conta contas matematica expressao hexadecimal binario porcentagem",
            Jump('K'),
        ),
        entry(
            "Mr Smith",
            "Ir para",
            "A",
            "mr smith agentes agents claude code sessoes subagentes dashboard",
            Jump('A'),
        ),
        entry(
            "Modo GPU",
            "Ir para",
            "G",
            "gpu nvidia placa de video economia desempenho",
            Jump('G'),
        ),
        entry(
            "Modo QWEN",
            "Ir para",
            "Q",
            "qwen llm local modelo servidor ia",
            Jump('Q'),
        ),
        entry(
            "SSH",
            "Ir para",
            "R",
            "ssh remoto servidores conexoes",
            Jump('R'),
        ),
        entry(
            "Avisos",
            "Ir para",
            "N",
            "avisos toasts notificacoes claude agentes progresso",
            Jump('N'),
        ),
        entry(
            "Temas",
            "Ir para",
            "t",
            "tema cores paleta aparencia visual",
            Start('t'),
        ),
        entry(
            "Configurações",
            "Ir para",
            ",",
            "configuracoes opcoes preferencias animacoes tela inicial",
            Start('o'),
        ),
        entry(
            "Lazygit",
            "Ferramenta",
            "g",
            "git commit branch diff push repositorio sistema selecionado",
            Start('g'),
        ),
        entry(
            "Lazydocker",
            "Ferramenta",
            "d",
            "docker containers compose imagens sistema selecionado",
            Start('d'),
        ),
        entry(
            "btop",
            "Ferramenta",
            "b",
            "monitor processos cpu memoria recursos maquina",
            Start('b'),
        ),
        entry(
            "spotatui",
            "Ferramenta",
            "f",
            "spotify musica player",
            Start('f'),
        ),
        entry(
            "atac",
            "Ferramenta",
            "i",
            "api postman insomnia request http rest cliente requisicao sistema selecionado",
            Start('i'),
        ),
        entry(
            "WhatsApp",
            "Ferramenta",
            "z",
            "whatsapp wpp zap wptui mensagens conversa",
            Start('z'),
        ),
        entry(
            "yt-dlp",
            "Ferramenta",
            "v",
            "baixar download video youtube ytdlp clipe trailer reel link musica audio",
            Start('v'),
        ),
        entry(
            "Nvim",
            "Ferramenta",
            "n",
            "editor vim neovim codigo editar arquivo",
            Start('n'),
        ),
        entry(
            "pgcli",
            "Ferramenta",
            "c",
            "postgres banco de dados sql psql consulta",
            Start('c'),
        ),
        entry(
            "lazysql",
            "Ferramenta",
            "l",
            "banco de dados sql tabelas consulta",
            Start('l'),
        ),
        entry(
            "Claude · conta work",
            "Claude",
            "a w",
            "claude ia assistente trabalho empresa",
            Claude(0),
        ),
        entry(
            "Claude · conta personal",
            "Claude",
            "a p",
            "claude ia assistente pessoal",
            Claude(1),
        ),
        entry(
            "Daily · gerar com o claude",
            "Daily",
            "g",
            "gerar daily standup resumo escrever",
            Daily('g'),
        ),
        entry(
            "Daily · copiar",
            "Daily",
            "y",
            "copiar daily clipboard area de transferencia",
            Daily('y'),
        ),
        entry(
            "Daily · coletar de novo",
            "Daily",
            "r",
            "recoletar atualizar commits work items",
            Daily('r'),
        ),
        entry(
            "Sistemas · Bots",
            "Sistemas",
            "Tab",
            "bots jobs fila worker telegram",
            Bots,
        ),
        entry(
            "Ajuda · teclas da tela",
            "Hub",
            "?",
            "ajuda atalhos teclas help",
            Help,
        ),
        entry("Sair", "Hub", "q", "sair fechar encerrar quit", Quit),
    ];
    // one entry per group of `modos.toml`, before "Sistemas · Bots"
    let bots_at = out
        .iter()
        .position(|e| e.action == Bots)
        .unwrap_or(out.len());
    let group_entries = c.groups.iter().enumerate().map(|(i, name)| {
        let aliases = match name.as_str() {
            "Produção" => "producao prod ambiente remoto somente leitura",
            "Local" => "local dev desenvolvimento maquina",
            _ => "grupo",
        };
        entry(
            &format!("Sistemas · {name}"),
            "Sistemas",
            &(i + 1).to_string(),
            aliases,
            Group(i),
        )
    });
    out.splice(bots_at..bots_at, group_entries);
    // WTF panels sit with the other screens, before the (possibly long) lists of what the hub has loaded
    let at = out
        .iter()
        .position(|e| e.group == "Sistemas")
        .unwrap_or(out.len());
    let panels = c.panels.iter().map(|p| {
        let label = if p.page_name.is_empty() {
            format!("WTF · {}", p.title)
        } else {
            format!("WTF · {} · {}", p.page_name, p.title)
        };
        entry(
            &label,
            "WTF",
            "",
            &format!("{} {}", p.page_name, p.aliases),
            Panel(p.page, p.index),
        )
    });
    out.splice(at..at, panels);
    // an empty name is a hidden system
    let shown = c
        .systems
        .iter()
        .enumerate()
        .filter(|(_, (_, n))| !n.is_empty());
    out.extend(shown.map(|(i, (project, name))| {
        entry(
            &format!("{project} · {name}"),
            "Sistema",
            "",
            "sistema selecionar ir para",
            System(i),
        )
    }));
    out.extend(c.ssh.iter().enumerate().map(|(i, name)| {
        entry(
            &format!("SSH · {name}"),
            "SSH",
            "",
            "conectar remoto servidor",
            Ssh(i),
        )
    }));
    out.extend(
        c.tabs
            .iter()
            .enumerate()
            .map(|(i, title)| entry(&format!("Aba · {title}"), "Aba", "", "aba dinamica", Dyn(i))),
    );
    out
}

// ---------- matching ----------

/// Lowercase without accents, so "inicio" finds "Início" and "acao" finds "Ação".
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

fn find_sub(text: &[char], token: &[char]) -> Option<usize> {
    text.windows(token.len()).position(|w| w == token)
}

/// How well one word matches `text` (both folded): a substring beats scattered letters, a word start beats the
/// middle of a word, earlier beats later. Scattered letters ("lzg" in "lazygit") only count from 3 letters on and
/// only when `fuzzy`: over a long text of aliases they would match almost anything.
fn score_token(token: &[char], text: &[char], fuzzy: bool) -> Option<i32> {
    if token.is_empty() {
        return Some(0);
    }
    if let Some(pos) = find_sub(text, token) {
        let mut score = 100 - pos.min(40) as i32;
        if pos == 0 || !text[pos - 1].is_alphanumeric() {
            score += 40;
        }
        if pos == 0 {
            score += 20;
        }
        return Some(score);
    }
    if !fuzzy || token.len() < 3 {
        return None;
    }
    let (mut next, mut last, mut first, mut score) = (0, None::<usize>, 0, 20);
    for (i, &c) in text.iter().enumerate() {
        if next == token.len() {
            break;
        }
        if c == token[next] {
            if next == 0 {
                first = i;
            }
            if last.is_some_and(|l| l + 1 == i) {
                score += 6;
            }
            if i == 0 || !text[i - 1].is_alphanumeric() {
                score += 8;
            }
            last = Some(i);
            next += 1;
        }
    }
    let last = last.filter(|_| next == token.len())?;
    // letters far apart are a coincidence, not a typo of the name ("dai" is not d-in-prod ... a-i-in-lojinha)
    let span = last - first + 1;
    if span > token.len() * 2 + 1 {
        return None;
    }
    Some((score - (span - token.len()) as i32).max(1))
}

/// Score of `entry` for `query`, or `None` when some word of the query finds nothing. Every word must match;
/// matching the label is worth twice as much as matching only its aliases and group.
pub fn score(query: &str, entry: &Entry) -> Option<i32> {
    let label: Vec<char> = fold(&entry.label).chars().collect();
    let extra: Vec<char> = fold(&format!("{} {}", entry.group, entry.aliases))
        .chars()
        .collect();
    let mut total = 0;
    for word in fold(query).split_whitespace() {
        let word: Vec<char> = word.chars().collect();
        let best = match (
            score_token(&word, &label, true),
            score_token(&word, &extra, false),
        ) {
            (Some(l), Some(e)) => l.max(e / 2),
            (Some(l), None) => l,
            (None, Some(e)) => e / 2,
            (None, None) => return None,
        };
        total += best;
    }
    // a shorter label is the more direct hit ("Daily" before "Daily · copiar")
    Some(total - (label.len() / 4) as i32)
}

// ---------- remote queries: AB# and @ ----------

/// What an `AB#` or `@` search asks the outside world.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Query {
    /// My open work items (`AB#`).
    Mine,
    /// One work item by its number (`AB#15103`).
    Id(u64),
    /// Work items whose title contains the text (`AB# login`).
    Text(String),
    /// Open pull requests waiting for my review or opened by me (`@`).
    Prs,
}

/// The remote query typed in `input` plus the words that filter its answer locally, or `None` for a plain
/// command search. `AB#` is Azure Boards' own link syntax; `@` lists pull requests, and what follows it filters.
pub fn parse_query(input: &str) -> Option<(Query, String)> {
    let s = input.trim_start();
    if let Some(rest) = s.strip_prefix('@') {
        return Some((Query::Prs, rest.trim().to_string()));
    }
    if !s.get(..3)?.eq_ignore_ascii_case("ab#") {
        return None;
    }
    let rest = s[3..].trim();
    let query = if rest.is_empty() {
        Query::Mine
    } else {
        match rest.parse::<u64>() {
            Ok(id) if rest.bytes().all(|b| b.is_ascii_digit()) => Query::Id(id),
            _ => Query::Text(rest.to_string()),
        }
    };
    Some((query, String::new()))
}

/// Quiet time after the last key before a number or title is sent: typing `AB#15103` is five edits, one request.
const TYPING_PAUSE: Duration = Duration::from_millis(350);

fn pause(query: &Query) -> Duration {
    match query {
        Query::Id(_) | Query::Text(_) => TYPING_PAUSE,
        // fetched once and filtered here, so there is nothing to wait for
        Query::Mine | Query::Prs => Duration::ZERO,
    }
}

enum Load {
    /// Waiting out the typing pause, or for the answer.
    Waiting,
    Ready,
    Failed(String),
}

/// The list while the input is a remote query: its answer, and the words that narrow it locally.
struct Remote {
    query: Query,
    filter: String,
    items: Vec<Entry>,
    load: Load,
}

/// What the list shows, for the drawing.
#[derive(Debug, PartialEq, Eq)]
pub enum View<'a> {
    /// The catalog of commands.
    Commands,
    /// A remote query is waiting for its answer.
    Loading,
    Failed(&'a str),
    /// A remote query's answer (possibly empty).
    Results,
}

// ---------- state and keys ----------

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    Close,
    Run(Action),
    /// Enter on a remote result: open this address.
    Open(String),
    /// Ctrl+Y on a remote result: copy this text.
    Copy(String),
    Quit,
}

pub struct Palette {
    pub entries: Vec<Entry>,
    pub input: String,
    pub selected: usize,
    /// Indices into `shown()`, best first.
    pub results: Vec<usize>,
    /// Footer message (copied / could not copy), cleared by the next key.
    pub note: Option<(String, bool)>,
    remote: Option<Remote>,
    /// Answers already fetched while this palette is open: typing a query again costs nothing.
    cache: HashMap<Query, Vec<Entry>>,
    inflight: HashSet<Query>,
    /// A query waiting out the typing pause: (when it is due, what to ask).
    pending: Option<(Instant, Query)>,
}

impl Palette {
    pub fn new(entries: Vec<Entry>) -> Palette {
        let mut p = Palette {
            entries,
            input: String::new(),
            selected: 0,
            results: Vec::new(),
            note: None,
            remote: None,
            cache: HashMap::new(),
            inflight: HashSet::new(),
            pending: None,
        };
        p.rank_commands();
        p
    }

    /// What `results` points into: the catalog, or the answer of a remote query.
    pub fn shown(&self) -> &[Entry] {
        self.remote.as_ref().map_or(&self.entries, |r| &r.items)
    }

    pub fn view(&self) -> View<'_> {
        match self.remote.as_ref().map(|r| &r.load) {
            None => View::Commands,
            Some(Load::Waiting) => View::Loading,
            Some(Load::Failed(e)) => View::Failed(e),
            Some(Load::Ready) => View::Results,
        }
    }

    /// A remote query is waiting for its answer (the screen keeps animating its spinner).
    pub fn loading(&self) -> bool {
        self.view() == View::Loading
    }

    fn rank_commands(&mut self) {
        self.selected = 0;
        if self.input.trim().is_empty() {
            self.results = (0..self.entries.len()).collect();
            return;
        }
        let mut scored: Vec<(i32, usize)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| score(&self.input, e).map(|s| (s, i)))
            .collect();
        // best first; equal scores keep the catalog order
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        self.results = scored.into_iter().map(|(_, i)| i).collect();
    }

    /// Orders a remote answer: the PR list is narrowed by the words after `@`; work items come as the server ranked them.
    fn rank_remote(&mut self) {
        self.selected = 0;
        let Some(r) = &self.remote else { return };
        if !matches!(r.load, Load::Ready) {
            self.results.clear();
        } else if r.query != Query::Prs || r.filter.is_empty() {
            self.results = (0..r.items.len()).collect();
        } else {
            let mut scored: Vec<(i32, usize)> = r
                .items
                .iter()
                .enumerate()
                .filter_map(|(i, e)| score(&r.filter, e).map(|s| (s, i)))
                .collect();
            scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            self.results = scored.into_iter().map(|(_, i)| i).collect();
        }
    }

    /// The input changed: a plain command search, or a remote query to schedule (or serve from the cache).
    fn input_changed(&mut self, now: Instant) {
        let Some((query, filter)) = parse_query(&self.input) else {
            self.remote = None;
            self.pending = None;
            self.rank_commands();
            return;
        };
        // same query, only the local words changed: nothing to fetch
        if let Some(r) = self.remote.as_mut().filter(|r| r.query == query) {
            r.filter = filter;
            self.rank_remote();
            return;
        }
        let cached = self.cache.get(&query).cloned();
        self.pending = match &cached {
            // a query already on its way will fill the list when it answers
            None if !self.inflight.contains(&query) => Some((now + pause(&query), query.clone())),
            _ => None,
        };
        let load = if cached.is_some() {
            Load::Ready
        } else {
            Load::Waiting
        };
        self.remote = Some(Remote {
            query,
            filter,
            items: cached.unwrap_or_default(),
            load,
        });
        self.rank_remote();
    }

    /// The query whose typing pause is over, to hand to the network (once).
    pub fn take_due(&mut self, now: Instant) -> Option<Query> {
        if !self.pending.as_ref().is_some_and(|(at, _)| *at <= now) {
            return None;
        }
        let (_, query) = self.pending.take()?;
        self.inflight.insert(query.clone());
        Some(query)
    }

    /// The answer to `query`. It is kept even when the input moved on, so coming back to it is instant.
    pub fn apply_remote(&mut self, query: Query, result: Result<Vec<Entry>, String>) {
        self.inflight.remove(&query);
        let current = self.remote.as_ref().is_some_and(|r| r.query == query);
        match result {
            Ok(items) => {
                self.cache.insert(query, items.clone());
                if let Some(r) = self.remote.as_mut().filter(|_| current) {
                    (r.items, r.load) = (items, Load::Ready);
                    self.rank_remote();
                }
            }
            Err(e) => {
                if let Some(r) = self.remote.as_mut().filter(|_| current) {
                    r.load = Load::Failed(e);
                    self.results.clear();
                    self.selected = 0;
                }
            }
        }
    }

    pub fn current(&self) -> Option<&Entry> {
        self.results
            .get(self.selected)
            .and_then(|&i| self.shown().get(i))
    }

    fn step(&mut self, delta: isize) {
        let n = self.results.len() as isize;
        if n > 0 {
            self.selected = (self.selected as isize + delta).rem_euclid(n) as usize;
        }
    }

    fn page(&mut self, down: bool) {
        let last = self.results.len().saturating_sub(1);
        self.selected = if down {
            (self.selected + PAGE).min(last)
        } else {
            self.selected.saturating_sub(PAGE)
        };
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Outcome {
        self.on_key_at(key, Instant::now())
    }

    /// `on_key` with the clock given, so the typing pause can be tested.
    pub fn on_key_at(&mut self, key: KeyEvent, now: Instant) -> Outcome {
        self.note = None;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Esc => return Outcome::Close,
            KeyCode::Char('c') if ctrl => return Outcome::Quit,
            KeyCode::Enter => {
                return match self.current() {
                    None => Outcome::Nothing,
                    Some(e) => match &e.link {
                        Some(link) => Outcome::Open(link.url.clone()),
                        None => Outcome::Run(e.action),
                    },
                };
            }
            KeyCode::Char('y') if ctrl => {
                if let Some(link) = self.current().and_then(|e| e.link.as_ref()) {
                    return Outcome::Copy(link.copy.clone());
                }
            }
            KeyCode::Down | KeyCode::Tab => self.step(1),
            KeyCode::Up | KeyCode::BackTab => self.step(-1),
            KeyCode::Char('n') if ctrl => self.step(1),
            KeyCode::Char('p') if ctrl => self.step(-1),
            KeyCode::PageDown => self.page(true),
            KeyCode::PageUp => self.page(false),
            KeyCode::Char('u') if ctrl => {
                self.input.clear();
                self.input_changed(now);
            }
            KeyCode::Char('w') if ctrl => {
                let kept = self.input.trim_end().rfind(' ').map_or(0, |i| i + 1);
                self.input.truncate(kept);
                self.input_changed(now);
            }
            KeyCode::Backspace => {
                self.input.pop();
                self.input_changed(now);
            }
            KeyCode::Char(c)
                if !ctrl
                    && !key.modifiers.contains(KeyModifiers::ALT)
                    && self.input.chars().count() < MAX_INPUT =>
            {
                self.input.push(c);
                self.input_changed(now);
            }
            _ => {}
        }
        Outcome::Nothing
    }
}

#[cfg(test)]
mod tests;
