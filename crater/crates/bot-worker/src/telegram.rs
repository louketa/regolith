//! Built-in `telegram.dispatch` executor. Mirrors the backend's `TelegramClient`
//! (same request, same PT-BR error mapping, same truncation) but runs on the PC,
//! where the Bot API token lives and where the bot limits are enforced.
//!
//! The token is held by the transport (`TelegramCurl`) and only reaches curl's stdin;
//! this module sees it solely to scrub error text.

use crate::http::Transport;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAX_TEXT: usize = 4096;
const HOUR: u64 = 3600;
/// A 429 with a longer `retry_after` than this is reported instead of awaited.
const MAX_RETRY_AFTER: u64 = 30;

pub const MSG_NO_TOKEN: &str = "Token do Telegram não configurado no worker";
pub const MSG_OUT_OF_WINDOW: &str = "Fora da janela de horário";
pub const MSG_INTERRUPTED: &str = "Worker interrompido";
pub const MSG_TIMEOUT: &str = "Tempo esgotado; a mensagem pode ter sido enviada";
pub const MSG_COUNTER: &str = "Contador por hora ilegível (~/.cache/regolith/telegram-sent.json); apague o arquivo para recomeçar";
pub const MSG_HOURLY_LIMIT: &str = "Limite por hora atingido";
const MSG_NETWORK: &str = "Não foi possível falar com o Telegram. Tente de novo.";

/// Clock, sleep, randomness and cancellation as seams, so tests need no real time.
pub struct Env<'a> {
    pub now: &'a dyn Fn() -> u64,
    /// Local `(hour, minute)` in the given IANA timezone.
    pub local_hm: &'a dyn Fn(&str) -> anyhow::Result<(u32, u32)>,
    /// Returns false when cancelled during the wait.
    pub sleep: &'a dyn Fn(Duration) -> bool,
    /// Uniform integer in `lo..=hi`.
    pub rand: &'a dyn Fn(u64, u64) -> u64,
    pub cancelled: &'a dyn Fn() -> bool,
    pub sent_file: PathBuf,
    pub log: &'a dyn Fn(String),
}

pub enum Run {
    Done(Value),
    /// General error (invalid payload, missing token): job `failed`.
    Failed(String),
    /// Stop/lost lease/shutdown, with the partial result (rest `skipped`); the caller
    /// decides whether to report it (only on shutdown).
    Cancelled(Value),
}

#[derive(Debug, PartialEq, Clone)]
pub struct Delivery {
    pub target_id: Value,
    pub status: &'static str,
    pub external_id: Option<String>,
    pub error: Option<String>,
}

fn delivery(
    id: &Value,
    status: &'static str,
    external_id: Option<String>,
    error: Option<String>,
) -> Delivery {
    Delivery {
        target_id: id.clone(),
        status,
        external_id,
        error,
    }
}

pub fn result_json(ds: &[Delivery]) -> Value {
    let count = |s: &str| ds.iter().filter(|d| d.status == s).count();
    json!({
        "deliveries": ds.iter().map(|d| json!({
            "target_id": d.target_id, "status": d.status, "external_id": d.external_id, "error": d.error,
        })).collect::<Vec<_>>(),
        "sent": count("sent"), "failed": count("failed"), "skipped": count("skipped"),
    })
}

// ---- limits -------------------------------------------------------------------------

struct Limits {
    max_per_hour: Option<u64>,
    min_s: u64,
    max_s: u64,
    window: Option<(u32, u32)>,
    timezone: String,
}

fn parse_hm(v: &Value) -> Option<u32> {
    let s = v.as_str()?;
    let (h, m) = s.trim().split_once(':')?;
    let (h, m) = (
        h.parse::<u32>().ok()?,
        m.get(..2).unwrap_or(m).parse::<u32>().ok()?,
    );
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn parse_limits(v: &Value) -> Limits {
    let num = |k: &str| v[k].as_u64();
    let (min, max) = match (num("min_interval_seconds"), num("max_interval_seconds")) {
        (Some(a), Some(b)) => (a.min(b), a.max(b)),
        (Some(a), None) | (None, Some(a)) => (a, a),
        (None, None) => (0, 0),
    };
    // a lone window bound is ignored (the backend validates the pair)
    let window = parse_hm(&v["window_start"]).zip(parse_hm(&v["window_end"]));
    Limits {
        max_per_hour: num("max_per_hour"),
        min_s: min,
        max_s: max,
        window,
        timezone: v["timezone"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("America/Sao_Paulo")
            .to_string(),
    }
}

/// `[start, end)` in minutes of the day; crosses midnight when start > end;
/// start == end means no restriction.
pub fn in_window(start: u32, end: u32, now: u32) -> bool {
    match start.cmp(&end) {
        std::cmp::Ordering::Equal => true,
        std::cmp::Ordering::Less => now >= start && now < end,
        std::cmp::Ordering::Greater => now >= start || now < end,
    }
}

/// Local time via `TZ=<zone> date`, one subprocess per job (no chrono dependency).
pub fn local_hm_via_date(tz: &str) -> anyhow::Result<(u32, u32)> {
    if tz.is_empty()
        || !tz
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_/+-".contains(c))
        || tz.contains("..")
    {
        anyhow::bail!("fuso horário inválido");
    }
    if Path::new("/usr/share/zoneinfo").is_dir()
        && !Path::new("/usr/share/zoneinfo").join(tz).is_file()
    {
        anyhow::bail!("fuso horário desconhecido");
    }
    let out = std::process::Command::new("date")
        .env_clear()
        .env("TZ", tz)
        .arg("+%H:%M")
        .output()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let (h, m) = s
        .trim()
        .split_once(':')
        .ok_or_else(|| anyhow::anyhow!("saída inesperada do date"))?;
    Ok((h.parse()?, m.parse()?))
}

/// Uniform in `lo..=hi` from `/dev/urandom`, falling back to the clock.
pub fn random_between(lo: u64, hi: u64) -> u64 {
    if hi <= lo {
        return lo;
    }
    let mut buf = [0u8; 8];
    let ok = std::fs::File::open("/dev/urandom")
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut buf))
        .is_ok();
    let n = if ok {
        u64::from_le_bytes(buf)
    } else {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as u64)
            .unwrap_or(0)
    };
    lo + n % (hi - lo + 1)
}

pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---- sent-per-hour store ------------------------------------------------------------

pub fn default_sent_file() -> PathBuf {
    if let Some(p) = std::env::var_os("HUB_TELEGRAM_SENT") {
        return PathBuf::from(p);
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    paths::cache_dir(&home).join("telegram-sent.json")
}

#[derive(Debug, PartialEq)]
pub struct CounterError;

/// Timestamps of sent messages within the last hour. A missing file is empty; one that
/// exists but cannot be read or parsed is an error (fail closed: never exceed the limit).
pub fn load_sent(path: &Path, now: u64) -> Result<Vec<u64>, CounterError> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(_) => return Err(CounterError),
    };
    let list: Vec<u64> = serde_json::from_str(&text).map_err(|_| CounterError)?;
    Ok(list
        .into_iter()
        .filter(|&t| t > now.saturating_sub(HOUR))
        .collect())
}

/// Atomic write (tmp file + rename).
pub fn save_sent(path: &Path, list: &[u64]) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, serde_json::to_string(list)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

// ---- Telegram -----------------------------------------------------------------------

/// Cuts at the last line break within the limit and closes any tag left open (as the backend does).
pub fn truncate_text(text: &str, html: bool) -> String {
    if text.chars().count() <= MAX_TEXT {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(MAX_TEXT - 64).collect();
    if let Some(i) = cut.rfind('\n') {
        cut.truncate(i);
    }
    if !html {
        return cut;
    }
    // drop a dangling "<tag..." and a dangling "&entity"
    if let Some(i) = cut.rfind('<').filter(|&i| !cut[i..].contains('>')) {
        cut.truncate(i);
    }
    if let Some(i) = cut.rfind('&').filter(|&i| {
        cut[i + 1..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '#')
    }) {
        cut.truncate(i);
    }
    let mut open: Vec<String> = Vec::new();
    let mut rest = cut.as_str();
    while let Some(i) = rest.find('<') {
        rest = &rest[i + 1..];
        let Some(end) = rest.find('>') else { break };
        let inner = &rest[..end];
        let (closing, inner) = inner
            .strip_prefix('/')
            .map_or((false, inner), |r| (true, r));
        let name: String = inner
            .chars()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect();
        let valid = !name.is_empty()
            && inner[name.len()..]
                .chars()
                .next()
                .is_none_or(char::is_whitespace);
        if valid {
            let name = name.to_ascii_lowercase();
            if closing {
                if let Some(p) = open.iter().rposition(|n| *n == name) {
                    open.truncate(p);
                }
            } else {
                open.push(name);
            }
        }
        rest = &rest[end + 1..];
    }
    for name in open.iter().rev() {
        cut.push_str(&format!("</{name}>"));
    }
    cut
}

fn redact(msg: &str, token: &str) -> String {
    if token.is_empty() {
        msg.to_string()
    } else {
        msg.replace(token, "***")
    }
}

/// Same mapping as the backend's `friendlyError`.
pub fn friendly_error(body: &Value, status: u16) -> String {
    let code = body["error_code"].as_i64().unwrap_or(status as i64);
    let desc = body["description"].as_str().unwrap_or("").to_lowercase();
    let params = &body["parameters"];
    if let Some(id) = params["migrate_to_chat_id"].as_i64() {
        return format!("O grupo virou supergrupo. Use o novo ID: {id}.");
    }
    if code == 429 {
        return format!(
            "Limite de envios do Telegram atingido. Tente de novo em {} s.",
            params["retry_after"].as_u64().unwrap_or(0)
        );
    }
    let has = |s: &str| desc.contains(s);
    match () {
        _ if code == 401 || has("unauthorized") => "Token do Telegram inválido.".into(),
        _ if has("chat not found") => {
            "Grupo não encontrado. Confira o ID e se o bot foi adicionado ao grupo.".into()
        }
        _ if has("bot was kicked") || has("bot is not a member") => {
            "O bot foi removido do grupo.".into()
        }
        _ if has("bot was blocked by the user") => "O bot foi bloqueado.".into(),
        _ if has("not enough rights") || has("have no rights to send") => {
            "O bot não tem permissão para enviar mensagens neste grupo.".into()
        }
        _ => format!("Falha no Telegram ({code})."),
    }
}

enum NetKind {
    /// curl could not resolve/connect: nothing reached Telegram, safe to retry.
    Connect,
    /// `--max-time`: the request may have been accepted.
    Timeout,
    Other,
}

fn net_kind(e: &anyhow::Error) -> NetKind {
    let m = e.to_string();
    if m.contains("(28)") {
        NetKind::Timeout
    } else if ["(5)", "(6)", "(7)"].iter().any(|c| m.contains(c)) {
        NetKind::Connect
    } else {
        NetKind::Other
    }
}

enum Sent {
    Ok(Option<String>),
    Err(String),
    Cancelled,
}

/// One `sendMessage` with the network retries and the single short 429 retry.
fn send_one(tg: &dyn Transport, token: &str, env: &Env, body: &Value) -> Sent {
    let mut retried_429 = false;
    let mut net_retries = 0;
    loop {
        if (env.cancelled)() {
            return Sent::Cancelled;
        }
        let reply = match tg.post("/sendMessage", body) {
            Ok(r) => r,
            Err(e) if net_retries < 2 && matches!(net_kind(&e), NetKind::Connect) => {
                net_retries += 1;
                if !(env.sleep)(Duration::from_millis(200)) {
                    return Sent::Cancelled;
                }
                continue;
            }
            Err(e) if matches!(net_kind(&e), NetKind::Timeout) => {
                return Sent::Err(MSG_TIMEOUT.into());
            }
            Err(_) => return Sent::Err(MSG_NETWORK.into()),
        };
        let parsed: Value = serde_json::from_str(&reply.body).unwrap_or(Value::Null);
        if (200..300).contains(&reply.status) && parsed["ok"] == json!(true) {
            let id = &parsed["result"]["message_id"];
            return Sent::Ok(
                id.as_i64()
                    .map(|n| n.to_string())
                    .or_else(|| id.as_str().map(String::from)),
            );
        }
        let body_obj = if parsed.is_object() {
            parsed
        } else {
            json!({})
        };
        let code = body_obj["error_code"]
            .as_i64()
            .unwrap_or(reply.status as i64);
        let retry_after = body_obj["parameters"]["retry_after"].as_u64();
        let wait = retry_after.filter(|&s| s <= MAX_RETRY_AFTER);
        if code == 429
            && !retried_429
            && body_obj["parameters"]["migrate_to_chat_id"].is_null()
            && wait.is_some()
        {
            let secs = wait.unwrap_or(1);
            retried_429 = true;
            (env.log)(format!("429 do Telegram, aguardando {secs}s"));
            if !(env.sleep)(Duration::from_secs(secs.max(1))) {
                return Sent::Cancelled;
            }
            continue;
        }
        return Sent::Err(redact(&friendly_error(&body_obj, reply.status), token));
    }
}

fn chat_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn interrupted(out: &mut Vec<Delivery>, targets: &[Value], from: usize) -> Run {
    for t in &targets[from..] {
        out.push(delivery(
            &t["id"],
            "skipped",
            None,
            Some(MSG_INTERRUPTED.into()),
        ));
    }
    Run::Cancelled(result_json(out))
}

/// Runs a whole `telegram.dispatch` payload. `token` is only used to scrub text and to
/// refuse to run without one; the transport carries it to curl.
pub fn execute(tg: &dyn Transport, token: &str, payload: &Value, limits: &Value, env: &Env) -> Run {
    if token.is_empty() {
        return Run::Failed(MSG_NO_TOKEN.into());
    }
    let message = payload["message"].as_str().filter(|m| !m.trim().is_empty());
    let targets = payload["targets"].as_array().filter(|t| !t.is_empty());
    let (Some(message), Some(targets)) = (message, targets) else {
        return Run::Failed("Payload inválido: faltam message ou targets".into());
    };
    if targets.iter().any(|t| t["id"].is_null()) {
        return Run::Failed("Payload inválido: destino sem id".into());
    }
    let parse_mode = payload["parse_mode"]
        .as_str()
        .filter(|m| !m.is_empty())
        .unwrap_or("HTML");
    let text = truncate_text(message, parse_mode.eq_ignore_ascii_case("html"));
    let limits = parse_limits(limits);
    let mut out: Vec<Delivery> = Vec::new();
    let skip_rest = |out: &mut Vec<Delivery>, from: usize, why: &str| {
        for t in &targets[from..] {
            out.push(delivery(&t["id"], "skipped", None, Some(why.into())));
        }
    };

    if let Some((s, e)) = limits.window {
        match (env.local_hm)(&limits.timezone) {
            Ok((h, m)) if !in_window(s, e, h * 60 + m) => {
                (env.log)(format!(
                    "fora da janela ({:02}:{:02}-{:02}:{:02})",
                    s / 60,
                    s % 60,
                    e / 60,
                    e % 60
                ));
                skip_rest(&mut out, 0, MSG_OUT_OF_WINDOW);
                return Run::Done(result_json(&out));
            }
            Ok(_) => {}
            Err(_) => {
                return Run::Failed(
                    "Não foi possível calcular a hora local (confira o fuso horário do bot)".into(),
                );
            }
        }
    }

    let Ok(mut sent) = load_sent(&env.sent_file, (env.now)()) else {
        return Run::Failed(MSG_COUNTER.into());
    };
    let mut attempted = false;
    for (i, t) in targets.iter().enumerate() {
        if (env.cancelled)() {
            return interrupted(&mut out, targets, i);
        }
        if limits
            .max_per_hour
            .is_some_and(|max| sent.len() as u64 >= max)
        {
            skip_rest(&mut out, i, MSG_HOURLY_LIMIT);
            break;
        }
        let Some(chat) = chat_of(&t["chat"]) else {
            out.push(delivery(
                &t["id"],
                "failed",
                None,
                Some("Destino sem ID de chat.".into()),
            ));
            continue;
        };
        if attempted && limits.max_s > 0 {
            let secs = (env.rand)(limits.min_s, limits.max_s);
            (env.log)(format!("aguardando {secs}s antes do próximo envio"));
            if !(env.sleep)(Duration::from_secs(secs)) {
                return interrupted(&mut out, targets, i);
            }
        }
        attempted = true;
        let body = json!({
            "chat_id": chat,
            "text": text,
            "parse_mode": parse_mode,
            "link_preview_options": {"is_disabled": false},
        });
        match send_one(tg, token, env, &body) {
            Sent::Cancelled => return interrupted(&mut out, targets, i),
            Sent::Ok(id) => {
                (env.log)(format!(
                    "enviado destino {} (message_id {})",
                    t["id"],
                    id.as_deref().unwrap_or("?")
                ));
                let now = (env.now)();
                sent.push(now);
                sent.retain(|&x| x > now.saturating_sub(HOUR));
                if let Err(e) = save_sent(&env.sent_file, &sent) {
                    (env.log)(format!("não foi possível gravar o contador por hora: {e}"));
                }
                out.push(delivery(&t["id"], "sent", id, None));
            }
            Sent::Err(msg) => {
                (env.log)(format!("falha no destino {}: {msg}", t["id"]));
                out.push(delivery(&t["id"], "failed", None, Some(msg)));
            }
        }
    }
    Run::Done(result_json(&out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Reply;
    use std::collections::VecDeque;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    const TOKEN: &str = "123456:SECRET-token_xyz";

    struct FakeTg {
        script: Mutex<VecDeque<anyhow::Result<Reply>>>,
        bodies: Mutex<Vec<Value>>,
    }

    impl FakeTg {
        fn new(replies: Vec<anyhow::Result<Reply>>) -> Self {
            Self {
                script: Mutex::new(replies.into()),
                bodies: Mutex::new(vec![]),
            }
        }
    }

    impl Transport for FakeTg {
        fn request(&self, _m: &str, path: &str, body: Option<&Value>) -> anyhow::Result<Reply> {
            assert_eq!(path, "/sendMessage");
            self.bodies.lock().unwrap().push(body.cloned().unwrap());
            self.script
                .lock()
                .unwrap()
                .pop_front()
                .expect("unexpected extra request")
        }
    }

    fn ok(id: i64) -> anyhow::Result<Reply> {
        Ok(Reply {
            status: 200,
            body: json!({"ok": true, "result": {"message_id": id}}).to_string(),
        })
    }

    fn err(status: u16, desc: &str, params: Value) -> anyhow::Result<Reply> {
        Ok(Reply { status, body: json!({"ok": false, "error_code": status, "description": desc, "parameters": params}).to_string() })
    }

    struct Rig {
        now: u64,
        hm: (u32, u32),
        sleeps: Mutex<Vec<Duration>>,
        file: PathBuf,
        cancel: AtomicBool,
        /// cancel once this many sleeps happened (usize::MAX = never)
        cancel_at_sleep: usize,
        sleep_count: AtomicUsize,
        logs: Mutex<Vec<String>>,
    }

    impl Rig {
        fn new(name: &str) -> Self {
            let file = std::env::temp_dir()
                .join(format!("hub-tg-test-{}-{name}.json", std::process::id()));
            let _ = std::fs::remove_file(&file);
            Self {
                now: 1_000_000,
                hm: (12, 0),
                sleeps: Mutex::new(vec![]),
                file,
                cancel: AtomicBool::new(false),
                cancel_at_sleep: usize::MAX,
                sleep_count: AtomicUsize::new(0),
                logs: Mutex::new(vec![]),
            }
        }

        fn run(&self, tg: &FakeTg, payload: &Value, limits: &Value) -> Run {
            let now = || self.now;
            let hm = |_: &str| Ok(self.hm);
            let sleep = |d: Duration| {
                self.sleeps.lock().unwrap().push(d);
                if self.sleep_count.fetch_add(1, Ordering::SeqCst) + 1 >= self.cancel_at_sleep {
                    self.cancel.store(true, Ordering::SeqCst);
                }
                !self.cancel.load(Ordering::SeqCst)
            };
            let rand = |lo: u64, _hi: u64| lo; // deterministic: the lower bound
            let cancelled = || self.cancel.load(Ordering::SeqCst);
            let log = |l: String| self.logs.lock().unwrap().push(l);
            let env = Env {
                now: &now,
                local_hm: &hm,
                sleep: &sleep,
                rand: &rand,
                cancelled: &cancelled,
                sent_file: self.file.clone(),
                log: &log,
            };
            execute(tg, TOKEN, payload, limits, &env)
        }
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.file);
        }
    }

    fn payload(n: usize) -> Value {
        let targets: Vec<Value> = (1..=n)
            .map(|i| json!({"id": i, "name": format!("G{i}"), "chat": format!("-100{i}")}))
            .collect();
        json!({"run_id": "r", "message": "<b>oi</b>", "parse_mode": "HTML", "targets": targets})
    }

    fn done(r: Run) -> Value {
        match r {
            Run::Done(v) => v,
            Run::Failed(e) => panic!("failed: {e}"),
            Run::Cancelled(_) => panic!("cancelled"),
        }
    }

    fn statuses(v: &Value) -> Vec<String> {
        v["deliveries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["status"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn window_cases() {
        assert!(in_window(480, 1320, 480) && in_window(480, 1320, 1319));
        assert!(!in_window(480, 1320, 1320) && !in_window(480, 1320, 479));
        // crosses midnight 22:00-06:00
        assert!(
            in_window(1320, 360, 1400) && in_window(1320, 360, 30) && in_window(1320, 360, 1320)
        );
        assert!(!in_window(1320, 360, 360) && !in_window(1320, 360, 720));
        assert!(in_window(0, 0, 777)); // equal = unrestricted
    }

    #[test]
    fn window_outside_skips_everything_and_sends_nothing() {
        let mut rig = Rig::new("out");
        rig.hm = (23, 30);
        let tg = FakeTg::new(vec![]);
        let v = done(rig.run(&tg, &payload(2), &json!({"window_start": "08:00", "window_end": "22:00", "timezone": "America/Sao_Paulo"})));
        assert_eq!(statuses(&v), ["skipped", "skipped"]);
        assert_eq!(v["deliveries"][0]["error"], MSG_OUT_OF_WINDOW);
        assert_eq!(
            (
                v["sent"].as_u64(),
                v["failed"].as_u64(),
                v["skipped"].as_u64()
            ),
            (Some(0), Some(0), Some(2))
        );
        assert!(tg.bodies.lock().unwrap().is_empty());
    }

    #[test]
    fn window_inside_crossing_midnight_and_absent() {
        let mut rig = Rig::new("in");
        rig.hm = (2, 0);
        let tg = FakeTg::new(vec![ok(1)]);
        let v = done(rig.run(
            &tg,
            &payload(1),
            &json!({"window_start": "22:00", "window_end": "06:00"}),
        ));
        assert_eq!(statuses(&v), ["sent"]);
        // no window (or only one bound) = 24h
        let rig = Rig::new("nowin");
        let tg = FakeTg::new(vec![ok(1)]);
        assert_eq!(
            statuses(&done(rig.run(
                &tg,
                &payload(1),
                &json!({"window_start": "08:00", "window_end": null})
            ))),
            ["sent"]
        );
    }

    #[test]
    fn interval_between_messages_only() {
        let rig = Rig::new("int");
        let tg = FakeTg::new(vec![ok(1), ok(2), ok(3)]);
        done(rig.run(
            &tg,
            &payload(3),
            &json!({"min_interval_seconds": 30, "max_interval_seconds": 120}),
        ));
        // not before the first; rand fake returns min
        assert_eq!(
            *rig.sleeps.lock().unwrap(),
            [Duration::from_secs(30), Duration::from_secs(30)]
        );
        // only one bound = fixed; none = no sleep
        let l = parse_limits(&json!({"min_interval_seconds": 45}));
        assert_eq!((l.min_s, l.max_s), (45, 45));
        let l = parse_limits(&json!({"max_interval_seconds": 9}));
        assert_eq!((l.min_s, l.max_s), (9, 9));
        let l = parse_limits(&json!({"min_interval_seconds": 50, "max_interval_seconds": 10}));
        assert_eq!((l.min_s, l.max_s), (10, 50));
        let rig = Rig::new("int0");
        let tg = FakeTg::new(vec![ok(1), ok(2)]);
        done(rig.run(&tg, &payload(2), &json!({})));
        assert!(rig.sleeps.lock().unwrap().is_empty());
    }

    #[test]
    fn random_stays_in_bounds() {
        for _ in 0..200 {
            let n = random_between(5, 9);
            assert!((5..=9).contains(&n));
        }
        assert_eq!(random_between(7, 7), 7);
    }

    #[test]
    fn sent_store_prunes_survives_and_tolerates_corruption() {
        let rig = Rig::new("store");
        let now = 1_000_000;
        save_sent(&rig.file, &[now - 4000, now - 3600, now - 3599, now - 10]).unwrap();
        assert_eq!(load_sent(&rig.file, now), Ok(vec![now - 3599, now - 10]));
        // exists but invalid: fail closed
        std::fs::write(&rig.file, "{not json").unwrap();
        assert_eq!(load_sent(&rig.file, now), Err(CounterError));
        let _ = std::fs::remove_file(&rig.file);
        // missing: empty
        assert_eq!(load_sent(&rig.file, now), Ok(vec![]));
        // unreadable (a directory) is also an error
        assert_eq!(load_sent(&std::env::temp_dir(), now), Err(CounterError));
    }

    #[test]
    fn hourly_limit_skips_rest_and_persists() {
        let rig = Rig::new("hour");
        let tg = FakeTg::new(vec![ok(1), ok(2)]);
        let v = done(rig.run(&tg, &payload(4), &json!({"max_per_hour": 2})));
        assert_eq!(statuses(&v), ["sent", "sent", "skipped", "skipped"]);
        assert_eq!(v["deliveries"][2]["error"], MSG_HOURLY_LIMIT);
        assert_eq!(load_sent(&rig.file, rig.now).unwrap().len(), 2);
        // "restart": a new run sees the persisted count and sends nothing
        let tg = FakeTg::new(vec![]);
        let v = done(rig.run(&tg, &payload(1), &json!({"max_per_hour": 2})));
        assert_eq!(statuses(&v), ["skipped"]);
        // an hour later the slots are free again
        let mut later = Rig::new("hour");
        later.file = rig.file.clone();
        later.now = rig.now + 3601;
        let tg = FakeTg::new(vec![ok(9)]);
        assert_eq!(
            statuses(&done(later.run(
                &tg,
                &payload(1),
                &json!({"max_per_hour": 2})
            ))),
            ["sent"]
        );
        std::mem::forget(later); // would delete the shared file twice; rig removes it
    }

    #[test]
    fn maps_telegram_errors() {
        let rig = Rig::new("map");
        let tg = FakeTg::new(vec![
            err(400, "Bad Request: chat not found", json!({})),
            err(
                403,
                "Forbidden: bot was kicked from the group chat",
                json!({}),
            ),
            err(
                400,
                "Bad Request: group chat was upgraded to a supergroup chat",
                json!({"migrate_to_chat_id": -1009}),
            ),
            err(401, "Unauthorized", json!({})),
            err(500, "boom", json!(null)),
        ]);
        let v = done(rig.run(&tg, &payload(5), &json!({})));
        let errs: Vec<&str> = v["deliveries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["error"].as_str().unwrap())
            .collect();
        assert_eq!(
            errs[0],
            "Grupo não encontrado. Confira o ID e se o bot foi adicionado ao grupo."
        );
        assert_eq!(errs[1], "O bot foi removido do grupo.");
        assert_eq!(errs[2], "O grupo virou supergrupo. Use o novo ID: -1009.");
        assert_eq!(errs[3], "Token do Telegram inválido.");
        assert_eq!(errs[4], "Falha no Telegram (500).");
        assert_eq!(v["failed"], 5);
    }

    #[test]
    fn short_429_waits_and_retries_same_message_once() {
        let rig = Rig::new("429s");
        let tg = FakeTg::new(vec![
            err(429, "Too Many Requests", json!({"retry_after": 5})),
            ok(77),
        ]);
        let v = done(rig.run(&tg, &payload(1), &json!({})));
        assert_eq!(v["deliveries"][0]["external_id"], "77");
        assert_eq!(*rig.sleeps.lock().unwrap(), [Duration::from_secs(5)]);
        let b = tg.bodies.lock().unwrap();
        assert_eq!(b.len(), 2);
        assert_eq!(b[0], b[1]);
        // a second 429 is not retried again
        let rig = Rig::new("429b");
        let tg = FakeTg::new(vec![
            err(429, "x", json!({"retry_after": 1})),
            err(429, "x", json!({"retry_after": 1})),
        ]);
        let v = done(rig.run(&tg, &payload(1), &json!({})));
        assert_eq!(
            v["deliveries"][0]["error"],
            "Limite de envios do Telegram atingido. Tente de novo em 1 s."
        );
    }

    #[test]
    fn long_429_fails_without_waiting() {
        let rig = Rig::new("429l");
        let tg = FakeTg::new(vec![err(429, "x", json!({"retry_after": 31})), ok(2)]);
        let v = done(rig.run(&tg, &payload(2), &json!({})));
        assert_eq!(statuses(&v), ["failed", "sent"]);
        assert_eq!(
            v["deliveries"][0]["error"],
            "Limite de envios do Telegram atingido. Tente de novo em 31 s."
        );
        assert!(rig.sleeps.lock().unwrap().is_empty());
    }

    #[test]
    fn network_error_is_generic_and_never_leaks_token() {
        let rig = Rig::new("net");
        let leaky = || {
            Err(anyhow::anyhow!(
                "curl: (7) failed to connect to https://api.telegram.org/bot{TOKEN}/sendMessage"
            ))
        };
        let tg = FakeTg::new(vec![leaky(), leaky(), leaky()]);
        let v = done(rig.run(&tg, &payload(1), &json!({})));
        assert_eq!(v["deliveries"][0]["error"], MSG_NETWORK);
        assert!(!v.to_string().contains("SECRET"));
        assert!(!rig.logs.lock().unwrap().join("\n").contains("SECRET"));
        assert_eq!(tg.bodies.lock().unwrap().len(), 3); // connect failures are retried twice
    }

    #[test]
    fn token_never_in_result_even_if_description_echoes_it() {
        let rig = Rig::new("leak");
        let tg = FakeTg::new(vec![err(
            400,
            &format!("Bad Request: weird {TOKEN}"),
            json!({}),
        )]);
        let v = done(rig.run(&tg, &payload(1), &json!({})));
        assert!(!v.to_string().contains("SECRET"));
        assert!(!rig.logs.lock().unwrap().join("\n").contains("SECRET"));
        assert_eq!(redact(&format!("x {TOKEN} y"), TOKEN), "x *** y");
    }

    #[test]
    fn missing_token_and_bad_payload_fail_without_sending() {
        let rig = Rig::new("bad");
        let tg = FakeTg::new(vec![]);
        let now = || 1;
        let hm = |_: &str| Ok((0, 0));
        let sleep = |_| true;
        let rand = |a: u64, _| a;
        let cancelled = || false;
        let log = |_: String| {};
        let env = Env {
            now: &now,
            local_hm: &hm,
            sleep: &sleep,
            rand: &rand,
            cancelled: &cancelled,
            sent_file: rig.file.clone(),
            log: &log,
        };
        match execute(&tg, "", &payload(1), &json!({}), &env) {
            Run::Failed(e) => assert_eq!(e, MSG_NO_TOKEN),
            _ => panic!("expected failed"),
        }
        for bad in [
            json!(null),
            json!({"message": "x", "targets": []}),
            json!({"targets": [{"id": 1, "chat": "1"}]}),
            json!({"message": "x", "targets": [{"chat": "1"}]}),
        ] {
            assert!(matches!(
                execute(&tg, TOKEN, &bad, &json!({}), &env),
                Run::Failed(_)
            ));
        }
        assert!(tg.bodies.lock().unwrap().is_empty());
    }

    #[test]
    fn cancel_mid_run_returns_cancelled() {
        let mut rig = Rig::new("cancel");
        rig.cancel_at_sleep = 1; // cancelled during the first interval wait
        let tg = FakeTg::new(vec![ok(1), ok(2)]);
        let r = rig.run(
            &tg,
            &payload(3),
            &json!({"min_interval_seconds": 10, "max_interval_seconds": 10}),
        );
        let Run::Cancelled(partial) = r else {
            panic!("expected cancelled")
        };
        assert_eq!(tg.bodies.lock().unwrap().len(), 1);
        assert_eq!(statuses(&partial), ["sent", "skipped", "skipped"]);
        assert_eq!(partial["deliveries"][1]["error"], MSG_INTERRUPTED);
        assert_eq!(
            (partial["sent"].as_u64(), partial["skipped"].as_u64()),
            (Some(1), Some(2))
        );
    }

    #[test]
    fn unreadable_counter_fails_closed_without_sending() {
        let rig = Rig::new("badcounter");
        std::fs::write(&rig.file, "garbage").unwrap();
        let tg = FakeTg::new(vec![]);
        match rig.run(&tg, &payload(2), &json!({})) {
            Run::Failed(e) => assert_eq!(e, MSG_COUNTER),
            _ => panic!("expected failed"),
        }
        assert!(tg.bodies.lock().unwrap().is_empty());
    }

    #[test]
    fn timeout_is_not_retried_but_connect_failure_is() {
        let rig = Rig::new("timeout");
        let tg = FakeTg::new(vec![
            Err(anyhow::anyhow!(
                "curl: (28) Operation timed out after 20001 milliseconds"
            )),
            ok(5),
        ]);
        let v = done(rig.run(&tg, &payload(2), &json!({})));
        assert_eq!(statuses(&v), ["failed", "sent"]);
        assert_eq!(v["deliveries"][0]["error"], MSG_TIMEOUT);
        assert_eq!(tg.bodies.lock().unwrap().len(), 2); // one attempt for target 1
        let rig = Rig::new("conn");
        let tg = FakeTg::new(vec![
            Err(anyhow::anyhow!("curl: (6) Could not resolve host")),
            ok(6),
        ]);
        assert_eq!(
            statuses(&done(rig.run(&tg, &payload(1), &json!({})))),
            ["sent"]
        );
        // unknown transport errors are not retried either (the request may have gone out)
        let rig = Rig::new("other");
        let tg = FakeTg::new(vec![Err(anyhow::anyhow!("curl: (56) Recv failure"))]);
        assert_eq!(
            done(rig.run(&tg, &payload(1), &json!({})))["deliveries"][0]["error"],
            MSG_NETWORK
        );
    }

    #[test]
    fn full_job_two_sent_one_failed_with_expected_request() {
        let rig = Rig::new("full");
        let tg = FakeTg::new(vec![
            ok(991),
            err(400, "Bad Request: chat not found", json!({})),
            ok(993),
        ]);
        let v = done(rig.run(
            &tg,
            &payload(3),
            &json!({"max_per_hour": 20, "min_interval_seconds": 1, "max_interval_seconds": 2}),
        ));
        assert_eq!(statuses(&v), ["sent", "failed", "sent"]);
        assert_eq!(
            (
                v["sent"].as_u64(),
                v["failed"].as_u64(),
                v["skipped"].as_u64()
            ),
            (Some(2), Some(1), Some(0))
        );
        assert_eq!(
            v["deliveries"][0],
            json!({"target_id": 1, "status": "sent", "external_id": "991", "error": null})
        );
        let b = tg.bodies.lock().unwrap();
        assert_eq!(
            b[0],
            json!({"chat_id": "-1001", "text": "<b>oi</b>", "parse_mode": "HTML", "link_preview_options": {"is_disabled": false}})
        );
        assert_eq!(rig.sleeps.lock().unwrap().len(), 2);
        assert_eq!(load_sent(&rig.file, rig.now).unwrap().len(), 2);
    }

    #[test]
    fn truncates_like_the_backend() {
        assert_eq!(truncate_text("curto", true), "curto");
        let long = format!("<b>{}</b>", "a\n".repeat(3000));
        let t = truncate_text(&long, true);
        assert!(
            t.chars().count() <= MAX_TEXT && t.ends_with("</b>"),
            "{}",
            &t[t.len().saturating_sub(20)..]
        );
        let long = format!("<i><b>{}&am", "x".repeat(5000));
        let t = truncate_text(&long, true);
        assert!(t.ends_with("</b></i>") && !t.contains("&am"));
    }

    #[test]
    fn friendly_error_extras() {
        assert_eq!(
            friendly_error(
                &json!({"description": "Forbidden: bot was blocked by the user"}),
                403
            ),
            "O bot foi bloqueado."
        );
        assert_eq!(
            friendly_error(
                &json!({"description": "not enough rights to send text messages"}),
                400
            ),
            "O bot não tem permissão para enviar mensagens neste grupo."
        );
        assert_eq!(
            friendly_error(&Value::Null, 502),
            "Falha no Telegram (502)."
        );
    }

    #[test]
    fn local_time_via_date_works_and_rejects_bad_zone() {
        let (h, m) = local_hm_via_date("UTC").unwrap();
        assert!(h < 24 && m < 60);
        assert!(local_hm_via_date("../etc/passwd").is_err());
        assert!(local_hm_via_date("a b").is_err());
    }
}
