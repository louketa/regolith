use super::*;
use std::sync::Mutex;

const PROJECTS: &str = r#"{"data":[{"id":1,"name":"Lojinha","description":"x","bots_count":2,"created_at":"2026-10-20T10:00:00Z"},{"id":2,"name":"Outro","description":null,"bots_count":0,"created_at":"2026-10-20T10:00:00Z"}],"meta":{"current_page":1,"per_page":100,"total":2,"last_page":1,"from":1,"to":2}}"#;
const BOTS: &str = r#"{"data":[
 {"id":10,"project":{"id":1,"name":"Lojinha"},"name":"Eco","type":"echo","enabled":false,"limits":{"max_per_hour":5,"min_interval_seconds":60,"max_interval_seconds":120,"window_start":null,"window_end":null,"timezone":"America/Sao_Paulo"},"config":{},"jobs_pending_count":2},
 {"id":11,"project":{"id":1,"name":"Lojinha"},"name":"Canal","type":"telegram","enabled":true,"limits":{},"config":{},"jobs_pending_count":0}],"meta":{"last_page":1}}"#;
const JOBS: &str = r#"{"data":[
 {"id":42,"bot":{"id":10,"name":"Eco","type":"echo","project":{"id":1,"name":"Lojinha"}},"type":"echo.test","status":"running","status_name":"Em execução","scheduled_at":"2026-10-23T14:00:00Z","expires_at":null,"idempotency_key":"k","repeatable":false,"attempts":1,"error":null,"finished_at":null,"created_at":"2026-10-23T14:00:00Z"},
 {"id":41,"bot":{"id":10,"name":"Eco","type":"echo","project":{"id":1,"name":"Lojinha"}},"type":"echo.test","status":"failed","status_name":"Falhou","scheduled_at":null,"expires_at":null,"idempotency_key":"k2","repeatable":false,"attempts":3,"error":"boom","finished_at":"2026-10-23T13:00:00Z","created_at":"2026-10-23T12:59:00Z"}],"meta":{"last_page":1}}"#;
const DETAIL: &str = r#"{"data":{"id":42,"bot":{"id":10,"name":"Eco","type":"echo","project":{"id":1,"name":"Lojinha"}},"type":"echo.test","status":"running","status_name":"Em execução","attempts":1,"error":null,"created_at":"2026-10-23T14:00:00Z","payload":{"msg":"oi"},"result":null,"log_tail":["a","b"],"worker_id":"pc","claimed_at":"2026-10-23T14:00:01Z","heartbeat_at":"2026-10-23T14:01:00Z","updated_at":"2026-10-23T14:01:00Z"}}"#;

/// Routes by "METHOD path-prefix"; unknown routes answer 404.
struct Fake {
    routes: Vec<(String, u16, String)>,
    calls: Mutex<Vec<(String, String, Option<Value>)>>,
}

impl Fake {
    fn new(routes: &[(&str, u16, &str)]) -> Self {
        Fake {
            routes: routes
                .iter()
                .map(|(k, s, b)| (k.to_string(), *s, b.to_string()))
                .collect(),
            calls: Mutex::new(vec![]),
        }
    }
}

impl Transport for Fake {
    fn request(&self, method: &str, path: &str, body: Option<&Value>) -> anyhow::Result<Reply> {
        self.calls
            .lock()
            .unwrap()
            .push((method.into(), path.into(), body.cloned()));
        let key = format!("{method} {path}");
        match self
            .routes
            .iter()
            .find(|(k, ..)| key.starts_with(k.as_str()))
        {
            Some((_, status, b)) if b == "NETERR" => {
                Err(anyhow::anyhow!("curl: (7) Failed to connect {status}"))
            }
            Some((_, status, b)) => Ok(Reply {
                status: *status,
                body: b.clone(),
            }),
            None => Ok(Reply {
                status: 404,
                body: "{}".into(),
            }),
        }
    }
}

fn key(c: KeyCode) -> KeyEvent {
    KeyEvent::from(c)
}

fn ch(c: char) -> KeyEvent {
    key(KeyCode::Char(c))
}

fn loaded() -> BotsTab {
    let api = Fake::new(&[
        ("GET /api/admin/bot-projects", 200, PROJECTS),
        ("GET /api/admin/bots", 200, BOTS),
        (
            "GET /api/admin/bot-jobs?filter[status]",
            200,
            r#"{"data":[]}"#,
        ),
        ("GET /api/admin/bot-jobs?filter[bot_id]=10", 200, JOBS),
    ]);
    let mut tab = BotsTab::new(None);
    let cmd = tab.tick().unwrap();
    tab.apply(exec(&api, cmd));
    tab
}

#[test]
fn parses_contract_samples() {
    let p = parse_project(&serde_json::from_str::<Value>(PROJECTS).unwrap()["data"][0]).unwrap();
    assert_eq!((p.id, p.name.as_str(), p.bots_count), (1, "Lojinha", 2));
    let b = parse_bot(&serde_json::from_str::<Value>(BOTS).unwrap()["data"][0]).unwrap();
    assert_eq!(
        (b.id, b.project_id, b.kind.as_str(), b.enabled, b.pending),
        (10, 1, "echo", false, 2)
    );
    let j = parse_job(&serde_json::from_str::<Value>(JOBS).unwrap()["data"][1]).unwrap();
    assert_eq!(
        (j.id, j.status.as_str(), j.error.as_deref()),
        (41, "failed", Some("boom"))
    );
    let d = parse_detail(&serde_json::from_str::<Value>(DETAIL).unwrap()["data"]).unwrap();
    assert_eq!(
        (
            d.worker_id.as_deref(),
            d.log_tail.len(),
            d.payload["msg"].as_str()
        ),
        (Some("pc"), 2, Some("oi"))
    );
}

#[test]
fn iso_and_ago() {
    assert_eq!(parse_iso("1970-01-02T00:00:01Z"), Some(86401));
    assert_eq!(
        parse_iso("2026-10-23T14:00:00.000000Z"),
        parse_iso("2026-10-23T14:00:00Z")
    );
    assert_eq!(
        parse_iso("2024-03-01T00:00:00Z").unwrap() - parse_iso("2024-02-28T00:00:00Z").unwrap(),
        2 * 86400
    );
    assert_eq!(parse_iso("nope"), None);
    assert_eq!(
        [ago(1), ago(30), ago(300), ago(7200), ago(200_000)],
        ["agora", "há 30s", "há 5 min", "há 2h", "há 2d"]
    );
}

#[test]
fn refresh_loads_everything_and_computes_counts() {
    let tab = loaded();
    assert!(tab.loaded && tab.error.is_none());
    assert_eq!(tab.projects.len(), 2);
    assert_eq!(tab.counts(1), (1, 2));
    assert_eq!(tab.counts(2), (0, 0));
    assert!(tab.jobs.is_none());
}

#[test]
fn tick_is_throttled_and_skipped_while_loading_or_in_setup() {
    let mut tab = BotsTab::new(None);
    assert_eq!(tab.tick(), Some(Cmd::Refresh { jobs_of: None }));
    assert_eq!(tab.tick(), None); // loading
    tab.apply(Msg::Snapshot {
        jobs_of: None,
        result: Ok(Snapshot::default()),
    });
    assert_eq!(tab.tick(), None); // not due yet
    tab.invalidate();
    assert!(tab.tick().is_some());
    assert_eq!(BotsTab::new(Some(vec!["x".into()])).tick(), None);
}

#[test]
fn navigates_projects_bots_jobs_detail_and_back() {
    let mut tab = loaded();
    tab.on_key(ch('j'));
    assert_eq!(tab.sel_project, 1);
    tab.on_key(ch('k'));
    tab.on_key(key(KeyCode::Enter));
    assert_eq!(tab.level, Level::Bots);
    assert_eq!(tab.project_bots().len(), 2);
    tab.on_key(ch('j'));
    tab.on_key(ch('j'));
    assert_eq!(tab.sel_bot, 1); // clamped
    tab.on_key(ch('k'));
    // J opens the jobs of the selected bot and triggers a refresh with its id
    tab.on_key(ch('J'));
    assert_eq!(tab.level, Level::Jobs);
    assert_eq!(tab.tick(), Some(Cmd::Refresh { jobs_of: Some(10) }));
    assert!(tab.jobs.is_none());
    let api = Fake::new(&[
        ("GET /api/admin/bot-projects", 200, PROJECTS),
        ("GET /api/admin/bots", 200, BOTS),
        ("GET /api/admin/bot-jobs?filter[bot_id]=10", 200, JOBS),
        (
            "GET /api/admin/bot-jobs?filter[status]",
            200,
            r#"{"data":[]}"#,
        ),
    ]);
    tab.apply(exec(&api, Cmd::Refresh { jobs_of: Some(10) }));
    assert_eq!(tab.jobs.as_ref().unwrap().len(), 2);
    assert!(
        api.calls
            .lock()
            .unwrap()
            .iter()
            .any(|(_, p, _)| p.contains("filter[bot_id]=10"))
    );
    // Enter asks for the detail
    assert_eq!(tab.on_key(key(KeyCode::Enter)), Some(Cmd::Detail(42)));
    assert_eq!(tab.level, Level::Detail);
    let api = Fake::new(&[("GET /api/admin/bot-jobs/42", 200, DETAIL)]);
    tab.apply(exec(&api, Cmd::Detail(42)));
    assert_eq!(tab.detail.as_ref().unwrap().log_tail, ["a", "b"]);
    tab.on_key(key(KeyCode::Esc));
    assert_eq!(tab.level, Level::Jobs);
    tab.on_key(ch('h'));
    assert_eq!(tab.level, Level::Bots);
    assert!(tab.jobs.is_none());
    tab.on_key(key(KeyCode::Esc));
    assert_eq!(tab.level, Level::Projects);
}

#[test]
fn stale_jobs_of_another_bot_are_ignored() {
    let mut tab = loaded();
    tab.on_key(key(KeyCode::Enter));
    tab.on_key(ch('J'));
    let snap = Snapshot {
        jobs: vec![],
        ..Snapshot::default()
    };
    tab.apply(Msg::Snapshot {
        jobs_of: Some(99),
        result: Ok(snap),
    });
    assert!(tab.jobs.is_none());
}

#[test]
fn toggle_is_optimistic_and_confirmed() {
    let mut tab = loaded();
    tab.on_key(key(KeyCode::Enter));
    assert!(!tab.project_bots()[0].enabled);
    let cmd = tab.on_key(ch(' ')).unwrap();
    assert_eq!(
        cmd,
        Cmd::Toggle {
            bot: 10,
            enabled: true
        }
    );
    assert!(tab.project_bots()[0].enabled); // optimistic
    // a refresh arriving mid-flight (stale: enabled=false) must not undo it
    let stale = Snapshot {
        bots: vec![Bot {
            id: 10,
            project_id: 1,
            name: "Eco".into(),
            kind: "echo".into(),
            enabled: false,
            pending: 0,
        }],
        ..Snapshot::default()
    };
    tab.apply(Msg::Snapshot {
        jobs_of: None,
        result: Ok(stale),
    });
    assert!(tab.project_bots()[0].enabled);
    let api = Fake::new(&[(
        "PATCH /api/admin/bots/10",
        200,
        r#"{"data":{"id":10,"enabled":true}}"#,
    )]);
    tab.apply(exec(&api, cmd));
    assert!(tab.project_bots()[0].enabled);
    assert_eq!(
        tab.status.as_ref().unwrap(),
        &("Eco ligado.".to_string(), true)
    );
    let calls = api.calls.lock().unwrap();
    assert_eq!(calls[0].2, Some(json!({"enabled": true})));
}

#[test]
fn toggle_rolls_back_on_error() {
    let mut tab = loaded();
    tab.on_key(key(KeyCode::Enter));
    tab.on_key(ch('j')); // "Canal", enabled
    let cmd = tab.on_key(key(KeyCode::Enter)).unwrap();
    assert_eq!(
        cmd,
        Cmd::Toggle {
            bot: 11,
            enabled: false
        }
    );
    assert!(!tab.project_bots()[1].enabled);
    let api = Fake::new(&[(
        "PATCH /api/admin/bots/11",
        500,
        r#"{"message":"Erro interno"}"#,
    )]);
    tab.apply(exec(&api, cmd));
    assert!(tab.project_bots()[1].enabled);
    let (msg, ok) = tab.status.clone().unwrap();
    assert!(!ok && msg.contains("500: Erro interno"), "{msg}");
    // network error too
    let cmd = tab.on_key(key(KeyCode::Enter)).unwrap();
    tab.apply(exec(&Fake::new(&[("PATCH", 0, "NETERR")]), cmd));
    assert!(tab.project_bots()[1].enabled);
}

#[test]
fn refresh_error_keeps_old_data() {
    let mut tab = loaded();
    tab.invalidate();
    let cmd = tab.tick().unwrap();
    tab.apply(exec(&Fake::new(&[("GET", 401, "{}")]), cmd));
    assert_eq!(tab.projects.len(), 2);
    assert!(tab.error.as_deref().unwrap().starts_with("401"));
    tab.invalidate();
    let cmd = tab.tick().unwrap();
    tab.apply(exec(
        &Fake::new(&[
            ("GET /api/admin/bot-projects", 200, PROJECTS),
            ("GET /api/admin/bots", 200, BOTS),
        ]),
        cmd,
    ));
    assert!(tab.error.is_none());
}

#[test]
fn cancel_needs_confirmation_and_an_active_job() {
    let mut tab = loaded();
    tab.on_key(key(KeyCode::Enter));
    tab.on_key(ch('J'));
    tab.apply(Msg::Snapshot {
        jobs_of: Some(10),
        result: Ok(Snapshot {
            jobs: JobsFixture::rows(),
            ..Snapshot::default()
        }),
    });
    tab.on_key(ch('c'));
    assert_eq!(tab.confirm, Some(42));
    assert_eq!(tab.on_key(ch('n')), None);
    assert!(tab.confirm.is_none());
    tab.on_key(ch('c'));
    let cmd = tab.on_key(ch('y')).unwrap();
    assert_eq!(cmd, Cmd::Cancel(42));
    let api = Fake::new(&[(
        "POST /api/admin/bot-jobs/42/cancel",
        200,
        r#"{"data":{"id":42,"status":"cancelled"}}"#,
    )]);
    tab.apply(exec(&api, cmd));
    assert_eq!(tab.status.as_ref().unwrap().0, "Job #42 cancelado.");
    // a finished job cannot be cancelled
    tab.on_key(ch('j'));
    tab.on_key(ch('c'));
    assert!(tab.confirm.is_none());
    assert!(!tab.status.as_ref().unwrap().1);
}

struct JobsFixture;
impl JobsFixture {
    fn rows() -> Vec<JobRow> {
        serde_json::from_str::<Value>(JOBS).unwrap()["data"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(parse_job)
            .collect()
    }
}

#[test]
fn enqueue_only_for_echo_bots() {
    let mut tab = loaded();
    tab.on_key(key(KeyCode::Enter));
    let cmd = tab.on_key(ch('e')).unwrap();
    assert_eq!(
        cmd,
        Cmd::Enqueue {
            bot: 10,
            enabled: false
        }
    );
    let api = Fake::new(&[(
        "POST /api/admin/bot-jobs",
        201,
        r#"{"data":{"id":77,"status":"pending"}}"#,
    )]);
    tab.apply(exec(&api, cmd));
    let (msg, ok) = tab.status.clone().unwrap();
    assert!(
        ok && msg.contains("#77") && msg.contains("desligado"),
        "{msg}"
    );
    let sent = api.calls.lock().unwrap()[0].2.clone().unwrap();
    assert_eq!(
        (
            sent["bot_id"].clone(),
            sent["type"].clone(),
            sent["payload"].clone()
        ),
        (json!(10), json!("echo.test"), json!({"msg": "oi"}))
    );
    assert!(
        sent["idempotency_key"]
            .as_str()
            .unwrap()
            .starts_with("hub-echo-10-")
    );
    // telegram bot: warning, no command
    tab.on_key(ch('j'));
    assert_eq!(tab.on_key(ch('e')), None);
    let (msg, ok) = tab.status.clone().unwrap();
    assert!(!ok && msg.contains("telegram"));
}

#[test]
fn worker_line_uses_heartbeat_age() {
    let mut tab = BotsTab::new(None);
    assert!(!tab.worker_line(1000).1);
    tab.worker = Some(Worker {
        id: Some("pc".into()),
        heartbeat_at: 1000,
    });
    let (line, online) = tab.worker_line(1030);
    assert!(online && line.contains("pc"));
    assert!(!tab.worker_line(1200).1);
}

#[test]
fn snapshot_infers_worker_from_running_job_detail() {
    let api = Fake::new(&[
        ("GET /api/admin/bot-projects", 200, PROJECTS),
        ("GET /api/admin/bots", 200, BOTS),
        ("GET /api/admin/bot-jobs?filter[status]=running", 200, JOBS),
        ("GET /api/admin/bot-jobs/42", 200, DETAIL),
        ("GET /api/admin/bot-jobs/41", 200, DETAIL),
    ]);
    let Msg::Snapshot { result, .. } = exec(&api, Cmd::Refresh { jobs_of: None }) else {
        panic!()
    };
    let w = result.unwrap().worker.unwrap();
    assert_eq!(
        (w.id.as_deref(), w.heartbeat_at),
        (Some("pc"), parse_iso("2026-10-23T14:01:00Z").unwrap())
    );
}

#[test]
fn init_explains_setup_without_token() {
    let dir = std::env::temp_dir().join(format!("hub-bots-init-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let missing = dir.join("nope.toml");
    let (tab, api) = init(&missing);
    assert!(
        api.is_none()
            && tab
                .setup
                .as_ref()
                .unwrap()
                .join("\n")
                .contains("bots-login")
    );
    let cfg = dir.join("bots.toml");
    std::fs::write(&cfg, "base_url = \"https://x.io\"\nworker_token = \"w\"\n").unwrap();
    let (tab, api) = init(&cfg);
    let text = tab.setup.unwrap().join("\n");
    assert!(
        api.is_none()
            && text.contains("hub bots-login local")
            && tab.host == "x.io"
            && !text.contains("\"w\"")
    );
    std::fs::write(&cfg, "base_url = \"https://x.io\"\nadmin_token = \"adm\"\n").unwrap();
    let (tab, api) = init(&cfg);
    assert!(tab.setup.is_none() && api.is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn second_toggle_while_in_flight_is_ignored() {
    let mut tab = loaded();
    tab.on_key(key(KeyCode::Enter));
    assert!(tab.on_key(ch(' ')).is_some());
    let enabled = tab.project_bots()[0].enabled;
    assert_eq!(tab.on_key(ch(' ')), None);
    assert_eq!(tab.project_bots()[0].enabled, enabled); // not flipped back
    assert!(!tab.status.as_ref().unwrap().1);
}

#[test]
fn stale_detail_of_another_job_is_dropped() {
    let mut tab = loaded();
    tab.on_key(key(KeyCode::Enter));
    tab.on_key(ch('J'));
    let api = Fake::new(&[
        ("GET /api/admin/bot-projects", 200, PROJECTS),
        ("GET /api/admin/bots", 200, BOTS),
        ("GET /api/admin/bot-jobs?filter[bot_id]=10", 200, JOBS),
        (
            "GET /api/admin/bot-jobs?filter[status]",
            200,
            r#"{"data":[]}"#,
        ),
    ]);
    tab.apply(exec(&api, Cmd::Refresh { jobs_of: Some(10) }));
    assert_eq!(tab.on_key(key(KeyCode::Enter)), Some(Cmd::Detail(42)));
    let api = Fake::new(&[("GET /api/admin/bot-jobs/42", 200, DETAIL)]);
    let Msg::Detail(Ok(mut other)) = exec(&api, Cmd::Detail(42)) else {
        panic!("detail")
    };
    other.row.id = 99; // reply for a job opened earlier
    tab.apply(Msg::Detail(Ok(other)));
    assert!(tab.detail.is_none());
    tab.apply(exec(&api, Cmd::Detail(42)));
    assert_eq!(tab.detail.as_ref().unwrap().row.id, 42);
}

#[test]
fn connection_errors_become_friendly_portuguese() {
    let e =
        "curl: (7) Failed to connect to localhost port 8000 after 0 ms: Couldn't connect to server";
    assert_eq!(
        friendly_error(e, "localhost:8000", true),
        "Sem conexão com localhost:8000 (o servidor está ligado?) · E: trocar ambiente"
    );
    assert_eq!(
        friendly_error("curl: (28) Operation timed out", "x.io", false),
        "Sem conexão com x.io (o servidor está ligado?)"
    );
    assert_eq!(
        friendly_error("403: o usuário do token não é admin", "x.io", true),
        "403: o usuário do token não é admin"
    );
    // end to end through the tab: raw curl text never reaches the screen
    let api = Fake::new(&[("GET", 0, "NETERR")]);
    let mut tab = BotsTab::new(None);
    tab.host = "localhost:8000".into();
    tab.can_switch = true;
    let cmd = tab.tick().unwrap();
    tab.apply(exec(&api, cmd));
    let err = tab.error.clone().unwrap();
    assert!(
        err.starts_with("Sem conexão com localhost:8000")
            && err.contains("E: trocar ambiente")
            && !err.contains("curl"),
        "{err}"
    );
}

fn write_env(dir: &Path, file: &str, base: &str, token: Option<&str>) {
    let t = token.map_or(String::new(), |t| format!("admin_token = \"{t}\"\n"));
    std::fs::write(dir.join(file), format!("base_url = \"{base}\"\n{t}")).unwrap();
}

#[test]
fn environments_are_discovered_and_switched() {
    let dir = std::env::temp_dir().join(format!("hub-bots-envs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write_env(&dir, "bots.toml", "http://localhost:8000", Some("loc"));
    write_env(&dir, "bots-prod.toml", "https://bots.example.com", None);
    let mut envs = Envs::from_dir(&dir);
    // opens on prod (no admin_token yet: it shows the login instructions); E cycles through the rest
    assert_eq!(envs.current().name, "prod");
    let (tab, api) = envs.open();
    assert!(
        api.is_none() && tab.can_switch && tab.env_name == "prod" && tab.host == "bots.example.com"
    );
    assert!(
        tab.setup
            .unwrap()
            .join("\n")
            .contains("hub bots-login prod")
    );
    // switching reloads: old state is gone
    let (mut tab, api) = envs.cycle();
    assert!(api.is_some() && tab.env_name == "local" && tab.host == "localhost:8000");
    tab.projects = vec![Project {
        id: 1,
        name: "A".into(),
        bots_count: 0,
    }];
    tab.sel_project = 1;
    // wraps around, and the token added meanwhile is picked up by the reload
    write_env(
        &dir,
        "bots-prod.toml",
        "https://bots.example.com",
        Some("adm"),
    );
    let (tab, api) = envs.cycle();
    assert!(tab.env_name == "prod" && tab.setup.is_none() && api.is_some());
    assert!(tab.projects.is_empty() && tab.sel_project == 0 && !tab.loaded);
    let (tab, _) = envs.cycle();
    assert_eq!(tab.env_name, "local");
    // a single file does not offer switching; no file at all falls back to local
    assert!(
        !Envs {
            list: envs.list[..1].to_vec(),
            active: 0
        }
        .open()
        .0
        .can_switch
    );
    // without a prod file, the first env (local) is the default
    let only_local =
        std::env::temp_dir().join(format!("hub-bots-envs-local-{}", std::process::id()));
    std::fs::create_dir_all(&only_local).unwrap();
    write_env(&only_local, "bots.toml", "http://localhost:8000", None);
    assert_eq!(Envs::from_dir(&only_local).current().name, "local");
    let _ = std::fs::remove_dir_all(&only_local);
    let empty = Envs::from_dir(&dir.join("none"));
    assert_eq!(
        (empty.list.len(), empty.current().name.as_str()),
        (1, "local")
    );
    let _ = std::fs::remove_dir_all(&dir);
}
