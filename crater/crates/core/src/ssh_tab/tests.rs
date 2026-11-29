use super::*;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

const CONFIG: &str = r#"
[acme-qa]
name = "Acme — QA"
description = "ubuntu@qa (AWS)"
args = ["-o", "IdentitiesOnly=yes", "-i", "~/repo/qa.pem", "ubuntu@qa.example.com"]

[prod-box]
args = ["prod-box"]
"#;

fn press(tab: &mut SshTab, code: KeyCode) -> Option<usize> {
    tab.on_key(KeyEvent::from(code))
}

fn tmp(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("crater-ssh-{}-{tag}.toml", std::process::id()))
}

fn entry(id: &str) -> SshEntry {
    SshEntry {
        id: id.into(),
        name: id.into(),
        description: String::new(),
        args: vec![id.into()],
    }
}

#[test]
fn entries_keep_the_file_order_expand_the_home_and_default_the_name_to_the_id() {
    let entries = parse(CONFIG, Path::new("/home/x")).unwrap();
    let ids: Vec<_> = entries.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["acme-qa", "prod-box"]);
    assert_eq!(entries[0].name, "Acme — QA");
    assert_eq!(
        entries[0].args,
        [
            "-o",
            "IdentitiesOnly=yes",
            "-i",
            "/home/x/repo/qa.pem",
            "ubuntu@qa.example.com"
        ]
    );
    assert_eq!(
        (entries[1].name.as_str(), entries[1].description.as_str()),
        ("prod-box", "")
    );
}

#[test]
fn an_entry_without_arguments_is_an_error_that_names_it() {
    for bad in [
        "[a]\nname = \"x\"\n",
        "[a]\nargs = []\n",
        "[a]\nargs = \"nao-e-lista\"\n",
    ] {
        let err = parse(bad, Path::new("/h")).unwrap_err();
        assert!(err.contains('a'), "{err}");
    }
    assert!(parse("isto nao e toml", Path::new("/h")).is_err());
}

#[test]
fn j_and_k_move_and_wrap_and_enter_returns_the_selected_index() {
    let mut tab = SshTab {
        entries: vec![entry("a"), entry("b")],
        ..SshTab::default()
    };
    assert_eq!(press(&mut tab, KeyCode::Enter), Some(0));
    press(&mut tab, KeyCode::Char('j'));
    assert_eq!(tab.selected, 1);
    press(&mut tab, KeyCode::Down);
    assert_eq!(tab.selected, 0, "wraps past the end");
    press(&mut tab, KeyCode::Char('k'));
    assert_eq!(
        (tab.selected, press(&mut tab, KeyCode::Enter)),
        (1, Some(1))
    );
    // nothing to open, nothing to move
    let mut empty = SshTab::default();
    assert_eq!(press(&mut empty, KeyCode::Enter), None);
    press(&mut empty, KeyCode::Char('j'));
    assert_eq!(empty.selected, 0);
}

#[test]
fn a_missing_file_is_an_empty_list_and_a_broken_one_an_error_and_r_reloads() {
    let missing = SshTab::load(&tmp("nao-existe"), Path::new("/h"));
    assert!(missing.entries.is_empty() && missing.error.is_none());

    let path = tmp("quebrado");
    std::fs::write(&path, "[a]\n").unwrap();
    let broken = SshTab::load(&path, Path::new("/h"));
    assert!(broken.entries.is_empty() && broken.error.is_some());

    std::fs::write(&path, "[a]\nargs = [\"a\"]\n").unwrap();
    let mut tab = SshTab::load(&path, Path::new("/h"));
    assert_eq!(tab.entries.len(), 1);
    std::fs::write(&path, "[a]\nargs = [\"a\"]\n[b]\nargs = [\"b\"]\n").unwrap();
    press(&mut tab, KeyCode::Char('r'));
    assert_eq!(tab.entries.len(), 2, "r rereads the file");
    let _ = std::fs::remove_file(&path);
}
