use super::*;
use std::fs;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("hub-claude-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn head(state: AgentState) -> Head {
    Head {
        pane: "1".into(),
        profile: String::new(),
        state,
        state_ts: 106.0,
        tool: "Bash".into(),
        subagents: 0,
    }
}

fn sum(state: AgentState, snap: Snap, events: &[Event]) -> Claude {
    summarize(head(state), snap, events, 110.0)
}

const EVENTS: &str = r#"{"kind":"request","text":"velho","ts":10}
{"kind":"tool","phase":"explore","tool":"Read","text":"/old","ts":11}
{"kind":"request","text":"implementar login","ts":100}
{"kind":"tool","phase":"explore","tool":"Read","text":"a.rb","ts":101}
{"kind":"tool","phase":"explore","tool":"Grep","text":"b.rb","ts":102}
{"kind":"tool","phase":"explore","tool":"Read","text":"a.rb","ts":103}
{"kind":"tool","phase":"implement","tool":"Edit","text":"auth.rb","ts":104}
{"kind":"test_start","text":"bundle exec rspec","ts":105}
"#;

#[test]
fn map_covers_only_the_last_request() {
    let c = sum(AgentState::Working, Snap::default(), &parse_events(EVENTS));
    assert_eq!(c.request, "implementar login");
    assert_eq!(c.interactions, 2);
    assert_eq!(c.first_ts, Some(10.0));
    assert_eq!(c.request_ts, Some(100.0));
    let kinds: Vec<_> = c.phases.iter().map(|p| (p.phase, p.count)).collect();
    assert_eq!(
        kinds,
        vec![(Phase::Explore, 3), (Phase::Implement, 1), (Phase::Test, 0)]
    );
    // repeated targets count once; the old request's "/old" is not part of the map
    assert_eq!((c.files_read, c.files_changed, c.tools), (2, 1, 3));
    assert_eq!(c.running_test.as_deref(), Some("bundle exec rspec"));
    assert_eq!(c.last_test, None);
}

#[test]
fn a_finished_test_stops_running_and_failures_are_counted() {
    let text = format!(
        "{EVENTS}{}\n",
        r#"{"kind":"tool","phase":"test","tool":"Bash","text":"bundle exec rspec","failed":true,"ts":106}"#
    );
    let c = sum(AgentState::Working, Snap::default(), &parse_events(&text));
    assert_eq!(c.running_test, None);
    let t = c.phases.iter().find(|p| p.phase == Phase::Test).unwrap();
    assert_eq!((t.count, t.failed), (1, 1));
    assert_eq!(
        c.last_test,
        Some(TestRun {
            command: "bundle exec rspec".into(),
            failed: true,
            ts: 106.0
        })
    );
}

#[test]
fn attention_clears_when_the_agent_resumes() {
    let text = format!(
        "{EVENTS}{}\n",
        r#"{"kind":"attention","text":"permissão","ts":106}"#
    );
    let c = sum(AgentState::Attention, Snap::default(), &parse_events(&text));
    assert_eq!(c.attention.as_deref(), Some("permissão"));
    let text = format!(
        "{text}{}\n",
        r#"{"kind":"tool","phase":"shell","tool":"Bash","text":"ls","ts":107}"#
    );
    let c = sum(AgentState::Working, Snap::default(), &parse_events(&text));
    assert_eq!(c.attention, None);
}

#[test]
fn garbage_lines_are_skipped_and_no_events_is_fine() {
    assert_eq!(
        parse_events("not json\n\n{\"kind\":\"stop\",\"ts\":1}\n").len(),
        1
    );
    let c = sum(AgentState::Idle, Snap::default(), &[]);
    assert_eq!(
        (c.request.as_str(), c.interactions, c.phases.len()),
        ("", 0, 0)
    );
    assert!(c.feed.is_empty() && c.activity.iter().all(|n| *n == 0));
}

#[test]
fn the_feed_keeps_the_latest_steps_of_the_current_request() {
    let c = sum(AgentState::Working, Snap::default(), &parse_events(EVENTS));
    let steps: Vec<_> = c
        .feed
        .iter()
        .map(|s| (s.tool.as_str(), s.target.as_str()))
        .collect();
    assert_eq!(
        steps,
        vec![
            ("Read", "a.rb"),
            ("Grep", "b.rb"),
            ("Read", "a.rb"),
            ("Edit", "auth.rb")
        ]
    );
    let many: String = (0..20)
        .map(|i| format!("{{\"kind\":\"tool\",\"phase\":\"shell\",\"tool\":\"Bash\",\"text\":\"c{i}\",\"ts\":{}}}\n", 100 + i))
        .collect();
    let c = sum(AgentState::Working, Snap::default(), &parse_events(&many));
    assert_eq!(c.feed.len(), FEED_STEPS);
    assert_eq!(c.feed.last().unwrap().target, "c19");
}

#[test]
fn activity_buckets_count_tool_calls_by_age_newest_last() {
    // now = 110: ts 101..104 are 6..9 s old (newest bucket); one tool 100 s ago is 3 buckets back
    let text = format!(
        "{EVENTS}{}\n",
        r#"{"kind":"tool","phase":"shell","tool":"Bash","text":"x","ts":10}"#
    );
    let c = sum(AgentState::Working, Snap::default(), &parse_events(&text));
    assert_eq!(c.activity.len(), BUCKETS);
    assert_eq!(c.activity[BUCKETS - 1], 4); // the 4 tools of the request (6..9 s old)
    // the whole session counts, not just the last request: ts 10 and ts 11 ("/old") are ~100 s old = 3 buckets back
    assert_eq!(c.activity[BUCKETS - 1 - 3], 2);
    let c = summarize(
        head(AgentState::Working),
        Snap::default(),
        &parse_events(&text),
        110.0 + 100.0,
    );
    assert_eq!(c.activity.iter().sum::<u32>(), 6);
    // older than the window falls out
    let c = summarize(
        head(AgentState::Working),
        Snap::default(),
        &parse_events(&text),
        110.0 + 5000.0,
    );
    assert_eq!(c.activity.iter().sum::<u32>(), 0);
}

#[test]
fn state_goes_stale_so_a_spinner_never_stays_forever() {
    assert_eq!(AgentState::Completed.effective(5.0), AgentState::Completed);
    assert_eq!(AgentState::Completed.effective(13.0), AgentState::Idle);
    assert_eq!(AgentState::Working.effective(60.0), AgentState::Working);
    assert_eq!(AgentState::Working.effective(301.0), AgentState::Idle);
    assert_eq!(
        AgentState::Attention.effective(9999.0),
        AgentState::Attention
    );
}

#[test]
fn snapshot_fields_parse_and_missing_ones_default() {
    let s = parse_snap(
        r#"{"profile":"PESSOAL","repo":"acme","branch":"main","dirty":2,"commits":4,"stack":["Vue"],"added":1,
        "modified":3,"removed":0,"ins":842,"del":120,"ctx_pct":42,"ctx_used":84000,"ctx_size":200000,"model":"Sonnet 5.5"}"#,
    );
    assert_eq!(
        (
            s.profile.as_str(),
            s.repo.as_str(),
            s.branch.as_str(),
            s.dirty,
            s.commits
        ),
        ("PESSOAL", "acme", "main", 2, 4)
    );
    assert_eq!(
        (s.ins, s.del, s.ctx_pct, s.ctx_size),
        (842, 120, Some(42.0), 200000)
    );
    assert_eq!(s.stack, vec!["Vue"]);
    assert_eq!(parse_snap("lixo"), Snap::default());
}

fn write_pane(d: &Path, pane: &str, state: &str, ts: f64, extra: &str) {
    fs::write(
        d.join(format!("pane-{pane}.state")),
        format!(r#"{{"state":"{state}","ts":{ts},"sid":"s{pane}","tool":"Edit"{extra}}}"#),
    )
    .unwrap();
}

#[test]
fn load_returns_every_session_work_account_first() {
    let d = tmp("load");
    write_pane(&d, "9", "idle", 100.0, r#","profile":"PESSOAL""#);
    write_pane(
        &d,
        "12",
        "working",
        200.0,
        r#","subagents":2,"profile":"EMPRESA""#,
    );
    write_pane(&d, "3", "idle", 150.0, r#","profile":"EMPRESA""#);
    fs::write(
        d.join("pane-12.snap.json"),
        r#"{"repo":"x","branch":"feat"}"#,
    )
    .unwrap();
    fs::write(
        d.join("s12.events.jsonl"),
        "{\"kind\":\"request\",\"text\":\"oi\",\"ts\":150}\n",
    )
    .unwrap();
    let all = load_with(&d, 210.0, None).unwrap();
    let order: Vec<_> = all
        .iter()
        .map(|c| (c.profile.as_str(), c.pane.as_str()))
        .collect();
    assert_eq!(
        order,
        vec![("EMPRESA", "3"), ("EMPRESA", "12"), ("PESSOAL", "9")]
    );
    let c = &all[1];
    assert_eq!(
        (c.state, c.tool.as_str(), c.subagents),
        (AgentState::Working, "Edit", 2)
    );
    assert_eq!((c.snap.branch.as_str(), c.request.as_str()), ("feat", "oi"));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_session_without_profile_is_the_work_account_unless_the_snapshot_says_otherwise() {
    let d = tmp("perfil");
    write_pane(&d, "1", "idle", 100.0, "");
    write_pane(&d, "2", "idle", 100.0, "");
    fs::write(d.join("pane-2.snap.json"), r#"{"profile":"PESSOAL"}"#).unwrap();
    let all = load_with(&d, 110.0, None).unwrap();
    assert_eq!(
        (all[0].profile.as_str(), all[1].profile.as_str()),
        ("EMPRESA", "PESSOAL")
    );
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn panes_tmux_no_longer_has_and_very_old_sessions_are_dropped() {
    let d = tmp("vivos");
    write_pane(&d, "1", "idle", 100.0, "");
    write_pane(&d, "2", "idle", 100.0, "");
    write_pane(&d, "3", "idle", 1.0, "");
    let live: HashSet<String> = ["1".to_string(), "3".to_string()].into();
    let all = load_with(&d, 110.0 + MAX_AGE_SECS, Some(&live)).unwrap();
    assert!(
        all.is_empty(),
        "1 é velha demais, 2 não está no tmux e 3 é velha"
    );
    let all = load_with(&d, 110.0, Some(&live)).unwrap();
    assert_eq!(
        all.iter().map(|c| c.pane.as_str()).collect::<Vec<_>>(),
        vec!["1", "3"]
    );
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn load_without_sessions_is_empty_not_an_error() {
    assert_eq!(
        load_with(
            &std::env::temp_dir().join("hub-claude-nao-existe-xyz"),
            1.0,
            None
        ),
        Ok(Vec::new())
    );
    let d = tmp("vazio");
    assert_eq!(load_with(&d, 1.0, None), Ok(Vec::new()));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn pick_prefers_the_choice_else_the_most_recently_active() {
    let mut a = sum(AgentState::Idle, Snap::default(), &[]);
    let mut b = a.clone();
    a.state_ts = 100.0;
    b.state_ts = 200.0;
    let v = vec![a, b];
    assert_eq!(pick(&v, None), Some(1));
    assert_eq!(pick(&v, Some(0)), Some(0));
    assert_eq!(
        pick(&v, Some(7)),
        Some(1),
        "escolha fora do alcance volta ao mais recente"
    );
    assert_eq!(pick(&[], Some(0)), None);
}

#[test]
fn a_session_id_cannot_point_outside_the_directory() {
    let d = tmp("sid");
    fs::write(
        d.join("pane-1.state"),
        r#"{"state":"idle","ts":1,"sid":"../segredo","tool":""}"#,
    )
    .unwrap();
    fs::write(
        d.parent().unwrap().join("segredo.events.jsonl"),
        "{\"kind\":\"request\",\"text\":\"vazou\",\"ts\":1}\n",
    )
    .unwrap();
    let all = load_with(&d, 2.0, None).unwrap();
    assert_eq!(all[0].request, "");
    let _ = fs::remove_dir_all(&d);
    let _ = fs::remove_file(std::env::temp_dir().join("segredo.events.jsonl"));
}

const HAND_BACK: &str = r#"{"kind":"request","text":"<agent-message from=\"a04dcfd0d21dd5292\">\n[Subagent hand-back] The text below is the final report of a subagent","ts":12}"#;

#[test]
fn a_subagent_hand_back_is_not_the_users_request() {
    let text = [
        r#"{"kind":"request","text":"corrige o login","ts":10}"#,
        r#"{"kind":"tool","phase":"implement","tool":"Edit","text":"a.rb","ts":11}"#,
        HAND_BACK,
        r#"{"kind":"tool","phase":"implement","tool":"Edit","text":"b.rb","ts":13}"#,
    ]
    .join("\n");
    let events = parse_events(&text);
    assert_eq!(
        events.len(),
        3,
        "the hand-back is not an event of the session: {events:?}"
    );
    let c = sum(AgentState::Working, Snap::default(), &events);
    assert_eq!(
        c.request, "corrige o login",
        "the quote stays the real request"
    );
    assert_eq!(c.request_ts, Some(10.0));
    assert_eq!(
        c.interactions, 1,
        "a hand-back is not an interaction of the user"
    );
}

#[test]
fn work_after_a_hand_back_still_belongs_to_the_request_that_started_it() {
    let text = format!(
        "{}\n{}\n{}\n{}\n",
        r#"{"kind":"request","text":"corrige o login","ts":10}"#,
        r#"{"kind":"tool","phase":"implement","tool":"Edit","text":"a.rb","ts":11}"#,
        HAND_BACK,
        r#"{"kind":"tool","phase":"implement","tool":"Edit","text":"b.rb","ts":13}"#,
    );
    let c = sum(AgentState::Working, Snap::default(), &parse_events(&text));
    assert_eq!(
        c.files_changed, 2,
        "both edits are in the map of the real request"
    );
}

#[test]
fn only_a_prompt_that_starts_with_an_injected_tag_is_injected() {
    assert!(is_injected_prompt("<agent-message from=\"x\">oi"));
    assert!(
        is_injected_prompt("  \n<agent-message from=\"x\">oi"),
        "leading blanks do not hide it"
    );
    assert!(
        !is_injected_prompt("explica o que é um <agent-message> no log"),
        "a real request that merely mentions it"
    );
    assert!(
        is_injected_prompt("<task-notification>\n<task-id>bn71027s0</task-id>"),
        "a finished background task"
    );
    assert!(
        is_injected_prompt("\n <task-notification>"),
        "leading blanks do not hide it either"
    );
    assert!(
        !is_injected_prompt("o <task-notification> chegou duas vezes, ajeita isso"),
        "a real request that merely mentions it"
    );
    assert!(!is_injected_prompt(""));
    let real = r#"{"kind":"request","text":"vê o <agent-message> do log","ts":1}"#;
    assert_eq!(parse_events(real).len(), 1);
}

const TASK_NOTICE: &str = r#"{"kind":"request","text":"<task-notification>\n<task-id>bn71027s0</task-id>\n<tool-use-id>toolu_01TY7q</tool-use-id>\n<output-file>/tmp/x/tasks/bn71027s0.output</output-file>","ts":12}"#;

#[test]
fn a_background_task_notice_is_not_the_users_request_either() {
    let text = [
        r#"{"kind":"request","text":"roda o build e me avisa","ts":10}"#,
        r#"{"kind":"tool","phase":"implement","tool":"Edit","text":"a.rb","ts":11}"#,
        TASK_NOTICE,
        r#"{"kind":"tool","phase":"implement","tool":"Edit","text":"b.rb","ts":13}"#,
    ]
    .join("\n");
    let events = parse_events(&text);
    assert_eq!(
        events.len(),
        3,
        "the notice is not an event of the session: {events:?}"
    );
    let c = sum(AgentState::Working, Snap::default(), &events);
    assert_eq!(
        c.request, "roda o build e me avisa",
        "the quote stays the real request"
    );
    assert_eq!(c.interactions, 1);
    assert_eq!(
        c.files_changed, 2,
        "the work after the notice still belongs to the real request"
    );
}
