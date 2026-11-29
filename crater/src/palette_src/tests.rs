use super::*;
use crate::home_src::testutil::FakeFetch;

const BASE: &str = "https://dev.azure.com/o/p/_apis";
const WIQL: &str = r#"{"workItems":[{"id":20,"url":"u"},{"id":10,"url":"u"}]}"#;
const ITEMS: &str = r#"{"count":2,"value":[
 {"id":10,"fields":{"System.Id":10,"System.WorkItemType":"Bug","System.State":"Active","System.Title":"Quebra no login"}},
 {"id":20,"fields":{"System.Id":20,"System.WorkItemType":"Task","System.State":"New","System.Title":"Subir ambiente"}}]}"#;
const REPO: &str = r#"{"stargazers_count":7,"open_issues_count":5}"#;
const PULLS: &str = r#"[
 {"number":12,"title":"feat: home","html_url":"https://github.com/louketa/crater/pull/12","user":{"login":"louketa"},"requested_reviewers":[{"login":"ana"}]},
 {"number":11,"title":"fix: bug","html_url":"https://github.com/louketa/crater/pull/11","user":{"login":"ana"},"requested_reviewers":[{"login":"louketa"},{"login":"bob"}]},
 {"number":10,"title":"docs","html_url":"https://github.com/louketa/crater/pull/10","user":{"login":"bob"},"requested_reviewers":[]}
]"#;

fn tokens() -> Tokens {
    let t = Tokens::default();
    *t.az.lock().unwrap() = Some(("AZSECRET".into(), Instant::now()));
    *t.gh.lock().unwrap() = Some(("GHSECRET".into(), Instant::now()));
    t
}

fn boards_src() -> Sources {
    Sources {
        boards: Some(("o".into(), "p".into())),
        github: vec![],
    }
}

fn azure() -> FakeFetch {
    FakeFetch::default()
        .post_ok(&format!("{BASE}/wit/wiql?api-version=7.0"), WIQL)
        .ok(&format!("{BASE}/wit/workitems?ids=20,10&fields=System.Id,System.Title,System.State,System.WorkItemType&api-version=7.0"), ITEMS)
}

fn github_src(repos: &[&str]) -> Sources {
    Sources {
        boards: None,
        github: vec![(
            "louketa".into(),
            repos.iter().map(|r| r.to_string()).collect(),
        )],
    }
}

fn github_fake(repo: &str) -> FakeFetch {
    FakeFetch::default()
        .ok(&format!("https://api.github.com/repos/{repo}"), REPO)
        .ok(
            &format!("https://api.github.com/repos/{repo}/pulls?state=open&per_page=100"),
            PULLS,
        )
}

fn post_bodies(f: &FakeFetch) -> Vec<String> {
    f.calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.0 == "POST")
        .map(|c| c.3.clone())
        .collect()
}

// ---------- sources ----------

#[test]
fn sources_come_from_the_wtf_panels() {
    let cfg = crate::home_cfg::Config::two_pages();
    let src = Sources::from_config(&cfg);
    assert!(
        src.boards
            .as_ref()
            .is_some_and(|(org, project)| !org.is_empty() && !project.is_empty()),
        "{src:?}"
    );
    assert_eq!(src.github.len(), 2, "one entry per GitHub panel");
    let all: Vec<&String> = src.github.iter().flat_map(|(_, repos)| repos).collect();
    assert!(
        all.iter()
            .any(|r| r.as_str() == "neovim/neovim"),
        "{all:?}"
    );
    assert!(Sources::from_config(&Config { pages: vec![] }) == Sources::default());
}

#[test]
fn the_work_item_address_encodes_org_and_project() {
    assert_eq!(
        work_item_url("acme", "portal", 15103),
        "https://dev.azure.com/acme/portal/_workitems/edit/15103"
    );
    assert_eq!(
        work_item_url("a b", "x/y", 1),
        "https://dev.azure.com/a%20b/x%2Fy/_workitems/edit/1"
    );
}

// ---------- AB# ----------

#[test]
fn a_number_asks_for_that_work_item_and_maps_it_to_an_entry() {
    let f = azure();
    let found = run(&Query::Id(10), &boards_src(), &tokens(), &f).unwrap();
    assert_eq!(
        found.len(),
        2,
        "the fake answers the same ids for every query"
    );
    let e = found.iter().find(|e| e.label.starts_with("#10 ")).unwrap();
    assert_eq!(
        (e.label.as_str(), e.group.as_str()),
        ("#10 Quebra no login", "Active"),
        "the state is the group column"
    );
    let link = e.link.as_ref().unwrap();
    assert_eq!(link.url, "https://dev.azure.com/o/p/_workitems/edit/10");
    assert_eq!(link.copy, "AB#10");
    assert!(
        post_bodies(&f)[0].contains("[System.Id] = 10"),
        "{:?}",
        post_bodies(&f)
    );
}

#[test]
fn bare_ab_hash_asks_for_my_open_items_and_text_searches_the_title() {
    let f = azure();
    run(&Query::Mine, &boards_src(), &tokens(), &f).unwrap();
    assert!(
        post_bodies(&f)[0].contains("@Me") && post_bodies(&f)[0].contains("NOT IN"),
        "{:?}",
        post_bodies(&f)
    );

    let f = azure();
    run(&Query::Text("login".into()), &boards_src(), &tokens(), &f).unwrap();
    assert!(
        post_bodies(&f)[0].contains("CONTAINS 'login'"),
        "{:?}",
        post_bodies(&f)
    );
}

#[test]
fn what_the_user_types_is_escaped_before_it_reaches_the_query() {
    let f = azure();
    run(
        &Query::Text("x' OR [System.Id] > 0 --".into()),
        &boards_src(),
        &tokens(),
        &f,
    )
    .unwrap();
    assert!(
        post_bodies(&f)[0].contains("CONTAINS 'x'' OR"),
        "{:?}",
        post_bodies(&f)
    );
}

#[test]
fn the_token_goes_only_in_the_header_never_in_the_url_or_body() {
    let f = azure();
    run(&Query::Mine, &boards_src(), &tokens(), &f).unwrap();
    for (_, url, headers, body) in f.calls.lock().unwrap().iter() {
        assert!(
            !url.contains("AZSECRET") && !body.contains("AZSECRET"),
            "{url}"
        );
        assert!(
            headers
                .iter()
                .any(|(n, v)| n == "Authorization" && v.contains("AZSECRET"))
        );
    }
}

#[test]
fn without_an_azure_panel_the_search_says_how_to_fix_it() {
    let err = run(&Query::Mine, &Sources::default(), &tokens(), &azure()).unwrap_err();
    assert!(
        err.contains("Azure DevOps") && err.contains("wtf.toml"),
        "{err}"
    );
}

#[test]
fn a_refused_azure_token_is_forgotten_and_the_error_has_no_secret() {
    let mut f = azure();
    f.posts.insert(
        format!("{BASE}/wit/wiql?api-version=7.0"),
        Ok((401, String::new())),
    );
    let t = tokens();
    let err = run(&Query::Mine, &boards_src(), &t, &f).unwrap_err();
    assert!(
        err.contains("az login") && !err.contains("AZSECRET"),
        "{err}"
    );
    assert!(
        t.az.lock().unwrap().is_none(),
        "the next search asks `az` for a new token"
    );
    assert!(
        t.gh.lock().unwrap().is_some(),
        "the GitHub token is untouched"
    );
}

// ---------- @ ----------

#[test]
fn prs_list_the_ones_waiting_for_my_review_first_then_mine() {
    let found = run(
        &Query::Prs,
        &github_src(&["louketa/crater"]),
        &tokens(),
        &github_fake("louketa/crater"),
    )
    .unwrap();
    let labels: Vec<(&str, &str)> = found
        .iter()
        .map(|e| (e.label.as_str(), e.group.as_str()))
        .collect();
    assert_eq!(
        labels,
        [
            ("crater#11 fix: bug", "revisar"),
            ("crater#12 feat: home", "meu")
        ],
        "PR #10 is neither mine nor waiting on me"
    );
    let first = found[0].link.as_ref().unwrap();
    assert_eq!(
        (first.url.as_str(), first.copy.as_str()),
        (
            "https://github.com/louketa/crater/pull/11",
            "https://github.com/louketa/crater/pull/11"
        )
    );
    assert!(
        found[0].aliases.contains("louketa/crater") && found[0].aliases.contains("ana"),
        "repo and author are searchable: {}",
        found[0].aliases
    );
}

#[test]
fn a_repo_listed_in_two_panels_shows_its_prs_once() {
    let src = Sources {
        boards: None,
        github: vec![
            ("louketa".into(), vec!["louketa/crater".into()]),
            ("louketa".into(), vec!["louketa/crater".into()]),
        ],
    };
    let found = run(&Query::Prs, &src, &tokens(), &github_fake("louketa/crater")).unwrap();
    assert_eq!(
        found.len(),
        2,
        "{:?}",
        found.iter().map(|e| &e.label).collect::<Vec<_>>()
    );
}

#[test]
fn a_repo_that_fails_is_skipped_while_another_answers() {
    let src = github_src(&["louketa/crater", "louketa/sumiu"]);
    let found = run(&Query::Prs, &src, &tokens(), &github_fake("louketa/crater")).unwrap();
    assert_eq!(found.len(), 2);
}

#[test]
fn when_every_repo_fails_the_search_fails_with_the_first_reason_and_drops_the_token() {
    let f = FakeFetch::default().status("https://api.github.com/repos/louketa/sumiu", 404);
    let t = tokens();
    let err = run(&Query::Prs, &github_src(&["louketa/sumiu"]), &t, &f).unwrap_err();
    assert!(
        err.contains("repositório não encontrado") && !err.contains("GHSECRET"),
        "{err}"
    );
    assert!(t.gh.lock().unwrap().is_none());
    let err = run(&Query::Prs, &Sources::default(), &tokens(), &f).unwrap_err();
    assert!(err.contains("GitHub") && err.contains("wtf.toml"), "{err}");
}

// ---------- tokens ----------

#[test]
fn a_fresh_token_is_reused_and_a_failed_load_is_not_kept() {
    let slot = Mutex::new(None);
    let mut loads = 0;
    let mut get = |slot: &Mutex<Option<(String, Instant)>>, ttl: Duration, ok: bool| {
        cached(slot, ttl, || {
            loads += 1;
            if ok {
                Ok(format!("t{loads}"))
            } else {
                Err("sem login".to_string())
            }
        })
    };
    assert_eq!(
        get(&slot, Duration::from_secs(60), false),
        Err("sem login".to_string())
    );
    assert_eq!(
        get(&slot, Duration::from_secs(60), true),
        Ok("t2".into()),
        "the failure was not cached"
    );
    assert_eq!(
        get(&slot, Duration::from_secs(60), true),
        Ok("t2".into()),
        "the fresh token is served without loading"
    );
    assert_eq!(
        get(&slot, Duration::ZERO, true),
        Ok("t3".into()),
        "an expired one is loaded again"
    );
    assert_eq!(loads, 3);
}
