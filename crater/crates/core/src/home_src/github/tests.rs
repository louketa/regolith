use super::*;
use crate::home_src::testutil::FakeFetch;

const TOKEN: &str = "ghp_SUPERSECRET123";

const REPO: &str = r#"{"id":1,"name":"crater","full_name":"louketa/crater","stargazers_count":7,"open_issues_count":5,"html_url":"https://github.com/louketa/crater"}"#;
const PULLS: &str = r#"[
 {"number":12,"title":"feat: home","html_url":"https://github.com/louketa/crater/pull/12","user":{"login":"louketa"},"requested_reviewers":[{"login":"ana"}]},
 {"number":11,"title":"fix: bug","html_url":"https://github.com/louketa/crater/pull/11","user":{"login":"ana"},"requested_reviewers":[{"login":"louketa"},{"login":"bob"}]},
 {"number":10,"title":"docs","html_url":"https://github.com/louketa/crater/pull/10","user":{"login":"bob"},"requested_reviewers":[]}
]"#;

fn repo_url(r: &str) -> String {
    format!("https://api.github.com/repos/{r}")
}

fn pulls_url(r: &str) -> String {
    format!("https://api.github.com/repos/{r}/pulls?state=open&per_page=100")
}

#[test]
fn body_has_stats_review_requests_and_my_prs() {
    let b = build_body(REPO, PULLS, "louketa").unwrap();
    assert_eq!(
        (b.stars, b.open_prs, b.open_issues, b.prs_capped),
        (7, 3, 2, false)
    );
    assert_eq!(
        b.my_prs.iter().map(|p| p.number).collect::<Vec<_>>(),
        vec![12]
    );
    assert_eq!(b.review_requests.len(), 1);
    assert_eq!(
        (
            b.review_requests[0].number,
            b.review_requests[0].author.as_str()
        ),
        (11, "ana")
    );
    assert_eq!(
        b.review_requests[0].url,
        "https://github.com/louketa/crater/pull/11"
    );
}

#[test]
fn bad_json_is_a_short_error() {
    assert!(build_body("<html>", PULLS, "x").is_err());
    assert!(build_body(REPO, "{}", "x").is_err());
    assert!(build_body(r#"{"message":"Not Found"}"#, PULLS, "x").is_err());
}

#[test]
fn a_full_page_of_pulls_is_flagged_as_capped() {
    let many = format!(
        "[{}]",
        (1..=100)
            .map(|n| format!(
                r#"{{"number":{n},"title":"t","html_url":"u","user":{{"login":"a"}}}}"#
            ))
            .collect::<Vec<_>>()
            .join(",")
    );
    let b = build_body(REPO, &many, "louketa").unwrap();
    assert!(b.prs_capped && b.open_prs == 100 && b.open_issues == 0);
}

#[test]
fn fetch_runs_per_repo_in_order_with_the_token_only_in_the_header() {
    let f = FakeFetch::default()
        .ok(&repo_url("a/one"), REPO)
        .ok(&pulls_url("a/one"), PULLS)
        .status(&repo_url("a/two"), 404)
        .ok(&repo_url("a/three"), REPO)
        .ok(&pulls_url("a/three"), "[]");
    let repos: Vec<String> = ["a/one", "a/two", "a/three"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let r = fetch_github(&f, TOKEN, "louketa", &repos);
    assert_eq!(
        r.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
        ["a/one", "a/two", "a/three"]
    );
    assert_eq!(r[0].url, "https://github.com/a/one");
    assert_eq!(r[0].body.as_ref().unwrap().open_prs, 3);
    assert_eq!(
        r[1].body,
        Err("repositório não encontrado (ou sem acesso)".to_string())
    );
    assert_eq!(r[2].body.as_ref().unwrap().open_prs, 0);
    for (_, url, headers, _) in f.calls.lock().unwrap().iter() {
        assert!(!url.contains(TOKEN));
        assert!(
            headers
                .iter()
                .any(|(n, v)| n == "Authorization" && v == &format!("Bearer {TOKEN}"))
        );
        assert!(headers.iter().any(|(n, _)| n == "User-Agent"));
    }
}

#[test]
fn status_and_network_errors_are_short_and_never_carry_the_token() {
    let f = FakeFetch::default().status(&repo_url("a/b"), 401);
    assert_eq!(
        fetch_github(&f, TOKEN, "u", &["a/b".to_string()])[0].body,
        Err("token do gh recusado (rode: gh auth login)".to_string())
    );
    let mut leaky = FakeFetch::default();
    leaky.routes.insert(
        repo_url("a/b"),
        Err(format!(
            "curl: (22) The requested URL returned error: Bearer {TOKEN}"
        )),
    );
    let msg = fetch_github(&leaky, TOKEN, "u", &["a/b".to_string()])[0]
        .body
        .clone()
        .unwrap_err();
    assert!(!msg.contains(TOKEN), "{msg}");
    let dead = fetch_github(&FakeFetch::default(), TOKEN, "u", &["a/b".to_string()]);
    assert_eq!(dead[0].body, Err("sem conexão com a internet".to_string()));
    assert!(!format!("{dead:?}").contains(TOKEN));
}
