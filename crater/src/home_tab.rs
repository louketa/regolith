//! HOME (native wtf) tab state: one `PanelState` per configured panel, refreshed by `Cmd`s that run
//! off the UI thread and come back as `Msg`s. Same shape as `daily_tab`.

use crate::home_cfg::{Config, Kind, Panel};
use crate::home_src::azdo::AzData;
use crate::home_src::claude::Claude;
use crate::home_src::feed::{FeedItem, FeedPage};
use crate::home_src::github::{PullRequest, RepoReport};
use crate::home_src::ipinfo::{IpDetails, IpState, Trace};
use crate::home_src::todoist::{self, Task};
use crate::home_src::{self, CpuSample, Mem, Notes, Story, UrlState, Weather};
use bot_worker::config::expand_home;
use bot_worker::http::Fetch;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Panels that are not on screen (other page, other tab) refresh at most this often.
const IDLE_REFRESH: Duration = Duration::from_secs(60);
/// A panel in `Error` retries after this long instead of its normal refresh (a 15 min weather retry is too slow).
const ERROR_RETRY: Duration = Duration::from_secs(30);
const SITE_EVERY: Duration = Duration::from_secs(60);
const SITE_IDLE: Duration = Duration::from_secs(300);
const SITE_TIMEOUT: u64 = 5;
const PAGE: usize = 10;

#[derive(Debug, Clone, PartialEq)]
pub struct SysData {
    pub uptime: Option<u64>,
    pub load: Option<(f64, f64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResData {
    /// `None` on the first sample (needs two for a delta).
    pub cpu_percent: Option<f64>,
    sample: Option<CpuSample>,
    pub mem: Option<Mem>,
}

#[cfg(test)]
impl ResData {
    pub fn for_tests(cpu_percent: Option<f64>, mem: Option<Mem>) -> Self {
        Self {
            cpu_percent,
            sample: None,
            mem,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Data {
    /// Computed at draw time from the clock; nothing to fetch.
    Calendar,
    Weather(Weather),
    System(SysData),
    HackerNews(Vec<Option<Story>>),
    Resources(ResData),
    Notes(Notes),
    /// One report per configured repo (`PanelState::repo` picks the one on screen).
    Github(Vec<RepoReport>),
    AzDo(AzData),
    /// One page per portal (`PanelState::repo` picks the one on screen).
    Feed(Vec<FeedPage>),
    IpInfo(IpState),
    UrlCheck(Vec<(String, UrlState)>),
    Todoist(Vec<Task>),
    /// Every live Claude Code session (work account first); empty when none has been tracked yet.
    Claude(Vec<Claude>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Loading,
    Ready(Data),
    Error(String),
}

/// What the Todoist text field is typing.
#[derive(Debug, Clone, PartialEq)]
pub enum TodoMode {
    Add,
    EditContent { task_id: String },
    EditDescription { task_id: String },
    EditDue { task_id: String },
}

impl TodoMode {
    pub fn prompt(&self) -> &'static str {
        match self {
            Self::Add => "+ ",
            Self::EditContent { .. } => "título: ",
            Self::EditDescription { .. } => "descrição: ",
            Self::EditDue { .. } => "data: ",
        }
    }

    fn limit(&self) -> usize {
        match self {
            Self::EditDescription { .. } => todoist::MAX_DESCRIPTION,
            _ => todoist::MAX_CONTENT,
        }
    }
}

/// The text field of a Todoist panel; `original` is what it was pre-filled with.
#[derive(Debug, Clone, PartialEq)]
pub struct TodoInput {
    pub mode: TodoMode,
    pub text: String,
    original: String,
}

/// The task shown in full inside a Todoist panel (by id, so a reload does not move it).
#[derive(Debug, Clone, PartialEq)]
pub struct TodoDetail {
    pub task_id: String,
    /// First visible line.
    pub scroll: usize,
}

#[derive(Debug)]
pub struct PanelState {
    pub state: State,
    pub last_fetch: Option<Instant>,
    pub in_flight: bool,
    /// Selected row of a list (stories, PRs, work items, news, URLs) or first visible line (notes).
    pub scroll: usize,
    /// GitHub panel: repo on screen. Feed panel: portal on screen.
    pub repo: usize,
    /// IP panel: the in-memory state the panel is built from.
    pub ip_state: IpState,
    ip_lookup_in_flight: bool,
    prev_cpu: Option<CpuSample>,
    notes_seen: Option<SystemTime>,
    /// System panel only: the Site check, on its own slower clock.
    pub site: Option<UrlState>,
    site_last: Option<Instant>,
    site_in_flight: bool,
    /// Todoist panel: the field being typed in (`Some` = the panel owns the keyboard).
    pub todo_input: Option<TodoInput>,
    /// Todoist panel: the task open in the detail view.
    pub todo_detail: Option<TodoDetail>,
    /// Todoist: an action (close/add/edit) is running; further ones wait for its answer.
    todo_acting: bool,
    /// Todoist: refreshes that were already running when an action started; their answers are stale.
    todo_stale: u8,
    /// Todoist: the task an edit changed, to find it again in the reloaded list.
    todo_follow: Option<String>,
    /// Todoist detail: last scroll that still fills the panel, set by the drawing (it knows the width).
    pub detail_max: Cell<usize>,
    /// Todoist panel: outcome of the last action, `true` = it worked. Cleared by the next key or refresh.
    pub todo_note: Option<(String, bool)>,
}

impl PanelState {
    fn new(kind: &Kind) -> Self {
        let state = if *kind == Kind::Calendar {
            State::Ready(Data::Calendar)
        } else {
            State::Loading
        };
        Self {
            state,
            last_fetch: None,
            in_flight: false,
            scroll: 0,
            repo: 0,
            ip_state: IpState::default(),
            ip_lookup_in_flight: false,
            prev_cpu: None,
            notes_seen: None,
            site: None,
            site_last: None,
            site_in_flight: false,
            todo_input: None,
            todo_detail: None,
            detail_max: Cell::new(0),
            todo_acting: false,
            todo_stale: 0,
            todo_follow: None,
            todo_note: None,
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Cmd {
    Weather {
        id: usize,
        city: String,
    },
    HackerNews {
        id: usize,
    },
    System {
        id: usize,
    },
    Site {
        id: usize,
        url: String,
    },
    Resources {
        id: usize,
        prev: Option<CpuSample>,
    },
    Claude {
        id: usize,
    },
    Notes {
        id: usize,
        path: PathBuf,
        seen: Option<SystemTime>,
    },
    Github {
        id: usize,
        user: String,
        repos: Vec<String>,
    },
    AzDo {
        id: usize,
        org: String,
        project: String,
    },
    Feed {
        id: usize,
        feeds: Vec<String>,
        limit: usize,
    },
    IpTrace {
        id: usize,
    },
    IpLookup {
        id: usize,
        ip: String,
    },
    UrlCheck {
        id: usize,
        urls: Vec<String>,
        timeout: u64,
    },
    Todoist {
        id: usize,
        filter: String,
        token_file: PathBuf,
    },
    /// Closes a task, then reloads the list.
    TodoistClose {
        id: usize,
        filter: String,
        token_file: PathBuf,
        task_id: String,
    },
    /// Creates a task, then reloads the list.
    TodoistAdd {
        id: usize,
        filter: String,
        token_file: PathBuf,
        text: String,
    },
    /// Changes one field of a task, then reloads the list.
    TodoistEdit {
        id: usize,
        filter: String,
        token_file: PathBuf,
        task_id: String,
        field: todoist::Field,
        value: String,
    },
}

pub enum Msg {
    Weather(usize, Result<Weather, String>),
    HackerNews(usize, Result<Vec<Option<Story>>, String>),
    System(usize, Result<SysData, String>),
    Site(usize, UrlState),
    Resources(usize, Result<ResData, String>),
    /// `Ok(None)`: the file did not change since the last read.
    Notes(usize, Result<Option<Notes>, String>),
    Github(usize, Result<Vec<RepoReport>, String>),
    AzDo(usize, Result<AzData, String>),
    Feed(usize, Result<Vec<FeedPage>, String>),
    IpTrace(usize, Option<Trace>),
    /// The IP the details belong to travels along, so a late answer for an old IP is dropped.
    IpLookup(usize, String, Option<IpDetails>),
    UrlCheck(usize, Vec<(String, UrlState)>),
    Todoist(usize, Result<Vec<Task>, String>),
    Claude(usize, Result<Vec<Claude>, String>),
    /// Result of a close/add/edit: `Ok((what happened, fresh list))`, or why the action failed.
    TodoistAct(usize, Result<(String, Vec<Task>), String>),
}

pub struct HomeTab {
    pub cfg: Config,
    pub page: usize,
    /// Focused panel, as an index inside the current page.
    pub focus: usize,
    /// Why `wtf.toml` was not used (the built-in layout runs instead).
    pub config_error: Option<String>,
    panels: Vec<PanelState>,
    /// First flat panel index of each page.
    starts: Vec<usize>,
    /// Commands raised by keys (Todoist actions); `tick` hands them out.
    pending: Vec<Cmd>,
    /// Claude session the cards describe (`h`/`l` on a Claude card); `None` = the most recently active one.
    pub claude_sel: Option<usize>,
}

impl HomeTab {
    pub fn new(cfg: Config, config_error: Option<String>) -> Self {
        let mut panels = Vec::new();
        let mut starts = Vec::new();
        for page in &cfg.pages {
            starts.push(panels.len());
            panels.extend(page.panels.iter().map(|p| PanelState::new(&p.kind)));
        }
        Self {
            cfg,
            page: 0,
            focus: 0,
            config_error,
            panels,
            starts,
            pending: Vec::new(),
            claude_sel: None,
        }
    }

    /// The focused panel is a Todoist panel with a task being typed: it takes every key.
    pub fn capturing(&self) -> bool {
        self.focused_id()
            .is_some_and(|id| self.panels[id].todo_input.is_some())
    }

    fn range(&self, page: usize) -> std::ops::Range<usize> {
        let start = self.starts.get(page).copied().unwrap_or(0);
        start..start + self.cfg.pages.get(page).map_or(0, |p| p.panels.len())
    }

    /// Panels of the current page with their states, in config order.
    pub fn visible(&self) -> Vec<(&Panel, &PanelState)> {
        let page = &self.cfg.pages[self.page.min(self.cfg.pages.len().saturating_sub(1))];
        self.range(self.page)
            .map(|i| &self.panels[i])
            .zip(&page.panels)
            .map(|(s, p)| (p, s))
            .collect()
    }

    pub fn page_name(&self) -> &str {
        self.cfg
            .pages
            .get(self.page)
            .map_or("", |p| p.name.as_str())
    }

    /// Something on the current page is still waiting for its first answer.
    pub fn loading(&self) -> bool {
        self.range(self.page)
            .any(|i| self.panels[i].state == State::Loading)
    }

    fn focused_id(&self) -> Option<usize> {
        let r = self.range(self.page);
        (self.focus < r.len()).then_some(r.start + self.focus)
    }

    fn page_of(&self, id: usize) -> usize {
        self.starts.iter().rposition(|s| *s <= id).unwrap_or(0)
    }

    fn panel_cfg(&self, id: usize) -> &Panel {
        let page = self.page_of(id);
        &self.cfg.pages[page].panels[id - self.starts[page]]
    }

    /// Commands due now. Panels on screen use their own refresh; the rest wait `IDLE_REFRESH` at least.
    pub fn tick(&mut self, now: Instant, active: bool) -> Vec<Cmd> {
        let mut cmds = std::mem::take(&mut self.pending);
        for id in 0..self.panels.len() {
            let on_screen = active && self.page_of(id) == self.page;
            let panel = self.panel_cfg(id).clone();
            let every = Duration::from_secs(panel.refresh);
            let every = if on_screen {
                every
            } else {
                every.max(IDLE_REFRESH)
            };
            // a failed panel retries soon (off screen: at the idle pace)
            let retry = if on_screen { ERROR_RETRY } else { IDLE_REFRESH };
            let every = if matches!(self.panels[id].state, State::Error(_)) {
                every.min(retry)
            } else {
                every
            };
            let st = &mut self.panels[id];
            let due = |last: Option<Instant>, every: Duration| {
                last.is_none_or(|t| now.duration_since(t) >= every)
            };
            if let Kind::System { url } = &panel.kind
                && !st.site_in_flight
                && due(
                    st.site_last,
                    if on_screen {
                        SITE_EVERY
                    } else {
                        SITE_IDLE
                    },
                )
            {
                st.site_in_flight = true;
                st.site_last = Some(now);
                cmds.push(Cmd::Site {
                    id,
                    url: url.clone(),
                });
            }
            if st.in_flight || panel.kind == Kind::Calendar || !due(st.last_fetch, every) {
                continue;
            }
            let cmd = match &panel.kind {
                Kind::Weather { city } => Cmd::Weather {
                    id,
                    city: city.clone(),
                },
                Kind::HackerNews => Cmd::HackerNews { id },
                Kind::System { .. } => Cmd::System { id },
                Kind::Resources => Cmd::Resources {
                    id,
                    prev: st.prev_cpu,
                },
                Kind::Notes { file } => Cmd::Notes {
                    id,
                    path: expand_home(file),
                    seen: st.notes_seen,
                },
                Kind::Github { user, repos } => Cmd::Github {
                    id,
                    user: user.clone(),
                    repos: repos.clone(),
                },
                Kind::AzDo { org, project } => Cmd::AzDo {
                    id,
                    org: org.clone(),
                    project: project.clone(),
                },
                Kind::Feed { feeds, limit } => Cmd::Feed {
                    id,
                    feeds: feeds.clone(),
                    limit: *limit,
                },
                Kind::IpInfo => Cmd::IpTrace { id },
                Kind::UrlCheck { urls, timeout } => Cmd::UrlCheck {
                    id,
                    urls: urls.clone(),
                    timeout: *timeout,
                },
                Kind::Todoist { filter, token_file } => Cmd::Todoist {
                    id,
                    filter: filter.clone(),
                    token_file: expand_home(token_file),
                },
                Kind::Claude { .. } => Cmd::Claude { id },
                Kind::Calendar => continue,
            };
            st.in_flight = true;
            st.last_fetch = Some(now);
            cmds.push(cmd);
        }
        cmds
    }

    fn content_len(&self, id: usize) -> usize {
        match &self.panels[id].state {
            State::Ready(Data::HackerNews(list)) => list.len(),
            State::Ready(Data::Notes(n)) => n.text.lines().count(),
            State::Ready(Data::Github(_)) => self.github_prs(id).len(),
            State::Ready(Data::AzDo(d)) => d.rows.len(),
            State::Ready(Data::Feed(_)) => self.feed_items(id).len(),
            State::Ready(Data::UrlCheck(list)) => list.len(),
            State::Ready(Data::Todoist(tasks)) => tasks.len(),
            _ => 0,
        }
    }

    fn scroll_by(&mut self, delta: isize) {
        let Some(id) = self.focused_id() else { return };
        let max = self.content_len(id).saturating_sub(1);
        let st = &mut self.panels[id];
        st.scroll = (st.scroll as isize + delta).clamp(0, max as isize) as usize;
    }

    fn scroll_to(&mut self, end: bool) {
        let Some(id) = self.focused_id() else { return };
        let max = self.content_len(id).saturating_sub(1);
        self.panels[id].scroll = if end { max } else { 0 };
    }

    fn set_page(&mut self, page: usize) {
        self.page = page;
        self.focus = 0;
    }

    /// Shows `page` with the focus on panel `index`; `false` (nothing changes) when either no longer exists.
    pub fn show_panel(&mut self, page: usize, index: usize) -> bool {
        let found = self
            .cfg
            .pages
            .get(page)
            .is_some_and(|p| index < p.panels.len());
        if found {
            self.page = page;
            self.focus = index;
        }
        found
    }

    /// The PRs of the repo on screen, selectable in this order: review requests, then mine.
    pub fn github_prs(&self, id: usize) -> Vec<&PullRequest> {
        let st = &self.panels[id];
        match &st.state {
            State::Ready(Data::Github(reports)) => reports
                .get(st.repo)
                .and_then(|r| r.body.as_ref().ok())
                .map(|b| b.review_requests.iter().chain(&b.my_prs).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// Items of the portal on screen of a feed panel (empty when that portal failed).
    pub fn feed_items(&self, id: usize) -> &[FeedItem] {
        match Self::feed_page(&self.panels[id]) {
            Some((p, _, _)) => p.items.as_deref().unwrap_or(&[]),
            None => &[],
        }
    }

    /// Portal on screen of a feed panel: `(page, index, total)`.
    pub fn feed_page(st: &PanelState) -> Option<(&FeedPage, usize, usize)> {
        match &st.state {
            State::Ready(Data::Feed(pages)) => {
                pages.get(st.repo).map(|p| (p, st.repo, pages.len()))
            }
            _ => None,
        }
    }

    /// Repo on screen of a GitHub panel: `(report, index, total)`.
    pub fn github_repo(st: &PanelState) -> Option<(&RepoReport, usize, usize)> {
        match &st.state {
            State::Ready(Data::Github(reports)) => {
                reports.get(st.repo).map(|r| (r, st.repo, reports.len()))
            }
            _ => None,
        }
    }

    /// Link of the selected row of the focused panel (`Enter`).
    fn selected_link(&self) -> Option<String> {
        let id = self.focused_id()?;
        let st = &self.panels[id];
        match &st.state {
            State::Ready(Data::HackerNews(list)) => list.get(st.scroll)?.as_ref().map(Story::link),
            State::Ready(Data::AzDo(d)) => d.rows.get(st.scroll).map(|r| r.url.clone()),
            State::Ready(Data::Feed(_)) => self
                .feed_items(id)
                .get(st.scroll)
                .map(|i| i.link.clone())
                .filter(|l| !l.is_empty()),
            State::Ready(Data::UrlCheck(list)) => list.get(st.scroll).map(|(u, _)| u.clone()),
            State::Ready(Data::Todoist(_)) => self.todo_task(id).map(Task::url),
            State::Ready(Data::Github(_)) => self
                .github_prs(id)
                .get(st.scroll)
                .map(|p| p.url.clone())
                .or_else(|| self.github_url(""))
                .filter(|u| !u.is_empty()),
            _ => None,
        }
    }

    /// URL of the repo on screen of the focused GitHub panel plus `suffix` (`/pulls`, `/issues`).
    fn github_url(&self, suffix: &str) -> Option<String> {
        let id = self.focused_id()?;
        let st = &self.panels[id];
        Self::github_repo(st).map(|(r, _, _)| format!("{}{suffix}", r.url))
    }

    /// `h`/`l` on a GitHub or feed panel: previous / next repo or portal (wraps around).
    fn switch_repo(&mut self, delta: isize) {
        let Some(id) = self.focused_id() else { return };
        let total = match &self.panels[id].state {
            State::Ready(Data::Github(reports)) => reports.len(),
            State::Ready(Data::Feed(pages)) => pages.len(),
            _ => 0,
        };
        if total > 0 {
            let st = &mut self.panels[id];
            st.repo = (st.repo as isize + delta).rem_euclid(total as isize) as usize;
            st.scroll = 0;
        }
    }

    fn focused_is_claude(&self) -> bool {
        self.focused_kind()
            .is_some_and(|k| matches!(k, Kind::Claude { .. }))
    }

    /// The Claude sessions on screen (every Claude card holds the same list).
    pub fn claude_sessions(&self) -> &[Claude] {
        self.range(self.page)
            .find_map(|i| match &self.panels[i].state {
                State::Ready(Data::Claude(v)) => Some(v.as_slice()),
                _ => None,
            })
            .unwrap_or(&[])
    }

    /// `h`/`l` on a Claude card: next/previous session (work and personal accounts, several panes).
    fn switch_claude(&mut self, delta: isize) {
        let sessions = self.claude_sessions();
        let Some(cur) = home_src::claude::pick(sessions, self.claude_sel) else {
            return;
        };
        let n = sessions.len() as isize;
        self.claude_sel = Some((cur as isize + delta).rem_euclid(n) as usize);
    }

    /// Enter on a Claude card: the 3D room's camera goes to the selected agent (`false` = nothing to focus).
    fn focus_agent(&mut self) -> bool {
        let Some(cur) = home_src::claude::pick(self.claude_sessions(), self.claude_sel) else {
            return false;
        };
        self.claude_sel = Some(cur);
        crate::home_ui::office_focus(cur)
    }

    fn focused_is_feed(&self) -> bool {
        self.focused_kind()
            .is_some_and(|k| matches!(k, Kind::Feed { .. }))
    }

    fn focused_is_github(&self) -> bool {
        self.focused_kind()
            .is_some_and(|k| matches!(k, Kind::Github { .. }))
    }

    pub fn focused_kind(&self) -> Option<&Kind> {
        let id = self.focused_id()?;
        Some(&self.panel_cfg(id).kind)
    }

    fn focused_is_todoist(&self) -> bool {
        self.focused_kind()
            .is_some_and(|k| matches!(k, Kind::Todoist { .. }))
    }

    /// Filter and token file of a Todoist panel.
    fn todoist_cfg(&self, id: usize) -> Option<(String, PathBuf)> {
        match &self.panel_cfg(id).kind {
            Kind::Todoist { filter, token_file } => Some((filter.clone(), expand_home(token_file))),
            _ => None,
        }
    }

    /// The task the keys act on: the one open in the detail view, else the selected row.
    fn todo_task(&self, id: usize) -> Option<&Task> {
        let st = &self.panels[id];
        let State::Ready(Data::Todoist(tasks)) = &st.state else {
            return None;
        };
        match &st.todo_detail {
            Some(d) => tasks.iter().find(|t| t.id == d.task_id),
            None => tasks.get(st.scroll),
        }
    }

    /// Marks an action as running. A refresh already in flight will answer with the old list: drop it.
    fn todo_begin_act(&mut self, id: usize, follow: Option<String>) {
        let st = &mut self.panels[id];
        if st.in_flight {
            st.todo_stale = st.todo_stale.saturating_add(1);
        }
        st.in_flight = true;
        st.todo_acting = true;
        st.todo_follow = follow;
    }

    /// `x`: close the task (and leave its detail view).
    fn todo_close(&mut self, id: usize) {
        let Some((filter, token_file)) = self.todoist_cfg(id) else {
            return;
        };
        let Some(task_id) = self.todo_task(id).map(|t| t.id.clone()) else {
            return;
        };
        if self.panels[id].todo_acting {
            return;
        }
        self.panels[id].todo_detail = None;
        self.todo_begin_act(id, None);
        self.pending.push(Cmd::TodoistClose {
            id,
            filter,
            token_file,
            task_id,
        });
    }

    /// `a` (new task) or `e`/`d`/`D` (edit title/description/date, pre-filled with the current value).
    fn todo_open_input(&mut self, id: usize, key: char) {
        if !matches!(self.panels[id].state, State::Ready(Data::Todoist(_)))
            || self.panels[id].todo_acting
        {
            return;
        }
        let (mode, text) = if key == 'a' {
            (TodoMode::Add, String::new())
        } else {
            let Some(t) = self.todo_task(id) else { return };
            let task_id = t.id.clone();
            match key {
                'e' => (TodoMode::EditContent { task_id }, t.content.clone()),
                'd' => (TodoMode::EditDescription { task_id }, t.description.clone()),
                _ => (
                    TodoMode::EditDue { task_id },
                    t.due_string.clone().unwrap_or_default(),
                ),
            }
        };
        self.panels[id].todo_input = Some(TodoInput {
            mode,
            original: text.clone(),
            text,
        });
    }

    /// Enter on the text field: queue the command, unless there is nothing to send.
    fn todo_submit(&mut self, id: usize, input: TodoInput) {
        let Some((filter, token_file)) = self.todoist_cfg(id) else {
            return;
        };
        if self.panels[id].todo_acting {
            return;
        }
        let text = input.text.trim().to_string();
        let changed = text != input.original.trim();
        let (task_id, field) = match input.mode {
            TodoMode::Add => {
                if !text.is_empty() {
                    self.todo_begin_act(id, None);
                    self.pending.push(Cmd::TodoistAdd {
                        id,
                        filter,
                        token_file,
                        text,
                    });
                }
                return;
            }
            // an empty title is never valid; an empty description or date clears it
            TodoMode::EditContent { task_id } if !text.is_empty() => {
                (task_id, todoist::Field::Content)
            }
            TodoMode::EditContent { .. } => return,
            TodoMode::EditDescription { task_id } => (task_id, todoist::Field::Description),
            TodoMode::EditDue { task_id } => (task_id, todoist::Field::DueString),
        };
        if changed {
            self.todo_begin_act(id, Some(task_id.clone()));
            self.pending.push(Cmd::TodoistEdit {
                id,
                filter,
                token_file,
                task_id,
                field,
                value: text,
            });
        }
    }

    /// Keys while a field is being typed: everything is text, `Enter` saves, `Esc` cancels.
    fn todo_input_key(&mut self, id: usize, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let Some(input) = self.panels[id].todo_input.as_mut() else {
            return;
        };
        let multiline = matches!(input.mode, TodoMode::EditDescription { .. });
        let room = input.text.chars().count() < input.mode.limit();
        match key.code {
            KeyCode::Esc => self.panels[id].todo_input = None,
            KeyCode::Backspace => {
                input.text.pop();
            }
            KeyCode::Char('u') if ctrl => input.text.clear(),
            KeyCode::Char(c) if !ctrl && room => input.text.push(c),
            // Alt+Enter or Ctrl+J (Alt+Enter may be eaten by the terminal) breaks the line in a description
            KeyCode::Char('j') if ctrl => {
                if multiline && room {
                    input.text.push('\n');
                }
            }
            KeyCode::Enter if alt => {
                if multiline && room {
                    input.text.push('\n');
                }
            }
            KeyCode::Enter => {
                if let Some(input) = self.panels[id].todo_input.take() {
                    self.todo_submit(id, input);
                }
            }
            _ => {}
        }
    }

    /// `v`/Space on a list row opens its detail.
    fn todo_open_detail(&mut self, id: usize) {
        if let Some(task_id) = self.todo_task(id).map(|t| t.id.clone()) {
            self.panels[id].todo_detail = Some(TodoDetail { task_id, scroll: 0 });
        }
    }

    /// Keys of the detail view that are its own; `false` = not handled here.
    fn todo_detail_key(&mut self, id: usize, key: KeyEvent) -> bool {
        let max = self.panels[id].detail_max.get();
        let Some(d) = self.panels[id].todo_detail.as_mut() else {
            return false;
        };
        let by = |d: &mut TodoDetail, delta: isize| {
            // a resize may have left the scroll past the end: start from the clamped value
            d.scroll = (d.scroll.min(max) as isize + delta).clamp(0, max as isize) as usize;
        };
        match key.code {
            KeyCode::Esc | KeyCode::Char('v' | ' ') => self.panels[id].todo_detail = None,
            KeyCode::Char('j') | KeyCode::Down => by(d, 1),
            KeyCode::Char('k') | KeyCode::Up => by(d, -1),
            KeyCode::PageDown => by(d, PAGE as isize),
            KeyCode::PageUp => by(d, -(PAGE as isize)),
            KeyCode::Home => d.scroll = 0,
            KeyCode::End => d.scroll = max,
            _ => return false,
        }
        true
    }

    /// After a reload: a task shown in detail that is gone sends the panel back to the list, and a
    /// field editing a gone task is closed (the note says so).
    fn todo_sync(&mut self, id: usize) {
        let st = &mut self.panels[id];
        let State::Ready(Data::Todoist(tasks)) = &st.state else {
            return;
        };
        let has = |tid: &str| tasks.iter().any(|t| t.id == tid);
        if st.todo_detail.as_ref().is_some_and(|d| !has(&d.task_id)) {
            st.todo_detail = None;
        }
        let editing_gone = st.todo_input.as_ref().is_some_and(|i| match &i.mode {
            TodoMode::Add => false,
            TodoMode::EditContent { task_id }
            | TodoMode::EditDescription { task_id }
            | TodoMode::EditDue { task_id } => !has(task_id),
        });
        if editing_gone {
            st.todo_input = None;
            st.todo_note = Some(("a tarefa sumiu, edição cancelada".into(), false));
        }
    }

    /// The text field of the focused Todoist panel, if one is open.
    pub fn todo_input(&self) -> Option<&TodoInput> {
        self.panels[self.focused_id()?].todo_input.as_ref()
    }

    /// The focused Todoist panel is showing a task in full.
    pub fn todo_detail_open(&self) -> bool {
        self.focused_id()
            .is_some_and(|id| self.panels[id].todo_detail.is_some())
    }

    /// Returns a URL for the app to open (`Enter`/`o`, and `P`/`I` on a GitHub panel).
    pub fn on_key(&mut self, key: KeyEvent) -> Option<String> {
        if let Some(id) = self.focused_id() {
            if self.panels[id].todo_input.is_some() {
                self.todo_input_key(id, key);
                return None;
            }
            self.panels[id].todo_note = None;
            if self.focused_is_todoist() && self.todo_detail_key(id, key) {
                return None;
            }
        }
        let count = self.range(self.page).len();
        // GitHub (repos) and feeds (portals) both page with h/l
        let github = self.focused_is_github() || self.focused_is_feed();
        let todoist = self.focused_is_todoist();
        let claude = self.focused_is_claude();
        match key.code {
            KeyCode::Tab if count > 0 => self.focus = (self.focus + 1) % count,
            KeyCode::BackTab if count > 0 => self.focus = (self.focus + count - 1) % count,
            KeyCode::Char(c @ '1'..='9') => {
                let n = c as usize - '1' as usize;
                if n < count {
                    self.focus = n;
                }
            }
            KeyCode::Char('j') | KeyCode::Down => self.scroll_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.scroll_by(-1),
            KeyCode::Char('e') if claude => crate::home_ui::toggle_office(),
            KeyCode::Enter if claude && self.focus_agent() => {}
            KeyCode::Char('h') | KeyCode::Left if claude => self.switch_claude(-1),
            KeyCode::Char('l') | KeyCode::Right if claude => self.switch_claude(1),
            KeyCode::Char('h') | KeyCode::Left if github => self.switch_repo(-1),
            KeyCode::Char('l') | KeyCode::Right if github => self.switch_repo(1),
            KeyCode::PageDown => self.scroll_by(PAGE as isize),
            KeyCode::PageUp => self.scroll_by(-(PAGE as isize)),
            KeyCode::Home => self.scroll_to(false),
            KeyCode::End => self.scroll_to(true),
            KeyCode::Char('n') if self.cfg.pages.len() > 1 => {
                self.set_page((self.page + 1) % self.cfg.pages.len().max(1))
            }
            KeyCode::Char('x') if todoist => {
                if let Some(id) = self.focused_id() {
                    self.todo_close(id);
                }
            }
            KeyCode::Char(c @ ('a' | 'e' | 'd' | 'D')) if todoist => {
                if let Some(id) = self.focused_id() {
                    self.todo_open_input(id, c);
                }
            }
            KeyCode::Char('v' | ' ') if todoist => {
                if let Some(id) = self.focused_id() {
                    self.todo_open_detail(id);
                }
            }
            // forces the next tick to reload the list
            KeyCode::Char('r') if todoist => {
                if let Some(id) = self.focused_id() {
                    self.panels[id].last_fetch = None;
                }
            }
            KeyCode::Char('o') if github => return self.github_url(""),
            KeyCode::Char('P') if github => return self.github_url("/pulls"),
            KeyCode::Char('I') if github => return self.github_url("/issues"),
            // on a Todoist task Enter shows it here; the browser is `o`
            KeyCode::Enter if todoist => {
                if let Some(id) = self.focused_id()
                    && self.panels[id].todo_detail.is_none()
                {
                    self.todo_open_detail(id);
                }
            }
            KeyCode::Enter | KeyCode::Char('o') => return self.selected_link(),
            _ => {}
        }
        None
    }

    pub fn apply(&mut self, msg: Msg) -> Option<Cmd> {
        let clock = home_src::local(home_src::now_unix()).time_text();
        self.apply_at(msg, &clock, Instant::now())
    }

    /// `apply` with the clock injected. Returns a follow-up command (the IP details lookup).
    pub fn apply_at(&mut self, msg: Msg, clock: &str, now: Instant) -> Option<Cmd> {
        match msg {
            Msg::Weather(id, r) => self.finish(id, r.map(Data::Weather)),
            Msg::HackerNews(id, r) => {
                self.finish(id, r.map(Data::HackerNews));
            }
            Msg::System(id, r) => self.finish(id, r.map(Data::System)),
            Msg::Claude(id, r) => self.finish(id, r.map(Data::Claude)),
            Msg::Resources(id, r) => {
                if let (Ok(res), Some(st)) = (&r, self.panels.get_mut(id)) {
                    st.prev_cpu = res.sample;
                }
                self.finish(id, r.map(Data::Resources));
            }
            Msg::Notes(id, Ok(None)) => {
                if let Some(st) = self.panels.get_mut(id) {
                    st.in_flight = false;
                }
            }
            Msg::Notes(id, r) => {
                if let Some(st) = self.panels.get_mut(id) {
                    st.notes_seen = r
                        .as_ref()
                        .ok()
                        .and_then(|n| n.as_ref())
                        .and_then(|n| n.mtime);
                }
                let r = r.map(|n| {
                    n.unwrap_or(Notes {
                        text: String::new(),
                        mtime: None,
                    })
                });
                self.finish(id, r.map(Data::Notes));
            }
            Msg::Site(id, state) => {
                if let Some(st) = self.panels.get_mut(id) {
                    st.site_in_flight = false;
                    st.site = Some(state);
                }
            }
            Msg::Github(id, r) => {
                // a repo list that shrank must not leave the panel on a missing repo
                if let (Ok(list), Some(st)) = (&r, self.panels.get_mut(id)) {
                    st.repo = st.repo.min(list.len().saturating_sub(1));
                }
                self.finish(id, r.map(Data::Github));
            }
            Msg::AzDo(id, r) => self.finish(id, r.map(Data::AzDo)),
            Msg::Feed(id, r) => {
                // fewer portals than before must not leave the panel on a missing page
                if let (Ok(list), Some(st)) = (&r, self.panels.get_mut(id)) {
                    let repo = st.repo.min(list.len().saturating_sub(1));
                    if repo != st.repo {
                        (st.repo, st.scroll) = (repo, 0);
                    }
                }
                self.finish(id, r.map(Data::Feed));
            }
            Msg::UrlCheck(id, list) => self.finish(id, Ok(Data::UrlCheck(list))),
            Msg::Todoist(id, r) => {
                if let Some(st) = self.panels.get_mut(id) {
                    // answer of a refresh that started before an action: the action's answer is newer
                    if st.todo_stale > 0 {
                        st.todo_stale -= 1;
                        return None;
                    }
                    // without a list there is nothing to type into or show
                    if r.is_err() {
                        st.todo_input = None;
                        st.todo_detail = None;
                    }
                }
                self.finish(id, r.map(Data::Todoist));
                self.todo_sync(id);
            }
            Msg::TodoistAct(id, r) => {
                let follow = self.panels.get_mut(id).and_then(|st| {
                    st.todo_acting = false;
                    st.todo_follow.take()
                });
                let note = match r {
                    Ok((done, tasks)) => {
                        // an edit may have reordered the list: keep the selection on the edited task
                        let at = follow.and_then(|f| tasks.iter().position(|t| t.id == f));
                        self.finish(id, Ok(Data::Todoist(tasks)));
                        if let (Some(at), Some(st)) = (at, self.panels.get_mut(id)) {
                            st.scroll = at;
                        }
                        (done, true)
                    }
                    // the action failed (or the reload after it): the list on screen stays as it was
                    Err(why) => {
                        if let Some(st) = self.panels.get_mut(id) {
                            st.in_flight = false;
                        }
                        (why, false)
                    }
                };
                if let Some(st) = self.panels.get_mut(id) {
                    st.todo_note = Some(note);
                }
                self.todo_sync(id);
            }
            Msg::IpTrace(id, trace) => {
                let st = self.panels.get_mut(id)?;
                st.in_flight = false;
                let lookup = st.ip_state.on_trace(trace, clock, now);
                st.state = State::Ready(Data::IpInfo(st.ip_state.clone()));
                // a pending IP with no lookup running (the one that was running belonged to an older IP) needs one
                let pending = st
                    .ip_state
                    .pending
                    .then(|| st.ip_state.ip.clone())
                    .flatten();
                let ip = lookup.or(pending).filter(|_| !st.ip_lookup_in_flight)?;
                st.ip_lookup_in_flight = true;
                return Some(Cmd::IpLookup { id, ip });
            }
            Msg::IpLookup(id, ip, details) => {
                let st = self.panels.get_mut(id)?;
                st.ip_lookup_in_flight = false;
                st.ip_state.on_lookup(&ip, details, now);
                st.state = State::Ready(Data::IpInfo(st.ip_state.clone()));
                // the IP changed while this lookup ran: its answer was dropped, so look the current one up
                let current = st
                    .ip_state
                    .ip
                    .clone()
                    .filter(|cur| st.ip_state.pending && *cur != ip);
                if let Some(cur) = current {
                    st.ip_lookup_in_flight = true;
                    return Some(Cmd::IpLookup { id, ip: cur });
                }
            }
        }
        None
    }

    fn finish(&mut self, id: usize, result: Result<Data, String>) {
        let Some(st) = self.panels.get_mut(id) else {
            return;
        };
        st.in_flight = false;
        st.state = match result {
            Ok(d) => State::Ready(d),
            Err(e) => State::Error(e),
        };
        // keep the selection inside a list that may have shrunk
        let max = self.content_len(id).saturating_sub(1);
        self.panels[id].scroll = self.panels[id].scroll.min(max);
    }
}

const INTERNAL_ERROR: &str = "falha interna";

/// What a command reports when its thread panicked: a short error for the panel, so the panel's
/// in-flight flags are always released.
fn failure(cmd: &Cmd) -> Msg {
    let err = || INTERNAL_ERROR.to_string();
    match cmd {
        Cmd::Weather { id, .. } => Msg::Weather(*id, Err(err())),
        Cmd::HackerNews { id } => Msg::HackerNews(*id, Err(err())),
        Cmd::System { id } => Msg::System(*id, Err(err())),
        Cmd::Claude { id } => Msg::Claude(*id, Err(err())),
        Cmd::Site { id, .. } => Msg::Site(*id, UrlState::Down(err())),
        Cmd::Resources { id, .. } => Msg::Resources(*id, Err(err())),
        Cmd::Notes { id, .. } => Msg::Notes(*id, Err(err())),
        Cmd::Github { id, .. } => Msg::Github(*id, Err(err())),
        Cmd::AzDo { id, .. } => Msg::AzDo(*id, Err(err())),
        Cmd::Feed { id, .. } => Msg::Feed(*id, Err(err())),
        Cmd::IpTrace { id } => Msg::IpTrace(*id, None),
        Cmd::IpLookup { id, ip } => Msg::IpLookup(*id, ip.clone(), None),
        Cmd::UrlCheck { id, urls, .. } => Msg::UrlCheck(
            *id,
            urls.iter()
                .map(|u| (u.clone(), UrlState::Down(err())))
                .collect(),
        ),
        Cmd::Todoist { id, .. } => Msg::Todoist(*id, Err(err())),
        Cmd::TodoistClose { id, .. } | Cmd::TodoistAdd { id, .. } | Cmd::TodoistEdit { id, .. } => {
            Msg::TodoistAct(*id, Err(err()))
        }
    }
}

/// Runs a Todoist action and reloads the list. A failed reload after a done action says so.
fn todoist_act(
    f: &dyn Fetch,
    token_file: &Path,
    filter: &str,
    done: &str,
    act: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(String, Vec<Task>), String> {
    let token = todoist::read_token(token_file)?;
    act(&token)?;
    todoist::fetch_tasks(f, &token, filter)
        .map(|tasks| (done.to_string(), tasks))
        .map_err(|e| format!("{done}, mas não consegui recarregar: {e}"))
}

/// `exec` that always answers: a panic inside it becomes the command's `failure` message.
pub fn exec_safe(f: &dyn Fetch, cmd: Cmd) -> Msg {
    let fallback = failure(&cmd);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| exec(f, cmd))).unwrap_or(fallback)
}

pub fn exec(f: &dyn Fetch, cmd: Cmd) -> Msg {
    exec_with(f, cmd, &home_src::gh_token, &home_src::az_token)
}

/// `exec` with the token sources injected. The tokens live only in these frames and go only into the
/// Authorization header; `CurlFetch` scrubs that header's value (and `net_error` the message) from errors.
pub fn exec_with(
    f: &dyn Fetch,
    cmd: Cmd,
    gh_token: &dyn Fn() -> Result<String, String>,
    az_token: &dyn Fn() -> Result<String, String>,
) -> Msg {
    match cmd {
        Cmd::Github { id, user, repos } => Msg::Github(
            id,
            gh_token().map(|t| home_src::github::fetch_github(f, &t, &user, &repos)),
        ),
        Cmd::AzDo { id, org, project } => Msg::AzDo(
            id,
            az_token().and_then(|t| home_src::azdo::fetch_azdo(f, &t, &org, &project)),
        ),
        Cmd::Feed { id, feeds, limit } => {
            Msg::Feed(id, home_src::feed::fetch_feeds(f, &feeds, limit))
        }
        Cmd::Todoist {
            id,
            filter,
            token_file,
        } => Msg::Todoist(
            id,
            todoist::read_token(&token_file).and_then(|t| todoist::fetch_tasks(f, &t, &filter)),
        ),
        Cmd::TodoistClose {
            id,
            filter,
            token_file,
            task_id,
        } => Msg::TodoistAct(
            id,
            todoist_act(f, &token_file, &filter, "tarefa concluída", |t| {
                todoist::close_task(f, t, &task_id)
            }),
        ),
        Cmd::TodoistAdd {
            id,
            filter,
            token_file,
            text,
        } => Msg::TodoistAct(
            id,
            todoist_act(f, &token_file, &filter, "tarefa criada para hoje", |t| {
                todoist::add_task(f, t, &text)
            }),
        ),
        Cmd::TodoistEdit {
            id,
            filter,
            token_file,
            task_id,
            field,
            value,
        } => Msg::TodoistAct(
            id,
            todoist_act(f, &token_file, &filter, "tarefa atualizada", |t| {
                todoist::update_task(f, t, &task_id, field, &value)
            }),
        ),
        Cmd::IpTrace { id } => Msg::IpTrace(id, home_src::ipinfo::trace_ip(f)),
        Cmd::IpLookup { id, ip } => {
            let details = home_src::ipinfo::lookup_ip(f, &ip);
            Msg::IpLookup(id, ip, details)
        }
        Cmd::UrlCheck { id, urls, timeout } => {
            Msg::UrlCheck(id, home_src::fetch_urlcheck(f, &urls, timeout))
        }
        Cmd::Weather { id, city } => Msg::Weather(id, home_src::fetch_weather(f, &city)),
        Cmd::HackerNews { id } => Msg::HackerNews(
            id,
            home_src::fetch_hn(f, home_src::HN_LIMIT, home_src::HN_PARALLEL),
        ),
        Cmd::System { id } => {
            let data = SysData {
                uptime: home_src::read_uptime(),
                load: home_src::read_loadavg(),
            };
            let all_missing = data.uptime.is_none() && data.load.is_none();
            Msg::System(
                id,
                if all_missing {
                    Err("não consegui ler /proc".into())
                } else {
                    Ok(data)
                },
            )
        }
        Cmd::Site { id, url } => {
            Msg::Site(id, home_src::check_url(f, &url, SITE_TIMEOUT))
        }
        Cmd::Resources { id, prev } => {
            let (sample, mem) = (home_src::read_cpu(), home_src::read_mem());
            let cpu_percent = prev
                .zip(sample)
                .and_then(|(a, b)| home_src::cpu_percent(a, b));
            let r = if sample.is_none() && mem.is_none() {
                Err("não consegui ler /proc".into())
            } else {
                Ok(ResData {
                    cpu_percent,
                    sample,
                    mem,
                })
            };
            Msg::Resources(id, r)
        }
        Cmd::Claude { id } => Msg::Claude(
            id,
            home_src::claude::load(&home_src::claude::dir(), home_src::now_unix() as f64),
        ),
        Cmd::Notes { id, path, seen } => {
            let unchanged = seen.is_some() && home_src::notes_mtime(&path) == seen;
            Msg::Notes(
                id,
                if unchanged {
                    Ok(None)
                } else {
                    home_src::read_notes(&path).map(Some)
                },
            )
        }
    }
}

#[cfg(test)]
mod tests;
