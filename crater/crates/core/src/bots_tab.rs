//! BOTS tab state: projects -> bots -> jobs, fed by the Laravel admin API.
//! Pure logic only: keys return a `Cmd`, `exec` runs it against a `Transport`, `apply` folds the result back.

use bot_worker::config::{self, Env};
use bot_worker::http::{Curl, Reply, Transport};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How often the bots are refreshed while the panel has the focus.
pub const REFRESH: Duration = Duration::from_secs(3);
/// A running job whose last heartbeat is older than this does not count as an active worker.
const ONLINE_SECS: i64 = 90;
/// Job type the hub enqueues for a bot of type `echo` (served by the worker's built-in echo).
const ECHO_JOB: &str = "echo.test";

#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub id: u64,
    pub name: String,
    pub bots_count: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bot {
    pub id: u64,
    pub project_id: u64,
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub pending: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct JobRow {
    pub id: u64,
    pub kind: String,
    pub status: String,
    pub created_at: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct JobDetail {
    pub row: JobRow,
    pub attempts: u64,
    pub worker_id: Option<String>,
    pub payload: Value,
    pub result: Value,
    pub log_tail: Vec<String>,
}

/// Newest heartbeat among running jobs, as unix seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Worker {
    pub id: Option<String>,
    pub heartbeat_at: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub projects: Vec<Project>,
    pub bots: Vec<Bot>,
    pub worker: Option<Worker>,
    pub jobs: Vec<JobRow>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    Projects,
    Bots,
    Jobs,
    Detail,
}

#[derive(Debug, PartialEq)]
pub enum Cmd {
    Refresh { jobs_of: Option<u64> },
    Toggle { bot: u64, enabled: bool },
    Cancel(u64),
    Enqueue { bot: u64, enabled: bool },
    Detail(u64),
}

pub enum Msg {
    Snapshot {
        jobs_of: Option<u64>,
        result: Result<Snapshot, String>,
    },
    Toggled {
        bot: u64,
        prev: bool,
        result: Result<bool, String>,
    },
    Detail(Result<JobDetail, String>),
    Done(Result<String, String>),
}

pub struct BotsTab {
    /// Environment shown in the header (config file name) and the host it talks to.
    pub env_name: String,
    pub host: String,
    /// More than one environment exists, so `E` can switch.
    pub can_switch: bool,
    /// Instructions shown instead of data when there is no usable admin token.
    pub setup: Option<Vec<String>>,
    /// `setup` explains a failure (missing/invalid config), not just a next step: drawn as the 404 card.
    pub setup_error: bool,
    /// The 404 card shows the original error message (toggled with Enter/Space).
    pub error_open: bool,
    pub level: Level,
    pub projects: Vec<Project>,
    pub bots: Vec<Bot>,
    /// Jobs of the bot being inspected; `None` until the first load.
    pub jobs: Option<Vec<JobRow>>,
    pub detail: Option<JobDetail>,
    pub worker: Option<Worker>,
    pub sel_project: usize,
    pub sel_bot: usize,
    pub sel_job: usize,
    project_id: u64,
    bot_id: u64,
    /// Bots with a PATCH in flight: refreshes must not overwrite their optimistic state.
    toggling: Vec<u64>,
    /// Job whose detail was requested; a reply for another job is stale.
    detail_job: u64,
    /// Job awaiting y/n before being cancelled.
    pub confirm: Option<u64>,
    /// Last action result: (message, ok).
    pub status: Option<(String, bool)>,
    /// Last refresh error; the old data stays on screen.
    pub error: Option<String>,
    pub loaded: bool,
    loading: bool,
    last_fetch: Option<Instant>,
}

impl BotsTab {
    pub fn new(setup: Option<Vec<String>>) -> Self {
        BotsTab {
            env_name: "local".into(),
            host: String::new(),
            can_switch: false,
            setup,
            setup_error: false,
            error_open: false,
            level: Level::Projects,
            projects: vec![],
            bots: vec![],
            jobs: None,
            detail: None,
            worker: None,
            sel_project: 0,
            sel_bot: 0,
            sel_job: 0,
            project_id: 0,
            bot_id: 0,
            toggling: vec![],
            detail_job: 0,
            confirm: None,
            status: None,
            error: None,
            loaded: false,
            loading: false,
            last_fetch: None,
        }
    }

    fn friendly(&self, e: String) -> String {
        friendly_error(&e, &self.host, self.can_switch)
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    /// Bots of the project being browsed.
    pub fn project_bots(&self) -> Vec<&Bot> {
        self.bots
            .iter()
            .filter(|b| b.project_id == self.project_id)
            .collect()
    }

    pub fn current_project(&self) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == self.project_id)
    }

    pub fn current_bot(&self) -> Option<&Bot> {
        self.bots.iter().find(|b| b.id == self.bot_id)
    }

    fn selected_project(&self) -> Option<&Project> {
        self.projects.get(self.sel_project)
    }

    fn selected_bot(&self) -> Option<&Bot> {
        self.project_bots().get(self.sel_bot).copied()
    }

    fn selected_job(&self) -> Option<&JobRow> {
        self.jobs.as_ref()?.get(self.sel_job)
    }

    /// (enabled, total) bots of a project, from the loaded bot list.
    pub fn counts(&self, project: u64) -> (usize, usize) {
        let all = self.bots.iter().filter(|b| b.project_id == project);
        (all.clone().filter(|b| b.enabled).count(), all.count())
    }

    fn jobs_of(&self) -> Option<u64> {
        matches!(self.level, Level::Jobs | Level::Detail).then_some(self.bot_id)
    }

    pub fn invalidate(&mut self) {
        self.last_fetch = None;
    }

    /// Called every frame while the tab is visible: a refresh when one is due.
    #[doc(hidden)]
    pub fn tick(&mut self) -> Option<Cmd> {
        self.tick_with(REFRESH)
    }

    /// Like `tick`, refreshing at most once per `every` (the panel sits on the Systems tab all the time, so
    /// it asks the API less often while it does not have the focus).
    pub fn tick_with(&mut self, every: Duration) -> Option<Cmd> {
        if self.setup.is_some() || self.loading {
            return None;
        }
        if self.last_fetch.is_some_and(|at| at.elapsed() < every) {
            return None;
        }
        self.loading = true;
        self.last_fetch = Some(Instant::now());
        Some(Cmd::Refresh {
            jobs_of: self.jobs_of(),
        })
    }

    /// The cursor is on the first row of the first level: one more `k` leaves the panel.
    pub fn at_top(&self) -> bool {
        self.level == Level::Projects && self.sel_project == 0
    }

    /// The panel is the 404 error card (bad config, or the first load failed).
    pub fn shows_error(&self) -> bool {
        self.setup_error || (self.setup.is_none() && !self.loaded && self.error.is_some())
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Option<Cmd> {
        if self.shows_error() && matches!(key.code, KeyCode::Enter | KeyCode::Char(' ')) {
            self.error_open = !self.error_open;
            return None;
        }
        if self.setup.is_some() {
            return None;
        }
        if let Some(job) = self.confirm.take() {
            if matches!(key.code, KeyCode::Char('y') | KeyCode::Enter) {
                self.status = Some((format!("Cancelando job #{job}..."), true));
                return Some(Cmd::Cancel(job));
            }
            self.status = Some(("Cancelado.".into(), true));
            return None;
        }
        let back = matches!(key.code, KeyCode::Esc | KeyCode::Char('h') | KeyCode::Left);
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.move_sel(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_sel(-1),
            KeyCode::Char('r') => self.invalidate(),
            _ if back => self.go_back(),
            KeyCode::Enter | KeyCode::Char(' ') => {
                return self.enter(key.code == KeyCode::Char(' '));
            }
            KeyCode::Char('J') if self.level == Level::Bots => return self.open_jobs(),
            KeyCode::Char('e') if matches!(self.level, Level::Bots | Level::Jobs) => {
                return self.enqueue();
            }
            KeyCode::Char('c') if self.level == Level::Jobs => self.ask_cancel(),
            _ => {}
        }
        None
    }

    fn move_sel(&mut self, delta: isize) {
        let (sel, len) = match self.level {
            Level::Projects => (&mut self.sel_project, self.projects.len()),
            Level::Bots => {
                let n = self
                    .bots
                    .iter()
                    .filter(|b| b.project_id == self.project_id)
                    .count();
                (&mut self.sel_bot, n)
            }
            Level::Jobs => (&mut self.sel_job, self.jobs.as_ref().map_or(0, Vec::len)),
            Level::Detail => return,
        };
        *sel = (*sel as isize + delta).clamp(0, len.saturating_sub(1) as isize) as usize;
    }

    fn go_back(&mut self) {
        self.level = match self.level {
            Level::Detail => Level::Jobs,
            Level::Jobs => {
                self.jobs = None;
                Level::Bots
            }
            Level::Bots | Level::Projects => {
                if self.level == Level::Bots {
                    self.sel_bot = 0;
                }
                Level::Projects
            }
        };
        self.detail = None;
        self.invalidate();
    }

    fn enter(&mut self, space: bool) -> Option<Cmd> {
        match self.level {
            Level::Projects if !space => {
                self.project_id = self.selected_project()?.id;
                self.sel_bot = 0;
                self.level = Level::Bots;
                None
            }
            Level::Bots => {
                let bot = self
                    .bots
                    .iter_mut()
                    .filter(|b| b.project_id == self.project_id)
                    .nth(self.sel_bot)?;
                if self.toggling.contains(&bot.id) {
                    self.status = Some((
                        format!("Aguarde: {} ainda está sendo alterado.", bot.name),
                        false,
                    ));
                    return None;
                }
                bot.enabled = !bot.enabled; // optimistic; rolled back if the PATCH fails
                let (id, enabled, name) = (bot.id, bot.enabled, bot.name.clone());
                self.toggling.push(id);
                let verb = if enabled { "Ligando" } else { "Desligando" };
                self.status = Some((format!("{verb} {name}..."), true));
                Some(Cmd::Toggle { bot: id, enabled })
            }
            Level::Jobs if !space => {
                let id = self.selected_job()?.id;
                self.level = Level::Detail;
                self.detail = None;
                self.detail_job = id;
                Some(Cmd::Detail(id))
            }
            _ => None,
        }
    }

    fn open_jobs(&mut self) -> Option<Cmd> {
        self.bot_id = self.selected_bot()?.id;
        self.level = Level::Jobs;
        self.jobs = None;
        self.sel_job = 0;
        self.invalidate();
        None
    }

    fn enqueue(&mut self) -> Option<Cmd> {
        let bot = if self.level == Level::Jobs {
            self.current_bot()
        } else {
            self.selected_bot()
        }?;
        if bot.kind != "echo" {
            self.status = Some((
                format!(
                    "e só enfileira para bot do tipo 'echo' (este é '{}')",
                    bot.kind
                ),
                false,
            ));
            return None;
        }
        let (id, enabled) = (bot.id, bot.enabled);
        self.status = Some(("Enfileirando echo...".into(), true));
        Some(Cmd::Enqueue { bot: id, enabled })
    }

    fn ask_cancel(&mut self) {
        match self.selected_job() {
            Some(j) if matches!(j.status.as_str(), "pending" | "running") => {
                self.confirm = Some(j.id)
            }
            Some(_) => {
                self.status = Some((
                    "só jobs pendentes ou em execução podem ser cancelados".into(),
                    false,
                ))
            }
            None => {}
        }
    }

    pub fn apply(&mut self, msg: Msg) {
        match msg {
            Msg::Snapshot { jobs_of, result } => {
                self.loading = false;
                match result {
                    Ok(snap) => self.apply_snapshot(jobs_of, snap),
                    // keep the old data on screen; a flaky refresh should not blank the tab
                    Err(e) => self.error = Some(self.friendly(e)),
                }
            }
            Msg::Toggled { bot, prev, result } => {
                self.toggling.retain(|b| *b != bot);
                let Some(b) = self.bots.iter_mut().find(|b| b.id == bot) else {
                    return;
                };
                self.status = Some(match result {
                    Ok(enabled) => {
                        b.enabled = enabled;
                        (
                            format!(
                                "{} {}.",
                                b.name,
                                if enabled { "ligado" } else { "desligado" }
                            ),
                            true,
                        )
                    }
                    Err(e) => {
                        b.enabled = prev;
                        (
                            format!(
                                "falhou ao alterar {}: {}",
                                b.name,
                                friendly_error(&e, &self.host, self.can_switch)
                            ),
                            false,
                        )
                    }
                });
                self.invalidate();
            }
            Msg::Detail(result) => match result {
                Ok(d) if self.level == Level::Detail && d.row.id == self.detail_job => {
                    self.detail = Some(d)
                }
                Ok(_) => {}
                Err(e) => {
                    self.status = Some((self.friendly(e), false));
                    self.level = Level::Jobs;
                }
            },
            Msg::Done(result) => {
                self.status = Some(match result {
                    Ok(m) => (m, true),
                    Err(e) => (self.friendly(e), false),
                });
                self.invalidate();
            }
        }
    }

    fn apply_snapshot(&mut self, jobs_of: Option<u64>, snap: Snapshot) {
        let mut bots = snap.bots;
        for b in bots.iter_mut().filter(|b| self.toggling.contains(&b.id)) {
            if let Some(local) = self.bots.iter().find(|o| o.id == b.id) {
                b.enabled = local.enabled;
            }
        }
        self.projects = snap.projects;
        self.bots = bots;
        self.worker = snap.worker;
        if jobs_of.is_some() && jobs_of == self.jobs_of() {
            self.jobs = Some(snap.jobs);
        }
        self.error = None;
        self.loaded = true;
        self.sel_project = self.sel_project.min(self.projects.len().saturating_sub(1));
        let n = self.project_bots().len();
        self.sel_bot = self.sel_bot.min(n.saturating_sub(1));
        self.sel_job = self
            .sel_job
            .min(self.jobs.as_ref().map_or(0, Vec::len).saturating_sub(1));
    }

    /// "worker online (id)" when a running job has a fresh heartbeat, else "sem atividade".
    pub fn worker_line(&self, now: i64) -> (String, bool) {
        match &self.worker {
            Some(w) if now - w.heartbeat_at <= ONLINE_SECS => (
                format!(
                    "worker online ({}) · heartbeat {}",
                    w.id.as_deref().unwrap_or("?"),
                    ago(now - w.heartbeat_at)
                ),
                true,
            ),
            _ => (
                "worker: sem atividade (nenhum job em execução)".into(),
                false,
            ),
        }
    }
}

// ---------------------------------------------------------------- API

fn fail(r: &Reply) -> String {
    let msg = serde_json::from_str::<Value>(&r.body)
        .ok()
        .and_then(|v| v["message"].as_str().map(String::from));
    match (r.status, msg) {
        (401, _) => "401: token de admin inválido ou expirado (gere outro com /api/login)".into(),
        (403, _) => "403: o usuário do token não é admin".into(),
        (s, Some(m)) => format!("{s}: {m}"),
        (s, None) => format!("http {s}"),
    }
}

fn body(r: Reply, ok: &[u16]) -> Result<Value, String> {
    if !ok.contains(&r.status) {
        return Err(fail(&r));
    }
    serde_json::from_str(&r.body).map_err(|_| "resposta inválida do servidor".to_string())
}

fn call(
    api: &dyn Transport,
    method: &str,
    path: &str,
    payload: Option<&Value>,
    ok: &[u16],
) -> Result<Value, String> {
    let reply = api
        .request(method, path, payload)
        .map_err(|e| e.to_string())?;
    body(reply, ok)
}

fn list(api: &dyn Transport, path: &str) -> Result<Vec<Value>, String> {
    let v = call(api, "GET", path, None, &[200])?;
    Ok(v["data"].as_array().cloned().unwrap_or_default())
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_string()
}

pub fn parse_project(v: &Value) -> Option<Project> {
    Some(Project {
        id: v["id"].as_u64()?,
        name: text(v, "name"),
        bots_count: v["bots_count"].as_u64().unwrap_or(0),
    })
}

pub fn parse_bot(v: &Value) -> Option<Bot> {
    Some(Bot {
        id: v["id"].as_u64()?,
        project_id: v["project"]["id"].as_u64()?,
        name: text(v, "name"),
        kind: text(v, "type"),
        enabled: v["enabled"].as_bool().unwrap_or(false),
        pending: v["jobs_pending_count"].as_u64().unwrap_or(0),
    })
}

pub fn parse_job(v: &Value) -> Option<JobRow> {
    Some(JobRow {
        id: v["id"].as_u64()?,
        kind: text(v, "type"),
        status: text(v, "status"),
        created_at: v["created_at"].as_str().map(String::from),
        error: v["error"].as_str().map(String::from),
    })
}

pub fn parse_detail(v: &Value) -> Option<JobDetail> {
    Some(JobDetail {
        row: parse_job(v)?,
        attempts: v["attempts"].as_u64().unwrap_or(0),
        worker_id: v["worker_id"].as_str().map(String::from),
        payload: v["payload"].clone(),
        result: v["result"].clone(),
        log_tail: v["log_tail"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|l| l.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

fn snapshot(api: &dyn Transport, jobs_of: Option<u64>) -> Result<Snapshot, String> {
    let projects = list(api, "/api/admin/bot-projects?per_page=100&sort=name")?
        .iter()
        .filter_map(parse_project)
        .collect();
    let bots = list(api, "/api/admin/bots?per_page=100&sort=name")?
        .iter()
        .filter_map(parse_bot)
        .collect();
    let jobs = match jobs_of {
        Some(b) => list(
            api,
            &format!("/api/admin/bot-jobs?filter[bot_id]={b}&per_page=20&sort=-created_at"),
        )?
        .iter()
        .filter_map(parse_job)
        .collect(),
        None => vec![],
    };
    // the API has no worker endpoint: infer it from the heartbeat of running jobs (list items lack it, details have it)
    let running =
        list(api, "/api/admin/bot-jobs?filter[status]=running&per_page=5").unwrap_or_default();
    let worker = running
        .iter()
        .filter_map(|j| j["id"].as_u64())
        .filter_map(|id| {
            call(
                api,
                "GET",
                &format!("/api/admin/bot-jobs/{id}"),
                None,
                &[200],
            )
            .ok()
        })
        .filter_map(|v| {
            let d = &v["data"];
            Some(Worker {
                id: d["worker_id"].as_str().map(String::from),
                heartbeat_at: parse_iso(d["heartbeat_at"].as_str()?)?,
            })
        })
        .max_by_key(|w| w.heartbeat_at);
    Ok(Snapshot {
        projects,
        bots,
        worker,
        jobs,
    })
}

/// Runs a command against the API (called on a background thread).
pub fn exec(api: &dyn Transport, cmd: Cmd) -> Msg {
    match cmd {
        Cmd::Refresh { jobs_of } => Msg::Snapshot {
            jobs_of,
            result: snapshot(api, jobs_of),
        },
        Cmd::Toggle { bot, enabled } => {
            let result = call(
                api,
                "PATCH",
                &format!("/api/admin/bots/{bot}"),
                Some(&json!({"enabled": enabled})),
                &[200],
            )
            .map(|v| v["data"]["enabled"].as_bool().unwrap_or(enabled));
            Msg::Toggled {
                bot,
                prev: !enabled,
                result,
            }
        }
        Cmd::Cancel(job) => Msg::Done(
            call(
                api,
                "POST",
                &format!("/api/admin/bot-jobs/{job}/cancel"),
                Some(&json!({})),
                &[200],
            )
            .map(|_| format!("Job #{job} cancelado.")),
        ),
        Cmd::Enqueue { bot, enabled } => {
            let key = format!(
                "hub-echo-{bot}-{}",
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos())
            );
            let payload = json!({"bot_id": bot, "type": ECHO_JOB, "payload": {"msg": "oi"}, "idempotency_key": key});
            Msg::Done(
                call(
                    api,
                    "POST",
                    "/api/admin/bot-jobs",
                    Some(&payload),
                    &[200, 201],
                )
                .map(|v| {
                    let note = if enabled {
                        ""
                    } else {
                        " (bot desligado: ligue-o para o worker pegar)"
                    };
                    format!("Job #{} {ECHO_JOB} enfileirado{note}.", v["data"]["id"])
                }),
            )
        }
        Cmd::Detail(job) => Msg::Detail(
            call(
                api,
                "GET",
                &format!("/api/admin/bot-jobs/{job}"),
                None,
                &[200],
            )
            .and_then(|v| parse_detail(&v["data"]).ok_or_else(|| "job inválido".to_string())),
        ),
    }
}

// ---------------------------------------------------------------- setup / time

/// Connection failures (curl 6/7/28) become a PT-BR hint instead of raw curl text.
pub fn friendly_error(e: &str, host: &str, can_switch: bool) -> String {
    if !["(6)", "(7)", "(28)"]
        .iter()
        .any(|c| e.contains(&format!("curl: {c}")))
    {
        return e.to_string();
    }
    let host = if host.is_empty() { "o servidor" } else { host };
    let tip = if can_switch {
        " · E: trocar ambiente"
    } else {
        ""
    };
    format!("Sem conexão com {host} (o servidor está ligado?){tip}")
}

fn login_help(env: &str) -> Vec<String> {
    [
        &format!(
            "O ambiente \"{env}\" ainda não tem admin_token (token de um usuário admin do Laravel)."
        ),
        "",
        "Gere e salve o token automaticamente (pede e-mail e senha; a senha não aparece):",
        &format!("   hub bots-login {env}"),
        "Depois volte aqui (E troca de ambiente; reabrir o hub também recarrega).",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Reads the config and builds the tab plus its API client; without a usable token the tab explains how to get one.
pub fn init(path: &Path) -> (BotsTab, Option<Curl>) {
    let env = config::env_name(path);
    let setup = |lines: Vec<String>, host: String, failed: bool| {
        let mut tab = BotsTab::new(Some(lines));
        tab.host = host;
        tab.setup_error = failed;
        (tab, None)
    };
    if !path.exists() {
        let lines = vec![
            format!("Config não encontrada: {}", path.display()),
            "Crie com base_url (e rode `hub bots-login` para gerar o admin_token):".into(),
            "   base_url = \"http://localhost:8000\"".into(),
        ];
        return setup(lines, String::new(), true);
    }
    match config::load(path) {
        Err(e) => setup(vec![format!("{e:#}")], String::new(), true),
        Ok(cfg) => {
            let host = config::host_of(&cfg.base_url);
            match cfg.admin_token {
                None => setup(login_help(&env), host, false),
                Some(token) => {
                    let mut tab = BotsTab::new(None);
                    tab.host = host;
                    (
                        tab,
                        Some(Curl {
                            base_url: cfg.base_url,
                            token,
                        }),
                    )
                }
            }
        }
    }
}

/// The environments found on disk and which one is active (in memory only).
pub struct Envs {
    pub list: Vec<Env>,
    pub active: usize,
}

impl Envs {
    /// `HUB_BOTS_CONFIG` pins a single file; otherwise every `bots*.toml` in the config dir,
    /// starting on "prod" when it exists (else the first). With no file at all, "local" is the default path.
    pub fn discover() -> Self {
        if let Some(p) = std::env::var_os("HUB_BOTS_CONFIG") {
            let path = std::path::PathBuf::from(p);
            return Envs {
                list: vec![Env {
                    name: config::env_name(&path),
                    path,
                }],
                active: 0,
            };
        }
        Self::from_dir(&config::config_dir())
    }

    pub fn from_dir(dir: &Path) -> Self {
        let mut list = config::discover_envs(dir);
        if list.is_empty() {
            list.push(Env {
                name: "local".into(),
                path: config::env_path(dir, "local"),
            });
        }
        let active = list.iter().position(|e| e.name == "prod").unwrap_or(0);
        Envs { list, active }
    }

    pub fn current(&self) -> &Env {
        &self.list[self.active]
    }

    /// Fresh tab (no selection, no old data) for the active environment.
    pub fn open(&self) -> (BotsTab, Option<Curl>) {
        let env = self.current();
        let (mut tab, api) = init(&env.path);
        tab.env_name = env.name.clone();
        tab.can_switch = self.list.len() > 1;
        (tab, api)
    }

    /// Moves to the next environment and reloads its config.
    pub fn cycle(&mut self) -> (BotsTab, Option<Curl>) {
        self.active = (self.active + 1) % self.list.len();
        self.open()
    }
}

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Days since 1970-01-01 of a civil date (Howard Hinnant).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// `2026-10-23T14:05:09Z` (optionally with fractions) to unix seconds.
pub fn parse_iso(s: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, m, d, h, mi, sec) = (
        n(0..4)?,
        n(5..7)?,
        n(8..10)?,
        n(11..13)?,
        n(14..16)?,
        n(17..19)?,
    );
    let days = days_from_civil(y, m, d);
    Some(days * 86400 + h * 3600 + mi * 60 + sec)
}

pub fn ago(secs: i64) -> String {
    match secs.max(0) {
        0..=4 => "agora".into(),
        s @ 5..=59 => format!("há {s}s"),
        s @ 60..=3599 => format!("há {} min", s / 60),
        s @ 3600..=86399 => format!("há {}h", s / 3600),
        s => format!("há {}d", s / 86400),
    }
}

#[cfg(test)]
mod tests;
