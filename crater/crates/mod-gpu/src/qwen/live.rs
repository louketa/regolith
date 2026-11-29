//! Atividade ao vivo do agente opencode: lê a sessão mais recente do projeto direto do
//! `opencode.db` (SQLite do perfil Windows) via `sqlite3 -readonly` — texto do agente, etapas e
//! ferramentas (com o arquivo alvo). Só leitura; sem dependência nova.

use serde_json::Value;
use std::process::{Command, Stdio};
use std::sync::Mutex;

/// Sem peça nova por mais que isso, o agente é dado como parado (travou ou terminou).
pub const STUCK_AFTER_MS: i64 = 60_000;

#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub tool: String,
    /// Arquivo, comando ou padrão que a ferramenta recebeu.
    pub target: String,
    /// `pending` | `running` | `completed` | `error`.
    pub status: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Live {
    pub steps: usize,
    pub tools: Vec<ToolCall>,
    /// Última fala do agente (não a do prompt).
    pub last_text: String,
    pub started_ms: i64,
    pub last_part_ms: i64,
}

impl Live {
    pub fn elapsed_s(&self, now_ms: i64) -> u64 {
        ((now_ms - self.started_ms).max(0) / 1000) as u64
    }
    pub fn quiet_for_ms(&self, now_ms: i64) -> i64 {
        (now_ms - self.last_part_ms).max(0)
    }
}

fn db_path() -> Option<std::path::PathBuf> {
    std::fs::read_dir("/mnt/c/Users")
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path().join(".local/share/opencode/opencode.db"))
        .find(|p| p.exists())
}

/// Última leitura boa por projeto: o `sqlite3` do WSL falha (`disk I/O error`) de vez em quando
/// enquanto o opencode escreve no banco — o painel mantém o que tinha em vez de piscar vazio.
static LAST: Mutex<Option<(String, Live)>> = Mutex::new(None);

/// Sessão mais recente de `~/repo/<project>`. `project` vem do rótulo do escopo (nome de pasta):
/// só `[A-Za-z0-9._-]` entra na consulta.
pub fn read_live(project: &str) -> Option<Live> {
    if project.is_empty()
        || !project
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    {
        return None;
    }
    for attempt in 0..3 {
        if let Some(live) = query(project) {
            *LAST.lock().ok()? = Some((project.to_string(), live.clone()));
            return Some(live);
        }
        if attempt < 2 {
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
    }
    LAST.lock()
        .ok()?
        .as_ref()
        .filter(|(p, _)| p == project)
        .map(|(_, l)| l.clone())
}

fn query(project: &str) -> Option<Live> {
    if project.is_empty()
        || !project
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    {
        return None;
    }
    let db = db_path()?;
    let sql = format!(
        "SELECT p.time_created AS t, json_extract(p.data,'$.type') AS type, \
         json_extract(p.data,'$.tool') AS tool, json_extract(p.data,'$.state.status') AS status, \
         coalesce(json_extract(p.data,'$.state.input.filePath'), json_extract(p.data,'$.state.input.command'), \
         json_extract(p.data,'$.state.input.pattern'), '') AS target, \
         CASE WHEN json_extract(p.data,'$.type')='text' THEN json_extract(p.data,'$.text') END AS text, \
         json_extract(m.data,'$.role') AS role \
         FROM part p JOIN message m ON m.id = p.message_id \
         WHERE p.session_id = (SELECT id FROM session WHERE directory LIKE '%/repo/{project}' \
         ORDER BY time_created DESC LIMIT 1) ORDER BY p.time_created, p.id"
    );
    // `timeout`: uma leitura travada no banco (opencode escrevendo) não pode parar o polling do painel.
    let out = Command::new("timeout")
        .args(["3", "sqlite3", "-readonly", "-json"])
        .arg(&db)
        .arg(sql)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    parse_rows(&String::from_utf8_lossy(&out.stdout))
}

/// `None` se a consulta não devolveu nada (sem sessão do projeto).
pub fn parse_rows(json: &str) -> Option<Live> {
    let rows: Vec<Value> = serde_json::from_str(json.trim()).ok()?;
    let first = rows.first()?;
    let mut live = Live {
        steps: 0,
        tools: Vec::new(),
        last_text: String::new(),
        started_ms: first["t"].as_i64().unwrap_or(0),
        last_part_ms: 0,
    };
    for r in &rows {
        live.last_part_ms = r["t"].as_i64().unwrap_or(live.last_part_ms);
        match r["type"].as_str() {
            Some("step-start") => live.steps += 1,
            Some("tool") => live.tools.push(ToolCall {
                tool: r["tool"].as_str().unwrap_or("?").to_string(),
                target: r["target"].as_str().unwrap_or("").to_string(),
                status: r["status"].as_str().unwrap_or("pending").to_string(),
            }),
            Some("text") if r["role"].as_str() == Some("assistant") => {
                live.last_text = r["text"].as_str().unwrap_or("").trim().to_string();
            }
            _ => {}
        }
    }
    Some(live)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROWS: &str = r#"[
      {"t":1000,"type":"text","role":"user","text":"Tarefa: x"},
      {"t":1100,"type":"step-start","role":"assistant"},
      {"t":1200,"type":"text","role":"assistant","text":"Vou editar o arquivo."},
      {"t":1300,"type":"tool","role":"assistant","tool":"edit","status":"completed","target":"src/a.vue"},
      {"t":1400,"type":"tool","role":"assistant","tool":"read","status":"running","target":"src/b.vue"}
    ]"#;

    #[test]
    fn summarizes_steps_tools_and_agent_text_ignoring_the_prompt() {
        let live = parse_rows(ROWS).unwrap();
        assert_eq!(live.steps, 1);
        assert_eq!(live.last_text, "Vou editar o arquivo.");
        assert_eq!(live.tools.len(), 2);
        assert_eq!(
            live.tools[0],
            ToolCall {
                tool: "edit".into(),
                target: "src/a.vue".into(),
                status: "completed".into()
            }
        );
        assert_eq!(live.tools[1].status, "running");
        assert_eq!(live.elapsed_s(4000), 3);
        assert_eq!(live.quiet_for_ms(1400 + 5000), 5000);
    }

    #[test]
    fn empty_or_broken_output_is_none() {
        assert_eq!(parse_rows(""), None);
        assert_eq!(parse_rows("[]"), None);
        assert_eq!(parse_rows("não é json"), None);
    }

    #[test]
    fn rejects_unsafe_project_names() {
        assert_eq!(read_live("x'; drop table part;--"), None);
        assert_eq!(read_live(""), None);
    }
}
