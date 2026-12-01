use super::*;

#[test]
fn config_defaults_and_steps() {
    let mut c = Config::default();
    assert!(c.ativo && c.fim_fixo);
    c.step("ativo", 1);
    assert!(!c.ativo);
    c.step("turno_minimo", 1);
    assert_eq!(c.turno_minimo, 20);
    c.set_number("intervalo", 1);
    assert_eq!(c.intervalo, 5, "clamped to the field range");
    assert_eq!(c.show("ativo"), "desligado");
    assert_eq!(c.show("turno_minimo"), "20");
}

#[test]
fn config_partial_file_keeps_defaults() {
    let c: Config = toml::from_str("progresso = false").unwrap();
    assert!(!c.progresso && c.fim && c.turno_minimo == 15);
}

#[test]
fn live_progress_and_percent() {
    let mut l = Live {
        running: true,
        start: 100.0,
        ..Default::default()
    };
    assert_eq!(l.percent(), None, "no task list, no percent");
    for (k, s) in [
        ("1", "completed"),
        ("2", "in_progress"),
        ("3", "pending"),
        ("4", "deleted"),
    ] {
        l.tasks.insert(k.into(), s.into());
    }
    assert_eq!(l.progress(), (1, 3));
    assert_eq!(l.percent(), Some(33));
    assert_eq!(l.elapsed(160.0), 60.0);
    l.running = false;
    l.end = 130.0;
    assert_eq!(l.elapsed(999.0), 30.0);
    assert_eq!(l.state(), "terminou");
}

#[test]
fn live_reads_dir_running_first() {
    let dir = std::env::temp_dir().join(format!("toasts-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("a.json"),
        r#"{"project":"lojinha","running":false,"start":200}"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("b.json"),
        r#"{"project":"acme","running":true,"start":100,"nid":3}"#,
    )
    .unwrap();
    std::fs::write(dir.join("c.json"), "quebrado").unwrap();
    let l = live(&dir);
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(l.len(), 2);
    assert_eq!(
        (l[0].session.as_str(), l[0].project.as_str()),
        ("b", "acme")
    );
}

#[test]
fn history_newest_first_skips_bad_lines() {
    let h = parse_history("{\"ts\":1,\"title\":\"a\"}\nlixo\n{\"ts\":2,\"title\":\"b\"}\n");
    assert_eq!(
        h.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(),
        ["b", "a"]
    );
}

#[test]
fn durations() {
    assert_eq!(fmt_dur(45.0), "45s");
    assert_eq!(fmt_dur(192.0), "3m12s");
    assert_eq!(fmt_dur(3900.0), "1h05m");
}
