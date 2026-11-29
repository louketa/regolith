use super::*;
use crate::home_src::testutil::FakeFetch;

const TOKEN: &str = "eyJ0eXAiOiJKV1Qi.AZSECRET.sig";
const BASE: &str = "https://dev.azure.com/minha-org/portal/_apis";

const WIQL: &str = r#"{"queryType":"flat","queryResultType":"workItem","workItems":[{"id":30,"url":"u"},{"id":10,"url":"u"},{"id":20,"url":"u"}]}"#;
const ITEMS: &str = r#"{"count":3,"value":[
 {"id":10,"rev":1,"fields":{"System.Id":10,"System.WorkItemType":"Bug","System.State":"Blocked","System.Title":"Quebra no login"}},
 {"id":20,"rev":1,"fields":{"System.Id":20,"System.WorkItemType":"Product Backlog Item","System.State":"In Progress","System.Title":"Relatório novo"}},
 {"id":30,"rev":1,"fields":{"System.Id":30,"System.WorkItemType":"Task","System.State":"To Do","System.Title":"Subir ambiente"}}]}"#;
const BUILDS: &str = r#"{"count":2,"value":[
 {"id":901,"buildNumber":"20261029.3","status":"completed","result":"succeeded","definition":{"name":"api-ci"},"sourceBranch":"refs/heads/main"},
 {"id":900,"buildNumber":"20261029.2","status":"inProgress","definition":{"name":"web-ci"},"sourceBranch":"refs/heads/feature/x"}]}"#;

fn wiql_url() -> String {
    format!("{BASE}/wit/wiql?api-version=7.0")
}

fn items_url() -> String {
    format!(
        "{BASE}/wit/workitems?ids=30,10,20&fields=System.Id,System.Title,System.State,System.WorkItemType&api-version=7.0"
    )
}

fn builds_url() -> String {
    format!("{BASE}/build/builds?$top=5&queryOrder=queueTimeDescending&api-version=7.0")
}

fn fake() -> FakeFetch {
    FakeFetch::default()
        .post_ok(&wiql_url(), WIQL)
        .ok(&items_url(), ITEMS)
        .ok(&builds_url(), BUILDS)
}

#[test]
fn wiql_excludes_done_states_and_asks_for_the_latest_first() {
    let q = wiql_query();
    assert!(
        q.contains("@Me")
            && q.contains("NOT IN ('Done','Closed','Removed','Resolved')")
            && q.ends_with("ORDER BY [System.ChangedDate] DESC"),
        "{q}"
    );
}

#[test]
fn items_keep_the_wiql_order_not_the_api_order() {
    let ids = parse_wiql_ids(WIQL).unwrap();
    assert_eq!(ids, vec![30, 10, 20]);
    let items = parse_work_items(ITEMS, &ids).unwrap();
    assert_eq!(
        items.iter().map(|w| w.id).collect::<Vec<_>>(),
        vec![30, 10, 20]
    );
    // an id the API did not return is skipped
    assert_eq!(parse_work_items(ITEMS, &[10, 99]).unwrap().len(), 1);
    assert!(
        parse_wiql_ids("<html>").is_err()
            && parse_work_items("{}", &[1]).is_err()
            && parse_builds("{}").is_err()
    );
}

#[test]
fn wiql_ids_are_capped_at_100() {
    let many = format!(
        r#"{{"workItems":[{}]}}"#,
        (1..=150)
            .map(|n| format!(r#"{{"id":{n}}}"#))
            .collect::<Vec<_>>()
            .join(",")
    );
    assert_eq!(parse_wiql_ids(&many).unwrap().len(), 100);
}

#[test]
fn rows_follow_the_script_layout_colors_and_urls() {
    let ids = parse_wiql_ids(WIQL).unwrap();
    let data = build_data(
        "minha-org",
        "portal",
        &parse_work_items(ITEMS, &ids).unwrap(),
        &parse_builds(BUILDS).unwrap(),
    );
    assert_eq!(
        data.header,
        "minha-org / portal · 3 itens abertos"
    );
    assert_eq!(data.rows.len(), 5);
    let task = &data.rows[0];
    assert_eq!(
        task.parts[0],
        AzPart {
            text: "#30    ".into(),
            color: Some(AzColor::Green),
            bold: false
        }
    );
    assert_eq!(task.parts[2].color, Some(AzColor::Aqua));
    assert_eq!(
        task.parts[3],
        AzPart {
            text: "Subir ambiente".into(),
            color: None,
            bold: false
        }
    );
    assert_eq!(
        task.url,
        "https://dev.azure.com/minha-org/portal/_workitems/edit/30"
    );
    let bug = &data.rows[1];
    assert_eq!(
        (bug.parts[1].text.as_str(), bug.parts[1].color),
        ("Bug      ", Some(AzColor::Red))
    );
    assert_eq!(
        (
            bug.parts[2].text.trim(),
            bug.parts[2].color,
            bug.parts[2].bold
        ),
        ("Blocked", Some(AzColor::Red), true)
    );
    let pbi = &data.rows[2];
    assert_eq!(
        (
            pbi.parts[1].text.trim(),
            pbi.parts[1].color,
            pbi.parts[2].color
        ),
        ("PBI", Some(AzColor::Blue), Some(AzColor::Yellow))
    );
    let ok = &data.rows[3];
    assert_eq!(
        (ok.parts[0].text.as_str(), ok.parts[0].color),
        ("build ", Some(AzColor::Gray))
    );
    assert_eq!(
        (ok.parts[1].text.as_str(), ok.parts[1].color),
        ("20261029.3  succeeded  ", Some(AzColor::Green))
    );
    assert_eq!(ok.parts[2].text, "api-ci  main");
    assert_eq!(
        ok.url,
        "https://dev.azure.com/minha-org/portal/_build/results?buildId=901"
    );
    // no result yet: the status is shown, uncolored; the branch loses `refs/heads/`
    assert_eq!(
        (
            data.rows[4].parts[1].text.as_str(),
            data.rows[4].parts[1].color
        ),
        ("20261029.2  inProgress  ", None)
    );
    assert_eq!(data.rows[4].parts[2].text, "web-ci  feature/x");
}

#[test]
fn the_header_marks_a_full_page_with_a_plus_and_the_project_is_encoded() {
    let items: Vec<WorkItem> = (1..=100)
        .map(|id| WorkItem {
            id,
            title: "t".into(),
            state: "New".into(),
            kind: "Bug".into(),
        })
        .collect();
    let d = build_data("org", "Meu Projeto", &items, &[]);
    assert_eq!(d.header, "org / Meu Projeto · 100+ itens abertos");
    assert_eq!(
        d.rows[0].url,
        "https://dev.azure.com/org/Meu%20Projeto/_workitems/edit/1"
    );
}

#[test]
fn fetch_posts_the_wiql_then_gets_items_and_builds_with_the_token_in_headers_only() {
    let f = fake();
    let d = fetch_azdo(&f, TOKEN, "minha-org", "portal").unwrap();
    assert_eq!(d.rows.len(), 5);
    let calls = f.calls.lock().unwrap();
    let post = calls.iter().find(|c| c.0 == "POST").unwrap();
    assert!(
        post.3.contains("@Me")
            && post
                .2
                .iter()
                .any(|(n, v)| n == "Authorization" && v == &format!("Bearer {TOKEN}"))
    );
    assert!(
        calls
            .iter()
            .all(|c| !c.1.contains(TOKEN) && !c.3.contains(TOKEN))
    );
    assert_eq!(calls.len(), 3);
}

#[test]
fn an_empty_wiql_skips_the_items_call() {
    let f = FakeFetch::default()
        .post_ok(&wiql_url(), r#"{"workItems":[]}"#)
        .ok(&builds_url(), BUILDS);
    let d = fetch_azdo(&f, TOKEN, "minha-org", "portal").unwrap();
    assert_eq!(
        (d.rows.len(), d.header.as_str()),
        (2, "minha-org / portal · 0 itens abertos")
    );
}

#[test]
fn errors_are_short_and_never_carry_the_token() {
    let mut expired = fake();
    expired
        .posts
        .insert(wiql_url(), Ok((203, "<html>sign in</html>".into())));
    assert_eq!(
        fetch_azdo(&expired, TOKEN, "minha-org", "portal").unwrap_err(),
        "sessão do az expirada (rode: az login)"
    );
    let mut leaky = fake();
    leaky
        .posts
        .insert(wiql_url(), Err(format!("curl: (22) Bearer {TOKEN}")));
    let e = fetch_azdo(&leaky, TOKEN, "minha-org", "portal").unwrap_err();
    assert!(!e.contains(TOKEN) && !e.contains("AZSECRET"), "{e}");
    assert_eq!(
        fetch_azdo(&FakeFetch::default(), TOKEN, "o", "p").unwrap_err(),
        "sem conexão com a internet"
    );
    let mut builds_down = fake();
    builds_down
        .routes
        .insert(builds_url(), Ok((500, String::new())));
    assert_eq!(
        fetch_azdo(&builds_down, TOKEN, "minha-org", "portal").unwrap_err(),
        "HTTP 500"
    );
}

#[test]
fn a_work_item_is_looked_up_by_its_number() {
    assert_eq!(
        by_id_query(15103),
        "SELECT [System.Id] FROM WorkItems WHERE [System.Id] = 15103"
    );
}

#[test]
fn a_title_search_is_scoped_to_the_project_and_newest_first() {
    let q = title_query("  login ");
    assert!(
        q.contains("[System.TeamProject] = @project")
            && q.contains("[System.Title] CONTAINS 'login'")
            && q.ends_with("ORDER BY [System.ChangedDate] DESC"),
        "{q}"
    );
}

#[test]
fn a_typed_quote_cannot_break_out_of_the_wiql_string() {
    let q = title_query("x' OR [System.Id] > 0 --");
    assert!(q.contains("CONTAINS 'x'' OR [System.Id] > 0 --'"), "{q}");
    // every quote the user typed is doubled, so the literal closes only where the query says
    let literal = q
        .split("CONTAINS '")
        .nth(1)
        .unwrap()
        .split(" ORDER BY")
        .next()
        .unwrap();
    assert!(literal.ends_with('\''));
    let inner = &literal[..literal.len() - 1];
    assert_eq!(inner.matches('\'').count() % 2, 0, "{inner}");
    assert!(
        !title_query("a\nb\tc").contains(['\n', '\t']),
        "control characters are dropped"
    );
}
