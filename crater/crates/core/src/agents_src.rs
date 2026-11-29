//! FUTURO(mr-smith): local-agent sources kept from the old AGENTES tab (removed from the UI). Mr Smith today
//! only shows Claude Code via the hook files read by `home_src::claude`; this module is what will feed local
//! agents/models later. It is compiled (so its tests keep running) but nothing calls it: `mod agents_src` in
//! main.rs carries `#[allow(dead_code)]`. To rewire: call `scan(&Sources::discover(), now_ms)` from a thread
//! (as the old `agents_tab::exec` did) and turn the returned `Conv`s into Mr Smith cards.
//! Local-agent sources: Claude Code transcripts (`~/.claude*/projects`) and the opencode
//! SQLite database. Everything is read-only, and only the tail of a transcript is read (they reach tens of MB).

use crate::bots_tab::parse_iso;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Conversations quiet for longer than this are left out (unless a process still holds them).
const WINDOW_MS: i64 = 24 * 3600 * 1000;
/// A transcript written to within this long ago counts as working right now.
const BUSY_MS: i64 = 30_000;
/// A sub-agent that never reported finishing and is untouched for this long is assumed dead.
const STALE_MS: i64 = 5 * 60_000;
const MAX_CONVS: usize = 40;
const MAX_AGENTS: usize = 15;
/// How much of a transcript's end is read for the title/cwd, and for the event stream.
const TITLE_TAIL: u64 = 128 * 1024;
const EVENTS_TAIL: u64 = 768 * 1024;
const MAX_EVENTS: usize = 80;
/// Longest text kept per event (the detail pane is a glance, not a viewer).
const TEXT_MAX: usize = 1500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Claude,
    Opencode,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Claude => "claude",
            Source::Opencode => "opencode",
        }
    }
}

/// A sub-agent running inside a conversation (a Claude `subagents/agent-*.jsonl`, an opencode child session).
#[derive(Clone, Debug, PartialEq)]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub model: String,
    pub running: bool,
    pub updated_ms: i64,
    pub path: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Conv {
    pub source: Source,
    pub id: String,
    pub title: String,
    pub project: String,
    pub cwd: String,
    pub updated_ms: i64,
    /// A process still holds the conversation open (Claude: a live `sessions/<pid>.json`).
    pub live: bool,
    /// Working right now: the turn is in progress or the transcript is being written.
    pub busy: bool,
    /// `session:@window.%pane` of the terminal running it, when known.
    pub tmux: Option<String>,
    pub path: Option<PathBuf>,
    pub agents: Vec<Agent>,
}

impl Conv {
    pub fn running_agents(&self) -> usize {
        self.agents.iter().filter(|a| a.running).count()
    }

    pub fn active(&self) -> bool {
        self.busy || self.running_agents() > 0
    }

    pub fn target(&self) -> Target {
        Target {
            source: self.source,
            id: self.id.clone(),
            path: self.path.clone(),
        }
    }
}

impl Agent {
    pub fn target(&self, source: Source) -> Target {
        Target {
            source,
            id: self.id.clone(),
            path: self.path.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// What was asked of the agent.
    Prompt,
    Response,
    /// A tool call: the payload the agent sent.
    Tool,
    /// What the tool answered.
    Result,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub ts_ms: i64,
    pub kind: Kind,
    pub text: String,
}

/// What to read the event stream of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub source: Source,
    pub id: String,
    pub path: Option<PathBuf>,
}

pub struct Sources {
    pub claude_dirs: Vec<PathBuf>,
    pub opencode_db: Option<PathBuf>,
}

impl Sources {
    /// `CLAUDE_CONFIG_DIR`, `~/.claude` and `~/.claude-personal`. The opencode DB is
    /// `HUB_OPENCODE_DB`, the Windows profile's (WSL) or the local one.
    pub fn discover() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        // the env var adds to the defaults: the hub may run from a shell that does not export it
        let mut claude_dirs: Vec<PathBuf> = std::env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .into_iter()
            .collect();
        claude_dirs.extend([home.join(".claude"), home.join(".claude-personal")]);
        claude_dirs.retain(|d| d.is_dir());
        claude_dirs.dedup();
        let rel = ".local/share/opencode/opencode.db";
        let windows = fs::read_dir("/mnt/c/Users")
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path().join(rel));
        let opencode_db = std::env::var_os("HUB_OPENCODE_DB")
            .map(PathBuf::from)
            .or_else(|| windows.chain([home.join(rel)]).find(|p| p.is_file()));
        Sources {
            claude_dirs,
            opencode_db,
        }
    }
}

/// Every conversation of every source, plus what went wrong reading a source (the others still show).
pub fn scan(src: &Sources, now_ms: i64) -> (Vec<Conv>, Option<String>) {
    let mut convs = claude_convs(&src.claude_dirs, now_ms);
    let mut error = None;
    if let Some(db) = &src.opencode_db {
        match opencode_convs(&|sql| run_sqlite(db, sql), now_ms) {
            Ok(more) => convs.extend(more),
            Err(e) => error = Some(format!("opencode: {e}")),
        }
    }
    convs.sort_by_key(|c| (!c.active(), !c.live, -c.updated_ms));
    convs.truncate(MAX_CONVS);
    (convs, error)
}

pub fn events(src: &Sources, target: &Target) -> Result<Vec<Event>, String> {
    match (target.source, &target.path, &src.opencode_db) {
        (Source::Claude, Some(path), _) => claude_events(path),
        (Source::Claude, None, _) => Err("conversa sem arquivo de transcrição".into()),
        (Source::Opencode, _, Some(db)) => opencode_events(&|sql| run_sqlite(db, sql), &target.id),
        (Source::Opencode, ..) => Err("opencode.db não encontrado".into()),
    }
}

/// Unix milliseconds of a file's last write.
fn mtime_ms(path: &Path) -> Option<i64> {
    let t = fs::metadata(path).ok()?.modified().ok()?;
    Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as i64)
}

/// Last `max` bytes of a file as lines; the first one is dropped when the cut landed mid-line.
fn read_tail(path: &Path, max: u64) -> std::io::Result<Vec<String>> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let start = len.saturating_sub(max);
    f.seek(SeekFrom::Start(start))?;
    let mut buf = Vec::new();
    f.take(max).read_to_end(&mut buf)?;
    let text = String::from_utf8_lossy(&buf);
    let skip = usize::from(start > 0);
    Ok(text.lines().skip(skip).map(String::from).collect())
}

fn truncate(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max).chain(std::iter::once('…')).collect()
    }
}

/// `"key":"value"` out of a raw JSON line without parsing it (lines can be huge).
fn raw_field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let marker = format!("\"{key}\":\"");
    let start = line.find(&marker)? + marker.len();
    let end = line[start..].find('"')?;
    Some(&line[start..start + end])
}

/// Live Claude sessions of one config dir: session id -> (status, tmux pane). A `sessions/<pid>.json`
/// whose process is gone is a leftover and does not count.
fn claude_live(dir: &Path) -> HashMap<String, (String, Option<String>)> {
    let mut out = HashMap::new();
    for entry in fs::read_dir(dir.join("sessions"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let Some(text) = fs::read_to_string(entry.path()).ok() else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let alive = v["pid"]
            .as_u64()
            .is_some_and(|pid| Path::new(&format!("/proc/{pid}")).exists());
        let Some(id) = v["sessionId"].as_str().filter(|_| alive) else {
            continue;
        };
        let status = v["status"].as_str().unwrap_or("").to_string();
        out.insert(
            id.to_string(),
            (status, v["tmux"].as_str().map(String::from)),
        );
    }
    out
}

fn claude_agents(session_dir: &Path, now_ms: i64) -> Vec<Agent> {
    let mut agents: Vec<Agent> = fs::read_dir(session_dir.join("subagents"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = path.file_name()?.to_str()?;
            let id = name
                .strip_suffix(".meta.json")?
                .strip_prefix("agent-")?
                .to_string();
            let meta: Value = serde_json::from_str(&fs::read_to_string(&path).ok()?).ok()?;
            let transcript = path.with_file_name(format!("agent-{id}.jsonl"));
            let updated_ms = mtime_ms(&transcript).unwrap_or(0);
            let finished = meta["finished"].as_bool().unwrap_or(false);
            Some(Agent {
                id,
                name: meta["agentType"].as_str().unwrap_or("agent").to_string(),
                detail: meta["description"].as_str().unwrap_or("").to_string(),
                model: meta["model"].as_str().unwrap_or("").to_string(),
                running: !finished && now_ms - updated_ms < STALE_MS,
                updated_ms,
                path: Some(transcript),
            })
        })
        .collect();
    agents.sort_by_key(|a| (!a.running, -a.updated_ms));
    agents.truncate(MAX_AGENTS);
    agents
}

pub fn claude_convs(dirs: &[PathBuf], now_ms: i64) -> Vec<Conv> {
    let mut by_id: HashMap<String, Conv> = HashMap::new();
    for dir in dirs {
        let live = claude_live(dir);
        for project in fs::read_dir(dir.join("projects"))
            .into_iter()
            .flatten()
            .flatten()
        {
            for entry in fs::read_dir(project.path()).into_iter().flatten().flatten() {
                let path = entry.path();
                let Some(id) = path
                    .extension()
                    .is_some_and(|x| x == "jsonl")
                    .then(|| path.file_stem()?.to_str().map(String::from))
                    .flatten()
                else {
                    continue;
                };
                let Some(updated_ms) = mtime_ms(&path) else {
                    continue;
                };
                let running = live.get(&id);
                if now_ms - updated_ms > WINDOW_MS && running.is_none() {
                    continue;
                }
                let lines = read_tail(&path, TITLE_TAIL).unwrap_or_default();
                let find = |marker: &str, field: &str| {
                    lines
                        .iter()
                        .rev()
                        .filter(|l| l.contains(marker))
                        .find_map(|l| raw_field(l, field))
                        .map(String::from)
                };
                let cwd = find("\"cwd\":\"", "cwd").unwrap_or_default();
                let title = find("\"type\":\"ai-title\"", "aiTitle")
                    .or_else(|| find("\"type\":\"last-prompt\"", "lastPrompt"))
                    .unwrap_or_else(|| id.chars().take(8).collect());
                // the cwd's folder name; the transcript folder's name when the cwd is unknown
                let base = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
                let project = base(Path::new(&cwd))
                    .or_else(|| base(&project.path()))
                    .unwrap_or_default();
                let conv = Conv {
                    source: Source::Claude,
                    agents: claude_agents(&path.with_extension(""), now_ms),
                    busy: running.is_some_and(|(s, _)| s == "busy")
                        || now_ms - updated_ms < BUSY_MS,
                    live: running.is_some(),
                    tmux: running.and_then(|(_, t)| t.clone()),
                    title: truncate(&title, 120),
                    id: id.clone(),
                    project,
                    cwd,
                    updated_ms,
                    path: Some(path),
                };
                // the same session can sit in two config dirs (a resume): keep the freshest
                if by_id
                    .get(&id)
                    .is_none_or(|old| old.updated_ms < conv.updated_ms)
                {
                    by_id.insert(id, conv);
                }
            }
        }
    }
    by_id.into_values().collect()
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn claude_line_events(v: &Value, out: &mut Vec<Event>) {
    let ts_ms = v["timestamp"]
        .as_str()
        .and_then(parse_iso)
        .map_or(0, |s| s * 1000);
    let role = v["type"].as_str().unwrap_or("");
    if !matches!(role, "user" | "assistant") || v["isMeta"].as_bool() == Some(true) {
        return;
    }
    let mut push = |kind, text: String| {
        let text = truncate(&text, TEXT_MAX);
        // the harness's own reminders are not the conversation
        if !text.is_empty() && !text.starts_with("<system-reminder>") {
            out.push(Event { ts_ms, kind, text });
        }
    };
    let text_kind = if role == "user" {
        Kind::Prompt
    } else {
        Kind::Response
    };
    match &v["message"]["content"] {
        Value::String(s) => push(text_kind, s.clone()),
        Value::Array(blocks) => {
            for b in blocks {
                match b["type"].as_str() {
                    Some("text") => push(text_kind, b["text"].as_str().unwrap_or("").to_string()),
                    Some("tool_use") => {
                        let input = serde_json::to_string(&b["input"]).unwrap_or_default();
                        push(
                            Kind::Tool,
                            format!("{} {input}", b["name"].as_str().unwrap_or("tool")),
                        );
                    }
                    Some("tool_result") => {
                        let mark = if b["is_error"].as_bool() == Some(true) {
                            "✗ "
                        } else {
                            ""
                        };
                        push(Kind::Result, format!("{mark}{}", text_of(&b["content"])));
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

/// Events out of the transcript lines (oldest first), the last `MAX_EVENTS`.
pub fn claude_events_from(lines: &[String]) -> Vec<Event> {
    let mut out = Vec::new();
    for line in lines
        .iter()
        .filter(|l| l.contains("\"type\":\"user\"") || l.contains("\"type\":\"assistant\""))
    {
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            claude_line_events(&v, &mut out);
        }
    }
    let skip = out.len().saturating_sub(MAX_EVENTS);
    out.split_off(skip)
}

pub fn claude_events(path: &Path) -> Result<Vec<Event>, String> {
    let lines = read_tail(path, EVENTS_TAIL).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(claude_events_from(&lines))
}

/// Runs `sqlite3 -readonly -json` and returns its stdout. The DB also holds account tokens: only
/// the queries below touch it, and none selects from the credential tables.
pub fn run_sqlite(db: &Path, sql: &str) -> Result<String, String> {
    let out = Command::new("sqlite3")
        .args(["-readonly", "-json", "-cmd", ".timeout 1000"])
        .arg(db)
        .arg(sql)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "sqlite3 não encontrado no PATH".to_string()
            } else {
                format!("sqlite3: {e}")
            }
        })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err.lines().next().unwrap_or("falhou").to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn rows(json: &str) -> Result<Vec<Value>, String> {
    if json.trim().is_empty() {
        return Ok(Vec::new()); // sqlite3 prints nothing for zero rows
    }
    serde_json::from_str(json).map_err(|e| format!("resposta inesperada: {e}"))
}

/// opencode stores the directory as seen from Windows (`//wsl.localhost/Arch/home/x`, `C:/Repo`).
fn wsl_path(dir: &str) -> String {
    let d = dir.replace('\\', "/");
    match d.strip_prefix("//wsl.localhost/") {
        Some(rest) => format!("/{}", rest.split_once('/').map_or("", |(_, p)| p)),
        None => d,
    }
}

fn model_name(v: &Value) -> String {
    let raw = v.as_str().unwrap_or("");
    match serde_json::from_str::<Value>(raw) {
        Ok(m) => m["id"]
            .as_str()
            .or(m["modelID"].as_str())
            .unwrap_or("")
            .to_string(),
        Err(_) => raw.to_string(),
    }
}

pub fn opencode_convs(
    run: &dyn Fn(&str) -> Result<String, String>,
    now_ms: i64,
) -> Result<Vec<Conv>, String> {
    let sql = format!(
        "select s.id, s.parent_id, s.title, s.directory, s.agent, s.model, s.time_updated, \
         (select json_extract(m.data,'$.role')='assistant' and json_extract(m.data,'$.time.completed') is null \
          from message m where m.session_id=s.id order by m.time_created desc limit 1) as open \
         from session s where s.time_archived is null and s.time_updated > {} order by s.time_updated desc limit 150",
        now_ms - WINDOW_MS
    );
    let rows = rows(&run(&sql)?)?;
    let ids: Vec<&str> = rows.iter().filter_map(|r| r["id"].as_str()).collect();
    let mut children: HashMap<&str, Vec<Agent>> = HashMap::new();
    let mut convs = Vec::new();
    for r in &rows {
        let (Some(id), updated_ms) = (r["id"].as_str(), r["time_updated"].as_i64().unwrap_or(0))
        else {
            continue;
        };
        let busy = r["open"].as_i64() == Some(1) && now_ms - updated_ms < STALE_MS;
        match r["parent_id"].as_str().filter(|p| ids.contains(p)) {
            Some(parent) => children.entry(parent).or_default().push(Agent {
                id: id.to_string(),
                name: r["agent"].as_str().unwrap_or("agent").to_string(),
                detail: r["title"].as_str().unwrap_or("").to_string(),
                model: model_name(&r["model"]),
                running: busy,
                updated_ms,
                path: None,
            }),
            None => {
                let cwd = wsl_path(r["directory"].as_str().unwrap_or(""));
                convs.push(Conv {
                    source: Source::Opencode,
                    id: id.to_string(),
                    title: truncate(r["title"].as_str().unwrap_or(""), 120),
                    project: Path::new(&cwd)
                        .file_name()
                        .map_or(String::new(), |n| n.to_string_lossy().into_owned()),
                    cwd,
                    updated_ms,
                    live: busy,
                    busy,
                    tmux: None,
                    path: None,
                    agents: Vec::new(),
                });
            }
        }
    }
    for c in &mut convs {
        c.agents = children.remove(c.id.as_str()).unwrap_or_default();
        c.agents.sort_by_key(|a| (!a.running, -a.updated_ms));
        c.agents.truncate(MAX_AGENTS);
    }
    Ok(convs)
}

pub fn opencode_events(
    run: &dyn Fn(&str) -> Result<String, String>,
    id: &str,
) -> Result<Vec<Event>, String> {
    // the id goes into the SQL text: only the characters opencode ids are made of
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err("id de sessão inválido".into());
    }
    let sql = format!(
        "select p.time_created as ts, json_extract(m.data,'$.role') as role, json_extract(p.data,'$.type') as type, \
         substr(json_extract(p.data,'$.text'),1,{TEXT_MAX}) as text, json_extract(p.data,'$.tool') as tool, \
         json_extract(p.data,'$.state.status') as status, \
         substr(json_extract(p.data,'$.state.input'),1,{TEXT_MAX}) as input, \
         substr(json_extract(p.data,'$.state.output'),1,{TEXT_MAX}) as output \
         from part p join message m on m.id=p.message_id where p.session_id='{id}' \
         order by p.time_created desc, p.id desc limit {MAX_EVENTS}"
    );
    let mut out = Vec::new();
    for r in rows(&run(&sql)?)?.iter().rev() {
        let ts_ms = r["ts"].as_i64().unwrap_or(0);
        let mut push = |kind, text: String| {
            let text = truncate(&text, TEXT_MAX);
            if !text.is_empty() {
                out.push(Event { ts_ms, kind, text });
            }
        };
        match r["type"].as_str() {
            Some("text") => push(
                if r["role"].as_str() == Some("user") {
                    Kind::Prompt
                } else {
                    Kind::Response
                },
                r["text"].as_str().unwrap_or("").to_string(),
            ),
            Some("tool") => {
                push(
                    Kind::Tool,
                    format!(
                        "{} {}",
                        r["tool"].as_str().unwrap_or("tool"),
                        r["input"].as_str().unwrap_or("")
                    ),
                );
                let mark = if r["status"].as_str() == Some("error") {
                    "✗ "
                } else {
                    ""
                };
                if let Some(o) = r["output"].as_str() {
                    push(Kind::Result, format!("{mark}{o}"));
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

/// Focuses the tmux pane a Claude session runs in (`session:@window.%pane`, as in `sessions/<pid>.json`).
pub fn tmux_jump(spec: &str) -> Result<(), String> {
    if std::env::var_os("TMUX").is_none() {
        return Err("o hub não está rodando dentro do tmux".into());
    }
    let (session, rest) = spec
        .split_once(':')
        .ok_or("pane tmux em formato desconhecido")?;
    let (window, pane) = rest
        .split_once('.')
        .ok_or("pane tmux em formato desconhecido")?;
    let out = Command::new("tmux")
        .args([
            "switch-client",
            "-t",
            &format!("{session}:"),
            ";",
            "select-window",
            "-t",
            window,
            ";",
            "select-pane",
            "-t",
            pane,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("tmux: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "tmux: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod tests;
