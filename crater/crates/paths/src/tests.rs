use super::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

/// A throwaway fake `$HOME`; never the real one.
fn fake_home() -> PathBuf {
    let h = std::env::temp_dir().join(format!(
        "paths-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&h);
    fs::create_dir_all(h.join(".config")).unwrap();
    h
}

#[test]
fn fresh_machine_uses_regolith() {
    let h = fake_home();
    assert_eq!(config_dir(&h), h.join(".config/regolith"));
    assert_eq!(cache_dir(&h), h.join(".cache/regolith"));
    assert_eq!(data_dir(&h), h.join(".local/share/regolith"));
}

#[test]
fn only_regolith_exists_uses_it() {
    let h = fake_home();
    fs::create_dir_all(h.join(".config/regolith")).unwrap();
    assert_eq!(config_dir(&h), h.join(".config/regolith"));
}

#[test]
fn only_oxid_moon_exists_uses_it() {
    let h = fake_home();
    fs::create_dir_all(h.join(".config/oxid-moon")).unwrap();
    assert_eq!(config_dir(&h), h.join(".config/oxid-moon"));
}

#[test]
fn only_hub_tui_exists_uses_it() {
    let h = fake_home();
    fs::create_dir_all(h.join(".config/hub-tui")).unwrap();
    assert_eq!(config_dir(&h), h.join(".config/hub-tui"));
}

#[test]
fn oxid_moon_beats_hub_tui_when_both_are_legacy() {
    let h = fake_home();
    fs::create_dir_all(h.join(".config/hub-tui")).unwrap();
    fs::create_dir_all(h.join(".config/oxid-moon")).unwrap();
    assert_eq!(config_dir(&h), h.join(".config/oxid-moon"));
}

#[test]
fn regolith_wins_over_every_legacy_folder() {
    let h = fake_home();
    fs::create_dir_all(h.join(".config/hub-tui")).unwrap();
    fs::create_dir_all(h.join(".config/oxid-moon")).unwrap();
    fs::create_dir_all(h.join(".config/regolith")).unwrap();
    assert_eq!(config_dir(&h), h.join(".config/regolith"));
}

#[test]
fn migrate_renames_keeps_mode_600_and_links_every_old_name() {
    let h = fake_home();
    let old = h.join(".config/oxid-moon");
    fs::create_dir_all(&old).unwrap();
    let token = old.join("bots.toml");
    fs::write(&token, "x").unwrap();
    fs::set_permissions(&token, fs::Permissions::from_mode(0o600)).unwrap();

    migrate(&h);

    let new = h.join(".config/regolith");
    assert!(new.is_dir());
    let mode = fs::metadata(new.join("bots.toml"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
    assert_eq!(fs::read_link(&old).unwrap(), PathBuf::from("regolith"));
    assert_eq!(
        fs::read_link(h.join(".config/hub-tui")).unwrap(),
        PathBuf::from("regolith")
    );
    assert!(
        old.join("bots.toml").exists(),
        "old name still reaches the files through the link"
    );
    assert_eq!(config_dir(&h), new);
}

#[test]
fn migrate_moves_a_machine_that_still_has_only_hub_tui() {
    let h = fake_home();
    fs::create_dir_all(h.join(".config/hub-tui")).unwrap();
    fs::write(h.join(".config/hub-tui/ssh.toml"), "x").unwrap();
    migrate(&h);
    assert!(h.join(".config/regolith/ssh.toml").is_file());
    assert_eq!(
        fs::read_link(h.join(".config/hub-tui")).unwrap(),
        PathBuf::from("regolith")
    );
    assert_eq!(
        fs::read_link(h.join(".config/oxid-moon")).unwrap(),
        PathBuf::from("regolith")
    );
}

#[test]
fn migrate_keeps_an_old_link_that_already_exists() {
    // this machine: oxid-moon is the real folder and hub-tui already points at it
    let h = fake_home();
    fs::create_dir_all(h.join(".config/oxid-moon")).unwrap();
    std::os::unix::fs::symlink("oxid-moon", h.join(".config/hub-tui")).unwrap();
    migrate(&h);
    assert!(h.join(".config/regolith").is_dir());
    assert_eq!(
        fs::read_link(h.join(".config/hub-tui")).unwrap(),
        PathBuf::from("oxid-moon")
    );
    assert!(
        h.join(".config/hub-tui").exists(),
        "the old chain still resolves to the real folder"
    );
}

#[test]
fn migrate_is_idempotent() {
    let h = fake_home();
    fs::create_dir_all(h.join(".config/oxid-moon")).unwrap();
    migrate(&h);
    migrate(&h);
    assert_eq!(
        fs::read_link(h.join(".config/oxid-moon")).unwrap(),
        PathBuf::from("regolith")
    );
    assert!(h.join(".config/regolith").is_dir());
}

#[test]
fn migrate_leaves_both_alone_when_regolith_already_exists() {
    let h = fake_home();
    fs::create_dir_all(h.join(".config/oxid-moon")).unwrap();
    fs::write(h.join(".config/oxid-moon/a"), "old").unwrap();
    fs::create_dir_all(h.join(".config/regolith")).unwrap();
    migrate(&h);
    assert!(
        h.join(".config/oxid-moon")
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_dir()
    );
    assert!(h.join(".config/oxid-moon/a").exists());
}

#[test]
fn migrate_without_legacy_folder_does_nothing() {
    let h = fake_home();
    migrate(&h);
    assert!(!h.join(".config/regolith").exists());
    assert!(h.join(".config/oxid-moon").symlink_metadata().is_err());
    assert!(h.join(".config/hub-tui").symlink_metadata().is_err());
}

#[test]
fn migrate_covers_cache_and_data_too() {
    let h = fake_home();
    fs::create_dir_all(h.join(".cache/oxid-moon")).unwrap();
    fs::create_dir_all(h.join(".local/share/hub-tui/daily")).unwrap();
    migrate(&h);
    assert!(h.join(".cache/regolith").is_dir());
    assert!(h.join(".local/share/regolith/daily").is_dir());
}

#[test]
fn machine_layer_owns_its_files_and_shares_the_rest() {
    let h = fake_home();
    let base = h.join(".config/regolith");
    fs::create_dir_all(base.join("configuracoes")).unwrap();
    fs::write(base.join("configuracoes/wtf.toml"), "comum").unwrap();
    fs::write(base.join("configuracoes/settings.toml"), "comum").unwrap();
    // sem a camada da máquina, tudo vem da pasta comum
    assert_eq!(
        conf_file(&h, "settings.toml"),
        base.join("configuracoes/settings.toml")
    );
    fs::create_dir_all(base.join("maquina")).unwrap();
    // com ela: settings.toml é sempre da máquina, mesmo antes de existir; o resto continua comum
    assert_eq!(
        conf_file(&h, "settings.toml"),
        base.join("maquina/settings.toml")
    );
    assert_eq!(
        conf_file(&h, "wtf.toml"),
        base.join("configuracoes/wtf.toml")
    );
    // um arquivo comum que a máquina sobrescreve passa a vir dela
    fs::write(base.join("maquina/wtf.toml"), "minha").unwrap();
    assert_eq!(conf_file(&h, "wtf.toml"), base.join("maquina/wtf.toml"));
}
