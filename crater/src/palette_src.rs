//! Remote side of the palette: the `AB#` search (Azure DevOps work items) and the `@` search (GitHub pull requests).
//! It asks where to look from the WTF dashboard itself (the Azure DevOps panel and the GitHub panels), and goes
//! through the same code the panels use (`home_src::azdo`, `home_src::github`), so there is no second config.
//! Tokens stay in memory only, and no error text carries one.

use crate::home_cfg::{Config, Kind};
use crate::home_src::azdo::{self, WorkItem};
use crate::home_src::{self, github, percent_encode};
use crate::palette::{Entry, Query};
use bot_worker::http::Fetch;
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a token is reused: `az` takes seconds to hand one out, and every search needs it.
const AZ_TTL: Duration = Duration::from_secs(20 * 60);
const GH_TTL: Duration = Duration::from_secs(30 * 60);

/// Where to look, as the WTF dashboard configures it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sources {
    /// `(org, project)` of the first Azure DevOps panel.
    pub boards: Option<(String, String)>,
    /// `(user, repos)` of every GitHub panel.
    pub github: Vec<(String, Vec<String>)>,
}

impl Sources {
    pub fn from_config(cfg: &Config) -> Sources {
        let mut sources = Sources::default();
        for panel in cfg.pages.iter().flat_map(|p| &p.panels) {
            match &panel.kind {
                Kind::AzDo { org, project } if sources.boards.is_none() => {
                    sources.boards = Some((org.clone(), project.clone()))
                }
                Kind::Github { user, repos } => sources.github.push((user.clone(), repos.clone())),
                _ => {}
            }
        }
        sources
    }
}

/// The two tokens the searches need. No `Debug` on purpose.
#[derive(Default)]
pub struct Tokens {
    az: Mutex<Option<(String, Instant)>>,
    gh: Mutex<Option<(String, Instant)>>,
}

/// The token in `slot` while it is fresh, else the one `load` returns (kept for next time). The lock is held while
/// loading, so two searches at once ask `az` once.
fn cached(
    slot: &Mutex<Option<(String, Instant)>>,
    ttl: Duration,
    load: impl FnOnce() -> Result<String, String>,
) -> Result<String, String> {
    let mut held = slot.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((token, at)) = held.as_ref()
        && at.elapsed() < ttl
    {
        return Ok(token.clone());
    }
    let token = load()?;
    *held = Some((token.clone(), Instant::now()));
    Ok(token)
}

impl Tokens {
    fn az(&self) -> Result<String, String> {
        cached(&self.az, AZ_TTL, home_src::az_token)
    }

    fn gh(&self) -> Result<String, String> {
        cached(&self.gh, GH_TTL, home_src::gh_token)
    }

    /// A refused token must not be served again: the next search asks for a new one.
    fn forget(&self, slot: &Mutex<Option<(String, Instant)>>) {
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

pub fn work_item_url(org: &str, project: &str, id: u64) -> String {
    format!(
        "https://dev.azure.com/{}/{}/_workitems/edit/{id}",
        percent_encode(org),
        percent_encode(project)
    )
}

fn work_item_entry(org: &str, project: &str, w: &WorkItem) -> Entry {
    Entry::remote(
        format!("#{} {}", w.id, w.title),
        w.state.clone(),
        format!("{} {}", w.kind, w.id),
        work_item_url(org, project, w.id),
        format!("AB#{}", w.id),
    )
}

/// The answer to `query`, as palette entries. Blocking: it runs on a worker thread.
pub fn run(
    query: &Query,
    src: &Sources,
    tokens: &Tokens,
    f: &dyn Fetch,
) -> Result<Vec<Entry>, String> {
    match query {
        Query::Prs => pulls(src, tokens, f),
        _ => boards(query, src, tokens, f),
    }
}

fn boards(
    query: &Query,
    src: &Sources,
    tokens: &Tokens,
    f: &dyn Fetch,
) -> Result<Vec<Entry>, String> {
    let (org, project) = src
        .boards
        .as_ref()
        .ok_or("sem painel de Azure DevOps na WTF (defina org e project no wtf.toml)")?;
    let wiql = match query {
        Query::Mine => azdo::wiql_query(),
        Query::Id(id) => azdo::by_id_query(*id),
        Query::Text(text) => azdo::title_query(text),
        Query::Prs => return Err("busca inválida".into()),
    };
    let token = tokens.az()?;
    let items = azdo::fetch_items(f, &token, org, project, &wiql)
        .inspect_err(|_| tokens.forget(&tokens.az))?;
    Ok(items
        .iter()
        .map(|w| work_item_entry(org, project, w))
        .collect())
}

/// Open PRs waiting for my review, then my own, over every repo of every GitHub panel. A repo that fails is skipped
/// while the others answer; only when none does the search fails (with the first reason).
fn pulls(src: &Sources, tokens: &Tokens, f: &dyn Fetch) -> Result<Vec<Entry>, String> {
    if src.github.is_empty() {
        return Err("sem painel de GitHub na WTF (defina user e repos no wtf.toml)".into());
    }
    let token = tokens.gh()?;
    let (mut review, mut mine) = (Vec::new(), Vec::new());
    let (mut seen, mut answered, mut first_error) = (HashSet::new(), 0, None);
    for (user, repos) in &src.github {
        for report in github::fetch_github(f, &token, user, repos) {
            let body = match &report.body {
                Ok(body) => body,
                Err(e) => {
                    first_error.get_or_insert_with(|| e.clone());
                    continue;
                }
            };
            answered += 1;
            let short = report
                .name
                .rsplit('/')
                .next()
                .unwrap_or(&report.name)
                .to_string();
            for (list, group, prs) in [
                (&mut review, "revisar", &body.review_requests),
                (&mut mine, "meu", &body.my_prs),
            ] {
                for pr in prs.iter().filter(|pr| seen.insert(pr.url.clone())) {
                    list.push(Entry::remote(
                        format!("{short}#{} {}", pr.number, pr.title),
                        group.to_string(),
                        format!("{} {}", report.name, pr.author),
                        pr.url.clone(),
                        pr.url.clone(),
                    ));
                }
            }
        }
    }
    if answered == 0 {
        tokens.forget(&tokens.gh);
        return Err(
            first_error.unwrap_or_else(|| "nenhum repositório nos painéis de GitHub".into())
        );
    }
    review.append(&mut mine);
    Ok(review)
}

#[cfg(test)]
mod tests;
