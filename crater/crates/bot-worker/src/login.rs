//! `POST /api/login` for the hub's `bots-login`: returns the Sanctum bearer token (`data.token`)
//! of an admin. Nothing here prints or logs the password or the token.

use crate::http::{Reply, Transport};
use serde_json::{Value, json};

/// Friendly text for a failed API reply (Laravel's `message`, or the first validation error).
pub fn api_error(r: &Reply) -> String {
    let v: Value = serde_json::from_str(&r.body).unwrap_or(Value::Null);
    let first = v["errors"]
        .as_object()
        .and_then(|e| e.values().next())
        .and_then(|a| a[0].as_str());
    match (r.status, first.or(v["message"].as_str())) {
        (429, _) => "muitas tentativas de login; aguarde um pouco e tente de novo".into(),
        (s, Some(m)) => format!("{s}: {m}"),
        (s, None) => format!("http {s}"),
    }
}

/// Logs in and checks the user is an admin before returning the token.
/// `authed` builds a transport that sends the given token as bearer.
pub fn login(
    anon: &dyn Transport,
    authed: &dyn Fn(&str) -> Box<dyn Transport>,
    email: &str,
    password: &str,
) -> anyhow::Result<String> {
    // remember=true: 30-day token instead of 12 h
    let reply = anon.post(
        "/api/login",
        &json!({"email": email, "password": password, "remember": true}),
    )?;
    if reply.status != 200 {
        anyhow::bail!("{}", api_error(&reply));
    }
    let v: Value = serde_json::from_str(&reply.body)
        .map_err(|_| anyhow::anyhow!("resposta inválida do servidor"))?;
    let token = v["data"]["token"]
        .as_str()
        .filter(|t| !t.is_empty())
        .ok_or_else(|| anyhow::anyhow!("resposta sem token"))?
        .to_string();
    let api = authed(&token);
    let probe = api.get("/api/admin/bot-projects?per_page=1")?;
    if probe.status != 200 {
        let _ = api.post("/api/logout", &json!({})); // do not leave a useless token behind
        anyhow::bail!("{} (o usuário precisa ser admin)", api_error(&probe));
    }
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    type Call = (String, String, Option<Value>);
    type Calls = Arc<Mutex<Vec<Call>>>;

    struct Fake {
        routes: Vec<(&'static str, u16, &'static str)>,
        calls: Calls,
    }

    impl Transport for Fake {
        fn request(&self, method: &str, path: &str, body: Option<&Value>) -> anyhow::Result<Reply> {
            self.calls
                .lock()
                .unwrap()
                .push((method.into(), path.into(), body.cloned()));
            let key = format!("{method} {path}");
            let (_, status, b) = self
                .routes
                .iter()
                .find(|(k, ..)| key.starts_with(k))
                .copied()
                .unwrap_or(("", 404, "{}"));
            Ok(Reply {
                status,
                body: b.into(),
            })
        }
    }

    fn run(
        login_reply: (u16, &'static str),
        admin_status: u16,
    ) -> (anyhow::Result<String>, Vec<Call>) {
        let calls: Calls = Arc::default();
        let anon = Fake {
            routes: vec![("POST /api/login", login_reply.0, login_reply.1)],
            calls: calls.clone(),
        };
        let c2 = calls.clone();
        let authed = move |_: &str| -> Box<dyn Transport> {
            Box::new(Fake {
                routes: vec![
                    (
                        "GET /api/admin",
                        admin_status,
                        r#"{"message":"Esta ação não é autorizada."}"#,
                    ),
                    ("POST /api/logout", 204, ""),
                ],
                calls: c2.clone(),
            })
        };
        let r = login(&anon, &authed, "a@b.c", "pw");
        let seen = calls.lock().unwrap().clone();
        (r, seen)
    }

    #[test]
    fn returns_token_for_admin_and_sends_the_contract_body() {
        let (r, calls) = run((200, r#"{"data":{"user":{},"token":"7|abc"}}"#), 200);
        assert_eq!(r.unwrap(), "7|abc");
        assert_eq!(
            calls[0].2,
            Some(json!({"email": "a@b.c", "password": "pw", "remember": true}))
        );
    }

    #[test]
    fn bad_credentials_show_the_api_message() {
        let (r, calls) = run(
            (
                422,
                r#"{"message":"x","errors":{"email":["Credenciais inválidas."]}}"#,
            ),
            200,
        );
        assert_eq!(r.unwrap_err().to_string(), "422: Credenciais inválidas.");
        assert_eq!(calls.len(), 1);
    }

    #[test]
    fn non_admin_is_refused_and_token_revoked() {
        let (r, calls) = run((200, r#"{"data":{"token":"7|abc"}}"#), 403);
        let e = r.unwrap_err().to_string();
        assert!(
            e.contains("403")
                && e.contains("não é autorizada")
                && e.contains("admin")
                && !e.contains("7|abc"),
            "{e}"
        );
        assert!(calls.iter().any(|c| c.1 == "/api/logout"));
    }

    #[test]
    fn throttle_and_garbage() {
        assert!(
            run((429, "{}"), 200)
                .0
                .unwrap_err()
                .to_string()
                .contains("muitas tentativas")
        );
        assert!(run((200, "{}"), 200).0.is_err());
    }
}
