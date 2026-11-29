//! Todoist panel (API v1): open tasks matching a filter, plus closing, adding and editing a task. The token comes
//! from a 0600 file and only travels in the Authorization header.

use super::{header, http_error, net_error, percent_encode};
use bot_worker::http::Fetch;
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const API: &str = "https://api.todoist.com/api/v1";
const LIMIT: usize = 200;
const TIMEOUT: u64 = 20;
/// Tasks created from the hub land in today's filter instead of vanishing into the inbox.
const ADD_DUE: &str = "today";
/// Todoist rejects longer task names.
pub const MAX_CONTENT: usize = 500;
/// Generous cap for a description typed in the hub (keeps the request sane).
pub const MAX_DESCRIPTION: usize = 16_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub content: String,
    /// `YYYY-MM-DD`; the time of day, if any, is dropped.
    pub due: Option<String>,
    /// 1 (normal) to 4 (urgent), as the API sends it.
    pub priority: u8,
    /// Empty when the task has none.
    pub description: String,
    pub labels: Vec<String>,
    /// The human text of the due date (`every monday`, `tomorrow 9am`), as Todoist keeps it.
    pub due_string: Option<String>,
}

/// The one field an edit changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Content,
    Description,
    DueString,
}

impl Task {
    pub fn url(&self) -> String {
        format!("https://app.todoist.com/app/task/{}", self.id)
    }
}

/// Reads the token file. It must not be readable by others: a lax mode is an error, not a warning.
pub fn read_token(path: &Path) -> Result<String, String> {
    let shown = path.display();
    let meta = std::fs::metadata(path).map_err(|_| {
        format!(
            "crie {shown} com o token do Todoist (todoist.com/app/settings/integrations/developer) e rode chmod 600"
        )
    })?;
    if meta.permissions().mode() & 0o077 != 0 {
        return Err(format!("{shown} está legível por outros (rode: chmod 600)"));
    }
    let text = std::fs::read_to_string(path).map_err(|_| format!("não consegui ler {shown}"))?;
    let token = text.trim();
    if token.is_empty() {
        return Err(format!("{shown} está vazio"));
    }
    Ok(token.to_string())
}

pub fn filter_url(filter: &str) -> String {
    format!(
        "{API}/tasks/filter?query={}&limit={LIMIT}",
        percent_encode(filter)
    )
}

fn invalid() -> String {
    "resposta do Todoist inválida".into()
}

fn status_error(status: u16) -> String {
    match status {
        401 | 403 => "token do Todoist inválido ou revogado".into(),
        400 => "filtro do Todoist inválido".into(),
        429 => "limite da API do Todoist, tente de novo já já".into(),
        s => http_error(s),
    }
}

fn task_from(v: &Value) -> Option<Task> {
    let due = v
        .pointer("/due/date")
        .and_then(Value::as_str)
        .map(|d| d.chars().take(10).collect());
    let due_string = v
        .pointer("/due/string")
        .and_then(Value::as_str)
        .map(String::from);
    let labels = v
        .get("labels")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    Some(Task {
        id: v.get("id")?.as_str()?.to_string(),
        content: v.get("content")?.as_str()?.to_string(),
        due,
        priority: v
            .get("priority")
            .and_then(Value::as_u64)
            .map_or(1, |p| p.clamp(1, 4) as u8),
        description: v
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        labels,
        due_string,
    })
}

/// Tasks of a `results` page: dated ones first (oldest due first), urgent before normal inside a day.
pub fn parse_tasks(json: &str) -> Result<Vec<Task>, String> {
    let v: Value = serde_json::from_str(json).map_err(|_| invalid())?;
    let results = v
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(invalid)?;
    let mut tasks: Vec<Task> = results.iter().filter_map(task_from).collect();
    tasks.sort_by_key(|t| (t.due.is_none(), t.due.clone(), Reverse(t.priority)));
    Ok(tasks)
}

fn auth(token: &str) -> (String, String) {
    header("Authorization", &format!("Bearer {token}"))
}

pub fn fetch_tasks(f: &dyn Fetch, token: &str, filter: &str) -> Result<Vec<Task>, String> {
    let reply = f
        .get(&filter_url(filter), &[auth(token)], TIMEOUT)
        .map_err(|e| net_error(&e, &[token]))?;
    if reply.status != 200 {
        return Err(status_error(reply.status));
    }
    parse_tasks(&reply.body)
}

fn post_ok(f: &dyn Fetch, token: &str, url: &str, body: &Value) -> Result<(), String> {
    let reply = f
        .post(url, &[auth(token)], &body.to_string(), TIMEOUT)
        .map_err(|e| net_error(&e, &[token]))?;
    if (200..300).contains(&reply.status) {
        Ok(())
    } else {
        Err(status_error(reply.status))
    }
}

pub fn close_task(f: &dyn Fetch, token: &str, id: &str) -> Result<(), String> {
    let url = format!("{API}/tasks/{}/close", percent_encode(id));
    post_ok(f, token, &url, &json!({}))
}

pub fn add_task(f: &dyn Fetch, token: &str, content: &str) -> Result<(), String> {
    let content = content.trim();
    if content.is_empty() {
        return Err("texto da tarefa vazio".into());
    }
    if content.chars().count() > MAX_CONTENT {
        return Err(format!(
            "tarefa longa demais (máx. {MAX_CONTENT} caracteres)"
        ));
    }
    let body = json!({ "content": content, "due_string": ADD_DUE });
    post_ok(f, token, &format!("{API}/tasks"), &body)
}

/// Changes one field of a task. Checked before any network call.
pub fn update_task(
    f: &dyn Fetch,
    token: &str,
    id: &str,
    field: Field,
    value: &str,
) -> Result<(), String> {
    let body = match field {
        Field::Content => {
            let content = value.trim();
            if content.is_empty() {
                return Err("texto da tarefa vazio".into());
            }
            if content.chars().count() > MAX_CONTENT {
                return Err(format!(
                    "tarefa longa demais (máx. {MAX_CONTENT} caracteres)"
                ));
            }
            json!({ "content": content })
        }
        Field::Description => {
            if value.chars().count() > MAX_DESCRIPTION {
                return Err(format!(
                    "descrição longa demais (máx. {MAX_DESCRIPTION} caracteres)"
                ));
            }
            json!({ "description": value })
        }
        Field::DueString => {
            let due = value.trim();
            if due.chars().count() > MAX_CONTENT {
                return Err("data longa demais".into());
            }
            // an empty due_string clears the date ("no date"): documented Todoist behavior, not checked in the SDK
            json!({ "due_string": if due.is_empty() { "no date" } else { due } })
        }
    };
    let url = format!("{API}/tasks/{}", percent_encode(id));
    post_ok(f, token, &url, &body).map_err(|e| {
        if e == status_error(400) {
            "o Todoist recusou o valor (data inválida?)".into()
        } else {
            e
        }
    })
}

#[cfg(test)]
mod tests;
