use super::*;
use crate::home_src::testutil::FakeFetch;
use std::fs;

const TOKEN: &str = "tdst-SECRET-0123";

const PAGE: &str = r#"{"results":[
 {"id":"3","content":"sem data","priority":1,"due":null},
 {"id":"2","content":"amanhã normal","priority":1,"due":{"date":"2026-10-31","string":"tomorrow"}},
 {"id":"1","content":"hoje urgente","priority":4,"due":{"date":"2026-10-30T09:00:00","string":"today 9am"}},
 {"id":"0","content":"hoje normal","priority":1,"due":{"date":"2026-10-30","string":"today"}},
 {"nope":true}],"next_cursor":null}"#;

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("hub-todoist-{name}-{}", std::process::id()));
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn filter_url_encodes_the_query_and_caps_the_page() {
    assert_eq!(
        filter_url("today | overdue"),
        "https://api.todoist.com/api/v1/tasks/filter?query=today%20%7C%20overdue&limit=200"
    );
}

#[test]
fn tasks_are_ordered_by_due_then_priority_and_junk_is_skipped() {
    let t = parse_tasks(PAGE).unwrap();
    assert_eq!(
        t.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        vec!["1", "0", "2", "3"]
    );
    assert_eq!(t[0].due.as_deref(), Some("2026-10-30"));
    assert_eq!(t[0].priority, 4);
    assert_eq!(t[3].due, None);
    assert_eq!(t[0].url(), "https://app.todoist.com/app/task/1");
    assert!(parse_tasks("<html>").is_err());
    assert!(parse_tasks(r#"{"items":[]}"#).is_err());
}

#[test]
fn detail_fields_parse_and_tolerate_missing_or_null() {
    let t = parse_tasks(
        r#"{"results":[
 {"id":"1","content":"a","description":"linha 1\nlinha 2","labels":["casa","x"],"due":{"date":"2026-10-30","string":"every monday"}},
 {"id":"2","content":"b","description":null,"labels":null,"due":{"date":"2026-10-30"}},
 {"id":"3","content":"c"}]}"#,
    )
    .unwrap();
    assert_eq!(t[0].description, "linha 1\nlinha 2");
    assert_eq!(t[0].labels, vec!["casa", "x"]);
    assert_eq!(t[0].due_string.as_deref(), Some("every monday"));
    assert_eq!(t[1].description, "");
    assert!(t[1].labels.is_empty() && t[1].due_string.is_none());
    assert_eq!(t[2].description, "");
    assert!(t[2].labels.is_empty() && t[2].due_string.is_none());
}

#[test]
fn fetch_sends_the_token_only_in_the_header() {
    let f = FakeFetch::default().ok(&filter_url("today"), PAGE);
    let tasks = fetch_tasks(&f, TOKEN, "today").unwrap();
    assert_eq!(tasks.len(), 4);
    let calls = f.calls.lock().unwrap();
    assert_eq!(calls[0].0, "GET");
    assert!(!calls[0].1.contains(TOKEN));
    assert!(
        calls[0]
            .2
            .contains(&("Authorization".into(), format!("Bearer {TOKEN}")))
    );
}

#[test]
fn fetch_maps_http_errors_and_scrubs_the_token_from_network_errors() {
    let f = FakeFetch::default().status(&filter_url("a"), 401);
    assert_eq!(
        fetch_tasks(&f, TOKEN, "a").unwrap_err(),
        "token do Todoist inválido ou revogado"
    );
    let f = FakeFetch::default().status(&filter_url("a"), 400);
    assert_eq!(
        fetch_tasks(&f, TOKEN, "a").unwrap_err(),
        "filtro do Todoist inválido"
    );
    let f = FakeFetch::default().status(&filter_url("a"), 500);
    assert_eq!(fetch_tasks(&f, TOKEN, "a").unwrap_err(), "HTTP 500");
    let mut f = FakeFetch::default();
    f.routes
        .insert(filter_url("a"), Err(format!("boom {TOKEN}")));
    let e = fetch_tasks(&f, TOKEN, "a").unwrap_err();
    assert!(!e.contains(TOKEN) && e.contains("***"), "{e}");
}

#[test]
fn close_posts_to_the_task_close_endpoint() {
    let f = FakeFetch::default().post_ok("https://api.todoist.com/api/v1/tasks/77/close", "");
    close_task(&f, TOKEN, "77").unwrap();
    assert_eq!(f.calls.lock().unwrap()[0].0, "POST");
    let f = FakeFetch::default();
    assert!(close_task(&f, TOKEN, "77").is_err());
}

#[test]
fn add_sends_content_due_today_and_rejects_bad_text() {
    let f = FakeFetch::default().post_ok("https://api.todoist.com/api/v1/tasks", "{}");
    add_task(&f, TOKEN, "  pagar a luz  ").unwrap();
    let body: Value = serde_json::from_str(&f.calls.lock().unwrap()[0].3).unwrap();
    assert_eq!(body, json!({"content":"pagar a luz","due_string":"today"}));
    assert!(add_task(&f, TOKEN, "   ").is_err());
    assert!(add_task(&f, TOKEN, &"x".repeat(MAX_CONTENT + 1)).is_err());
    assert_eq!(
        f.calls.lock().unwrap().len(),
        1,
        "invalid text never hits the network"
    );
}

const EDIT_URL: &str = "https://api.todoist.com/api/v1/tasks/a%2F1";

fn edit_body(field: Field, value: &str) -> Value {
    let f = FakeFetch::default().post_ok(EDIT_URL, "{}");
    update_task(&f, TOKEN, "a/1", field, value).unwrap();
    let calls = f.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "POST");
    assert!(!calls[0].1.contains(TOKEN));
    assert!(
        calls[0]
            .2
            .contains(&("Authorization".into(), format!("Bearer {TOKEN}")))
    );
    serde_json::from_str(&calls[0].3).unwrap()
}

#[test]
fn update_sends_only_the_edited_field() {
    assert_eq!(
        edit_body(Field::Content, "  novo  "),
        json!({"content":"novo"})
    );
    assert_eq!(
        edit_body(Field::Description, "a\nb"),
        json!({"description":"a\nb"})
    );
    assert_eq!(
        edit_body(Field::DueString, " tomorrow 9am "),
        json!({"due_string":"tomorrow 9am"})
    );
}

#[test]
fn update_empty_description_clears_and_empty_date_means_no_date() {
    assert_eq!(edit_body(Field::Description, ""), json!({"description":""}));
    assert_eq!(
        edit_body(Field::DueString, "  "),
        json!({"due_string":"no date"})
    );
}

#[test]
fn update_rejects_bad_values_without_touching_the_network() {
    let f = FakeFetch::default().post_ok(EDIT_URL, "{}");
    assert!(update_task(&f, TOKEN, "a/1", Field::Content, "  ").is_err());
    let long = "x".repeat(MAX_CONTENT + 1);
    assert!(update_task(&f, TOKEN, "a/1", Field::Content, &long).is_err());
    assert!(update_task(&f, TOKEN, "a/1", Field::DueString, &long).is_err());
    let huge = "x".repeat(MAX_DESCRIPTION + 1);
    assert!(update_task(&f, TOKEN, "a/1", Field::Description, &huge).is_err());
    assert!(f.calls.lock().unwrap().is_empty());
}

#[test]
fn update_maps_http_and_network_errors_without_the_token() {
    let post_status = |status: u16| {
        let mut f = FakeFetch::default();
        f.posts
            .insert(EDIT_URL.to_string(), Ok((status, String::new())));
        f
    };
    let f = post_status(404);
    assert_eq!(
        update_task(&f, TOKEN, "a/1", Field::Content, "x").unwrap_err(),
        "HTTP 404"
    );
    let f = post_status(400);
    assert!(
        update_task(&f, TOKEN, "a/1", Field::DueString, "blah")
            .unwrap_err()
            .contains("data inválida")
    );
    let mut f = FakeFetch::default();
    f.posts
        .insert(EDIT_URL.to_string(), Err(format!("boom {TOKEN}")));
    let e = update_task(&f, TOKEN, "a/1", Field::Content, "x").unwrap_err();
    assert!(!e.contains(TOKEN) && e.contains("***"), "{e}");
}

#[test]
fn token_file_must_exist_be_private_and_not_empty() {
    let d = dir("token");
    let p = d.join("todoist.token");
    assert!(read_token(&p).unwrap_err().contains("chmod 600"));

    fs::write(&p, format!("{TOKEN}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o644)).unwrap();
    let e = read_token(&p).unwrap_err();
    assert!(e.contains("chmod 600") && !e.contains(TOKEN), "{e}");

    fs::set_permissions(&p, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(read_token(&p).unwrap(), TOKEN);

    fs::write(&p, "  \n").unwrap();
    assert!(read_token(&p).unwrap_err().contains("vazio"));
    let _ = fs::remove_dir_all(d);
}
