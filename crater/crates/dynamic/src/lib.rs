//! Dynamic tabs: a TOML manifest describes a command whose output becomes a screen, plus key-bound
//! actions. The selected row reaches actions through environment variables, never by splicing
//! output into the shell command, so odd file or container names cannot inject anything.

use serde::Deserialize;
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const COMMAND_TIMEOUT: Duration = Duration::from_secs(15);
/// Keys the host app already uses; actions must not shadow them.
pub const RESERVED_KEYS: [char; 6] = ['j', 'k', 'r', 'q', '[', ']'];

#[derive(Deserialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// One row per output line, a single cell.
    #[default]
    Lines,
    /// One row per line, cells split on tabs.
    Tsv,
    /// A JSON array of objects, or one object per line.
    Json,
}

#[derive(Deserialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum View {
    #[default]
    List,
    Table,
    /// Raw output, no selection.
    Text,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Action {
    pub key: char,
    pub label: String,
    pub run: String,
    #[serde(default)]
    pub confirm: bool,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Manifest {
    pub name: String,
    pub source: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub cwd: Option<String>,
    /// Seconds between automatic refreshes while the tab is visible; 0 = only on `r`.
    #[serde(default)]
    pub refresh: u64,
    #[serde(default)]
    pub format: Format,
    #[serde(default)]
    pub view: View,
    #[serde(default)]
    pub columns: Vec<String>,
    #[serde(default)]
    pub actions: Vec<Action>,
    /// Command that prints the full output of the selected row (log, details); same variables as the actions.
    #[serde(default)]
    pub output: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub cells: Vec<String>,
    pub raw: String,
}

#[derive(Clone, Debug, Default)]
pub struct Output {
    pub columns: Vec<String>,
    pub rows: Vec<Row>,
    pub text: String,
}

/// A manifest file that could not be used; shown as a tab so the mistake is visible.
pub struct LoadError {
    pub file: String,
    pub message: String,
}

fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => Path::new(&home).join(rest),
        _ => PathBuf::from(path),
    }
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, String> {
        let manifest: Manifest = toml::from_str(text).map_err(|e| e.to_string())?;
        for (i, a) in manifest.actions.iter().enumerate() {
            if RESERVED_KEYS.contains(&a.key) {
                return Err(format!("a tecla '{}' é reservada ({})", a.key, a.label));
            }
            if manifest.actions[..i].iter().any(|b| b.key == a.key) {
                return Err(format!("a tecla '{}' está repetida", a.key));
            }
        }
        Ok(manifest)
    }

    fn dir(&self) -> PathBuf {
        self.cwd
            .as_deref()
            .map(expand_home)
            .unwrap_or_else(|| PathBuf::from("."))
    }

    pub fn fetch(&self) -> Result<Output, String> {
        fetch_with(self, COMMAND_TIMEOUT)
    }

    /// Runs an action for the selected row (if any); `Ok` carries a short status message.
    pub fn run_action(&self, action: &Action, row: Option<&Row>) -> Result<String, String> {
        run_action_with(self, action, row, COMMAND_TIMEOUT)
    }

    /// Everything the `output` command prints for `row` (stdout then stderr), even when it fails.
    pub fn row_output(&self, row: &Row) -> Result<String, String> {
        let cmd = self.output.as_deref().ok_or("esta aba não tem saída")?;
        let env = row_env(&self.columns, row);
        let done = run_sh(cmd, &self.dir(), &env, COMMAND_TIMEOUT)?;
        Ok(format!("{}{}", done.stdout, done.stderr)
            .trim_end()
            .to_string())
    }
}

/// Loads `*.toml` from `dir` in filename order. A missing directory means no tabs.
pub fn load_dir(dir: &Path) -> Vec<Result<Manifest, LoadError>> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let file = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|text| Manifest::parse(&text))
                .map_err(|message| LoadError { file, message })
        })
        .collect()
}

struct Finished {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn run_sh(
    cmd: &str,
    cwd: &Path,
    env: &[(String, String)],
    timeout: Duration,
) -> Result<Finished, String> {
    let mut child = Command::new("bash")
        .args(["-c", cmd])
        .current_dir(cwd)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(|e| format!("não consegui rodar: {e}"))?;
    // Drain both pipes on threads so a chatty command cannot block on a full pipe.
    let drain = |mut pipe: Box<dyn Read + Send>| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).into_owned()
        })
    };
    let out = drain(Box::new(child.stdout.take().expect("piped stdout")));
    let err = drain(Box::new(child.stderr.take().expect("piped stderr")));
    let deadline = Instant::now() + timeout;
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                // SAFETY: signals only the process group created for this command above.
                unsafe { libc::killpg(child.id() as libc::pid_t, libc::SIGKILL) };
                let _ = child.wait();
                return Err(format!("tempo esgotado ({}s)", timeout.as_secs()));
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    Ok(Finished {
        code,
        stdout: out.join().unwrap_or_default(),
        stderr: err.join().unwrap_or_default(),
    })
}

fn first_line(text: &str) -> &str {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
}

fn failure(done: &Finished) -> String {
    let code = done
        .code
        .map(|c| c.to_string())
        .unwrap_or_else(|| "sinal".into());
    let detail = first_line(&done.stderr);
    if detail.is_empty() {
        format!("saiu com código {code}")
    } else {
        format!("código {code}: {detail}")
    }
}

fn fetch_with(m: &Manifest, timeout: Duration) -> Result<Output, String> {
    let done = run_sh(&m.source, &m.dir(), &[], timeout)?;
    if done.code != Some(0) {
        return Err(failure(&done));
    }
    parse_output(&done.stdout, m.format, &m.columns)
}

pub fn parse_output(text: &str, format: Format, columns: &[String]) -> Result<Output, String> {
    let mut out = Output {
        columns: columns.to_vec(),
        text: text.trim_end().to_string(),
        rows: Vec::new(),
    };
    match format {
        Format::Lines => {
            out.rows = text
                .lines()
                .filter(|l| !l.is_empty())
                .map(|l| Row {
                    cells: vec![l.into()],
                    raw: l.into(),
                })
                .collect();
        }
        Format::Tsv => {
            out.rows = text
                .lines()
                .filter(|l| !l.is_empty())
                .map(|l| Row {
                    cells: l.split('\t').map(String::from).collect(),
                    raw: l.into(),
                })
                .collect();
        }
        Format::Json => {
            let objects = json_objects(text)?;
            if out.columns.is_empty() {
                if let Some(first) = objects.first() {
                    out.columns = first.keys().cloned().collect();
                }
            }
            out.rows = objects
                .iter()
                .map(|obj| Row {
                    cells: out
                        .columns
                        .iter()
                        .map(|c| obj.get(c).map(json_cell).unwrap_or_default())
                        .collect(),
                    raw: serde_json::Value::Object(obj.clone()).to_string(),
                })
                .collect();
        }
    }
    Ok(out)
}

fn json_objects(text: &str) -> Result<Vec<serde_json::Map<String, serde_json::Value>>, String> {
    use serde_json::Value;
    let as_objects = |values: Vec<Value>| {
        values
            .into_iter()
            .map(|v| match v {
                Value::Object(o) => Ok(o),
                _ => Err("o JSON precisa ser objetos".to_string()),
            })
            .collect()
    };
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Array(items)) => as_objects(items),
        Ok(obj @ Value::Object(_)) => as_objects(vec![obj]),
        Ok(_) => Err("o JSON precisa ser objetos".into()),
        // `docker compose ps --format json` prints one object per line.
        Err(_) => as_objects(
            text.lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| serde_json::from_str(l).map_err(|e| format!("JSON inválido: {e}")))
                .collect::<Result<_, _>>()?,
        ),
    }
}

fn json_cell(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// `ROW` is the raw row, `COL_n` the cells (1-based), `FIELD_<NAME>` the cells by column name.
fn row_env(columns: &[String], row: &Row) -> Vec<(String, String)> {
    let mut env = vec![("ROW".to_string(), row.raw.clone())];
    for (i, cell) in row.cells.iter().enumerate() {
        env.push((format!("COL_{}", i + 1), cell.clone()));
        if let Some(name) = columns.get(i) {
            let key: String = name
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_uppercase()
                    } else {
                        '_'
                    }
                })
                .collect();
            env.push((format!("FIELD_{key}"), cell.clone()));
        }
    }
    env
}

fn run_action_with(
    m: &Manifest,
    action: &Action,
    row: Option<&Row>,
    timeout: Duration,
) -> Result<String, String> {
    let env = row.map(|r| row_env(&m.columns, r)).unwrap_or_default();
    let done = run_sh(&action.run, &m.dir(), &env, timeout)?;
    if done.code != Some(0) {
        return Err(format!("{}: {}", action.label, failure(&done)));
    }
    let detail = first_line(&done.stdout);
    Ok(if detail.is_empty() {
        format!("{}: ok", action.label)
    } else {
        format!("{}: {detail}", action.label)
    })
}

#[cfg(test)]
mod tests;
