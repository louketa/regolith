use super::*;
use bot_worker::http::Reply;
use serde_json::Value;

struct Fake(Vec<(&'static str, u16, &'static str)>);

impl Transport for Fake {
    fn request(&self, method: &str, path: &str, _: Option<&Value>) -> anyhow::Result<Reply> {
        let key = format!("{method} {path}");
        let (_, status, body) = self
            .0
            .iter()
            .find(|(k, ..)| key.starts_with(k))
            .copied()
            .unwrap_or(("", 404, "{}"));
        Ok(Reply {
            status,
            body: body.into(),
        })
    }
}

fn tmp(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("hub-login-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn secret_reader_handles_backspace_and_abort() {
    assert_eq!(read_secret(&mut &b"abc\n"[..]).unwrap(), "abc");
    assert_eq!(read_secret(&mut &b"abx\x7fc\r"[..]).unwrap(), "abc");
    assert_eq!(
        read_secret(&mut "senhá\u{7f}a\n".as_bytes()).unwrap(),
        "senha"
    );
    assert!(read_secret(&mut &b"ab\x03"[..]).is_err());
    assert!(read_secret(&mut &b"\x04"[..]).is_err());
    assert!(read_secret(&mut &b"abc"[..]).is_err());
}

#[test]
fn env_file_defaults_to_prod_and_errors_clearly() {
    let d = tmp("envfile");
    let e = env_file(&d, None).unwrap_err().to_string();
    assert!(
        e.contains("\"prod\"") && e.contains("bots-prod.toml"),
        "{e}"
    );
    std::fs::write(d.join("bots-prod.toml"), "").unwrap();
    assert_eq!(env_file(&d, None).unwrap(), d.join("bots-prod.toml"));
    assert!(env_file(&d, Some("local")).is_err());
}

#[test]
fn login_saves_token_without_leaking_it() {
    let d = tmp("save");
    let p = d.join("bots-prod.toml");
    std::fs::write(&p, "base_url = \"https://x.io\"\n# admin_token = \"<x>\"\n").unwrap();
    let anon = Fake(vec![(
        "POST /api/login",
        200,
        r#"{"data":{"user":{},"token":"9|sekret"}}"#,
    )]);
    let authed =
        |_: &str| -> Box<dyn Transport> { Box::new(Fake(vec![("GET /api/admin", 200, "{}")])) };
    let msg = login_and_save(&p, &anon, &authed, "a@b.c", "pw").unwrap();
    assert_eq!(msg, format!("Login ok, token salvo em {}", p.display()));
    assert!(!msg.contains("sekret"));
    let cfg = config::load(&p).unwrap();
    assert_eq!(cfg.admin_token.as_deref(), Some("9|sekret"));
}

#[test]
fn refused_login_leaves_file_untouched() {
    let d = tmp("refuse");
    let p = d.join("bots-prod.toml");
    std::fs::write(&p, "base_url = \"https://x.io\"\n").unwrap();
    let anon = Fake(vec![(
        "POST /api/login",
        200,
        r#"{"data":{"token":"9|sekret"}}"#,
    )]);
    let authed = |_: &str| -> Box<dyn Transport> {
        Box::new(Fake(vec![(
            "GET /api/admin",
            403,
            r#"{"message":"Esta ação não é autorizada."}"#,
        )]))
    };
    let e = login_and_save(&p, &anon, &authed, "a@b.c", "pw")
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("não é autorizada") && !e.contains("sekret"),
        "{e}"
    );
    assert_eq!(
        std::fs::read_to_string(&p).unwrap(),
        "base_url = \"https://x.io\"\n"
    );
    assert!(login_and_save(&p, &anon, &authed, "", "pw").is_err());
}
