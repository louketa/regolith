//! GitHub panel: per repo, stars, open PRs/issues, the PRs waiting for my review and my own PRs,
//! through the REST API. The token (from `gh auth token`) only travels in the Authorization header.

use super::{get_reply, header, http_error};
use bot_worker::http::Fetch;
use serde_json::Value;

const API: &str = "https://api.github.com";
/// One page of `pulls`; a repo with more open PRs shows `100+`.
const PER_PAGE: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoBody {
    pub stars: u64,
    pub open_prs: u64,
    /// More PRs are open than one page holds.
    pub prs_capped: bool,
    pub open_issues: u64,
    pub review_requests: Vec<PullRequest>,
    pub my_prs: Vec<PullRequest>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoReport {
    /// `owner/name`
    pub name: String,
    /// `https://github.com/owner/name` (the UI appends `/pulls` or `/issues`).
    pub url: String,
    pub body: Result<RepoBody, String>,
}

struct Pull {
    pr: PullRequest,
    reviewers: Vec<String>,
}

pub fn parse_repo(json: &str) -> anyhow::Result<(u64, u64)> {
    let v: Value =
        serde_json::from_str(json).map_err(|_| anyhow::anyhow!("resposta do GitHub inválida"))?;
    let num = |k: &str| v.get(k).and_then(Value::as_u64);
    // `open_issues_count` includes the open PRs
    Ok((
        num("stargazers_count").ok_or_else(|| anyhow::anyhow!("resposta do GitHub sem dados"))?,
        num("open_issues_count").unwrap_or(0),
    ))
}

fn parse_pulls(json: &str) -> anyhow::Result<Vec<Pull>> {
    let v: Value =
        serde_json::from_str(json).map_err(|_| anyhow::anyhow!("resposta do GitHub inválida"))?;
    let list = v
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("resposta do GitHub inválida"))?;
    let text = |p: &Value, k: &str| {
        p.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    Ok(list
        .iter()
        .filter_map(|p| {
            let reviewers = p
                .get("requested_reviewers")
                .and_then(Value::as_array)
                .map(|r| {
                    r.iter()
                        .filter_map(|u| u.get("login")?.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            Some(Pull {
                pr: PullRequest {
                    number: p.get("number")?.as_u64()?,
                    title: text(p, "title"),
                    author: p
                        .pointer("/user/login")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    url: text(p, "html_url"),
                },
                reviewers,
            })
        })
        .collect())
}

/// Stats plus the two PR lists of one repo (`user` compared without regard to case).
pub fn build_body(repo_json: &str, pulls_json: &str, user: &str) -> anyhow::Result<RepoBody> {
    let (stars, issues_and_prs) = parse_repo(repo_json)?;
    let pulls = parse_pulls(pulls_json)?;
    let open_prs = pulls.len() as u64;
    let same = |a: &str| a.eq_ignore_ascii_case(user);
    Ok(RepoBody {
        stars,
        open_prs,
        prs_capped: pulls.len() >= PER_PAGE,
        open_issues: issues_and_prs.saturating_sub(open_prs),
        review_requests: pulls
            .iter()
            .filter(|p| p.reviewers.iter().any(|r| same(r)))
            .map(|p| p.pr.clone())
            .collect(),
        my_prs: pulls
            .iter()
            .filter(|p| same(&p.pr.author))
            .map(|p| p.pr.clone())
            .collect(),
    })
}

fn headers(token: &str) -> Vec<(String, String)> {
    vec![
        header("Authorization", &format!("Bearer {token}")),
        header("Accept", "application/vnd.github+json"),
        header("User-Agent", "crater"),
        header("X-GitHub-Api-Version", "2022-11-28"),
    ]
}

fn status_error(status: u16) -> String {
    match status {
        401 => "token do gh recusado (rode: gh auth login)".into(),
        403 | 429 => "limite da API do GitHub (ou sem acesso)".into(),
        404 => "repositório não encontrado (ou sem acesso)".into(),
        other => http_error(other),
    }
}

fn get_body(f: &dyn Fetch, url: &str, token: &str) -> Result<String, String> {
    let r = get_reply(f, url, &headers(token), &[token])?;
    if r.status != 200 {
        return Err(status_error(r.status));
    }
    Ok(r.body)
}

fn fetch_repo(f: &dyn Fetch, token: &str, user: &str, repo: &str) -> Result<RepoBody, String> {
    let repo_json = get_body(f, &format!("{API}/repos/{repo}"), token)?;
    let pulls_json = get_body(
        f,
        &format!("{API}/repos/{repo}/pulls?state=open&per_page={PER_PAGE}"),
        token,
    )?;
    build_body(&repo_json, &pulls_json, user).map_err(|e| e.to_string())
}

/// All repos in parallel (one thread each), in the order given; a failing repo does not hide the others.
pub fn fetch_github(f: &dyn Fetch, token: &str, user: &str, repos: &[String]) -> Vec<RepoReport> {
    std::thread::scope(|s| {
        let handles: Vec<_> = repos
            .iter()
            .map(|r| s.spawn(move || fetch_repo(f, token, user, r)))
            .collect();
        repos
            .iter()
            .zip(handles)
            .map(|(name, h)| RepoReport {
                name: name.clone(),
                url: format!("https://github.com/{name}"),
                body: h.join().unwrap_or_else(|_| Err("falha interna".into())),
            })
            .collect()
    })
}

#[cfg(test)]
mod tests;
