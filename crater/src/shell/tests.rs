use super::*;

#[test]
fn popup_is_centered_and_fits_small_screens() {
    let area = Rect::new(0, 0, 100, 40);
    let r = rect(area);
    assert_eq!((r.width, r.height), (80, 28));
    assert_eq!((r.x, r.y), (10, 6));
    let inner = body(area);
    assert_eq!((inner.width, inner.height), (78, 26));
    let tiny = Rect::new(0, 0, 30, 8);
    let r = rect(tiny);
    assert!(r.width <= 30 && r.height <= 8);
}

/// Runs the rcfile's prompt pieces in a throwaway HOME against a real repo.
fn prompt_in(dir: &Path, home: &Path) -> String {
    let rc = home.join("shell.bashrc");
    std::fs::write(&rc, RCFILE).unwrap();
    let script = format!(
        "source '{}'; cd '{}'; __hub_prompt; printf '%s' \"$PS1\"",
        rc.display(),
        dir.display()
    );
    let out = std::process::Command::new("bash")
        .args(["-c", &script])
        .env("HOME", home)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn git(dir: &Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

#[test]
fn the_prompt_shows_the_branch_and_whether_the_tree_is_dirty() {
    let tmp = std::env::temp_dir().join(format!("hub-shell-prompt-{}", std::process::id()));
    let (home, repo, plain) = (tmp.join("home"), tmp.join("repo"), tmp.join("plain"));
    for d in [&home, &repo, &plain] {
        std::fs::create_dir_all(d).unwrap();
    }
    git(&repo, &["init", "-q", "-b", "main"]);
    assert!(prompt_in(&repo, &home).contains("(main)"), "clean repo");
    std::fs::write(repo.join("a.txt"), "x").unwrap();
    assert!(
        prompt_in(&repo, &home).contains("(main*)"),
        "untracked file = dirty"
    );
    // outside a repo the prompt has no branch part
    assert!(!prompt_in(&plain, &home).contains('('));
    // a hostile branch name is text: it must not run anything when the prompt is expanded
    git(&repo, &["checkout", "-q", "-b", "x$(touch-pwned)"]);
    let ps1 = prompt_in(&repo, &home);
    assert!(ps1.contains("\\$(touch-pwned)"), "{ps1}");
    let _ = std::fs::remove_dir_all(&tmp);
}
