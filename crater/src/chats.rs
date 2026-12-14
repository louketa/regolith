//! Conversation history of the coding agents for the `hub mini` pane: the most recent sessions of Claude Code
//! (both accounts: `~/.claude` work, `~/.claude-personal` personal, from `projects/*/<session>.jsonl`), Codex,
//! Junie, Antigravity (agy) and Copilot, one agent on screen at a time.
//! Only the start and the end of each file are read (they can have many MB) and the result is cached by
//! modification time, so a refresh every few seconds costs a directory listing.

use serde_json::Value;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How much of each end of a transcript is read.
const WINDOW: u64 = 128 * 1024;
/// Longest title kept (the pane cuts it again to its width).
const TITLE_MAX: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Agent {
    #[default]
    Claude,
    Codex,
    Junie,
    Agy,
    Copilot,
    /// Cursor CLI (`agent`).
    Cursor,
}

impl Agent {
    pub const ALL: [Agent; 6] = [
        Agent::Claude,
        Agent::Codex,
        Agent::Junie,
        Agent::Agy,
        Agent::Copilot,
        Agent::Cursor,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Junie => "junie",
            Agent::Agy => "agy",
            Agent::Copilot => "copilot",
            Agent::Cursor => "agent",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|a| *a == self).unwrap_or(0)
    }

    pub fn next(self) -> Agent {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Agent {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    /// Program and arguments that reopen conversation `id` (Claude is launched by `inspect::claude`).
    pub fn resume(self, id: &str) -> (&'static str, Vec<String>) {
        let args: Vec<String> = match self {
            Agent::Claude => vec!["--resume".into(), id.into()],
            Agent::Codex => vec!["resume".into(), id.into()],
            Agent::Junie => vec![format!("--session-id={id}"), "--resume".into()],
            Agent::Agy => vec!["--conversation".into(), id.into()],
            Agent::Copilot => vec![format!("--resume={id}")],
            Agent::Cursor => vec!["--resume".into(), id.into()],
        };
        let program = match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Junie => "junie",
            Agent::Agy => "agy",
            Agent::Copilot => "copilot",
            Agent::Cursor => "agent",
        };
        (program, args)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chat {
    pub agent: Agent,
    pub id: String,
    pub title: String,
    /// Folder the conversation was started in; `claude --resume` only finds it from there.
    pub cwd: PathBuf,
    pub personal: bool,
    pub modified: SystemTime,
}

#[derive(Default)]
pub struct Chats {
    pub list: Vec<Chat>,
    cache: HashMap<PathBuf, (SystemTime, Option<Chat>)>,
}

impl Chats {
    /// Re-reads the `limit` most recent conversations of `agent`.
    pub fn reload(&mut self, home: &Path, agent: Agent, limit: usize) {
        match agent {
            Agent::Claude => {
                let mut files = Vec::new();
                for (dir, personal) in [(".claude", false), (".claude-personal", true)] {
                    files.extend(
                        transcripts(&home.join(dir).join("projects"))
                            .into_iter()
                            .map(|(path, at)| (path, at, personal)),
                    );
                }
                self.fill(files, limit, |path, at, personal| {
                    read_chat(path, at, personal, home)
                });
            }
            Agent::Codex => {
                let titles = codex_titles(home);
                let files = tag(files_under(&home.join(".codex/sessions"), "jsonl"));
                self.fill(files, limit, |path, at, _| {
                    read_codex(path, at, &titles, home)
                });
            }
            Agent::Junie => {
                let dirs = junie_projects(home);
                let files = tag(subfolders(&home.join(".junie/sessions"), "transcript.md"));
                self.fill(files, limit, |path, at, _| {
                    read_junie(path, at, &dirs, home)
                });
            }
            Agent::Copilot => {
                let files = tag(subfolders(
                    &home.join(".copilot/session-state"),
                    "workspace.yaml",
                ));
                self.fill(files, limit, |path, at, _| read_copilot(path, at, home));
            }
            Agent::Cursor => {
                let files = tag(cursor_chats(&home.join(".cursor/chats")));
                self.fill(files, limit, |path, at, _| read_cursor(path, at, home));
            }
            Agent::Agy => {
                self.cache.clear();
                self.list = read_agy(home, limit);
            }
        }
    }

    /// The newest `limit` readable files, through the cache by modification time.
    fn fill(
        &mut self,
        mut files: Vec<(PathBuf, SystemTime, bool)>,
        limit: usize,
        read: impl Fn(&Path, SystemTime, bool) -> Option<Chat>,
    ) {
        files.sort_by_key(|f| std::cmp::Reverse(f.1));
        let mut list = Vec::new();
        let mut seen = HashMap::new();
        for (path, at, flag) in files {
            if list.len() >= limit {
                break;
            }
            let hit = self.cache.remove(&path).filter(|(t, _)| *t == at);
            let (_, chat) = hit.unwrap_or_else(|| (at, read(&path, at, flag)));
            if let Some(chat) = &chat {
                list.push(chat.clone());
            }
            seen.insert(path, (at, chat));
        }
        // only what is still listed stays cached
        self.cache = seen;
        self.list = list;
    }
}

fn tag(files: Vec<(PathBuf, SystemTime)>) -> Vec<(PathBuf, SystemTime, bool)> {
    files.into_iter().map(|(p, t)| (p, t, false)).collect()
}

/// Every `*.<ext>` file below `root`, any depth.
fn files_under(root: &Path, ext: &str) -> Vec<(PathBuf, SystemTime)> {
    let mut out = Vec::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                todo.push(path);
            } else if path.extension().is_some_and(|x| x == ext)
                && let Ok(at) = e.metadata().and_then(|m| m.modified())
            {
                out.push((path, at));
            }
        }
    }
    out
}

/// `<root>/<session>/<name>` for every session folder.
fn subfolders(root: &Path, name: &str) -> Vec<(PathBuf, SystemTime)> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let file = e.path().join(name);
            let at = file.metadata().and_then(|m| m.modified()).ok()?;
            Some((file, at))
        })
        .collect()
}

fn jsonl(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Codex: first thing typed in each session, from `~/.codex/history.jsonl`.
fn codex_titles(home: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for v in jsonl(&home.join(".codex/history.jsonl")) {
        if let (Some(id), Some(text)) = (
            v.get("session_id").and_then(Value::as_str),
            v.get("text").and_then(Value::as_str),
        ) {
            out.entry(id.to_string()).or_insert_with(|| one_line(text));
        }
    }
    out
}

fn read_codex(
    path: &Path,
    modified: SystemTime,
    titles: &HashMap<String, String>,
    home: &Path,
) -> Option<Chat> {
    let (head, _) = ends(path)?;
    let meta: Value = serde_json::from_str(head.lines().next()?).ok()?;
    let payload = meta.get("payload")?;
    let id = payload.get("id")?.as_str()?;
    let title = titles.get(id)?.clone();
    Some(Chat {
        agent: Agent::Codex,
        id: id.to_string(),
        title,
        cwd: payload
            .get("cwd")
            .and_then(Value::as_str)
            .map_or_else(|| home.to_path_buf(), PathBuf::from),
        personal: false,
        modified,
    })
}

/// `<root>/<workspace>/<chat>/meta.json` of the Cursor CLI.
fn cursor_chats(root: &Path) -> Vec<(PathBuf, SystemTime)> {
    let Ok(workspaces) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    workspaces
        .flatten()
        .flat_map(|w| subfolders(&w.path(), "meta.json"))
        .collect()
}

fn read_cursor(path: &Path, modified: SystemTime, home: &Path) -> Option<Chat> {
    let dir = path.parent()?;
    let meta: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    if meta.get("hasConversation").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let prompts: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("prompt_history.json")).ok()?)
            .ok()?;
    let title = one_line(prompts.get(0)?.as_str()?);
    if title.is_empty() {
        return None;
    }
    Some(Chat {
        agent: Agent::Cursor,
        id: dir.file_name()?.to_str()?.to_string(),
        title,
        cwd: meta
            .get("cwd")
            .and_then(Value::as_str)
            .map_or_else(|| home.to_path_buf(), PathBuf::from),
        personal: false,
        modified,
    })
}

/// Junie: folder of each project by the text typed there, from `~/.junie/history.jsonl`
/// (the session itself does not record where it ran).
fn junie_projects(home: &Path) -> HashMap<String, PathBuf> {
    let mut out = HashMap::new();
    for v in jsonl(&home.join(".junie/history.jsonl")) {
        if let (Some(text), Some(dir)) = (
            v.get("text").and_then(Value::as_str),
            v.get("projectPath").and_then(Value::as_str),
        ) {
            out.insert(one_line(text), PathBuf::from(dir));
        }
    }
    out
}

fn read_junie(
    path: &Path,
    modified: SystemTime,
    dirs: &HashMap<String, PathBuf>,
    home: &Path,
) -> Option<Chat> {
    let (head, _) = ends(path)?;
    let mut lines = head.lines().skip_while(|l| l.trim() != "## User");
    lines.next()?;
    let mut text = Vec::new();
    for line in lines {
        if line.starts_with('#') {
            break;
        }
        text.push(line);
    }
    let title = one_line(&text.join(" "));
    if title.is_empty() {
        return None;
    }
    Some(Chat {
        agent: Agent::Junie,
        id: path.parent()?.file_name()?.to_str()?.to_string(),
        cwd: dirs
            .get(&title)
            .cloned()
            .unwrap_or_else(|| home.to_path_buf()),
        title,
        personal: false,
        modified,
    })
}

fn read_copilot(path: &Path, modified: SystemTime, home: &Path) -> Option<Chat> {
    let text = std::fs::read_to_string(path).ok()?;
    let field = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let id = field("id")?;
    let title = field("name").map_or_else(
        || format!("sessão {}", &id[..id.len().min(8)]),
        |n| one_line(&n),
    );
    Some(Chat {
        agent: Agent::Copilot,
        title,
        cwd: field("cwd").map_or_else(|| home.to_path_buf(), PathBuf::from),
        id,
        personal: false,
        modified,
    })
}

/// Antigravity: conversations rebuilt from `~/.gemini/antigravity-cli/history.jsonl`.
fn read_agy(home: &Path, limit: usize) -> Vec<Chat> {
    let mut by_id: HashMap<String, Chat> = HashMap::new();
    for v in jsonl(&home.join(".gemini/antigravity-cli/history.jsonl")) {
        let Some(id) = v.get("conversationId").and_then(Value::as_str) else {
            continue;
        };
        let text = v.get("display").and_then(Value::as_str).unwrap_or_default();
        let at = SystemTime::UNIX_EPOCH
            + std::time::Duration::from_millis(
                v.get("timestamp").and_then(Value::as_u64).unwrap_or(0),
            );
        let chat = by_id.entry(id.to_string()).or_insert_with(|| Chat {
            agent: Agent::Agy,
            id: id.to_string(),
            title: String::new(),
            cwd: v
                .get("workspace")
                .and_then(Value::as_str)
                .map_or_else(|| home.to_path_buf(), PathBuf::from),
            personal: false,
            modified: at,
        });
        chat.modified = chat.modified.max(at);
        if chat.title.is_empty() && !text.starts_with('/') && !text.trim().is_empty() {
            chat.title = one_line(text);
        }
    }
    let mut list: Vec<Chat> = by_id
        .into_values()
        .filter(|c| !c.title.is_empty())
        .collect();
    list.sort_by_key(|c| std::cmp::Reverse(c.modified));
    list.truncate(limit);
    list
}

/// `projects/<folder>/<session>.jsonl` (sub-agent transcripts live deeper and are not conversations).
fn transcripts(projects: &Path) -> Vec<(PathBuf, SystemTime)> {
    let mut out = Vec::new();
    let Ok(folders) = std::fs::read_dir(projects) else {
        return out;
    };
    for folder in folders.flatten() {
        let Ok(files) = std::fs::read_dir(folder.path()) else {
            continue;
        };
        for file in files.flatten() {
            let path = file.path();
            if path.extension().is_some_and(|e| e == "jsonl")
                && let Ok(at) = file.metadata().and_then(|m| m.modified())
            {
                out.push((path, at));
            }
        }
    }
    out
}

/// The first and the last `WINDOW` bytes as text (the same text when the file is small).
fn ends(path: &Path) -> Option<(String, String)> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let mut head = Vec::new();
    (&mut file).take(WINDOW).read_to_end(&mut head).ok()?;
    let tail = if len <= WINDOW {
        head.clone()
    } else {
        file.seek(SeekFrom::Start(len.saturating_sub(WINDOW)))
            .ok()?;
        let mut tail = Vec::new();
        file.read_to_end(&mut tail).ok()?;
        tail
    };
    Some((
        String::from_utf8_lossy(&head).into_owned(),
        String::from_utf8_lossy(&tail).into_owned(),
    ))
}

fn read_chat(path: &Path, modified: SystemTime, personal: bool, home: &Path) -> Option<Chat> {
    let (head, tail) = ends(path)?;
    parse(
        path.file_stem()?.to_str()?,
        &head,
        &tail,
        modified,
        personal,
        home,
    )
}

fn parse(
    id: &str,
    head: &str,
    tail: &str,
    modified: SystemTime,
    personal: bool,
    home: &Path,
) -> Option<Chat> {
    let (mut cwd, mut prompt) = (None, None);
    for line in head.lines() {
        // a line cut by the window or a huge record: skipped
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if cwd.is_none() {
            cwd = v.get("cwd").and_then(Value::as_str).map(PathBuf::from);
        }
        if prompt.is_none() && v.get("type").and_then(Value::as_str) == Some("user") {
            prompt = typed_prompt(&v);
        }
        if cwd.is_some() && prompt.is_some() {
            break;
        }
    }
    let mut title = None;
    for line in tail.lines() {
        if !line.contains("-title\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let found = ["customTitle", "aiTitle"]
            .iter()
            .find_map(|k| v.get(k).and_then(Value::as_str))
            .filter(|t| !t.trim().is_empty());
        if let Some(t) = found {
            title = Some(t.to_string());
        }
    }
    let title = title.or(prompt)?;
    Some(Chat {
        agent: Agent::Claude,
        id: id.to_string(),
        title: one_line(&title),
        cwd: cwd.unwrap_or_else(|| home.to_path_buf()),
        personal,
        modified,
    })
}

/// What the person typed in a `user` record: tool results, meta records and the `<command-…>` wrappers that
/// slash commands leave are not prompts.
fn typed_prompt(v: &Value) -> Option<String> {
    if v.get("isMeta").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let content = v.get("message")?.get("content")?;
    let text = match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts.iter().find_map(|p| {
            (p.get("type").and_then(Value::as_str) == Some("text"))
                .then(|| p.get("text").and_then(Value::as_str))
                .flatten()
                .map(String::from)
        })?,
        _ => return None,
    };
    let text = text.trim();
    (!text.is_empty() && !text.starts_with('<')).then(|| text.to_string())
}

fn one_line(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > TITLE_MAX {
        flat.chars().take(TITLE_MAX - 1).chain(['…']).collect()
    } else {
        flat
    }
}

/// `3min`, `2h`, `5d`: how long ago, in at most four characters.
pub fn age(modified: SystemTime, now: SystemTime) -> String {
    let secs = now.duration_since(modified).map_or(0, |d| d.as_secs());
    match secs {
        0..=59 => "agora".into(),
        60..=3599 => format!("{}min", secs / 60),
        3600..=86_399 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn write(dir: &Path, folder: &str, id: &str, body: &str) {
        let folder = dir.join("projects").join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("{id}.jsonl")), body).unwrap();
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hub-chats-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const PROMPT: &str = r#"{"type":"user","cwd":"/home/x/app","message":{"role":"user","content":"corrige   o login\ncom calma"}}"#;

    #[test]
    fn the_title_is_the_ai_title_or_else_the_first_prompt() {
        let home = Path::new("/home/x");
        let titled = format!(
            "{PROMPT}\n{}\n",
            r#"{"type":"ai-title","aiTitle":"Login quebrado"}"#
        );
        let chat = parse("a", &titled, &titled, at(1), false, home).unwrap();
        assert_eq!(chat.title, "Login quebrado");
        assert_eq!(chat.cwd, Path::new("/home/x/app"));
        let chat = parse("a", PROMPT, PROMPT, at(1), false, home).unwrap();
        assert_eq!(chat.title, "corrige o login com calma");
    }

    #[test]
    fn the_last_title_wins_and_a_custom_one_counts() {
        let body = [
            PROMPT,
            r#"{"type":"ai-title","aiTitle":"Antigo"}"#,
            r#"{"type":"custom-title","customTitle":"Meu nome"}"#,
        ]
        .join("\n");
        let chat = parse("a", &body, &body, at(1), true, Path::new("/h")).unwrap();
        assert_eq!((chat.title.as_str(), chat.personal), ("Meu nome", true));
    }

    #[test]
    fn tool_results_and_command_wrappers_are_not_prompts() {
        let body = [
            r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"x"}]}}"#,
            r#"{"type":"user","message":{"content":"<command-name>/clear</command-name>"}}"#,
            r#"{"type":"user","isMeta":true,"message":{"content":"meta"}}"#,
        ]
        .join("\n");
        assert!(parse("a", &body, &body, at(1), false, Path::new("/h")).is_none());
        let typed = format!(
            "{body}\n{}",
            r#"{"type":"user","message":{"content":[{"type":"text","text":"oi"}]}}"#
        );
        let chat = parse("a", &typed, &typed, at(1), false, Path::new("/h")).unwrap();
        assert_eq!(
            (chat.title.as_str(), chat.cwd.as_path()),
            ("oi", Path::new("/h"))
        );
    }

    #[test]
    fn both_accounts_are_listed_newest_first_and_capped() {
        let home = temp("lista");
        write(&home.join(".claude"), "-p", "old", PROMPT);
        std::thread::sleep(Duration::from_millis(20));
        write(&home.join(".claude-personal"), "-p", "new", PROMPT);
        write(&home.join(".claude"), "-p", "empty", "{}\n");
        let mut chats = Chats::default();
        chats.reload(&home, Agent::Claude, 10);
        let ids: Vec<_> = chats
            .list
            .iter()
            .map(|c| (c.id.as_str(), c.personal))
            .collect();
        assert_eq!(ids, [("new", true), ("old", false)]);
        chats.reload(&home, Agent::Claude, 1);
        assert_eq!(chats.list.len(), 1);
    }

    #[test]
    fn age_is_short() {
        let now = at(100_000);
        assert_eq!(age(at(99_990), now), "agora");
        assert_eq!(age(at(100_000 - 300), now), "5min");
        assert_eq!(age(at(100_000 - 7_300), now), "2h");
        assert_eq!(age(at(100_000), at(300_000)), "2d");
    }

    fn put(path: &Path, body: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    #[test]
    fn codex_takes_the_folder_from_the_session_and_the_title_from_the_history() {
        let home = temp("codex");
        put(
            &home.join(".codex/sessions/2026/12/01/rollout-x-abc.jsonl"),
            "{\"type\":\"session_meta\",\"payload\":{\"id\":\"abc\",\"cwd\":\"/w/app\"}}\n",
        );
        put(
            &home.join(".codex/history.jsonl"),
            "{\"session_id\":\"abc\",\"ts\":1,\"text\":\"faz  o   deploy\"}\n{\"session_id\":\"abc\",\"ts\":2,\"text\":\"depois\"}\n",
        );
        let mut chats = Chats::default();
        chats.reload(&home, Agent::Codex, 5);
        let c = &chats.list[0];
        assert_eq!((c.id.as_str(), c.title.as_str()), ("abc", "faz o deploy"));
        assert_eq!(
            (c.agent, c.cwd.as_path()),
            (Agent::Codex, Path::new("/w/app"))
        );
    }

    #[test]
    fn junie_copilot_and_agy_are_read_from_their_own_files() {
        let home = temp("outros");
        put(
            &home.join(".junie/sessions/session-1/transcript.md"),
            "# Session transcript\n\n## User\n\n corrige o  deploy\n\n## Thinking\nx\n",
        );
        put(
            &home.join(".junie/history.jsonl"),
            "{\"text\":\"corrige o deploy\",\"projectPath\":\"/w/caliope\"}\n",
        );
        put(
            &home.join(".copilot/session-state/cp1/workspace.yaml"),
            "id: cp1\ncwd: /w/cp\nname: meu chat\n",
        );
        put(
            &home.join(".gemini/antigravity-cli/history.jsonl"),
            "{\"display\":\"/model\",\"timestamp\":5,\"workspace\":\"/w/ag\",\"conversationId\":\"c1\"}\n{\"display\":\"oi agy\",\"timestamp\":9,\"workspace\":\"/w/ag\",\"conversationId\":\"c1\"}\n",
        );
        let mut chats = Chats::default();
        let mut get = |agent| {
            chats.reload(&home, agent, 5);
            chats.list[0].clone()
        };
        let j = get(Agent::Junie);
        assert_eq!(
            (j.id.as_str(), j.title.as_str()),
            ("session-1", "corrige o deploy")
        );
        assert_eq!(j.cwd, Path::new("/w/caliope"));
        let c = get(Agent::Copilot);
        assert_eq!(
            (c.id.as_str(), c.title.as_str(), c.cwd.as_path()),
            ("cp1", "meu chat", Path::new("/w/cp"))
        );
        let a = get(Agent::Agy);
        assert_eq!(
            (a.id.as_str(), a.title.as_str(), a.cwd.as_path()),
            ("c1", "oi agy", Path::new("/w/ag"))
        );
    }

    #[test]
    fn cursor_reads_meta_and_the_first_prompt() {
        let home = temp("cursor");
        let chat = home.join(".cursor/chats/hash/abc");
        put(
            &chat.join("meta.json"),
            "{\"hasConversation\":true,\"cwd\":\"/w/app\"}",
        );
        put(
            &chat.join("prompt_history.json"),
            "[\"faz  isso\",\"e aquilo\"]",
        );
        let empty = home.join(".cursor/chats/hash/vazio");
        put(&empty.join("meta.json"), "{\"hasConversation\":false}");
        let mut chats = Chats::default();
        chats.reload(&home, Agent::Cursor, 5);
        assert_eq!(chats.list.len(), 1);
        let c = &chats.list[0];
        assert_eq!(
            (c.id.as_str(), c.title.as_str(), c.cwd.as_path()),
            ("abc", "faz isso", Path::new("/w/app"))
        );
    }

    #[test]
    fn the_agents_cycle_both_ways() {
        assert_eq!(Agent::Cursor.next(), Agent::Claude);
        assert_eq!(Agent::Claude.prev(), Agent::Cursor);
        assert_eq!(Agent::Copilot.next(), Agent::Cursor);
    }
}
