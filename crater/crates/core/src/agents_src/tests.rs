use super::*;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}
use std::sync::atomic::{AtomicU32, Ordering};

/// Fresh empty directory per test, removed by the caller.
fn scratch() -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "hub-agents-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn lines(raw: &[&str]) -> Vec<String> {
    raw.iter().map(|s| s.to_string()).collect()
}

#[test]
fn claude_convs_reads_title_cwd_agents_and_liveness() {
    let root = scratch();
    let project = root.join("projects/-home-x-repo-app");
    let sub = project.join("sess1/subagents");
    fs::create_dir_all(&sub).unwrap();
    fs::create_dir_all(root.join("sessions")).unwrap();
    fs::write(
        project.join("sess1.jsonl"),
        "{\"type\":\"user\",\"cwd\":\"/home/x/repo/app\",\"message\":{}}\n{\"type\":\"ai-title\",\"aiTitle\":\"Corrigir o login\",\"sessionId\":\"sess1\"}\n",
    )
    .unwrap();
    fs::write(sub.join("agent-a1.meta.json"), r#"{"agentType":"revisor","description":"revisa o diff","model":"sonnet","finished":false}"#).unwrap();
    fs::write(sub.join("agent-a1.jsonl"), "{}\n").unwrap();
    fs::write(
        sub.join("agent-a2.meta.json"),
        r#"{"agentType":"uat","description":"roda testes","finished":true}"#,
    )
    .unwrap();
    fs::write(sub.join("agent-a2.jsonl"), "{}\n").unwrap();
    // one live process (this test's), one leftover whose pid is long gone
    fs::write(
        root.join("sessions/live.json"),
        format!(
            r#"{{"pid":{},"sessionId":"sess1","status":"busy","tmux":"0:@2.%2"}}"#,
            std::process::id()
        ),
    )
    .unwrap();
    fs::write(
        root.join("sessions/dead.json"),
        r#"{"pid":4294967,"sessionId":"sess2","status":"busy"}"#,
    )
    .unwrap();

    let convs = claude_convs(std::slice::from_ref(&root), now_ms());
    assert_eq!(convs.len(), 1);
    let c = &convs[0];
    assert_eq!(
        (c.title.as_str(), c.project.as_str(), c.cwd.as_str()),
        ("Corrigir o login", "app", "/home/x/repo/app")
    );
    assert!(c.live && c.busy && c.active());
    assert_eq!(c.tmux.as_deref(), Some("0:@2.%2"));
    assert_eq!(c.agents.len(), 2);
    assert_eq!(
        (c.agents[0].name.as_str(), c.agents[0].running),
        ("revisor", true),
        "running agents come first"
    );
    assert_eq!(
        (c.agents[1].name.as_str(), c.agents[1].running),
        ("uat", false)
    );
    assert_eq!(c.running_agents(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn claude_convs_drops_old_idle_transcripts_but_keeps_live_ones() {
    let root = scratch();
    let project = root.join("projects/-p");
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(root.join("sessions")).unwrap();
    fs::write(project.join("old.jsonl"), "{}\n").unwrap();
    fs::write(project.join("held.jsonl"), "{}\n").unwrap();
    fs::write(
        root.join("sessions/a.json"),
        format!(
            r#"{{"pid":{},"sessionId":"held","status":"idle"}}"#,
            std::process::id()
        ),
    )
    .unwrap();
    let later = now_ms() + WINDOW_MS + 60_000;
    let convs = claude_convs(std::slice::from_ref(&root), later);
    assert_eq!(
        convs.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
        ["held"]
    );
    assert!(!convs[0].busy, "idle and quiet");
    assert_eq!(
        convs[0].title, "held",
        "no title in the transcript: the id stands in"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn claude_events_cover_prompt_response_tool_and_result() {
    let events = claude_events_from(&lines(&[
        r#"{"type":"user","timestamp":"2026-10-26T12:00:00.000Z","message":{"role":"user","content":"corrija o login"}}"#,
        r#"{"type":"user","isMeta":true,"message":{"content":"<system-reminder>x</system-reminder>"}}"#,
        r#"{"type":"assistant","timestamp":"2026-10-26T12:00:05.000Z","message":{"content":[{"type":"thinking","thinking":""},{"type":"text","text":"Vou ler o arquivo."},{"type":"tool_use","name":"Read","input":{"file_path":"/a.rs"}}]}}"#,
        r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t","content":"fn main() {}","is_error":false}]}}"#,
        r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t","content":[{"type":"text","text":"boom"}],"is_error":true}]}}"#,
        r#"{"type":"user","message":{"content":"<system-reminder>ruído</system-reminder>"}}"#,
        r#"{"type":"mode","mode":"normal"}"#,
        "linha quebrada com \"type\":\"user\" mas sem json",
    ]));
    let got: Vec<(Kind, &str)> = events.iter().map(|e| (e.kind, e.text.as_str())).collect();
    assert_eq!(
        got,
        [
            (Kind::Prompt, "corrija o login"),
            (Kind::Response, "Vou ler o arquivo."),
            (Kind::Tool, r#"Read {"file_path":"/a.rs"}"#),
            (Kind::Result, "fn main() {}"),
            (Kind::Result, "✗ boom"),
        ]
    );
    assert_eq!(events[0].ts_ms, 1_793_016_000_000);
}

#[test]
fn claude_events_keep_only_the_newest_and_cut_long_text() {
    let many: Vec<String> = (0..MAX_EVENTS + 5)
        .map(|i| format!(r#"{{"type":"assistant","message":{{"content":[{{"type":"text","text":"msg {i}"}}]}}}}"#))
        .collect();
    let events = claude_events_from(&many);
    assert_eq!(events.len(), MAX_EVENTS);
    assert_eq!(
        events.last().unwrap().text,
        format!("msg {}", MAX_EVENTS + 4)
    );
    let long = format!(
        r#"{{"type":"assistant","message":{{"content":[{{"type":"text","text":"{}"}}]}}}}"#,
        "é".repeat(TEXT_MAX + 50)
    );
    let text = &claude_events_from(&[long])[0].text;
    assert_eq!(text.chars().count(), TEXT_MAX + 1);
    assert!(text.ends_with('…'));
}

#[test]
fn read_tail_drops_the_partial_first_line() {
    let root = scratch();
    let file = root.join("t.jsonl");
    fs::write(&file, "aaaaaaaa\nbbbb\ncccc\n").unwrap();
    assert_eq!(read_tail(&file, 7).unwrap(), ["cccc"]);
    assert_eq!(
        read_tail(&file, 1000).unwrap(),
        ["aaaaaaaa", "bbbb", "cccc"]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn wsl_path_maps_windows_views_of_wsl() {
    assert_eq!(
        wsl_path("//wsl.localhost/Arch/home/ana/repo/shopee-project"),
        "/home/ana/repo/shopee-project"
    );
    assert_eq!(wsl_path(r"\\wsl.localhost\Arch\home\x"), "/home/x");
    assert_eq!(wsl_path("C:/Repo"), "C:/Repo");
}

const SESSIONS: &str = r#"[
 {"id":"ses_parent","parent_id":null,"title":"Rodapé do site","directory":"//wsl.localhost/Arch/home/ana/repo/shopee-project","agent":"build","model":"{\"id\":\"qwen3-coder\",\"providerID\":\"llamacpp\"}","time_updated":1000000,"open":1},
 {"id":"ses_child","parent_id":"ses_parent","title":"Verificar arquivo (@general subagent)","directory":"C:/x","agent":"general","model":null,"time_updated":990000,"open":0},
 {"id":"ses_orphan","parent_id":"ses_gone","title":"Sessão solta","directory":"C:/Repo","agent":null,"model":"plain-model","time_updated":500000,"open":null}
]"#;

#[test]
fn opencode_convs_nest_child_sessions_as_agents() {
    let convs = opencode_convs(&|_| Ok(SESSIONS.to_string()), 1_000_100).unwrap();
    assert_eq!(convs.len(), 2, "the child is not a conversation of its own");
    let parent = convs.iter().find(|c| c.id == "ses_parent").unwrap();
    assert_eq!(
        (parent.project.as_str(), parent.cwd.as_str()),
        ("shopee-project", "/home/ana/repo/shopee-project")
    );
    assert!(parent.busy && parent.active());
    assert_eq!(parent.agents.len(), 1);
    assert_eq!(
        (parent.agents[0].name.as_str(), parent.agents[0].running),
        ("general", false)
    );
    let orphan = convs.iter().find(|c| c.id == "ses_orphan").unwrap();
    assert!(
        !orphan.busy && orphan.agents.is_empty(),
        "a child whose parent is out of the window stands alone"
    );
    assert_eq!(orphan.project, "Repo");
}

#[test]
fn opencode_open_turn_that_went_silent_is_not_busy() {
    let convs = opencode_convs(&|_| Ok(SESSIONS.to_string()), 1_000_000 + STALE_MS + 1).unwrap();
    assert!(!convs.iter().find(|c| c.id == "ses_parent").unwrap().busy);
}

#[test]
fn opencode_convs_handle_empty_output_and_errors() {
    assert!(
        opencode_convs(&|_| Ok(String::new()), 0)
            .unwrap()
            .is_empty()
    );
    assert!(opencode_convs(&|_| Err("sqlite3 não encontrado no PATH".into()), 0).is_err());
    assert!(opencode_convs(&|_| Ok("não é json".into()), 0).is_err());
}

#[test]
fn opencode_events_turn_parts_into_stream_oldest_first() {
    let newest_first = r#"[
     {"ts":3,"role":"assistant","type":"text","text":"Pronto.","tool":null,"status":null,"input":null,"output":null},
     {"ts":2,"role":"assistant","type":"tool","text":null,"tool":"edit","status":"completed","input":"{\"filePath\":\"/a.vue\"}","output":"Edit applied"},
     {"ts":2,"role":"assistant","type":"step-start","text":null,"tool":null,"status":null,"input":null,"output":null},
     {"ts":1,"role":"user","type":"text","text":"adicione o contato","tool":null,"status":null,"input":null,"output":null}
    ]"#;
    let events = opencode_events(
        &|sql| {
            assert!(sql.contains("'ses_1'"));
            Ok(newest_first.to_string())
        },
        "ses_1",
    )
    .unwrap();
    let got: Vec<(Kind, &str)> = events.iter().map(|e| (e.kind, e.text.as_str())).collect();
    assert_eq!(
        got,
        [
            (Kind::Prompt, "adicione o contato"),
            (Kind::Tool, r#"edit {"filePath":"/a.vue"}"#),
            (Kind::Result, "Edit applied"),
            (Kind::Response, "Pronto."),
        ]
    );
}

#[test]
fn opencode_events_refuse_an_id_that_could_inject_sql() {
    let never = |_: &str| -> Result<String, String> { panic!("must not query") };
    assert!(opencode_events(&never, "x'; drop table session; --").is_err());
    assert!(opencode_events(&never, "").is_err());
}

#[test]
fn tmux_jump_rejects_malformed_specs() {
    // outside tmux the first check fails; inside, the format check does — either way an Err
    assert!(tmux_jump("sem-formato").is_err());
}
