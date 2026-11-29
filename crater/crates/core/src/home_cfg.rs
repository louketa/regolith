//! Home (wtf) layout: `~/.config/regolith/wtf.toml` (override with `HUB_WTF_CONFIG`).
//! Same grid model as the Go wtf: `columns`/`rows` sizes (0 = share what is left) and panels
//! with `top/left/height/width` cells. No file means the built-in layout (`Config::default`).

use anyhow::{Context, bail};
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// Reference layout for users to copy (the tests keep it equal to the built-in default).
#[allow(dead_code)]
pub const EXAMPLE: &str = r#"# Home layout (crater). Without this file the built-in layout below is used.
# Grid: sizes of columns/rows in the wtf style; 0 = share the remaining space.
# Panel kinds: calendar, weather, system, hackernews, resources, notes, github, azdo, feed, ipinfo, urlcheck, todoist
# Optional per panel: title, refresh (seconds), height, width and the kind's own fields:
#   weather: city          system: url (health check)        notes: file
#   github: user, repos    azdo: org, project                feed: feeds, limit (per feed; one portal per page, h/l switch; "hackernews" in feeds = Hacker News page)
#   urlcheck: urls, timeout (seconds)
#   todoist: filter (default "today | overdue"), token_file (default ~/.config/regolith/todoist.token, mode 600)

[[page]]
name = "home"
[page.grid]
columns = [0, 0, 0]
rows = [10, 0, 0, 0, 0]

[[page.panel]]
kind = "calendar"
top = 0
left = 0
refresh = 600

[[page.panel]]
kind = "weather"
city = "Sao Paulo"
top = 0
left = 1
refresh = 900

[[page.panel]]
kind = "github"
title = "Meus projetos"
user = "octocat"
repos = ["louketa/regolith", "ratatui/ratatui", "rust-lang/rust"]
top = 1
left = 0
refresh = 300

[[page.panel]]
kind = "feed"
feeds = ["https://g1.globo.com/rss/g1/", "https://tecnoblog.net/feed/", "hackernews"]
limit = 100
top = 1
left = 1
height = 2
width = 2
refresh = 1800

[[page.panel]]
kind = "github"
title = "Ferramentas"
user = "octocat"
repos = ["neovim/neovim", "tmux/tmux", "wezterm/wezterm", "alacritty/alacritty"]
top = 2
left = 0
refresh = 300

[[page.panel]]
kind = "azdo"
org = "minha-org"
project = "meu-projeto"
top = 3
left = 0
height = 2
width = 2
refresh = 120

[[page.panel]]
kind = "ipinfo"
top = 3
left = 2
refresh = 3

[[page.panel]]
kind = "system"
url = "https://example.com"
top = 4
left = 2
refresh = 1

[[page.panel]]
kind = "notes"
file = "~/.config/wtf/notas.md"
top = 0
left = 2
refresh = 5
"#;

pub const DEFAULT_CITY: &str = "Sao Paulo";
pub const DEFAULT_NOTES: &str = "~/.config/wtf/notas.md";
pub const DEFAULT_SYSTEM_URL: &str = "https://example.com";
pub const DEFAULT_GITHUB_USER: &str = "octocat";
pub const DEFAULT_AZ_ORG: &str = "minha-org";
pub const DEFAULT_AZ_PROJECT: &str = "meu-projeto";
pub const DEFAULT_FEEDS: [&str; 3] = [
    "https://g1.globo.com/rss/g1/",
    "https://tecnoblog.net/feed/",
    "hackernews",
];
pub const DEFAULT_FEED_LIMIT: usize = 100;
pub const DEFAULT_URLS: [&str; 3] = [
    "https://github.com",
    "https://dev.azure.com",
    "https://api.todoist.com",
];
pub const DEFAULT_URL_TIMEOUT: u64 = 5;
pub const DEFAULT_TODOIST_FILTER: &str = "today | overdue";
pub const DEFAULT_TODOIST_TOKEN: &str = "~/.config/regolith/todoist.token";

/// Which card of the Claude dashboard a `claude` panel draws (all read the same session data).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaudeView {
    /// Claude Code version, model and working directory.
    Header,
    /// Branch, clean/dirty and commits since the session started.
    Git,
    /// Languages and frameworks detected in the repo.
    Stack,
    /// Context window usage bar.
    Context,
    /// The agent portrait with what it is doing right now.
    Agent,
    /// Activity map of the current request.
    Map,
    /// Files created/modified/removed and lines +/-.
    Changes,
    /// Session summary: start, active time, interactions, last activity.
    Session,
    /// Logo, version/model/directory, branch and stack in one card (the top bar of the dashboard).
    Overview,
    /// What the agent is doing, as a feed: the prompt and the tool calls the hooks saw.
    Feed,
    /// Last test result, subagents, commits and pending attention.
    Quick,
    /// The selected session's context window and model.
    Model,
}

impl ClaudeView {
    pub const ALL: [(&'static str, ClaudeView); 12] = [
        ("header", Self::Header),
        ("git", Self::Git),
        ("stack", Self::Stack),
        ("context", Self::Context),
        ("agent", Self::Agent),
        ("map", Self::Map),
        ("changes", Self::Changes),
        ("session", Self::Session),
        ("overview", Self::Overview),
        ("feed", Self::Feed),
        ("quick", Self::Quick),
        ("model", Self::Model),
    ];

    fn parse(s: &str) -> Option<Self> {
        Self::ALL.iter().find(|(n, _)| *n == s).map(|(_, v)| *v)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Header => "Claude Code",
            Self::Git => "Git",
            Self::Stack => "Stack",
            Self::Context => "Contexto",
            Self::Agent => "Agent Smith",
            Self::Map => "Session Map",
            Self::Changes => "Mudanças no projeto",
            Self::Session => "Resumo da sessão",
            Self::Overview => "Claude Code",
            Self::Feed => "Terminal",
            Self::Quick => "Quick info",
            Self::Model => "Context & Modelo",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Calendar,
    Weather {
        city: String,
    },
    System {
        url: String,
    },
    HackerNews,
    Resources,
    Notes {
        file: String,
    },
    /// Repos as `owner/name`; `user` decides which pull requests are "mine" / waiting for my review.
    Github {
        user: String,
        repos: Vec<String>,
    },
    AzDo {
        org: String,
        project: String,
    },
    /// RSS/Atom feeds; `limit` caps the items taken from each one.
    Feed {
        feeds: Vec<String>,
        limit: usize,
    },
    IpInfo,
    UrlCheck {
        urls: Vec<String>,
        timeout: u64,
    },
    /// Open tasks matching a Todoist `filter`; the API token is read from `token_file`.
    Todoist {
        filter: String,
        token_file: String,
    },
    /// A card of the Claude Code dashboard, fed by the files the Claude scripts write (see `home_src::claude`).
    Claude {
        view: ClaudeView,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panel {
    pub kind: Kind,
    pub title: String,
    pub top: usize,
    pub left: usize,
    pub height: usize,
    pub width: usize,
    /// Seconds between refreshes.
    pub refresh: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grid {
    pub columns: Vec<u16>,
    pub rows: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub name: String,
    pub grid: Grid,
    pub panels: Vec<Panel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub pages: Vec<Page>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum RawKind {
    Calendar,
    Weather,
    System,
    HackerNews,
    Resources,
    Notes,
    Github,
    AzDo,
    Feed,
    IpInfo,
    UrlCheck,
    Todoist,
    Claude,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPanel {
    kind: RawKind,
    title: Option<String>,
    top: usize,
    left: usize,
    height: Option<usize>,
    width: Option<usize>,
    refresh: Option<u64>,
    city: Option<String>,
    file: Option<String>,
    url: Option<String>,
    user: Option<String>,
    repos: Option<Vec<String>>,
    org: Option<String>,
    project: Option<String>,
    feeds: Option<Vec<String>>,
    limit: Option<usize>,
    urls: Option<Vec<String>>,
    timeout: Option<u64>,
    filter: Option<String>,
    token_file: Option<String>,
    view: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGrid {
    columns: Vec<u16>,
    rows: Vec<u16>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPage {
    name: String,
    grid: RawGrid,
    #[serde(default)]
    panel: Vec<RawPanel>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(default)]
    page: Vec<RawPage>,
}

impl Kind {
    fn default_title(&self) -> &'static str {
        match self {
            Kind::Calendar => "Calendário",
            Kind::Weather { .. } => "Clima",
            Kind::System { .. } => "Sistema",
            Kind::HackerNews => "Hacker News",
            Kind::Resources => "Recursos",
            Kind::Notes { .. } => "Notas",
            Kind::Github { .. } => "GitHub",
            Kind::AzDo { .. } => "Azure DevOps",
            Kind::Feed { .. } => "Notícias",
            Kind::IpInfo => "IPInfo",
            Kind::UrlCheck { .. } => "Serviços no ar",
            Kind::Todoist { .. } => "Todoist",
            Kind::Claude { view } => view.title(),
        }
    }

    fn default_refresh(&self) -> u64 {
        match self {
            Kind::Calendar => 600,
            Kind::Weather { .. } | Kind::HackerNews => 900,
            Kind::System { .. } => 1,
            Kind::Resources => 2,
            Kind::Notes { .. } => 5,
            Kind::Github { .. } => 300,
            Kind::AzDo { .. } => 120,
            Kind::Feed { .. } => 1800,
            Kind::IpInfo => 3,
            Kind::UrlCheck { .. } | Kind::Todoist { .. } => 60,
            Kind::Claude { .. } => 1,
        }
    }
}

fn panel(kind: Kind, top: usize, left: usize, width: usize) -> Panel {
    Panel {
        title: kind.default_title().into(),
        refresh: kind.default_refresh(),
        kind,
        top,
        left,
        height: 1,
        width,
    }
}

fn titled(mut p: Panel, title: &str) -> Panel {
    p.title = title.into();
    p
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

impl Default for Config {
    /// Must match `EXAMPLE`.
    fn default() -> Self {
        let cols = vec![0, 0, 0];
        let github = |repos: &[&str]| Kind::Github {
            user: DEFAULT_GITHUB_USER.into(),
            repos: strings(repos),
        };
        let mut azdo = panel(
            Kind::AzDo {
                org: DEFAULT_AZ_ORG.into(),
                project: DEFAULT_AZ_PROJECT.into(),
            },
            3,
            0,
            2,
        );
        azdo.height = 2;
        let home = Page {
            name: "home".into(),
            grid: Grid {
                columns: cols.clone(),
                rows: vec![10, 0, 0, 0, 0],
            },
            panels: vec![
                panel(Kind::Calendar, 0, 0, 1),
                panel(
                    Kind::Weather {
                        city: DEFAULT_CITY.into(),
                    },
                    0,
                    1,
                    1,
                ),
                titled(
                    panel(
                        github(&[
                            "louketa/regolith",
                            "ratatui/ratatui",
                            "rust-lang/rust",
                        ]),
                        1,
                        0,
                        1,
                    ),
                    "Meus projetos",
                ),
                {
                    let mut news = panel(
                        Kind::Feed {
                            feeds: strings(&DEFAULT_FEEDS),
                            limit: DEFAULT_FEED_LIMIT,
                        },
                        1,
                        1,
                        2,
                    );
                    // takes the room the Hacker News panel had
                    news.height = 2;
                    news
                },
                titled(
                    panel(
                        github(&[
                            "neovim/neovim",
                            "tmux/tmux",
                            "wezterm/wezterm",
                            "alacritty/alacritty",
                        ]),
                        2,
                        0,
                        1,
                    ),
                    "Ferramentas",
                ),
                azdo,
                panel(Kind::IpInfo, 3, 2, 1),
                panel(
                    Kind::System {
                        url: DEFAULT_SYSTEM_URL.into(),
                    },
                    4,
                    2,
                    1,
                ),
                panel(
                    Kind::Notes {
                        file: DEFAULT_NOTES.into(),
                    },
                    0,
                    2,
                    1,
                ),
            ],
        };
        Config { pages: vec![home] }
    }
}

impl Config {
    /// The built-in Mr Smith layout (`SMITH_LAYOUT`, checked by a test).
    pub fn smith() -> Self {
        parse(SMITH_LAYOUT).unwrap_or_default()
    }

    /// The previous built-in layout (home without notes + an `ops` page); the panel-id based tests
    /// of the tabs use it so they keep exercising urlcheck/resources on a second page.
    #[doc(hidden)] // usado pelos testes do TUI (cfg(test) não atravessa crates)
    pub fn two_pages() -> Self {
        let mut c = Config::default();
        c.pages[0].panels.pop();
        // the ids of the tab tests assume a separate Hacker News panel at index 5 and a one-row news panel
        c.pages[0].panels[3].height = 1;
        c.pages[0]
            .panels
            .insert(5, panel(Kind::HackerNews, 2, 1, 2));
        let strs = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        c.pages.push(Page {
            name: "ops".into(),
            grid: Grid {
                columns: vec![0, 0, 0],
                rows: vec![0, 0],
            },
            panels: vec![
                panel(
                    Kind::UrlCheck {
                        urls: strs(&DEFAULT_URLS),
                        timeout: DEFAULT_URL_TIMEOUT,
                    },
                    0,
                    0,
                    1,
                ),
                panel(Kind::Resources, 0, 1, 1),
                panel(
                    Kind::Notes {
                        file: DEFAULT_NOTES.into(),
                    },
                    0,
                    2,
                    1,
                ),
            ],
        });
        c
    }
}

pub fn config_path() -> PathBuf {
    if let Some(p) = std::env::var_os("HUB_WTF_CONFIG") {
        return PathBuf::from(p);
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    paths::config_dir(&home).join("wtf.toml")
}

/// Built-in Mr Smith layout (the Claude Code dashboard).
pub const SMITH_LAYOUT: &str = include_str!("../../../docs/mr-smith.toml");

/// `~/.config/regolith/smith.toml` (override with `HUB_SMITH_CONFIG`).
pub fn smith_config_path() -> PathBuf {
    if let Some(p) = std::env::var_os("HUB_SMITH_CONFIG") {
        return PathBuf::from(p);
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    paths::config_dir(&home).join("smith.toml")
}

/// A missing file is not an error: the built-in layout is used.
pub fn load(path: &Path) -> anyhow::Result<Config> {
    load_or(path, || Ok(Config::default()))
}

/// Mr Smith layout: the file when there is one, else `SMITH_LAYOUT`.
pub fn load_smith(path: &Path) -> anyhow::Result<Config> {
    load_or(path, || parse(SMITH_LAYOUT))
}

fn load_or(
    path: &Path,
    default: impl FnOnce() -> anyhow::Result<Config>,
) -> anyhow::Result<Config> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => default(),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

fn convert(p: RawPanel) -> anyhow::Result<Kind> {
    let clean = |o: Option<String>, d: &str| {
        o.map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| d.to_string())
    };
    // trimmed, blank entries dropped; an absent or empty list falls back to `default`
    let list = |o: Option<Vec<String>>, default: &[&str]| {
        let v: Vec<String> = o
            .unwrap_or_default()
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if v.is_empty() { strings(default) } else { v }
    };
    Ok(match p.kind {
        RawKind::Calendar => Kind::Calendar,
        RawKind::Weather => Kind::Weather {
            city: clean(p.city, DEFAULT_CITY),
        },
        RawKind::System => Kind::System {
            url: clean(p.url, DEFAULT_SYSTEM_URL),
        },
        RawKind::HackerNews => Kind::HackerNews,
        RawKind::Resources => Kind::Resources,
        RawKind::Notes => Kind::Notes {
            file: clean(p.file, DEFAULT_NOTES),
        },
        RawKind::Github => {
            let repos = list(p.repos, &[]);
            if repos.is_empty() {
                bail!("painel github precisa de repos = [\"dono/repo\", ...]");
            }
            if let Some(bad) = repos
                .iter()
                .find(|r| r.split('/').filter(|s| !s.is_empty()).count() != 2)
            {
                bail!("repo \"{bad}\" deve ser dono/repo");
            }
            Kind::Github {
                user: clean(p.user, DEFAULT_GITHUB_USER),
                repos,
            }
        }
        RawKind::AzDo => Kind::AzDo {
            org: clean(p.org, DEFAULT_AZ_ORG),
            project: clean(p.project, DEFAULT_AZ_PROJECT),
        },
        RawKind::Feed => Kind::Feed {
            feeds: list(p.feeds, &DEFAULT_FEEDS),
            limit: p.limit.filter(|n| *n > 0).unwrap_or(DEFAULT_FEED_LIMIT),
        },
        RawKind::IpInfo => Kind::IpInfo,
        RawKind::UrlCheck => Kind::UrlCheck {
            urls: list(p.urls, &DEFAULT_URLS),
            timeout: p.timeout.filter(|n| *n > 0).unwrap_or(DEFAULT_URL_TIMEOUT),
        },
        RawKind::Todoist => Kind::Todoist {
            filter: clean(p.filter, DEFAULT_TODOIST_FILTER),
            token_file: clean(p.token_file, DEFAULT_TODOIST_TOKEN),
        },
        RawKind::Claude => {
            let name = p.view.as_deref().map(str::trim).unwrap_or_default();
            let view = ClaudeView::parse(name).with_context(|| {
                let all: Vec<&str> = ClaudeView::ALL.iter().map(|(n, _)| *n).collect();
                format!(
                    "painel claude precisa de view = \"{}\" (recebi \"{name}\")",
                    all.join("\" | \"")
                )
            })?;
            Kind::Claude { view }
        }
    })
}

/// Pure parsing; TOML errors carry the line number.
pub fn parse(text: &str) -> anyhow::Result<Config> {
    let raw: Raw = toml::from_str(text).map_err(|e| {
        let line = e.span().map(|s| text[..s.start].matches('\n').count() + 1);
        match line {
            Some(l) => anyhow::anyhow!("wtf.toml inválido (linha {l}): {}", e.message()),
            None => anyhow::anyhow!("wtf.toml inválido: {}", e.message()),
        }
    })?;
    if raw.page.is_empty() {
        bail!("wtf.toml precisa de pelo menos uma [[page]]");
    }
    let mut pages = Vec::new();
    for (pi, page) in raw.page.into_iter().enumerate() {
        let n = pi + 1;
        if page.grid.columns.is_empty() || page.grid.rows.is_empty() {
            bail!("página {n}: grid.columns e grid.rows não podem ser vazios");
        }
        let (nc, nr) = (page.grid.columns.len(), page.grid.rows.len());
        let mut panels = Vec::new();
        for (i, p) in page.panel.into_iter().enumerate() {
            let (height, width) = (p.height.unwrap_or(1), p.width.unwrap_or(1));
            if height == 0 || width == 0 {
                bail!(
                    "página {n}, painel {}: height e width devem ser >= 1",
                    i + 1
                );
            }
            if p.top + height > nr || p.left + width > nc {
                bail!(
                    "página {n}, painel {}: fora da grade ({nc} colunas x {nr} linhas)",
                    i + 1
                );
            }
            let (top, left, title, refresh) = (p.top, p.left, p.title.clone(), p.refresh);
            let kind = convert(p).with_context(|| format!("página {n}, painel {}", i + 1))?;
            let title = title
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| kind.default_title().into());
            let refresh = refresh
                .filter(|r| *r > 0)
                .unwrap_or_else(|| kind.default_refresh());
            panels.push(Panel {
                kind,
                title,
                top,
                left,
                height,
                width,
                refresh,
            });
        }
        pages.push(Page {
            name: page.name,
            grid: Grid {
                columns: page.grid.columns,
                rows: page.grid.rows,
            },
            panels,
        });
    }
    Ok(Config { pages })
}

#[cfg(test)]
mod tests;
