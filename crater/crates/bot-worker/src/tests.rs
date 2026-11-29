use crate::job::is_builtin_echo;
use crate::job::*;
use anyhow::anyhow;
use bot_worker::config;
use bot_worker::http::{Reply, Transport, split_output};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

fn reply(status: u16, body: &str) -> anyhow::Result<Reply> {
    Ok(Reply {
        status,
        body: body.into(),
    })
}

#[test]
fn config_parses_with_defaults() {
    let c = config::parse(
        "base_url = \"http://localhost:8000/\"\nworker_token = \"abc\"\n[executors.\"tg.send\"]\ncommand = [\"/bin/x\", \"a\"]\ncwd = \"~/b\"\n",
        None,
        None,
    )
    .unwrap();
    assert_eq!(c.base_url, "http://localhost:8000");
    assert_eq!(c.poll_seconds, 10);
    assert!(!c.worker_id.is_empty());
    assert_eq!(config::job_types(&c), vec!["tg.send", "echo", "echo.test"]);
}

#[test]
fn config_env_token_overrides_and_is_never_in_debug_or_errors() {
    let c = config::parse(
        "base_url = \"https://x.io\"\nworker_token = \"filetoken\"\n",
        Some("envtoken".into()),
        Some("envadmin".into()),
    )
    .unwrap();
    assert_eq!(c.admin_token.as_deref(), Some("envadmin"));
    assert!(!format!("{c:?}").contains("envadmin"));
    assert_eq!(c.worker_token, "envtoken");
    assert!(!format!("{c:?}").contains("envtoken"));
    let err = config::parse(
        "base_url = \"https://x.io\"\nworker_token = \"sekret\" oops\n",
        None,
        None,
    )
    .unwrap_err();
    assert!(!format!("{err:#}").contains("sekret"));
}

#[test]
fn config_rejects_bad_input() {
    assert!(config::parse("base_url = \"ftp://x\"\nworker_token = \"a\"\n", None, None).is_err());
    let c = config::parse("base_url = \"http://x\"\n", None, None).unwrap();
    assert!(c.require_worker_token().is_err());
    assert!(c.admin_token.is_none());
    assert!(
        config::parse(
            "base_url = \"http://x\"\nworker_token = \"a\"\n[executors.t]\ncommand = []\n",
            None,
            None
        )
        .is_err()
    );
}

#[test]
fn log_buf_keeps_last_lines_truncated() {
    let mut b = LogBuf::new();
    for i in 0..150 {
        b.push(&format!("l{i}"));
    }
    b.push(&"x".repeat(900));
    let t = b.tail();
    assert_eq!(t.len(), 100);
    assert_eq!(t[0], "l51");
    assert_eq!(t[99].chars().count(), 500);
}

#[test]
fn extracts_last_json_object() {
    let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        last_json_object(&l(&["hi", "{\"a\":1}", "[1]", "42", "done"])),
        json!({"a": 1})
    );
    assert_eq!(
        last_json_object(&l(&["{\"a\":1}", "{\"b\":2}"])),
        json!({"b": 2})
    );
    assert_eq!(last_json_object(&l(&["nothing"])), json!({}));
}

#[test]
fn failure_message_prefers_stderr_and_truncates() {
    let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(failure_message(&l(&["boom", ""]), &l(&["out"])), "boom");
    assert_eq!(failure_message(&[], &l(&["out"])), "out");
    assert_eq!(
        failure_message(&l(&[&"y".repeat(700)]), &[])
            .chars()
            .count(),
        500
    );
    assert_eq!(failure_message(&[], &[]), "executor failed");
}

#[test]
fn heartbeat_decisions() {
    let ok = r#"{"data":{"action":"continue","reason":null,"lease_seconds":90}}"#;
    assert_eq!(decide(&reply(200, ok), 120), Beat::Continue(90));
    let stop = r#"{"data":{"action":"stop","reason":"bot_disabled","lease_seconds":120}}"#;
    assert_eq!(
        decide(&reply(200, stop), 120),
        Beat::Stop("bot_disabled".into())
    );
    assert_eq!(decide(&reply(409, "{}"), 120), Beat::Lost);
    assert_eq!(decide(&reply(500, ""), 120), Beat::Retry);
    assert_eq!(decide(&reply(429, ""), 120), Beat::Retry);
    assert_eq!(decide(&Err(anyhow!("net")), 120), Beat::Retry);
}

#[test]
fn heartbeat_interval_and_backoff() {
    assert_eq!(heartbeat_interval(120), Duration::from_secs(30));
    assert_eq!(heartbeat_interval(8), Duration::from_secs(5));
    assert_eq!(backoff(0, Duration::from_secs(10)), Duration::from_secs(10));
    assert_eq!(backoff(2, Duration::from_secs(10)), Duration::from_secs(40));
    assert_eq!(
        backoff(30, Duration::from_secs(10)),
        Duration::from_secs(300)
    );
}

#[test]
fn parses_claim_replies() {
    assert!(
        parse_claim(&Reply {
            status: 204,
            body: String::new()
        })
        .unwrap()
        .is_none()
    );
    let body = r#"{"data":{"id":42,"type":"echo","claim_token":"t","payload":{"a":1},"attempts":1,"lease_seconds":120,"bot":{"limits":{"max_per_hour":5},"config":{}}}}"#;
    let j = parse_claim(&Reply {
        status: 200,
        body: body.into(),
    })
    .unwrap()
    .unwrap();
    assert_eq!(
        (j.id, j.kind.as_str(), j.payload["a"].clone()),
        (42, "echo", json!(1))
    );
    let e = parse_claim(&Reply {
        status: 401,
        body: String::new(),
    })
    .err()
    .unwrap();
    assert!(e.to_string().contains("401"));
    assert!(
        parse_claim(&Reply {
            status: 503,
            body: String::new()
        })
        .is_err()
    );
}

#[test]
fn splits_curl_output() {
    let r = split_output("{\"a\":\n1}\n200").unwrap();
    assert_eq!((r.status, r.body.as_str()), (200, "{\"a\":\n1}"));
    let r = split_output("\n204").unwrap();
    assert_eq!((r.status, r.body.as_str()), (204, ""));
    assert!(split_output("garbage").is_err());
}

struct Fake {
    calls: RefCell<Vec<(String, Value)>>,
}

impl Transport for Fake {
    fn request(&self, _method: &str, path: &str, body: Option<&Value>) -> anyhow::Result<Reply> {
        self.calls
            .borrow_mut()
            .push((path.into(), body.cloned().unwrap_or(Value::Null)));
        Ok(Reply {
            status: 200,
            body: "{}".into(),
        })
    }
}

fn test_cfg(toml: &str) -> config::Config {
    config::parse(
        &format!("base_url = \"http://x\"\nworker_token = \"tok\"\n{toml}"),
        None,
        None,
    )
    .unwrap()
}

fn test_job(kind: &str, payload: Value) -> Job {
    serde_json::from_value(json!({"id": 7, "type": kind, "claim_token": "ct", "payload": payload, "bot": {"limits": {"max_per_hour": 3}, "config": {"k": "v"}}})).unwrap()
}

#[test]
fn echo_job_completes_ok() {
    let api = Fake {
        calls: RefCell::new(vec![]),
    };
    process(
        &api,
        &test_cfg(""),
        &test_job("echo", json!({"hello": "w"})),
        &AtomicBool::new(false),
    );
    let calls = api.calls.borrow();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "/api/worker/jobs/7/complete");
    assert_eq!(calls[0].1["status"], "ok");
    assert_eq!(calls[0].1["result"], json!({"echo": {"hello": "w"}}));
}

#[test]
fn child_gets_payload_env_and_no_token() {
    let api = Fake {
        calls: RefCell::new(vec![]),
    };
    let cfg = test_cfg(
        "[executors.shell]\ncommand = [\"sh\", \"-c\", \"cat; echo; echo \\\"$BOT_JOB_TYPE $BOT_LIMITS_JSON ${BOT_WORKER_TOKEN:-none}\\\" >&2; echo \\\"{\\\\\\\"id\\\\\\\":$BOT_JOB_ID}\\\"\"]\n",
    );
    process(
        &api,
        &cfg,
        &test_job("shell", json!({"p": 1})),
        &AtomicBool::new(false),
    );
    let calls = api.calls.borrow();
    let b = &calls[0].1;
    assert_eq!(b["status"], "ok");
    assert_eq!(b["result"], json!({"id": 7}));
    let log = b["log_tail"].to_string();
    assert!(
        log.contains("{\\\"p\\\":1}") || log.contains("{\"p\":1}"),
        "{log}"
    );
    assert!(log.contains("shell {\\\"max_per_hour\\\":3} none"), "{log}");
}

#[test]
fn failing_child_reports_failed() {
    let api = Fake {
        calls: RefCell::new(vec![]),
    };
    let cfg = test_cfg("[executors.bad]\ncommand = [\"sh\", \"-c\", \"echo oops >&2; exit 3\"]\n");
    process(
        &api,
        &cfg,
        &test_job("bad", json!({})),
        &AtomicBool::new(false),
    );
    let calls = api.calls.borrow();
    assert_eq!(calls[0].1["status"], "failed");
    assert_eq!(calls[0].1["error"], "oops");
}

#[test]
fn unknown_type_fails_and_stop_flag_skips_complete() {
    let api = Fake {
        calls: RefCell::new(vec![]),
    };
    process(
        &api,
        &test_cfg(""),
        &test_job("nope", json!({})),
        &AtomicBool::new(false),
    );
    assert_eq!(api.calls.borrow()[0].1["status"], "failed");
    let api = Fake {
        calls: RefCell::new(vec![]),
    };
    let cfg = test_cfg("[executors.slow]\ncommand = [\"sleep\", \"30\"]\n");
    process(
        &api,
        &cfg,
        &test_job("slow", json!({})),
        &AtomicBool::new(true),
    );
    assert!(api.calls.borrow().is_empty());
}

#[test]
fn builtin_echo_kinds() {
    assert!(is_builtin_echo("echo") && is_builtin_echo("echo.test") && !is_builtin_echo("echo.x"));
}

struct FakeTg {
    calls: std::sync::Mutex<Vec<Value>>,
    fail_second: bool,
}

impl Transport for FakeTg {
    fn request(&self, _m: &str, path: &str, body: Option<&Value>) -> anyhow::Result<Reply> {
        assert_eq!(path, "/sendMessage");
        let mut calls = self.calls.lock().unwrap();
        calls.push(body.cloned().unwrap());
        let n = calls.len();
        if self.fail_second && n == 2 {
            return Ok(Reply {
                status: 400,
                body:
                    r#"{"ok":false,"error_code":400,"description":"Bad Request: chat not found"}"#
                        .into(),
            });
        }
        Ok(Reply {
            status: 200,
            body: format!(r#"{{"ok":true,"result":{{"message_id":{}}}}}"#, 900 + n),
        })
    }
}

fn tg_job() -> Job {
    let mut j = test_job(
        "telegram.dispatch",
        json!({"run_id": "r", "message": "<b>x</b>", "parse_mode": "HTML", "targets": [
            {"id": 1, "name": "A", "chat": "-1"}, {"id": 2, "name": "B", "chat": "-2"}, {"id": 3, "name": "C", "chat": "-3"}]}),
    );
    j.bot.limits = json!({"max_per_hour": 20, "min_interval_seconds": null, "max_interval_seconds": null, "timezone": "America/Sao_Paulo"});
    j
}

fn tmp_sent(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("hub-tg-job-{}-{name}.json", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

#[test]
fn telegram_job_completes_ok_with_per_target_result() {
    let api = Fake {
        calls: RefCell::new(vec![]),
    };
    let cfg = test_cfg("telegram_token = \"111:SECRETTG\"\n");
    let tg = FakeTg {
        calls: Default::default(),
        fail_second: true,
    };
    let sent = tmp_sent("ok");
    process_with(&api, &cfg, &tg_job(), &AtomicBool::new(false), &tg, &sent);
    let calls = api.calls.borrow();
    assert_eq!(calls.len(), 1);
    let b = &calls[0].1;
    assert_eq!(calls[0].0, "/api/worker/jobs/7/complete");
    assert_eq!(b["status"], "ok");
    assert_eq!(b["result"]["sent"], 2);
    assert_eq!(b["result"]["failed"], 1);
    assert_eq!(b["result"]["deliveries"][0]["external_id"], "901");
    assert_eq!(
        b["result"]["deliveries"][1]["error"],
        "Grupo não encontrado. Confira o ID e se o bot foi adicionado ao grupo."
    );
    assert!(!b.to_string().contains("SECRETTG"));
    let _ = std::fs::remove_file(&sent);
}

#[test]
fn telegram_job_without_token_fails_without_sending() {
    let api = Fake {
        calls: RefCell::new(vec![]),
    };
    let tg = FakeTg {
        calls: Default::default(),
        fail_second: false,
    };
    process_with(
        &api,
        &test_cfg(""),
        &tg_job(),
        &AtomicBool::new(false),
        &tg,
        &tmp_sent("notoken"),
    );
    assert_eq!(api.calls.borrow()[0].1["status"], "failed");
    assert_eq!(
        api.calls.borrow()[0].1["error"],
        "Token do Telegram não configurado no worker"
    );
    assert!(tg.calls.lock().unwrap().is_empty());
}

#[test]
fn shutdown_mid_telegram_job_completes_failed_with_partial_deliveries() {
    let api = Fake {
        calls: RefCell::new(vec![]),
    };
    let cfg = test_cfg("telegram_token = \"111:SECRETTG\"\n");
    let stop = AtomicBool::new(false);
    let tg = StopAfterFirst { stop: &stop };
    let mut job = tg_job();
    job.bot.limits = json!({"min_interval_seconds": 30, "max_interval_seconds": 30});
    process_with(&api, &cfg, &job, &stop, &tg, &tmp_sent("shutdown"));
    let calls = api.calls.borrow();
    assert_eq!(calls.len(), 1);
    let b = &calls[0].1;
    assert_eq!(
        (b["status"].as_str(), b["error"].as_str()),
        (Some("failed"), Some("Worker interrompido"))
    );
    assert_eq!(b["result"]["sent"], 1);
    assert_eq!(b["result"]["skipped"], 2);
    assert_eq!(b["result"]["deliveries"][2]["error"], "Worker interrompido");
}

struct StopAfterFirst<'a> {
    stop: &'a AtomicBool,
}

impl Transport for StopAfterFirst<'_> {
    fn request(&self, _m: &str, _p: &str, _b: Option<&Value>) -> anyhow::Result<Reply> {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(Reply {
            status: 200,
            body: r#"{"ok":true,"result":{"message_id":1}}"#.into(),
        })
    }
}

struct Status(u16, RefCell<u32>);

impl Transport for Status {
    fn request(&self, _m: &str, _p: &str, _b: Option<&Value>) -> anyhow::Result<Reply> {
        *self.1.borrow_mut() += 1;
        Ok(Reply {
            status: self.0,
            body: "{}".into(),
        })
    }
}

#[test]
fn complete_does_not_retry_permanent_4xx() {
    for code in [401, 404, 409, 422] {
        let api = Status(code, RefCell::new(0));
        process(
            &api,
            &test_cfg(""),
            &test_job("echo", json!({})),
            &AtomicBool::new(false),
        );
        assert_eq!(*api.1.borrow(), 1, "http {code}");
    }
}

#[test]
fn config_file_mode_warning() {
    assert!(!config::mode_too_open(0o600) && !config::mode_too_open(0o400));
    assert!(
        config::mode_too_open(0o644)
            && config::mode_too_open(0o660)
            && config::mode_too_open(0o604)
    );
}

#[test]
fn telegram_token_config_types_env_and_debug() {
    let c = test_cfg("telegram_token = \"111:SECRETTG\"\n");
    assert_eq!(
        config::job_types(&c),
        vec!["echo", "echo.test", "telegram.dispatch"]
    );
    assert!(!format!("{c:?}").contains("SECRETTG"));
    assert_eq!(c.telegram_api_base, "https://api.telegram.org");
    // no token => the type is not claimed
    assert!(!config::job_types(&test_cfg("")).contains(&"telegram.dispatch".to_string()));
    let mut c = test_cfg("telegram_api_base = \"http://127.0.0.1:9/\"\n");
    assert_eq!(c.telegram_api_base, "http://127.0.0.1:9");
    c.set_telegram_token("envtok".into()).unwrap();
    assert_eq!(c.telegram_token.as_deref(), Some("envtok"));
    assert!(c.set_telegram_token("a\nb".into()).is_err());
    let err = config::parse(
        "base_url = \"http://x\"\ntelegram_token = \"SECRETTG\" oops\n",
        None,
        None,
    )
    .unwrap_err();
    assert!(!format!("{err:#}").contains("SECRETTG"));
}

// ---- environments and admin_token editing

fn tmp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("hub-envs-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn discovers_environments_local_first() {
    let d = tmp_dir("discover");
    for f in [
        "bots-prod.toml",
        "bots.toml",
        "bots-dev.toml",
        "bots-.toml",
        "bots.bak",
        "services.toml",
        "botsx.toml",
    ] {
        std::fs::write(d.join(f), "").unwrap();
    }
    let names: Vec<String> = config::discover_envs(&d)
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(names, ["local", "dev", "prod"]);
    assert_eq!(config::env_path(&d, "prod"), d.join("bots-prod.toml"));
    assert_eq!(config::env_path(&d, "local"), d.join("bots.toml"));
    assert_eq!(config::env_name(&d.join("other.toml")), "other");
    assert!(config::discover_envs(&d.join("missing")).is_empty());
    assert_eq!(
        config::host_of("https://bots.example.com/x"),
        "bots.example.com"
    );
    assert_eq!(config::host_of("http://localhost:8000"), "localhost:8000");
}

fn mode(p: &std::path::Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).unwrap().permissions().mode() & 0o777
}

#[test]
fn admin_token_is_inserted_updated_and_file_kept() {
    use std::os::unix::fs::PermissionsExt;
    let d = tmp_dir("token");
    let p = d.join("bots-prod.toml");
    // no key: inserted before the first table, rest preserved
    std::fs::write(
        &p,
        "base_url = \"https://x.io\"\nworker_token = \"w\"\n\n[executors.t]\ncommand = [\"a\"]\n",
    )
    .unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
    config::set_admin_token(&p, "1|abc").unwrap();
    let t = std::fs::read_to_string(&p).unwrap();
    assert_eq!(
        t,
        "base_url = \"https://x.io\"\nworker_token = \"w\"\nadmin_token = \"1|abc\"\n\n[executors.t]\ncommand = [\"a\"]\n"
    );
    assert_eq!(mode(&p), 0o600);
    // existing key: replaced in place
    config::set_admin_token(&p, "2|def").unwrap();
    let t = std::fs::read_to_string(&p).unwrap();
    assert_eq!(t.matches("admin_token").count(), 1);
    assert!(t.contains("admin_token = \"2|def\"") && !t.contains("1|abc"));
    // commented key: uncommented in place; key inside a table is not touched
    std::fs::write(&p, "base_url = \"https://x.io\"\n# admin_token = \"<token>\"   # hint\n[executors.t]\ncommand = [\"a\"]\nadmin_token = \"keep\"\n").unwrap();
    config::set_admin_token(&p, "3|ghi").unwrap();
    let t = std::fs::read_to_string(&p).unwrap();
    assert!(
        t.contains("\nadmin_token = \"3|ghi\"\n[executors.t]")
            && t.contains("admin_token = \"keep\""),
        "{t}"
    );
    // parses back
    assert_eq!(
        config::parse(&t, None, None)
            .unwrap()
            .admin_token
            .as_deref(),
        Some("3|ghi")
    );
    // file without trailing newline / no tables: appended
    std::fs::write(&p, "base_url = \"https://x.io\"").unwrap();
    config::set_admin_token(&p, "4|j").unwrap();
    assert_eq!(
        std::fs::read_to_string(&p).unwrap(),
        "base_url = \"https://x.io\"\nadmin_token = \"4|j\"\n"
    );
    // no temp file left behind; bad tokens and missing files are rejected
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
    assert!(config::set_admin_token(&p, "a\"b").is_err());
    assert!(config::set_admin_token(&d.join("nope.toml"), "x").is_err());
}

// ------------------------------------------------------------------ supplier.import

use bot_worker::http::RawPost;
use bot_worker::supplier::{self, Sort, shopee};

const SHOPEE_TOML: &str = "[suppliers.shopee]\napp_id = \"APPID\"\nsecret = \"SHOPSECRET\"\n";
const SIG: &str = "f0d5668b138f98525f7e8644a07d242621c7caa2d115508fd1c5906f3fcb7f05";

#[test]
fn supplier_config_parses_and_enables_job_type() {
    let c = test_cfg(SHOPEE_TOML);
    assert_eq!(c.suppliers["shopee"].app_id, "APPID");
    assert!(c.suppliers["shopee"].endpoint.is_none());
    assert_eq!(
        config::job_types(&c),
        vec![
            "echo",
            "echo.test",
            "supplier.import",
            "supplier.price_sync"
        ]
    );
    let c = test_cfg(
        "[suppliers.shopee]\napp_id = \"A\"\nsecret = \"S\"\nendpoint = \"http://127.0.0.1:9/g/\"\n",
    );
    assert_eq!(
        c.suppliers["shopee"].endpoint.as_deref(),
        Some("http://127.0.0.1:9/g")
    );
    // no credentials (or half of them) => the type is not claimed
    assert!(!config::job_types(&test_cfg("")).contains(&"supplier.import".to_string()));
    let half = test_cfg("[suppliers.shopee]\napp_id = \"A\"\n");
    assert!(
        half.suppliers.is_empty()
            && !config::job_types(&half).contains(&"supplier.import".to_string())
    );
    assert!(
        config::parse(
            "base_url = \"http://x\"\n[suppliers.shopee]\napp_id = \"A B\"\nsecret = \"S\"\n",
            None,
            None
        )
        .is_err()
    );
}

#[test]
fn supplier_endpoint_must_be_https_or_local_http() {
    let parse = |ep: &str| {
        config::parse(
            &format!(
                "base_url = \"http://x\"\n[suppliers.shopee]\napp_id = \"A\"\nsecret = \"S\"\nendpoint = \"{ep}\"\n"
            ),
            None,
            None,
        )
    };
    for ok in [
        "https://api.example.com/graphql",
        "http://localhost:8080/g",
        "http://127.0.0.1:9/g",
        "http://[::1]:9/g",
    ] {
        assert!(parse(ok).is_ok(), "{ok}");
    }
    for bad in [
        "http://api.example.com/graphql",
        "http://localhost.evil.com/g",
        "http://127.0.0.1.evil.com/",
        "ftp://x",
        "http://localhost@evil.com/",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn supplier_env_wins_and_secrets_stay_out_of_debug() {
    let mut c = test_cfg(SHOPEE_TOML);
    let env = |k: &str| match k {
        "BOT_SHOPEE_SECRET" => Some("ENVSECRET".to_string()),
        _ => None,
    };
    c.apply_supplier_env(env).unwrap();
    assert_eq!(
        (
            c.suppliers["shopee"].app_id.as_str(),
            c.suppliers["shopee"].secret.as_str()
        ),
        ("APPID", "ENVSECRET")
    );
    let mut only_env = test_cfg("");
    only_env
        .apply_supplier_env(|k| k.starts_with("BOT_SHOPEE_").then(|| format!("v-{k}")))
        .unwrap();
    assert!(config::job_types(&only_env).contains(&"supplier.import".to_string()));
    let dbg = format!("{c:?} {:?}", c.suppliers["shopee"]);
    assert!(
        !dbg.contains("ENVSECRET") && !dbg.contains("SHOPSECRET") && !dbg.contains("APPID"),
        "{dbg}"
    );
}

#[test]
fn shopee_signature_known_vector() {
    // sha256("APPID1700000000" + '{"query":"x"}' + "SECRET")
    assert_eq!(
        shopee::signature("APPID", 1700000000, "{\"query\":\"x\"}", "SECRET"),
        SIG
    );
    assert_eq!(
        shopee::authorization("APPID", "SECRET", 1700000000, "{\"query\":\"x\"}"),
        format!("Authorization: SHA256 Credential=APPID, Timestamp=1700000000, Signature={SIG}")
    );
}

#[test]
fn shopee_query_shape_and_keyword_escaping() {
    assert_eq!(
        shopee::query(Sort::BestSelling, 10, 2, "  "),
        "{ productOfferV2(sortType: 2, page: 2, limit: 10) { nodes { itemId productName priceMin priceDiscountRate imageUrl offerLink shopName sales ratingStar periodEndTime } pageInfo { page limit hasNextPage } } }"
    );
    let q = shopee::query(Sort::HighestDiscount, 5, 1, " tênis \"x\" \\ ");
    let want = r#"{ productOfferV2(sortType: 1, page: 1, limit: 5, keyword: "tênis \"x\" \\") {"#;
    assert!(q.starts_with(want), "{q}");
}

struct FakeSupplier {
    reply: anyhow::Result<Reply>,
    seen: std::sync::Mutex<Vec<(String, String, String)>>,
}

impl FakeSupplier {
    fn json(status: u16, v: Value) -> Self {
        Self {
            reply: Ok(Reply {
                status,
                body: v.to_string(),
            }),
            seen: Default::default(),
        }
    }
}

impl RawPost for FakeSupplier {
    fn post_raw(&self, url: &str, header: &str, body: &str) -> anyhow::Result<Reply> {
        self.seen
            .lock()
            .unwrap()
            .push((url.into(), header.into(), body.into()));
        match &self.reply {
            Ok(r) => Ok(Reply {
                status: r.status,
                body: r.body.clone(),
            }),
            Err(e) => Err(anyhow!("{e}")),
        }
    }
}

const NOW: u64 = 1_800_000_000;

fn node(id: &str, extra: Value) -> Value {
    let mut n = json!({"itemId": id, "productName": format!("Produto {id}"), "priceMin": "80.00", "priceDiscountRate": 20,
        "imageUrl": "https://img.example/a.jpg", "offerLink": "https://s.shopee.com.br/x", "shopName": "Loja Boa",
        "sales": 12345, "ratingStar": "4.80", "periodEndTime": NOW + 1000});
    for (k, v) in extra.as_object().unwrap() {
        n[k] = v.clone();
    }
    n
}

fn nodes_reply(nodes: Vec<Value>) -> FakeSupplier {
    FakeSupplier::json(
        200,
        json!({"data": {"productOfferV2": {"nodes": nodes, "pageInfo": {"page": 1, "limit": 10, "hasNextPage": false}}}}),
    )
}

fn req(sort: Sort) -> supplier::Request {
    supplier::Request {
        rule_id: 3,
        keyword: "fone".into(),
        sort,
        limit: 10,
        page: 1,
    }
}

fn shopee_fetch(fake: &FakeSupplier, sort: Sort) -> anyhow::Result<Vec<supplier::Offer>> {
    use supplier::Fetcher;
    shopee::Shopee::new(&test_cfg(SHOPEE_TOML).suppliers["shopee"]).fetch(fake, NOW, &req(sort))
}

#[test]
fn shopee_maps_offer_like_the_backend() {
    let fake = nodes_reply(vec![node("1", json!({}))]);
    let offers = shopee_fetch(&fake, Sort::BestSelling).unwrap();
    assert_eq!(offers.len(), 1);
    let o = &offers[0];
    assert_eq!(
        (o.external_id.as_str(), o.name.as_str()),
        ("1", "Produto 1")
    );
    assert_eq!(
        (o.price_cents, o.original_price_cents, o.discount_percent),
        (8000, Some(10000), Some(20))
    );
    assert_eq!(
        o.description.as_deref(),
        Some("Loja Boa · 12.345 vendidos · nota 4,8")
    );
    assert_eq!(
        (o.sales, o.rating, o.shop_name.as_deref()),
        (Some(12345.0), Some(4.8), Some("Loja Boa"))
    );
    let v = serde_json::to_value(o).unwrap();
    assert_eq!(v["affiliate_url"], "https://s.shopee.com.br/x");
    // request: endpoint, signed header over the exact body, sortType
    let seen = fake.seen.lock().unwrap();
    let (url, header, body) = &seen[0];
    assert_eq!(url, "https://open-api.affiliate.shopee.com.br/graphql");
    let want = r#"{"query":"{ productOfferV2(sortType: 2, page: 1, limit: 10, keyword: \"fone\")"#;
    assert!(body.starts_with(want), "{body}");
    assert_eq!(
        header,
        &shopee::authorization("APPID", "SHOPSECRET", NOW, body)
    );
}

#[test]
fn shopee_discount_rules_and_description_fallback() {
    let fake = nodes_reply(vec![
        node(
            "a",
            json!({"priceDiscountRate": 0, "sales": null, "ratingStar": null, "shopName": ""}),
        ),
        node("b", json!({"priceDiscountRate": 100})),
        node(
            "c",
            json!({"priceMin": 10.0, "priceDiscountRate": 33.9, "ratingStar": 5, "sales": 0}),
        ),
    ]);
    let o = shopee_fetch(&fake, Sort::BestSelling).unwrap();
    assert_eq!(
        (o[0].discount_percent, o[0].original_price_cents),
        (None, None)
    );
    assert_eq!(o[0].description.as_deref(), Some("Oferta da Shopee"));
    assert_eq!(o[1].discount_percent, None);
    assert_eq!(
        (
            o[2].price_cents,
            o[2].discount_percent,
            o[2].original_price_cents
        ),
        (1000, Some(33), Some(1493))
    );
    assert_eq!(o[2].description.as_deref(), Some("Loja Boa · nota 5"));
}

#[test]
fn shopee_discards_unusable_offers_and_truncates_name() {
    let long_name = "n".repeat(300);
    let fake = nodes_reply(vec![
        node("ok", json!({"productName": long_name})),
        node("", json!({})),
        node("noname", json!({"productName": " "})),
        node(
            "http-link",
            json!({"offerLink": "http://s.shopee.com.br/x"}),
        ),
        node("http-img", json!({"imageUrl": "http://i/a.jpg"})),
        node("no-img", json!({"imageUrl": null})),
        node(
            "long-img",
            json!({"imageUrl": format!("https://i/{}", "a".repeat(260))}),
        ),
        node(
            "long-link",
            json!({"offerLink": format!("https://s/{}", "a".repeat(2050))}),
        ),
        node("zero", json!({"priceMin": 0})),
        node("nan", json!({"priceMin": "abc"})),
        node("ended", json!({"periodEndTime": NOW - 1})),
        node("endnow", json!({"periodEndTime": NOW})),
        node("noend", json!({"periodEndTime": 0})),
    ]);
    let o = shopee_fetch(&fake, Sort::BestSelling).unwrap();
    assert_eq!(
        o.iter().map(|o| o.external_id.as_str()).collect::<Vec<_>>(),
        vec!["ok", "noend"]
    );
    assert_eq!(o[0].name.chars().count(), 120);
}

#[test]
fn shopee_highest_discount_sorts_after_filtering() {
    let fake = nodes_reply(vec![
        node("low", json!({"priceDiscountRate": 10})),
        node("none", json!({"priceDiscountRate": 0})),
        node("high", json!({"priceDiscountRate": 60})),
        node("mid", json!({"priceDiscountRate": 30})),
    ]);
    let o = shopee_fetch(&fake, Sort::HighestDiscount).unwrap();
    assert_eq!(
        o.iter().map(|o| o.external_id.as_str()).collect::<Vec<_>>(),
        vec!["high", "mid", "low", "none"]
    );
    assert!(fake.seen.lock().unwrap()[0].2.contains("sortType: 1"));
}

#[test]
fn shopee_errors_are_short_and_never_leak_secrets() {
    let e = |f: FakeSupplier| format!("{:#}", shopee_fetch(&f, Sort::BestSelling).unwrap_err());
    assert_eq!(
        e(FakeSupplier::json(
            200,
            json!({"errors": [{"message": "SHOPSECRET", "extensions": {"code": 10020}}]})
        )),
        "Shopee API error (code 10020)"
    );
    assert_eq!(
        e(FakeSupplier::json(429, json!({}))),
        "Shopee rate limit (HTTP 429)"
    );
    assert_eq!(
        e(FakeSupplier::json(502, json!({}))),
        "Shopee unexpected response (HTTP 502)"
    );
    assert_eq!(
        e(FakeSupplier::json(200, json!({"data": null}))),
        "Shopee unexpected response (HTTP 200)"
    );
    let net = FakeSupplier {
        reply: Err(anyhow!("curl: leaked SHOPSECRET and APPID")),
        seen: Default::default(),
    };
    let msg = e(net);
    assert!(
        msg.starts_with("Shopee request failed")
            && !msg.contains("SHOPSECRET")
            && !msg.contains("APPID"),
        "{msg}"
    );
}

fn offer(i: usize) -> supplier::Offer {
    supplier::Offer {
        external_id: i.to_string(),
        name: "n".repeat(120),
        description: Some("d".repeat(200)),
        image: "https://i/".into(),
        affiliate_url: "https://a/".into(),
        price_cents: 100,
        original_price_cents: None,
        discount_percent: None,
        sales: None,
        shop_name: None,
        rating: None,
    }
}

#[test]
fn supplier_result_is_cut_to_32kb_keeping_valid_json() {
    let mut log = vec![];
    let small = supplier::result_json((0..3).map(offer).collect(), &mut log);
    assert_eq!(small["offers"].as_array().unwrap().len(), 3);
    assert!(log.is_empty());
    let r = supplier::result_json((0..200).map(offer).collect(), &mut log);
    let text = r.to_string();
    assert!(text.len() <= 32 * 1024);
    let kept = serde_json::from_str::<Value>(&text).unwrap()["offers"]
        .as_array()
        .unwrap()
        .len();
    assert!(kept > 0 && kept < 200);
    assert!(log[0].contains(&format!("kept {kept} of 200")), "{log:?}");
}

#[test]
fn supplier_payload_validation() {
    let p = json!({"supplier": "shopee", "rule_id": 4, "keyword": " k ", "sort": "highest_discount", "limit": 99, "page": 100});
    let (slug, r) = supplier::parse_payload(&p).unwrap();
    assert_eq!(slug, "shopee");
    assert_eq!(
        r,
        supplier::Request {
            rule_id: 4,
            keyword: "k".into(),
            sort: Sort::HighestDiscount,
            limit: 25,
            page: 100
        }
    );
    let bad = |extra: Value| {
        let mut p = json!({"supplier": "shopee", "rule_id": 4, "sort": "best_selling"});
        for (k, v) in extra.as_object().unwrap() {
            p[k] = v.clone();
        }
        supplier::parse_payload(&p).is_err()
    };
    assert!(!bad(json!({"keyword": "k".repeat(100)})) && bad(json!({"keyword": "k".repeat(101)})));
    assert!(
        bad(json!({"page": 0})) && bad(json!({"page": 101})) && bad(json!({"page": 1_000_000}))
    );
    assert!(bad(json!({"keyword": "k", "extra": "x".repeat(9000)})));
    assert!(
        supplier::parse_payload(&json!({"supplier": "shopee", "rule_id": 4, "sort": "x"})).is_err()
    );
    assert!(supplier::parse_payload(&json!({"rule_id": 4, "sort": "best_selling"})).is_err());
    assert!(
        supplier::parse_payload(&json!({"supplier": "shopee", "sort": "best_selling"})).is_err()
    );
}

fn supplier_job(slug: &str) -> Job {
    test_job(
        "supplier.import",
        json!({"supplier": slug, "rule_id": 3, "keyword": "fone", "sort": "best_selling", "limit": 10, "page": 1}),
    )
}

fn run_supplier_job(
    cfg: &config::Config,
    job: &Job,
    sup: &FakeSupplier,
    stop: &AtomicBool,
) -> Vec<(String, Value)> {
    let api = Fake {
        calls: RefCell::new(vec![]),
    };
    let tg = FakeTg {
        calls: Default::default(),
        fail_second: false,
    };
    process_full(&api, cfg, job, stop, &tg, &tmp_sent("sup"), sup);
    api.calls.into_inner()
}

#[test]
fn supplier_job_end_to_end_completes_with_offers() {
    let sup = nodes_reply(vec![node("1", json!({})), node("2", json!({"itemId": ""}))]);
    let calls = run_supplier_job(
        &test_cfg(SHOPEE_TOML),
        &supplier_job("shopee"),
        &sup,
        &AtomicBool::new(false),
    );
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "/api/worker/jobs/7/complete");
    assert_eq!(calls[0].1["status"], "ok");
    let offers = calls[0].1["result"]["offers"].as_array().unwrap();
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0]["external_id"], "1");
    assert_eq!(offers[0]["price_cents"], 8000);
    assert!(!calls[0].1.to_string().contains("SHOPSECRET"));
}

#[test]
fn supplier_job_fails_for_unknown_supplier_and_api_errors() {
    let sup = nodes_reply(vec![]);
    let calls = run_supplier_job(
        &test_cfg(SHOPEE_TOML),
        &supplier_job("amazon"),
        &sup,
        &AtomicBool::new(false),
    );
    assert_eq!(
        (calls[0].1["status"].clone(), calls[0].1["error"].clone()),
        (json!("failed"), json!("no fetcher for supplier amazon"))
    );
    assert!(sup.seen.lock().unwrap().is_empty());
    let sup = FakeSupplier::json(200, json!({"errors": [{"extensions": {"code": 10020}}]}));
    let calls = run_supplier_job(
        &test_cfg(SHOPEE_TOML),
        &supplier_job("shopee"),
        &sup,
        &AtomicBool::new(false),
    );
    assert_eq!(
        (calls[0].1["status"].clone(), calls[0].1["error"].clone()),
        (json!("failed"), json!("Shopee API error (code 10020)"))
    );
    // known supplier without credentials in this worker
    let calls = run_supplier_job(
        &test_cfg(""),
        &supplier_job("shopee"),
        &nodes_reply(vec![]),
        &AtomicBool::new(false),
    );
    assert_eq!(calls[0].1["status"], "failed");
    // bad payload
    let calls = run_supplier_job(
        &test_cfg(SHOPEE_TOML),
        &test_job("supplier.import", json!({})),
        &nodes_reply(vec![]),
        &AtomicBool::new(false),
    );
    assert_eq!(calls[0].1["status"], "failed");
}

#[test]
fn supplier_job_skips_complete_on_shutdown() {
    let sup = nodes_reply(vec![node("1", json!({}))]);
    let calls = run_supplier_job(
        &test_cfg(SHOPEE_TOML),
        &supplier_job("shopee"),
        &sup,
        &AtomicBool::new(true),
    );
    assert!(calls.is_empty());
}

struct PanicPost;

impl RawPost for PanicPost {
    fn post_raw(&self, _: &str, _: &str, _: &str) -> anyhow::Result<Reply> {
        panic!("boom");
    }
}

#[test]
fn supplier_fetch_panic_fails_the_job_and_worker_survives() {
    let api = Fake {
        calls: RefCell::new(vec![]),
    };
    let tg = FakeTg {
        calls: Default::default(),
        fail_second: false,
    };
    process_full(
        &api,
        &test_cfg(SHOPEE_TOML),
        &supplier_job("shopee"),
        &AtomicBool::new(false),
        &tg,
        &tmp_sent("panic"),
        &PanicPost,
    );
    let calls = api.calls.borrow();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        (calls[0].1["status"].clone(), calls[0].1["error"].clone()),
        (json!("failed"), json!("fetch panicked"))
    );
}

// ------------------------------------------------------------------ supplier.price_sync

use bot_worker::supplier::{ItemOutcome, ItemStatus, PriceLookup};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

const SYNC_TOML: &str =
    "[suppliers.shopee]\napp_id = \"APPID\"\nsecret = \"SHOPSECRET\"\nitem_delay_ms = 0\n";

type Responder = Box<dyn Fn(usize, u64) -> anyhow::Result<Reply> + Send + Sync>;

/// Fake supplier API: answers by (0-based call index, requested itemId) and records every request.
struct PriceFake {
    respond: Responder,
    calls: AtomicUsize,
    seen: std::sync::Mutex<Vec<(String, String, String)>>,
    /// Set on the first call (simulates a stop arriving mid-batch).
    stop_on_call: Option<Arc<AtomicBool>>,
}

impl PriceFake {
    fn new(respond: impl Fn(usize, u64) -> anyhow::Result<Reply> + Send + Sync + 'static) -> Self {
        Self {
            respond: Box::new(respond),
            calls: AtomicUsize::new(0),
            seen: Default::default(),
            stop_on_call: None,
        }
    }

    fn count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

/// The itemId literal the request asked for.
fn requested_id(body: &str) -> u64 {
    let rest = body.split("itemId: ").nth(1).expect("itemId literal");
    rest.chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .unwrap()
}

impl RawPost for PriceFake {
    fn post_raw(&self, url: &str, header: &str, body: &str) -> anyhow::Result<Reply> {
        self.seen
            .lock()
            .unwrap()
            .push((url.into(), header.into(), body.into()));
        if let Some(s) = &self.stop_on_call {
            s.store(true, Ordering::SeqCst);
        }
        let i = self.calls.fetch_add(1, Ordering::SeqCst);
        (self.respond)(i, requested_id(body))
    }
}

fn price_node(id: u64, extra: Value) -> Value {
    let mut n = json!({"itemId": id.to_string(), "priceMin": "80.00", "priceDiscountRate": 20, "periodEndTime": 0});
    for (k, v) in extra.as_object().unwrap() {
        n[k] = v.clone();
    }
    n
}

fn nodes_json(nodes: Vec<Value>) -> anyhow::Result<Reply> {
    reply(
        200,
        &json!({"data": {"productOfferV2": {"nodes": nodes}}}).to_string(),
    )
}

fn ok_price(_: usize, id: u64) -> anyhow::Result<Reply> {
    nodes_json(vec![price_node(id, json!({}))])
}

fn shopee_lookup(fake: &PriceFake, id: u64) -> ItemOutcome {
    shopee::Shopee::new(&test_cfg(SYNC_TOML).suppliers["shopee"]).lookup(fake, NOW, id)
}

fn sync_job_with(lease: u64, items: &[&str]) -> Job {
    let items: Vec<Value> = items.iter().map(|i| json!({"external_id": i})).collect();
    serde_json::from_value(
        json!({"id": 7, "type": "supplier.price_sync", "claim_token": "ct", "lease_seconds": lease,
        "payload": {"supplier": "shopee", "run_id": "2026-10-25T1400", "items": items}}),
    )
    .unwrap()
}

fn sync_job(items: &[&str]) -> Job {
    sync_job_with(120, items)
}

fn run_sync_job(
    cfg_toml: &str,
    job: &Job,
    sup: &PriceFake,
    stop: &AtomicBool,
) -> Vec<(String, Value)> {
    let api = Fake {
        calls: RefCell::new(vec![]),
    };
    let tg = FakeTg {
        calls: Default::default(),
        fail_second: false,
    };
    process_full(
        &api,
        &test_cfg(cfg_toml),
        job,
        stop,
        &tg,
        &tmp_sent("sync"),
        sup,
    );
    api.calls.into_inner()
}

fn statuses(complete: &Value) -> Vec<String> {
    complete["result"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["status"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn price_sync_job_type_needs_complete_credentials() {
    assert!(config::job_types(&test_cfg(SHOPEE_TOML)).contains(&"supplier.price_sync".to_string()));
    assert!(!config::job_types(&test_cfg("")).contains(&"supplier.price_sync".to_string()));
    let half = test_cfg("[suppliers.shopee]\napp_id = \"A\"\n");
    assert!(!config::job_types(&half).contains(&"supplier.price_sync".to_string()));
}

#[test]
fn item_delay_config_default_limit_and_example() {
    assert_eq!(
        test_cfg(SHOPEE_TOML).suppliers["shopee"].item_delay_ms,
        2000
    );
    assert_eq!(test_cfg(SYNC_TOML).suppliers["shopee"].item_delay_ms, 0);
    let parse = |ms: &str| {
        config::parse(
            &format!(
                "base_url = \"http://x\"\n[suppliers.shopee]\napp_id = \"A\"\nsecret = \"S\"\nitem_delay_ms = {ms}\n"
            ),
            None,
            None,
        )
    };
    assert_eq!(
        parse("60000").unwrap().suppliers["shopee"].item_delay_ms,
        60000
    );
    assert!(parse("60001").is_err());
    assert!(parse("-1").is_err());
    // an env-only override keeps the file's delay
    let mut c =
        test_cfg("[suppliers.shopee]\napp_id = \"A\"\nsecret = \"S\"\nitem_delay_ms = 500\n");
    c.apply_supplier_env(|k| (k == "BOT_SHOPEE_SECRET").then(|| "E".to_string()))
        .unwrap();
    assert_eq!(c.suppliers["shopee"].item_delay_ms, 500);
    assert!(config::EXAMPLE.contains("item_delay_ms"));
}

#[test]
fn file_settings_survive_when_credentials_come_only_from_env() {
    let mut c =
        test_cfg("[suppliers.shopee]\nitem_delay_ms = 700\nendpoint = \"http://127.0.0.1:9/g/\"\n");
    assert!(c.suppliers.is_empty());
    c.apply_supplier_env(|k| k.starts_with("BOT_SHOPEE_").then(|| format!("v-{k}")))
        .unwrap();
    assert_eq!(c.suppliers["shopee"].item_delay_ms, 700);
    assert_eq!(
        c.suppliers["shopee"].endpoint.as_deref(),
        Some("http://127.0.0.1:9/g")
    );
    // no table at all => defaults
    let mut d = test_cfg("");
    d.apply_supplier_env(|k| k.starts_with("BOT_SHOPEE_").then(|| format!("v-{k}")))
        .unwrap();
    assert_eq!(
        (
            d.suppliers["shopee"].item_delay_ms,
            d.suppliers["shopee"].endpoint.clone()
        ),
        (2000, None)
    );
    // the range is checked even without credentials in the file
    assert!(
        config::parse(
            "base_url = \"http://x\"\n[suppliers.shopee]\nitem_delay_ms = 70000\n",
            None,
            None
        )
        .is_err()
    );
}

#[test]
fn item_query_uses_an_integer_literal_and_bad_ids_never_reach_it() {
    let q = shopee::item_query(123);
    assert!(q.contains("itemId: 123)"), "{q}");
    assert!(!q.contains('"'), "{q}");
    let long = "1".repeat(19);
    let p = json!({"supplier": "shopee", "run_id": "r", "items": [{"external_id": "1;x"}, {"external_id": ""}, {"external_id": long}, {"external_id": 5}, {}, {"external_id": "42"}, {"external_id": "007"}]});
    let r = supplier::parse_sync_payload(&p).unwrap();
    let ids: Vec<Option<u64>> = r.items.iter().map(|i| i.item_id).collect();
    assert_eq!(ids, vec![None, None, None, None, None, Some(42), Some(7)]);
    // the whole job: only the valid ids make requests, the rest are `error` in place
    let sup = PriceFake::new(ok_price);
    let calls = run_sync_job(
        SYNC_TOML,
        &sync_job(&["1;x", "", &long, "42"]),
        &sup,
        &AtomicBool::new(false),
    );
    assert_eq!(sup.count(), 1);
    assert!(sup.seen.lock().unwrap()[0].2.contains("itemId: 42)"));
    assert_eq!(statuses(&calls[0].1), vec!["error", "error", "error", "ok"]);
    assert_eq!(calls[0].1["result"]["items"][0]["external_id"], "1;x");
}

#[test]
fn sync_payload_validation() {
    let ok = |items: Value| json!({"supplier": "shopee", "run_id": "r", "items": items});
    assert!(supplier::parse_sync_payload(&ok(json!([{"external_id": "1"}]))).is_ok());
    assert!(supplier::parse_sync_payload(&ok(json!([]))).is_err());
    assert!(supplier::parse_sync_payload(&ok(json!(null))).is_err());
    let many = |n: usize| {
        ok(Value::Array(
            (0..n)
                .map(|i| json!({"external_id": (i + 1).to_string()}))
                .collect(),
        ))
    };
    assert!(supplier::parse_sync_payload(&many(50)).is_ok());
    assert!(supplier::parse_sync_payload(&many(51)).is_err());
    assert!(supplier::parse_sync_payload(&json!({"items": [{"external_id": "1"}]})).is_err());
    assert!(
        supplier::parse_sync_payload(&json!({"supplier": " ", "items": [{"external_id": "1"}]}))
            .is_err()
    );
    let mut big = ok(json!([{"external_id": "1"}]));
    big["pad"] = json!("x".repeat(9000));
    assert!(supplier::parse_sync_payload(&big).is_err());
    // run_id only labels the log
    let mut p = ok(json!([{"external_id": "1"}]));
    p["run_id"] = json!("a b\nc;d");
    assert_eq!(supplier::parse_sync_payload(&p).unwrap().run_id, "abcd");
}

#[test]
fn price_sync_signature_covers_the_exact_body_and_uses_now() {
    let sup = PriceFake::new(ok_price);
    shopee_lookup(&sup, 123);
    let (url, header, body) = sup.seen.lock().unwrap()[0].clone();
    assert_eq!(url, "https://open-api.affiliate.shopee.com.br/graphql");
    assert_eq!(body, json!({"query": shopee::item_query(123)}).to_string());
    let sig = shopee::signature("APPID", NOW, &body, "SHOPSECRET");
    assert_eq!(
        header,
        format!("Authorization: SHA256 Credential=APPID, Timestamp={NOW}, Signature={sig}")
    );
    // a later `now` gives a different timestamp and signature
    let sup = PriceFake::new(ok_price);
    shopee::Shopee::new(&test_cfg(SYNC_TOML).suppliers["shopee"]).lookup(&sup, NOW + 5, 123);
    let h2 = sup.seen.lock().unwrap()[0].1.clone();
    assert!(h2.contains(&format!("Timestamp={}", NOW + 5)) && !h2.contains(&sig));
}

#[test]
fn price_sync_ok_prices() {
    let sup = PriceFake::new(ok_price);
    let o = shopee_lookup(&sup, 1);
    assert_eq!(
        (
            o.status,
            o.price_cents,
            o.original_price_cents,
            o.discount_percent
        ),
        (ItemStatus::Ok, Some(8000), Some(10000), Some(20))
    );
    let one = |extra: Value, id: u64| {
        let sup = PriceFake::new(move |_, id| nodes_json(vec![price_node(id, extra.clone())]));
        shopee_lookup(&sup, id)
    };
    for rate in [
        json!(0),
        json!(100),
        json!(150),
        json!(-5),
        json!(null),
        json!("abc"),
    ] {
        let o = one(json!({"priceDiscountRate": rate}), 2);
        assert_eq!(
            (
                o.status,
                o.price_cents,
                o.original_price_cents,
                o.discount_percent
            ),
            (ItemStatus::Ok, Some(8000), None, None)
        );
    }
    let o = one(json!({"priceMin": 19.9, "priceDiscountRate": 1}), 3);
    assert_eq!(
        (o.price_cents, o.original_price_cents, o.discount_percent),
        (Some(1990), Some(2010), Some(1))
    );
    // period not over yet, or no period at all
    assert_eq!(
        one(json!({"periodEndTime": NOW + 1}), 4).status,
        ItemStatus::Ok
    );
    assert_eq!(one(json!({"periodEndTime": 0}), 4).status, ItemStatus::Ok);
    // price outside 1..=4e9 cents, or not a number => error, never ok
    for price in [
        json!("40000001.00"),
        json!(5e9),
        json!("NaN"),
        json!("abc"),
        json!(0.001),
    ] {
        let o = one(json!({"priceMin": price}), 5);
        assert_eq!(
            (o.status, o.price_cents),
            (ItemStatus::Error, None),
            "{o:?}"
        );
    }
    let o = one(json!({"priceMin": "40000000.00"}), 5);
    assert_eq!(
        (o.status, o.price_cents),
        (ItemStatus::Ok, Some(4_000_000_000))
    );
}

#[test]
fn price_sync_not_found_and_unavailable() {
    let empty = PriceFake::new(|_, _| nodes_json(vec![]));
    assert_eq!(shopee_lookup(&empty, 1).status, ItemStatus::NotFound);
    let other = PriceFake::new(|_, id| nodes_json(vec![price_node(id + 1, json!({}))]));
    assert_eq!(shopee_lookup(&other, 1).status, ItemStatus::NotFound);
    let junk = PriceFake::new(|_, _| nodes_json(vec![json!(null)]));
    assert_eq!(shopee_lookup(&junk, 1).status, ItemStatus::NotFound);
    let one = |extra: Value| {
        let sup = PriceFake::new(move |_, id| nodes_json(vec![price_node(id, extra.clone())]));
        let o = shopee_lookup(&sup, 9);
        (
            o.status,
            o.price_cents,
            o.original_price_cents,
            o.discount_percent,
        )
    };
    let none = (ItemStatus::Unavailable, None, None, None);
    assert_eq!(one(json!({"priceMin": 0})), none);
    assert_eq!(one(json!({"priceMin": "0.00"})), none);
    assert_eq!(one(json!({"priceMin": -3})), none);
    assert_eq!(one(json!({"periodEndTime": NOW - 1})), none);
    // the period ending exactly now counts as over
    assert_eq!(one(json!({"periodEndTime": NOW})), none);
}

#[test]
fn missing_price_is_error_not_unavailable() {
    // a schema change that drops priceMin must never look like a product that went away
    let mut no_key = price_node(9, json!({}));
    no_key.as_object_mut().unwrap().remove("priceMin");
    for node in [no_key, price_node(9, json!({"priceMin": null}))] {
        let sup = PriceFake::new(move |_, _| nodes_json(vec![node.clone()]));
        let o = shopee_lookup(&sup, 9);
        assert_eq!(
            (o.status, o.halt, o.price_cents),
            (ItemStatus::Error, false, None)
        );
    }
}

#[test]
fn original_price_above_the_cap_drops_the_discount_too() {
    let sup = PriceFake::new(|_, id| {
        nodes_json(vec![price_node(
            id,
            json!({"priceMin": "39000000.00", "priceDiscountRate": 50}),
        )])
    });
    let o = shopee_lookup(&sup, 1);
    assert_eq!(
        (
            o.status,
            o.price_cents,
            o.original_price_cents,
            o.discount_percent
        ),
        (ItemStatus::Ok, Some(3_900_000_000), None, None)
    );
}

#[test]
fn repeated_external_id_is_looked_up_once() {
    let sup = PriceFake::new(|i, id| {
        if i == 0 {
            nodes_json(vec![])
        } else {
            ok_price(i, id)
        }
    });
    // "007" and "7" are the same number
    let calls = run_sync_job(
        SYNC_TOML,
        &sync_job(&["7", "5", "007", "7", "", "5"]),
        &sup,
        &AtomicBool::new(false),
    );
    assert_eq!(sup.count(), 2);
    let asked: Vec<u64> = sup
        .seen
        .lock()
        .unwrap()
        .iter()
        .map(|s| requested_id(&s.2))
        .collect();
    assert_eq!(asked, vec![7, 5]);
    assert_eq!(
        statuses(&calls[0].1),
        vec!["not_found", "ok", "not_found", "not_found", "error", "ok"]
    );
    let ids: Vec<&str> = calls[0].1["result"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["external_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["7", "5", "007", "7", "", "5"]);
}

#[test]
fn pause_runs_between_requests_with_the_configured_delay() {
    let sleeps = RefCell::new(Vec::new());
    let sleep = |d: Duration| {
        sleeps.borrow_mut().push(d);
        true
    };
    let (now, cancelled, log) = (|| NOW, || false, |_: String| {});
    let env = supplier::SyncEnv {
        now: &now,
        sleep: &sleep,
        cancelled: &cancelled,
        log: &log,
    };
    let cfg = test_cfg(&SYNC_TOML.replace("item_delay_ms = 0", "item_delay_ms = 250"));
    let payload = json!({"supplier": "shopee", "run_id": "r", "items": [{"external_id": "1"}, {"external_id": "2"}, {"external_id": "3"}, {"external_id": "4"}]});
    let sup = PriceFake::new(ok_price);
    let result = supplier::run_price_sync(&cfg, &sup, &payload, &env)
        .unwrap()
        .unwrap();
    assert_eq!(result["items"].as_array().unwrap().len(), 4);
    assert_eq!(*sleeps.borrow(), vec![Duration::from_millis(250); 3]);
    // delay 0: no pause at all
    sleeps.borrow_mut().clear();
    supplier::run_price_sync(
        &test_cfg(SYNC_TOML),
        &PriceFake::new(ok_price),
        &payload,
        &env,
    )
    .unwrap();
    assert!(sleeps.borrow().is_empty());
    // a sleep that reports cancellation ends the batch without a result
    let cancel_sleep = |_: Duration| false;
    let env = supplier::SyncEnv {
        now: &now,
        sleep: &cancel_sleep,
        cancelled: &cancelled,
        log: &log,
    };
    let sup = PriceFake::new(ok_price);
    assert!(
        supplier::run_price_sync(&cfg, &sup, &payload, &env)
            .unwrap()
            .is_none()
    );
    assert_eq!(sup.count(), 1);
}

#[test]
fn price_sync_failures_are_error_never_not_found() {
    let cases: Vec<(&str, PriceFake, bool)> = vec![
        (
            "http 502",
            PriceFake::new(|_, _| reply(502, "<html>")),
            false,
        ),
        (
            "http 500 with nodes",
            PriceFake::new(|_, id| {
                reply(
                    500,
                    &json!({"data": {"productOfferV2": {"nodes": [price_node(id, json!({}))]}}})
                        .to_string(),
                )
            }),
            false,
        ),
        (
            "invalid json",
            PriceFake::new(|_, _| reply(200, "not json")),
            false,
        ),
        (
            "non-object json",
            PriceFake::new(|_, _| reply(200, "[1]")),
            false,
        ),
        (
            "no nodes key",
            PriceFake::new(|_, _| reply(200, "{\"data\":{}}")),
            false,
        ),
        (
            "network",
            PriceFake::new(|_, _| Err(anyhow!("curl: leaked SHOPSECRET and APPID"))),
            false,
        ),
        (
            "other api code",
            PriceFake::new(|_, _| reply(200, r#"{"errors":[{"extensions":{"code":10000}}]}"#)),
            false,
        ),
        (
            "credential 10020",
            PriceFake::new(|_, _| reply(200, r#"{"errors":[{"extensions":{"code":10020}}]}"#)),
            true,
        ),
        (
            "credential 10035",
            PriceFake::new(|_, _| reply(200, r#"{"errors":[{"extensions":{"code":10035}}]}"#)),
            true,
        ),
        (
            "rate limit 10030",
            PriceFake::new(|_, _| reply(200, r#"{"errors":[{"extensions":{"code":10030}}]}"#)),
            true,
        ),
        ("http 429", PriceFake::new(|_, _| reply(429, "")), true),
        (
            "http 429 with errors",
            PriceFake::new(|_, _| reply(429, r#"{"errors":[{"extensions":{"code":10000}}]}"#)),
            true,
        ),
    ];
    for (name, fake, halt) in cases {
        let o = shopee_lookup(&fake, 1);
        assert_eq!(
            (o.status, o.halt, o.price_cents),
            (ItemStatus::Error, halt, None),
            "{name}"
        );
        let note = o.note.unwrap_or_default();
        assert!(
            !note.contains("SHOPSECRET") && !note.contains("APPID"),
            "{name}: {note}"
        );
    }
}

fn nth_item(complete: &Value, i: usize) -> &Value {
    &complete["result"]["items"][i]
}

#[test]
fn rate_limit_at_item_k_stops_the_batch_and_marks_the_rest_error() {
    for limited in [
        Box::new(|_: usize| reply(429, ""))
            as Box<dyn Fn(usize) -> anyhow::Result<Reply> + Send + Sync>,
        Box::new(|_| reply(200, r#"{"errors":[{"extensions":{"code":10030}}]}"#)),
        Box::new(|_| reply(200, r#"{"errors":[{"extensions":{"code":10020}}]}"#)),
    ] {
        let sup = PriceFake::new(move |i, id| if i == 2 { limited(i) } else { ok_price(i, id) });
        let calls = run_sync_job(
            SYNC_TOML,
            &sync_job(&["1", "2", "3", "4", "5"]),
            &sup,
            &AtomicBool::new(false),
        );
        assert_eq!(sup.count(), 3);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].1["status"], "ok");
        assert_eq!(
            statuses(&calls[0].1),
            vec!["ok", "ok", "error", "error", "error"]
        );
        assert_eq!(nth_item(&calls[0].1, 4)["price_cents"], Value::Null);
        assert_eq!(nth_item(&calls[0].1, 0)["price_cents"], 8000);
    }
}

#[test]
fn three_errors_in_a_row_stop_the_batch_but_an_ok_resets_the_count() {
    let down = |i: usize, id: u64| {
        if (1..=3).contains(&i) {
            Err(anyhow!("curl: timeout"))
        } else {
            ok_price(i, id)
        }
    };
    let sup = PriceFake::new(down);
    let calls = run_sync_job(
        SYNC_TOML,
        &sync_job(&["1", "2", "3", "4", "5", "6"]),
        &sup,
        &AtomicBool::new(false),
    );
    assert_eq!(sup.count(), 4);
    assert_eq!(
        statuses(&calls[0].1),
        vec!["ok", "error", "error", "error", "error", "error"]
    );
    // two errors, one ok, two errors: never three in a row
    let flaky = |i: usize, id: u64| {
        if matches!(i, 0 | 1 | 3 | 4) {
            reply(502, "")
        } else {
            ok_price(i, id)
        }
    };
    let sup = PriceFake::new(flaky);
    let calls = run_sync_job(
        SYNC_TOML,
        &sync_job(&["1", "2", "3", "4", "5", "6"]),
        &sup,
        &AtomicBool::new(false),
    );
    assert_eq!(sup.count(), 6);
    assert_eq!(
        statuses(&calls[0].1),
        vec!["error", "error", "ok", "error", "error", "ok"]
    );
}

#[test]
fn price_sync_job_end_to_end_completes_in_payload_order() {
    let sup = PriceFake::new(|_, id| match id {
        20 => nodes_json(vec![]),
        30 => nodes_json(vec![price_node(id, json!({"priceMin": 0}))]),
        _ => nodes_json(vec![price_node(id, json!({}))]),
    });
    let calls = run_sync_job(
        SYNC_TOML,
        &sync_job(&["30", "10", "20"]),
        &sup,
        &AtomicBool::new(false),
    );
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "/api/worker/jobs/7/complete");
    assert_eq!(calls[0].1["status"], "ok");
    assert_eq!(calls[0].1["error"], Value::Null);
    let items = calls[0].1["result"]["items"].as_array().unwrap();
    let ids: Vec<&str> = items
        .iter()
        .map(|i| i["external_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["30", "10", "20"]);
    assert_eq!(
        statuses(&calls[0].1),
        vec!["unavailable", "ok", "not_found"]
    );
    assert_eq!(
        items[1],
        json!({"external_id": "10", "status": "ok", "price_cents": 8000, "original_price_cents": 10000, "discount_percent": 20})
    );
    assert_eq!(
        items[2],
        json!({"external_id": "20", "status": "not_found", "price_cents": null, "original_price_cents": null, "discount_percent": null})
    );
    assert!(
        items
            .iter()
            .all(|i| i.get("affiliate_url").is_none() && i.get("image").is_none())
    );
    // requests in payload order, each with its own literal
    let ids_asked: Vec<u64> = sup
        .seen
        .lock()
        .unwrap()
        .iter()
        .map(|s| requested_id(&s.2))
        .collect();
    assert_eq!(ids_asked, vec![30, 10, 20]);
    let all = calls[0].1.to_string();
    assert!(
        !all.contains("SHOPSECRET") && !all.contains("APPID"),
        "{all}"
    );
    // the final log_tail carries the progress
    let log = calls[0].1["log_tail"].to_string();
    assert!(
        log.contains(
            "price_sync shopee run 2026-10-25T1400: 3/3 ok=1 not_found=1 unavailable=1 error=0"
        ),
        "{log}"
    );
}

#[test]
fn price_sync_job_fails_on_bad_payload_or_supplier_without_requests() {
    let sup = PriceFake::new(ok_price);
    let no_items: Job = serde_json::from_value(json!({"id": 7, "type": "supplier.price_sync", "claim_token": "ct", "payload": {"supplier": "shopee"}})).unwrap();
    let calls = run_sync_job(SYNC_TOML, &no_items, &sup, &AtomicBool::new(false));
    assert_eq!(calls[0].1["status"], "failed");
    let mut unknown = sync_job(&["1"]);
    unknown.payload["supplier"] = json!("amazon");
    let calls = run_sync_job(SYNC_TOML, &unknown, &sup, &AtomicBool::new(false));
    assert_eq!(
        (calls[0].1["status"].clone(), calls[0].1["error"].clone()),
        (
            json!("failed"),
            json!("no price lookup for supplier amazon")
        )
    );
    // known supplier, no credentials in this worker
    let calls = run_sync_job("", &sync_job(&["1"]), &sup, &AtomicBool::new(false));
    assert_eq!(calls[0].1["status"], "failed");
    assert!(!calls[0].1.to_string().contains("SHOPSECRET"));
    let ids: Vec<String> = (1..=51).map(|i| i.to_string()).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let calls = run_sync_job(SYNC_TOML, &sync_job(&refs), &sup, &AtomicBool::new(false));
    assert_eq!(calls[0].1["status"], "failed");
    assert_eq!(sup.count(), 0);
}

#[test]
fn price_sync_full_batch_fits_the_result_limit() {
    let sup = PriceFake::new(ok_price);
    // 18-digit ids with a discount: the largest legitimate entries
    let ids: Vec<String> = (0..50)
        .map(|i| (100_000_000_000_000_000u64 + i).to_string())
        .collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let calls = run_sync_job(SYNC_TOML, &sync_job(&refs), &sup, &AtomicBool::new(false));
    assert_eq!(sup.count(), 50);
    assert_eq!(calls[0].1["status"], "ok");
    assert_eq!(calls[0].1["result"]["items"].as_array().unwrap().len(), 50);
    let size = calls[0].1["result"].to_string().len();
    assert!(size < supplier::RESULT_MAX_BYTES / 2, "{size}");
}

#[test]
fn price_sync_stop_before_start_makes_no_request_and_no_complete() {
    let sup = PriceFake::new(ok_price);
    let calls = run_sync_job(
        SYNC_TOML,
        &sync_job(&["1", "2"]),
        &sup,
        &AtomicBool::new(true),
    );
    assert!(calls.is_empty());
    assert_eq!(sup.count(), 0);
}

#[test]
fn price_sync_panic_fails_the_job_and_worker_survives() {
    let api = Fake {
        calls: RefCell::new(vec![]),
    };
    let tg = FakeTg {
        calls: Default::default(),
        fail_second: false,
    };
    process_full(
        &api,
        &test_cfg(SYNC_TOML),
        &sync_job(&["1"]),
        &AtomicBool::new(false),
        &tg,
        &tmp_sent("syncpanic"),
        &PanicPost,
    );
    let calls = api.calls.borrow();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        (calls[0].1["status"].clone(), calls[0].1["error"].clone()),
        (json!("failed"), json!("fetch panicked"))
    );
}

#[test]
fn pause_between_items_is_cancellable() {
    let stop = Arc::new(AtomicBool::new(false));
    let mut sup = PriceFake::new(ok_price);
    sup.stop_on_call = Some(stop.clone());
    let toml = SYNC_TOML.replace("item_delay_ms = 0", "item_delay_ms = 60000");
    let started = Instant::now();
    let calls = run_sync_job(&toml, &sync_job(&["1", "2", "3"]), &sup, &stop);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(sup.count(), 1);
    assert!(calls.is_empty());
}

/// Backend fake: heartbeat gets `beat`; complete is recorded; `on_beat` can flip the stop flag.
struct BeatApi {
    beat: (u16, &'static str),
    calls: RefCell<Vec<(String, Value)>>,
    on_beat: Box<dyn Fn()>,
}

impl Transport for BeatApi {
    fn request(&self, _method: &str, path: &str, body: Option<&Value>) -> anyhow::Result<Reply> {
        self.calls
            .borrow_mut()
            .push((path.into(), body.cloned().unwrap_or(Value::Null)));
        if path.ends_with("/heartbeat") {
            (self.on_beat)();
            return reply(self.beat.0, self.beat.1);
        }
        reply(200, "{}")
    }
}

/// Runs a slow batch (60 s pause) until the first heartbeat (~5 s) and returns what the backend saw.
fn run_until_heartbeat(
    beat: (u16, &'static str),
    stop: Arc<AtomicBool>,
    flip_stop: bool,
) -> (Vec<(String, Value)>, usize) {
    let s2 = stop.clone();
    let api = BeatApi {
        beat,
        calls: RefCell::new(vec![]),
        on_beat: Box::new(move || {
            if flip_stop {
                s2.store(true, Ordering::SeqCst)
            }
        }),
    };
    let tg = FakeTg {
        calls: Default::default(),
        fail_second: false,
    };
    let sup = PriceFake::new(ok_price);
    let toml = SYNC_TOML.replace("item_delay_ms = 0", "item_delay_ms = 60000");
    // lease 20 s => heartbeat every 5 s
    process_full(
        &api,
        &test_cfg(&toml),
        &sync_job_with(20, &["1", "2", "3"]),
        &stop,
        &tg,
        &tmp_sent("beat"),
        &sup,
    );
    (api.calls.into_inner(), sup.count())
}

#[test]
fn heartbeat_stop_aborts_price_sync_without_complete() {
    let stop = Arc::new(AtomicBool::new(false));
    let started = Instant::now();
    let (calls, requests) = run_until_heartbeat(
        (
            200,
            r#"{"data":{"action":"stop","reason":"bot_disabled","lease_seconds":20}}"#,
        ),
        stop,
        false,
    );
    assert!(started.elapsed() < Duration::from_secs(15));
    assert_eq!(requests, 1);
    assert!(
        calls.iter().all(|c| c.0.ends_with("/heartbeat")),
        "{calls:?}"
    );
    assert_eq!(calls.len(), 1);
}

#[test]
fn heartbeat_409_aborts_price_sync_without_complete() {
    let (calls, requests) =
        run_until_heartbeat((409, "{}"), Arc::new(AtomicBool::new(false)), false);
    assert_eq!(requests, 1);
    assert!(
        calls.iter().all(|c| c.0.ends_with("/heartbeat")),
        "{calls:?}"
    );
}

#[test]
fn heartbeat_log_tail_has_progress_and_no_secrets() {
    // continue at the first heartbeat, then shut the worker down so the test ends
    let (calls, _) = run_until_heartbeat(
        (200, r#"{"data":{"action":"continue","lease_seconds":20}}"#),
        Arc::new(AtomicBool::new(false)),
        true,
    );
    assert_eq!(calls.len(), 1);
    assert!(calls[0].0.ends_with("/heartbeat"));
    let tail = calls[0].1["log_tail"].to_string();
    assert!(
        tail.contains(
            "price_sync shopee run 2026-10-25T1400: 1/3 ok=1 not_found=0 unavailable=0 error=0"
        ),
        "{tail}"
    );
    assert!(
        !tail.contains("SHOPSECRET") && !tail.contains("APPID") && !tail.contains("Authorization"),
        "{tail}"
    );
}
