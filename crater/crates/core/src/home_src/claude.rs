//! Claude Code session data for the `claude` panels of the Home tab. Read-only: the statusline scripts and the
//! hooks in `~/.claude/scripts` (`statusline-dev.sh`, `cc-hook.py`) write small files in
//! `$XDG_RUNTIME_DIR/claude-sl/` (`/tmp/claude-sl/` without it, as on WSL) and this module only reads them:
//!
//! - `pane-<id>.state`     `{state, ts, sid, tool, cwd, subagents, profile}` what the hooks last saw
//! - `pane-<id>.snap.json` git, stack, context and model, refreshed by the statusline
//! - `<sid>.events.jsonl`  one event per line (request, tool, test_start, attention, stop)
//!
//! One `Claude` per live session: the work account and the personal one run side by side, each in its own tmux
//! pane. It is a map of the activity the hooks observed, not of what the model thinks.

use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Where the scripts write: `$XDG_RUNTIME_DIR/claude-sl`, or `/tmp/claude-sl`.
pub fn dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("claude-sl")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    Idle,
    Working,
    Attention,
    Completed,
}

impl AgentState {
    fn parse(s: &str) -> Self {
        match s {
            "working" => Self::Working,
            "attention" => Self::Attention,
            "completed" => Self::Completed,
            _ => Self::Idle,
        }
    }

    /// A finished turn goes back to idle after a while, and a "working" nobody updated for minutes is stale
    /// (Claude was interrupted or closed): the panels never show a spinner forever.
    pub fn effective(self, age_secs: f64) -> Self {
        match self {
            Self::Completed if age_secs > 12.0 => Self::Idle,
            Self::Working if age_secs > 300.0 => Self::Idle,
            s => s,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Explore,
    Implement,
    Test,
    Shell,
    Commit,
    Delegate,
    Other,
}

impl Phase {
    fn parse(s: &str) -> Self {
        match s {
            "explore" => Self::Explore,
            "implement" => Self::Implement,
            "test" => Self::Test,
            "shell" => Self::Shell,
            "commit" => Self::Commit,
            "delegate" => Self::Delegate,
            _ => Self::Other,
        }
    }
}

/// One step of the session map: what the hooks saw the agent do in a phase of the current request.
#[derive(Debug, Clone, PartialEq)]
pub struct PhaseInfo {
    pub phase: Phase,
    pub count: usize,
    pub failed: usize,
    /// Distinct targets (files, commands), in order of first appearance.
    pub targets: Vec<String>,
}

/// Last finished test run of the current request.
#[derive(Debug, Clone, PartialEq)]
pub struct TestRun {
    pub command: String,
    pub failed: bool,
    pub ts: f64,
}

/// A line of the activity feed: one tool call the hooks saw.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub phase: Phase,
    pub tool: String,
    pub target: String,
    pub failed: bool,
}

/// Seconds covered by one bucket of `Claude::activity`, and how many buckets there are.
pub const BUCKET_SECS: f64 = 30.0;
pub const BUCKETS: usize = 24;
/// How many steps the feed keeps.
pub const FEED_STEPS: usize = 8;

/// Git, stack, context and model, as the statusline last saw them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snap {
    pub profile: String,
    pub cwd: String,
    pub repo: String,
    pub branch: String,
    pub dirty: usize,
    pub commits: usize,
    pub stack: Vec<String>,
    pub added: usize,
    pub modified: usize,
    pub removed: usize,
    pub ins: usize,
    pub del: usize,
    pub ctx_pct: Option<f64>,
    pub ctx_used: u64,
    pub ctx_size: u64,
    pub model: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Claude {
    pub pane: String,
    /// `EMPRESA` (work account) or `PESSOAL`.
    pub profile: String,
    pub state: AgentState,
    pub state_ts: f64,
    pub tool: String,
    /// Subagents running right now (hooks `SubagentStart`/`SubagentStop`).
    pub subagents: usize,
    pub snap: Snap,
    /// Last prompt of the session and when it was sent.
    pub request: String,
    pub request_ts: Option<f64>,
    /// First and last event of the whole session.
    pub first_ts: Option<f64>,
    pub last_ts: Option<f64>,
    pub interactions: usize,
    pub phases: Vec<PhaseInfo>,
    pub running_test: Option<String>,
    pub last_test: Option<TestRun>,
    pub attention: Option<String>,
    pub files_read: usize,
    pub files_changed: usize,
    pub tools: usize,
    /// Most recent steps of the current request, oldest first.
    pub feed: Vec<Step>,
    /// Tool calls per `BUCKET_SECS` over the last `BUCKETS` buckets, oldest first.
    pub activity: Vec<u32>,
}

impl Claude {
    pub fn effective_state(&self, now: f64) -> AgentState {
        self.state.effective(now - self.state_ts)
    }
}

/// Which session the cards describe: the one picked with `h`/`l`, else the most recently active.
pub fn pick(sessions: &[Claude], sel: Option<usize>) -> Option<usize> {
    if sessions.is_empty() {
        return None;
    }
    match sel {
        Some(i) if i < sessions.len() => Some(i),
        _ => sessions
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.state_ts.total_cmp(&b.1.state_ts))
            .map(|(i, _)| i),
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Event {
    kind: String,
    ts: f64,
    phase: Phase,
    tool: String,
    text: String,
    failed: bool,
}

fn parse_events(text: &str) -> Vec<Event> {
    text.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .map(|v| {
            let s = |k: &str| {
                v.get(k)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            Event {
                kind: s("kind"),
                ts: v.get("ts").and_then(Value::as_f64).unwrap_or(0.0),
                phase: Phase::parse(&s("phase")),
                tool: s("tool"),
                text: s("text"),
                failed: v.get("failed").and_then(Value::as_bool).unwrap_or(false),
            }
        })
        .filter(|e| !(e.kind == "request" && is_injected_prompt(&e.text)))
        .collect()
}

/// Prompts the harness injects into the session, which are not something the user asked: a subagent's final report
/// handed back (`<agent-message from="…">`) and the notice of a finished background task (`<task-notification>`).
const INJECTED: [&str; 2] = ["<agent-message", "<task-notification"];

/// Such a prompt is never "your request".
fn is_injected_prompt(text: &str) -> bool {
    let text = text.trim_start();
    INJECTED.iter().any(|tag| text.starts_with(tag))
}

fn parse_snap(text: &str) -> Snap {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return Snap::default();
    };
    let s = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0) as usize;
    Snap {
        profile: s("profile"),
        cwd: s("cwd"),
        repo: s("repo"),
        branch: s("branch"),
        dirty: n("dirty"),
        commits: n("commits"),
        stack: v
            .get("stack")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        added: n("added"),
        modified: n("modified"),
        removed: n("removed"),
        ins: n("ins"),
        del: n("del"),
        ctx_pct: v.get("ctx_pct").and_then(Value::as_f64),
        ctx_used: v.get("ctx_used").and_then(Value::as_u64).unwrap_or(0),
        ctx_size: v.get("ctx_size").and_then(Value::as_u64).unwrap_or(0),
        model: s("model"),
        version: s("version"),
    }
}

/// What `summarize` needs from the state file.
struct Head {
    pane: String,
    profile: String,
    state: AgentState,
    state_ts: f64,
    tool: String,
    subagents: usize,
}

/// The session summary built from the events of one session. The map covers the last request only.
fn summarize(head: Head, snap: Snap, events: &[Event], now: f64) -> Claude {
    let last_req = events.iter().rposition(|e| e.kind == "request");
    let seg = &events[last_req.unwrap_or(0)..];
    let mut phases: Vec<PhaseInfo> = Vec::new();
    let (mut running_test, mut attention, mut last_test) = (None, None, None);
    let (mut read, mut changed, mut tools): (Vec<&str>, Vec<&str>, Vec<&str>) =
        (vec![], vec![], vec![]);
    let mut feed: Vec<Step> = Vec::new();
    for e in seg {
        match e.kind.as_str() {
            "tool" => {
                let info = match phases.iter().position(|p| p.phase == e.phase) {
                    Some(i) => &mut phases[i],
                    None => {
                        phases.push(PhaseInfo {
                            phase: e.phase,
                            count: 0,
                            failed: 0,
                            targets: vec![],
                        });
                        phases.last_mut().unwrap()
                    }
                };
                info.count += 1;
                info.failed += usize::from(e.failed);
                if !e.text.is_empty() && !info.targets.contains(&e.text) {
                    info.targets.push(e.text.clone());
                }
                if e.phase == Phase::Test {
                    running_test = None;
                    last_test = Some(TestRun {
                        command: e.text.clone(),
                        failed: e.failed,
                        ts: e.ts,
                    });
                }
                let bucket = match e.phase {
                    Phase::Explore => Some(&mut read),
                    Phase::Implement => Some(&mut changed),
                    _ => None,
                };
                if let Some(b) = bucket
                    && !e.text.is_empty()
                    && !b.contains(&e.text.as_str())
                {
                    b.push(&e.text);
                }
                if !e.tool.is_empty() && !tools.contains(&e.tool.as_str()) {
                    tools.push(&e.tool);
                }
                feed.push(Step {
                    phase: e.phase,
                    tool: e.tool.clone(),
                    target: e.text.clone(),
                    failed: e.failed,
                });
                attention = None;
            }
            "test_start" => {
                if !phases.iter().any(|p| p.phase == Phase::Test) {
                    phases.push(PhaseInfo {
                        phase: Phase::Test,
                        count: 0,
                        failed: 0,
                        targets: vec![],
                    });
                }
                running_test = Some(e.text.clone());
                attention = None;
            }
            "attention" => {
                attention = Some(if e.text.is_empty() {
                    "aguardando você".to_string()
                } else {
                    e.text.clone()
                })
            }
            "request" => attention = None,
            _ => {}
        }
    }
    if feed.len() > FEED_STEPS {
        feed.drain(..feed.len() - FEED_STEPS);
    }
    // tool calls per bucket, newest bucket last
    let mut activity = vec![0u32; BUCKETS];
    for e in events.iter().filter(|e| e.kind == "tool") {
        let age = now - e.ts;
        if (0.0..BUCKET_SECS * BUCKETS as f64).contains(&age) {
            activity[BUCKETS - 1 - (age / BUCKET_SECS) as usize] += 1;
        }
    }
    let request = last_req.map(|i| events[i].text.clone()).unwrap_or_default();
    let profile = match head.profile.as_str() {
        "" if snap.profile.is_empty() => "EMPRESA".to_string(),
        "" => snap.profile.clone(),
        p => p.to_string(),
    };
    Claude {
        pane: head.pane,
        profile,
        state: head.state,
        state_ts: head.state_ts,
        tool: head.tool,
        subagents: head.subagents,
        snap,
        request,
        request_ts: last_req.map(|i| events[i].ts),
        first_ts: events.first().map(|e| e.ts),
        last_ts: events.last().map(|e| e.ts),
        interactions: events.iter().filter(|e| e.kind == "request").count(),
        phases,
        running_test,
        last_test,
        attention,
        files_read: read.len(),
        files_changed: changed.len(),
        tools: tools.len(),
        feed,
        activity,
    }
}

/// Panes tmux still has, so a session whose pane was closed without `SessionEnd` does not linger.
/// `None` when tmux is not available (then only the age filter applies).
fn live_panes() -> Option<HashSet<String>> {
    let out = std::process::Command::new("tmux")
        .args(["list-panes", "-a", "-F", "#{pane_id}"])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    Some(
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| l.trim_start_matches('%').to_string())
            .collect(),
    )
}

/// Sessions untouched for longer than this are dropped even when their pane still exists.
const MAX_AGE_SECS: f64 = 12.0 * 3600.0;

/// Every live Claude session under `dir`: work account first, then personal, each by pane number.
pub fn load(dir: &Path, now: f64) -> Result<Vec<Claude>, String> {
    load_with(dir, now, live_panes().as_ref())
}

pub fn load_with(
    dir: &Path,
    now: f64,
    live: Option<&HashSet<String>>,
) -> Result<Vec<Claude>, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("Não consegui ler {}: {}", dir.display(), e.kind())),
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(pane) = name
            .strip_prefix("pane-")
            .and_then(|n| n.strip_suffix(".state"))
        else {
            continue;
        };
        if live.is_some_and(|l| !l.contains(pane)) {
            continue;
        }
        let Some(v) = std::fs::read_to_string(entry.path())
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            continue;
        };
        let ts = v.get("ts").and_then(Value::as_f64).unwrap_or(0.0);
        if now - ts > MAX_AGE_SECS {
            continue;
        }
        let s = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let snap = std::fs::read_to_string(dir.join(format!("pane-{pane}.snap.json")))
            .map(|t| parse_snap(&t))
            .unwrap_or_default();
        // a session id is a UUID; never let a hand-edited state file point outside `dir`
        let sid = s("sid");
        let events = if sid.is_empty() || sid.contains(['/', '\\']) || sid.contains("..") {
            Vec::new()
        } else {
            std::fs::read_to_string(dir.join(format!("{sid}.events.jsonl")))
                .map(|t| parse_events(&t))
                .unwrap_or_default()
        };
        let head = Head {
            pane: pane.to_string(),
            profile: s("profile"),
            state: AgentState::parse(&s("state")),
            state_ts: ts,
            tool: s("tool"),
            subagents: v.get("subagents").and_then(Value::as_u64).unwrap_or(0) as usize,
        };
        out.push(summarize(head, snap, &events, now));
    }
    out.sort_by(|a, b| {
        let rank = |c: &Claude| usize::from(c.profile != "EMPRESA");
        rank(a).cmp(&rank(b)).then(
            a.pane
                .parse::<u64>()
                .unwrap_or(0)
                .cmp(&b.pane.parse::<u64>().unwrap_or(0)),
        )
    });
    Ok(out)
}

#[cfg(test)]
mod tests;
