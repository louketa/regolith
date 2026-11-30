use super::*;

const SHORT: Duration = Duration::from_secs(5);

fn manifest(extra: &str) -> Manifest {
    Manifest::parse(&format!("name = \"T\"\nsource = \"true\"\n{extra}")).unwrap()
}

#[test]
fn lines_become_single_cell_rows() {
    let out = parse_output("a\n\nb\n", Format::Lines, &[]).unwrap();
    assert_eq!(
        out.rows.iter().map(|r| r.raw.as_str()).collect::<Vec<_>>(),
        ["a", "b"]
    );
}

#[test]
fn tsv_splits_cells() {
    let out = parse_output(
        "web\tUp\nlb\tExited\n",
        Format::Tsv,
        &["name".into(), "status".into()],
    )
    .unwrap();
    assert_eq!(out.rows[1].cells, ["lb", "Exited"]);
}

#[test]
fn json_array_and_ndjson_both_work_and_derive_columns() {
    let array = parse_output(
        r#"[{"Name":"web","N":2},{"Name":"db","N":null}]"#,
        Format::Json,
        &[],
    )
    .unwrap();
    assert_eq!(array.columns, ["Name", "N"]);
    assert_eq!(array.rows[0].cells, ["web", "2"]);
    assert_eq!(array.rows[1].cells, ["db", ""]);
    let nd = parse_output(
        "{\"Name\":\"a\"}\n{\"Name\":\"b\"}\n",
        Format::Json,
        &["Name".into()],
    )
    .unwrap();
    assert_eq!(nd.rows.len(), 2);
    assert!(parse_output("[1,2]", Format::Json, &[]).is_err());
}

#[test]
fn manifest_rejects_reserved_and_duplicate_keys() {
    let reserved = "name = \"T\"\nsource = \"true\"\n[[actions]]\nkey = \"q\"\nlabel = \"x\"\nrun = \"true\"\n";
    assert!(Manifest::parse(reserved).unwrap_err().contains("reservada"));
    let dup = "name = \"T\"\nsource = \"true\"\n[[actions]]\nkey = \"d\"\nlabel = \"a\"\nrun = \"true\"\n[[actions]]\nkey = \"d\"\nlabel = \"b\"\nrun = \"true\"\n";
    assert!(Manifest::parse(dup).unwrap_err().contains("repetida"));
}

#[test]
fn fetch_runs_source_in_cwd() {
    assert!(manifest("cwd = \"/tmp\"\n").cwd.is_some());
    let m = Manifest::parse("name = \"T\"\nsource = \"pwd\"\ncwd = \"/tmp\"\n").unwrap();
    assert_eq!(fetch_with(&m, SHORT).unwrap().rows[0].raw, "/tmp");
}

#[test]
fn failing_source_reports_code_and_stderr() {
    let m = Manifest::parse("name = \"T\"\nsource = \"echo boom >&2; exit 4\"\n").unwrap();
    assert_eq!(fetch_with(&m, SHORT).unwrap_err(), "código 4: boom");
}

#[test]
fn slow_source_times_out_and_is_killed() {
    let m = Manifest::parse("name = \"T\"\nsource = \"sleep 30\"\n").unwrap();
    let started = Instant::now();
    assert!(
        fetch_with(&m, Duration::from_millis(300))
            .unwrap_err()
            .contains("tempo esgotado")
    );
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn action_gets_row_through_env_not_through_the_shell_string() {
    let m = Manifest::parse(
        "name = \"T\"\nsource = \"true\"\ncolumns = [\"name\", \"state\"]\n[[actions]]\nkey = \"e\"\nlabel = \"echo\"\nrun = 'echo \"$FIELD_NAME|$COL_2\"'\n",
    )
    .unwrap();
    // a hostile cell must stay data
    let row = Row {
        cells: vec!["$(touch /tmp/crater-pwned); x".into(), "Up".into()],
        raw: "r".into(),
    };
    let msg = run_action_with(&m, &m.actions[0], Some(&row), SHORT).unwrap();
    assert_eq!(msg, "echo: $(touch /tmp/crater-pwned); x|Up");
    assert!(!Path::new("/tmp/crater-pwned").exists());
}

#[test]
fn failing_action_is_an_error_with_its_label() {
    let m = Manifest::parse(
        "name = \"T\"\nsource = \"true\"\n[[actions]]\nkey = \"f\"\nlabel = \"fail\"\nrun = \"exit 2\"\n",
    )
    .unwrap();
    assert_eq!(
        run_action_with(&m, &m.actions[0], None, SHORT).unwrap_err(),
        "fail: saiu com código 2"
    );
}

#[test]
fn load_dir_sorts_and_keeps_broken_manifests_visible() {
    let dir = std::env::temp_dir().join(format!("crater-dyn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("b.toml"), "name = \"B\"\nsource = \"true\"\n").unwrap();
    std::fs::write(dir.join("a.toml"), "name = \"A\"\n").unwrap(); // missing source
    std::fs::write(dir.join("notes.txt"), "ignored").unwrap();
    let loaded = load_dir(&dir);
    assert_eq!(loaded.len(), 2);
    assert_eq!(
        loaded[0].as_ref().err().map(|e| e.file.as_str()),
        Some("a.toml")
    );
    assert_eq!(loaded[1].as_ref().ok().map(|m| m.name.as_str()), Some("B"));
    assert!(load_dir(&dir.join("missing")).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn row_output_gets_the_row_and_keeps_stderr() {
    let m = manifest(
        "columns = [\"nome\"]\noutput = 'echo \"log de $FIELD_NOME\"; echo falhou >&2; exit 1'",
    );
    let row = Row {
        cells: vec!["build".into()],
        raw: "build".into(),
    };
    assert_eq!(m.row_output(&row).unwrap(), "log de build\nfalhou");
    assert!(manifest("").row_output(&row).is_err());
}
