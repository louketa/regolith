//! Azure DevOps panel (port of the author's `azdo.py`): open work items assigned to me plus the latest
//! builds, as rows of colored parts with the page to open. The `az` token only travels in the header.

use super::{get_reply, header, http_error, net_error, percent_encode};
use bot_worker::http::Fetch;
use serde_json::{Value, json};
use std::collections::HashMap;

const LIMIT: usize = 100;
const TIMEOUT: u64 = 20;
const DONE: [&str; 4] = ["Done", "Closed", "Removed", "Resolved"];

/// Semantic color names (the UI maps them to theme colors).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AzColor {
    Red,
    Blue,
    Green,
    Fuchsia,
    Gray,
    Aqua,
    Yellow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AzPart {
    pub text: String,
    pub color: Option<AzColor>,
    pub bold: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AzRow {
    pub parts: Vec<AzPart>,
    /// Page the row opens in the browser.
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AzData {
    pub header: String,
    pub rows: Vec<AzRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkItem {
    pub id: u64,
    pub title: String,
    pub state: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Build {
    pub id: u64,
    pub number: String,
    /// `result`, or `status` while it has none yet.
    pub outcome: String,
    pub definition: String,
    pub branch: String,
}

pub fn wiql_query() -> String {
    let states = DONE
        .iter()
        .map(|s| format!("'{s}'"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "SELECT [System.Id] FROM WorkItems WHERE [System.AssignedTo] = @Me AND [System.State] NOT IN ({states}) ORDER BY [System.ChangedDate] DESC"
    )
}

fn parse(json: &str) -> anyhow::Result<Value> {
    serde_json::from_str(json).map_err(|_| anyhow::anyhow!("resposta do Azure DevOps inválida"))
}

pub fn parse_wiql_ids(json: &str) -> anyhow::Result<Vec<u64>> {
    let v = parse(json)?;
    let items = v
        .get("workItems")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("resposta do Azure DevOps sem itens"))?;
    Ok(items
        .iter()
        .filter_map(|w| w.get("id")?.as_u64())
        .take(LIMIT)
        .collect())
}

/// Work items in the order of `ids` (the API does not keep it); ids the API left out are skipped.
pub fn parse_work_items(json: &str, ids: &[u64]) -> anyhow::Result<Vec<WorkItem>> {
    let v = parse(json)?;
    let list = v
        .get("value")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("resposta do Azure DevOps sem itens"))?;
    let mut by_id: HashMap<u64, WorkItem> = HashMap::new();
    for w in list {
        let f = w.get("fields").unwrap_or(&Value::Null);
        let text = |k: &str| {
            f.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        if let Some(id) = f.get("System.Id").and_then(Value::as_u64) {
            by_id.insert(
                id,
                WorkItem {
                    id,
                    title: text("System.Title"),
                    state: text("System.State"),
                    kind: text("System.WorkItemType"),
                },
            );
        }
    }
    Ok(ids.iter().filter_map(|id| by_id.remove(id)).collect())
}

pub fn parse_builds(json: &str) -> anyhow::Result<Vec<Build>> {
    let v = parse(json)?;
    let list = v
        .get("value")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("resposta do Azure DevOps sem builds"))?;
    Ok(list
        .iter()
        .filter_map(|b| {
            let text = |k: &str| {
                b.get(k)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            let outcome = Some(text("result"))
                .filter(|r| !r.is_empty())
                .unwrap_or_else(|| text("status"));
            Some(Build {
                id: b.get("id")?.as_u64()?,
                number: text("buildNumber"),
                outcome,
                definition: b
                    .pointer("/definition/name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                branch: text("sourceBranch").replace("refs/heads/", ""),
            })
        })
        .collect())
}

fn type_color(kind: &str) -> Option<AzColor> {
    match kind {
        "Bug" => Some(AzColor::Red),
        "PBI" => Some(AzColor::Blue),
        "Task" => Some(AzColor::Green),
        "Feature" => Some(AzColor::Fuchsia),
        _ => None,
    }
}

/// Color and bold flag of a work item state.
fn state_style(state: &str) -> (Option<AzColor>, bool) {
    match state {
        "New" => (Some(AzColor::Gray), false),
        "To Do" => (Some(AzColor::Aqua), false),
        "In Progress" => (Some(AzColor::Yellow), false),
        "Code Review" => (Some(AzColor::Fuchsia), false),
        "Need Fixing" => (Some(AzColor::Red), false),
        "Waiting Homologation" => (Some(AzColor::Green), false),
        "Blocked" => (Some(AzColor::Red), true),
        _ => (None, false),
    }
}

fn build_color(outcome: &str) -> Option<AzColor> {
    match outcome {
        "succeeded" => Some(AzColor::Green),
        "failed" => Some(AzColor::Red),
        "canceled" => Some(AzColor::Gray),
        "partiallySucceeded" => Some(AzColor::Yellow),
        _ => None,
    }
}

fn part(text: String, color: Option<AzColor>, bold: bool) -> AzPart {
    AzPart { text, color, bold }
}

/// Header plus one row per work item, then one per recent build (same layout as `azdo.py`).
pub fn build_data(org: &str, project: &str, items: &[WorkItem], builds: &[Build]) -> AzData {
    let base = format!(
        "https://dev.azure.com/{}/{}",
        percent_encode(org),
        percent_encode(project)
    );
    let mut rows = Vec::new();
    for w in items {
        let kind = if w.kind == "Product Backlog Item" {
            "PBI"
        } else {
            w.kind.as_str()
        };
        let (state_color, bold) = state_style(&w.state);
        rows.push(AzRow {
            parts: vec![
                part(format!("#{:<5} ", w.id), type_color(kind), false),
                part(format!("{kind:<8} "), type_color(kind), false),
                part(format!("{:<21} ", w.state), state_color, bold),
                part(w.title.clone(), None, false),
            ],
            url: format!("{base}/_workitems/edit/{}", w.id),
        });
    }
    for b in builds {
        rows.push(AzRow {
            parts: vec![
                part("build ".into(), Some(AzColor::Gray), false),
                part(
                    format!("{}  {}  ", b.number, b.outcome),
                    build_color(&b.outcome),
                    false,
                ),
                part(format!("{}  {}", b.definition, b.branch), None, false),
            ],
            url: format!("{base}/_build/results?buildId={}", b.id),
        });
    }
    let more = if items.len() >= LIMIT { "+" } else { "" };
    AzData {
        header: format!("{org} / {project} · {}{more} itens abertos", items.len()),
        rows,
    }
}

fn headers(token: &str) -> Vec<(String, String)> {
    vec![
        header("Authorization", &format!("Bearer {token}")),
        header("Accept", "application/json"),
    ]
}

fn status_error(status: u16) -> String {
    match status {
        // an expired login makes Azure DevOps answer 203 with a sign-in page
        401 | 403 | 203 => "sessão do az expirada (rode: az login)".into(),
        404 => "organização ou projeto não encontrado".into(),
        other => http_error(other),
    }
}

fn body_of(r: bot_worker::http::Reply) -> Result<String, String> {
    if r.status != 200 {
        return Err(status_error(r.status));
    }
    Ok(r.body)
}

fn work_items(f: &dyn Fetch, token: &str, base: &str, wiql: &str) -> Result<Vec<WorkItem>, String> {
    let body = json!({ "query": wiql }).to_string();
    let r = f
        .post(
            &format!("{base}/wit/wiql?api-version=7.0"),
            &headers(token),
            &body,
            TIMEOUT,
        )
        .map_err(|e| net_error(&e, &[token]))?;
    let ids = parse_wiql_ids(&body_of(r)?).map_err(|e| e.to_string())?;
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let list = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
    let url = format!(
        "{base}/wit/workitems?ids={list}&fields=System.Id,System.Title,System.State,System.WorkItemType&api-version=7.0"
    );
    parse_work_items(
        &body_of(get_reply(f, &url, &headers(token), &[token])?)?,
        &ids,
    )
    .map_err(|e| e.to_string())
}

fn builds(f: &dyn Fetch, token: &str, base: &str) -> Result<Vec<Build>, String> {
    let url = format!("{base}/build/builds?$top=5&queryOrder=queueTimeDescending&api-version=7.0");
    parse_builds(&body_of(get_reply(f, &url, &headers(token), &[token])?)?)
        .map_err(|e| e.to_string())
}

/// One work item by its number.
pub fn by_id_query(id: u64) -> String {
    format!("SELECT [System.Id] FROM WorkItems WHERE [System.Id] = {id}")
}

/// A WIQL string literal: the text sits between single quotes, so a quote inside it is doubled.
fn wiql_literal(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .replace('\'', "''")
}

/// Work items of the project whose title contains `text`, most recently changed first, any state.
pub fn title_query(text: &str) -> String {
    format!(
        "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project AND [System.Title] CONTAINS '{}' ORDER BY [System.ChangedDate] DESC",
        wiql_literal(text.trim())
    )
}

/// Work items I touched on or after `date` (`YYYY-MM-DD`), newest first, any state.
pub fn changed_since_query(date: &str) -> String {
    format!(
        "SELECT [System.Id] FROM WorkItems WHERE [System.ChangedBy] = @Me AND [System.ChangedDate] >= '{date}' ORDER BY [System.ChangedDate] DESC"
    )
}

/// Work items answering `wiql`, for callers that are not the panel (the DAILY tab).
pub fn fetch_items(
    f: &dyn Fetch,
    token: &str,
    org: &str,
    project: &str,
    wiql: &str,
) -> Result<Vec<WorkItem>, String> {
    let base = format!(
        "https://dev.azure.com/{}/{}/_apis",
        percent_encode(org),
        percent_encode(project)
    );
    work_items(f, token, &base, wiql)
}

/// Work items and builds are fetched in parallel; either failing fails the panel (like the script).
pub fn fetch_azdo(f: &dyn Fetch, token: &str, org: &str, project: &str) -> Result<AzData, String> {
    let base = format!(
        "https://dev.azure.com/{}/{}/_apis",
        percent_encode(org),
        percent_encode(project)
    );
    let (items, recent) = std::thread::scope(|s| {
        let b = s.spawn(|| builds(f, token, &base));
        let items = work_items(f, token, &base, &wiql_query());
        (
            items,
            b.join().unwrap_or_else(|_| Err("falha interna".into())),
        )
    });
    Ok(build_data(org, project, &items?, &recent?))
}

#[cfg(test)]
mod tests;
