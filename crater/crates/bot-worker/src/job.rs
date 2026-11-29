//! One job: claim reply parsing, child execution, heartbeat and complete.

use crate::config::{Config, expand_home};
use crate::http::{RawCurl, RawPost, Reply, TelegramCurl, Transport};
use crate::telegram::{self, Run};
use anyhow::Context;
use bot_worker::supplier;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

const LOG_LINES: usize = 100;
const LOG_LINE_CHARS: usize = 500;
const ERROR_CHARS: usize = 500;

#[derive(Deserialize)]
pub struct Job {
    pub id: u64,
    #[serde(rename = "type")]
    pub kind: String,
    pub claim_token: String,
    #[serde(default)]
    pub payload: Value,
    #[serde(default = "default_lease")]
    pub lease_seconds: u64,
    #[serde(default)]
    pub bot: Bot,
}

#[derive(Deserialize, Default)]
pub struct Bot {
    #[serde(default)]
    pub limits: Value,
    #[serde(default)]
    pub config: Value,
}

fn default_lease() -> u64 {
    120
}

/// Result of polling: a job, nothing, or an error to back off from.
pub fn claim(api: &dyn Transport, cfg: &Config, types: &[String]) -> anyhow::Result<Option<Job>> {
    let reply = api.post(
        "/api/worker/jobs/claim",
        &json!({"worker_id": cfg.worker_id, "types": types}),
    )?;
    parse_claim(&reply)
}

pub fn parse_claim(reply: &Reply) -> anyhow::Result<Option<Job>> {
    match reply.status {
        204 => Ok(None),
        200 => {
            let v: Value = serde_json::from_str(&reply.body).context("claim: invalid JSON")?;
            let job =
                serde_json::from_value(v["data"].clone()).context("claim: unexpected job shape")?;
            Ok(Some(job))
        }
        401 => anyhow::bail!("claim: 401 unauthorized (check worker_token)"),
        s => anyhow::bail!("claim: http {s}"),
    }
}

/// What to do after a heartbeat.
#[derive(Debug, PartialEq)]
pub enum Beat {
    Continue(u64),
    Stop(String),
    Lost,
    Retry,
}

pub fn decide(reply: &anyhow::Result<Reply>, current_lease: u64) -> Beat {
    let Ok(r) = reply else { return Beat::Retry };
    match r.status {
        200 => {
            let v: Value = serde_json::from_str(&r.body).unwrap_or(Value::Null);
            let d = &v["data"];
            if d["action"] == "stop" {
                return Beat::Stop(d["reason"].as_str().unwrap_or("stop").to_string());
            }
            Beat::Continue(d["lease_seconds"].as_u64().unwrap_or(current_lease))
        }
        409 => Beat::Lost,
        _ => Beat::Retry,
    }
}

pub fn heartbeat_interval(lease_seconds: u64) -> Duration {
    Duration::from_secs((lease_seconds / 4).max(5))
}

/// Exponential backoff: base * 2^attempt, capped at 5 minutes.
pub fn backoff(attempt: u32, base: Duration) -> Duration {
    base.saturating_mul(1u32 << attempt.min(10))
        .min(Duration::from_secs(300))
}

/// Last lines of child output, each truncated.
pub struct LogBuf(VecDeque<String>);

impl LogBuf {
    pub fn new() -> Self {
        Self(VecDeque::new())
    }

    pub fn push(&mut self, line: &str) {
        if self.0.len() == LOG_LINES {
            self.0.pop_front();
        }
        self.0.push_back(truncate(line, LOG_LINE_CHARS));
    }

    pub fn tail(&self) -> Vec<String> {
        self.0.iter().cloned().collect()
    }
}

pub fn truncate(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// Last stdout line that is a JSON object, else `{}`.
pub fn last_json_object(lines: &[String]) -> Value {
    lines
        .iter()
        .rev()
        .filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok())
        .find(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

/// Last non-empty line of stderr, else of stdout, truncated.
pub fn failure_message(stderr: &[String], stdout: &[String]) -> String {
    let last = |v: &[String]| v.iter().rev().find(|l| !l.trim().is_empty()).cloned();
    last(stderr)
        .or_else(|| last(stdout))
        .map(|l| truncate(l.trim(), ERROR_CHARS))
        .unwrap_or_else(|| "executor failed".into())
}

enum Outcome {
    Finished {
        ok: bool,
        result: Value,
        error: Option<String>,
        log: Vec<String>,
    },
    /// Lease lost, server said stop, or the worker is shutting down: do not complete.
    Aborted,
}

/// SIGTERM the child's process group, SIGKILL after a few seconds.
fn kill_group(child: &mut Child) {
    let pgid = child.id() as libc::pid_t;
    // SAFETY: only signals the group created with process_group(0) for this child.
    unsafe { libc::killpg(pgid, libc::SIGTERM) };
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    unsafe { libc::killpg(pgid, libc::SIGKILL) };
    let _ = child.wait();
}

fn spawn_child(cfg: &Config, job: &Job) -> anyhow::Result<Child> {
    let ex = &cfg.executors[&job.kind];
    let mut cmd = Command::new(&ex.command[0]);
    cmd.args(&ex.command[1..]);
    if let Some(cwd) = &ex.cwd {
        cmd.current_dir(expand_home(cwd));
    }
    // clean env: the worker token must not leak to the child
    cmd.env_clear();
    for key in ["PATH", "HOME"] {
        if let Some(v) = std::env::var_os(key) {
            cmd.env(key, v);
        }
    }
    cmd.env("BOT_JOB_ID", job.id.to_string())
        .env("BOT_JOB_TYPE", &job.kind)
        .env("BOT_LIMITS_JSON", job.bot.limits.to_string())
        .env("BOT_CONFIG_JSON", job.bot.config.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let mut child = cmd
        .spawn()
        .with_context(|| format!("spawning {}", ex.command[0]))?;
    if let Some(mut stdin) = child.stdin.take() {
        // payload is small (<= 8 KB); a child that ignores stdin just gets EPIPE
        let _ = stdin.write_all(job.payload.to_string().as_bytes());
    }
    Ok(child)
}

fn run_child(api: &dyn Transport, cfg: &Config, job: &Job, stop: &AtomicBool) -> Outcome {
    let mut child = match spawn_child(cfg, job) {
        Ok(c) => c,
        Err(e) => {
            return Outcome::Finished {
                ok: false,
                result: json!({}),
                error: Some(truncate(&format!("{e:#}"), ERROR_CHARS)),
                log: vec![],
            };
        }
    };
    let (tx, rx) = mpsc::channel::<(bool, String)>();
    let mut readers = Vec::new();
    if let Some(out) = child.stdout.take() {
        let tx = tx.clone();
        readers.push(thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let _ = tx.send((false, line));
            }
        }));
    }
    if let Some(err) = child.stderr.take() {
        let tx = tx.clone();
        readers.push(thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                let _ = tx.send((true, line));
            }
        }));
    }
    drop(tx);

    let (mut log, mut out_lines, mut err_lines) = (LogBuf::new(), Vec::new(), Vec::new());
    let mut take = |log: &mut LogBuf, (is_err, line): (bool, String)| {
        log.push(&line);
        if is_err {
            err_lines.push(line)
        } else {
            out_lines.push(line)
        }
    };
    let mut lease = job.lease_seconds;
    let mut next_beat = Instant::now() + heartbeat_interval(lease);
    let mut beat_failures = 0u32;
    let status = loop {
        if stop.load(Ordering::SeqCst) {
            kill_group(&mut child);
            println!("job {} aborted: shutting down", job.id);
            return Outcome::Aborted;
        }
        if let Ok(line) = rx.recv_timeout(Duration::from_millis(200)) {
            take(&mut log, line);
            while let Ok(line) = rx.try_recv() {
                take(&mut log, line);
            }
        }
        if let Ok(Some(st)) = child.try_wait() {
            break st;
        }
        if Instant::now() >= next_beat {
            let reply = api.post(
                &format!("/api/worker/jobs/{}/heartbeat", job.id),
                &json!({"claim_token": job.claim_token, "log_tail": log.tail()}),
            );
            match decide(&reply, lease) {
                Beat::Continue(l) => {
                    lease = l;
                    beat_failures = 0;
                    next_beat = Instant::now() + heartbeat_interval(lease);
                    println!("heartbeat ok job {}", job.id);
                }
                Beat::Stop(reason) => {
                    println!("job {} stopped by server ({reason})", job.id);
                    kill_group(&mut child);
                    return Outcome::Aborted;
                }
                Beat::Lost => {
                    println!("job {} lease lost (409), killing executor", job.id);
                    kill_group(&mut child);
                    return Outcome::Aborted;
                }
                Beat::Retry => {
                    println!("heartbeat failed job {}, will retry", job.id);
                    beat_failures += 1;
                    next_beat =
                        Instant::now() + backoff(beat_failures.min(2), Duration::from_secs(5));
                }
            }
        }
    };
    // drain what is left; a grandchild holding the pipes must not block us forever
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => take(&mut log, line),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => {}
        }
    }
    drop(readers);
    if status.success() {
        Outcome::Finished {
            ok: true,
            result: last_json_object(&out_lines),
            error: None,
            log: log.tail(),
        }
    } else {
        Outcome::Finished {
            ok: false,
            result: json!({}),
            error: Some(failure_message(&err_lines, &out_lines)),
            log: log.tail(),
        }
    }
}

/// Types served by the built-in echo (`echo.test` is what the hub's BOTS tab enqueues,
/// since the backend requires `<bot type>.<name>`).
pub fn is_builtin_echo(kind: &str) -> bool {
    kind == "echo" || kind == "echo.test"
}

/// Built-in executor for validating the whole flow without external scripts.
fn run_echo(job: &Job, stop: &AtomicBool) -> Outcome {
    for _ in 0..5 {
        if stop.load(Ordering::SeqCst) {
            return Outcome::Aborted;
        }
        thread::sleep(Duration::from_millis(200));
    }
    Outcome::Finished {
        ok: true,
        result: json!({"echo": job.payload}),
        error: None,
        log: vec!["echo".into()],
    }
}

/// Sleeps in short steps so a stop is noticed quickly; false = cancelled.
fn sleep_cancellable(d: Duration, cancel: &AtomicBool) -> bool {
    let until = Instant::now() + d;
    while Instant::now() < until {
        if cancel.load(Ordering::SeqCst) {
            return false;
        }
        thread::sleep(
            Duration::from_millis(100).min(until.saturating_duration_since(Instant::now())),
        );
    }
    !cancel.load(Ordering::SeqCst)
}

/// Built-in `telegram.dispatch`: the executor runs in a scoped thread while this thread
/// keeps the heartbeat going and watches stop / lost lease / shutdown.
fn run_telegram(
    api: &dyn Transport,
    cfg: &Config,
    job: &Job,
    stop: &AtomicBool,
    tg: &(dyn Transport + Sync),
    sent_file: &std::path::Path,
) -> Outcome {
    let cancel = AtomicBool::new(false);
    let log = Mutex::new(LogBuf::new());
    let token = cfg.telegram_token.clone().unwrap_or_default();
    let (tx, rx) = mpsc::channel::<Run>();
    thread::scope(|scope| {
        scope.spawn(|| {
            let cancelled = || cancel.load(Ordering::SeqCst);
            let push = |l: String| {
                if let Ok(mut b) = log.lock() {
                    b.push(&l);
                }
            };
            let sleep = |d: Duration| sleep_cancellable(d, &cancel);
            let env = telegram::Env {
                now: &telegram::unix_now,
                local_hm: &telegram::local_hm_via_date,
                sleep: &sleep,
                rand: &telegram::random_between,
                cancelled: &cancelled,
                sent_file: sent_file.to_path_buf(),
                log: &push,
            };
            let _ = tx.send(telegram::execute(
                tg,
                &token,
                &job.payload,
                &job.bot.limits,
                &env,
            ));
        });
        let tail = || log.lock().map(|b| b.tail()).unwrap_or_default();
        let mut lease = job.lease_seconds;
        let mut next_beat = Instant::now() + heartbeat_interval(lease);
        let mut beat_failures = 0u32;
        loop {
            if stop.load(Ordering::SeqCst) {
                cancel.store(true, Ordering::SeqCst);
                println!("job {} interrupted: shutting down", job.id);
                // report what already went out; the executor stops within ~100 ms
                // (or after the request in flight, bounded by curl's --max-time)
                return match rx.recv_timeout(Duration::from_secs(25)) {
                    Ok(Run::Cancelled(result)) => Outcome::Finished {
                        ok: false,
                        result,
                        error: Some(telegram::MSG_INTERRUPTED.into()),
                        log: tail(),
                    },
                    Ok(Run::Done(result)) => Outcome::Finished {
                        ok: true,
                        result,
                        error: None,
                        log: tail(),
                    },
                    _ => Outcome::Aborted,
                };
            }
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(Run::Done(result)) => {
                    return Outcome::Finished {
                        ok: true,
                        result,
                        error: None,
                        log: tail(),
                    };
                }
                Ok(Run::Failed(e)) => {
                    return Outcome::Finished {
                        ok: false,
                        result: json!({}),
                        error: Some(truncate(&e, ERROR_CHARS)),
                        log: tail(),
                    };
                }
                Ok(Run::Cancelled(_)) => return Outcome::Aborted,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Outcome::Finished {
                        ok: false,
                        result: json!({}),
                        error: Some("executor failed".into()),
                        log: tail(),
                    };
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            if Instant::now() >= next_beat {
                let reply = api.post(
                    &format!("/api/worker/jobs/{}/heartbeat", job.id),
                    &json!({"claim_token": job.claim_token, "log_tail": tail()}),
                );
                match decide(&reply, lease) {
                    Beat::Continue(l) => {
                        lease = l;
                        beat_failures = 0;
                        next_beat = Instant::now() + heartbeat_interval(lease);
                        println!("heartbeat ok job {}", job.id);
                    }
                    Beat::Stop(reason) => {
                        println!("job {} stopped by server ({reason})", job.id);
                        cancel.store(true, Ordering::SeqCst);
                        return Outcome::Aborted;
                    }
                    Beat::Lost => {
                        println!("job {} lease lost (409), stopping executor", job.id);
                        cancel.store(true, Ordering::SeqCst);
                        return Outcome::Aborted;
                    }
                    Beat::Retry => {
                        println!("heartbeat failed job {}, will retry", job.id);
                        beat_failures += 1;
                        next_beat =
                            Instant::now() + backoff(beat_failures.min(2), Duration::from_secs(5));
                    }
                }
            }
        }
    })
}

/// Built-in `supplier.import`: the fetch runs in a scoped thread while this one keeps the
/// heartbeat and watches stop / lost lease / shutdown. A single request, so cancelling
/// only waits for curl's `--max-time`.
fn run_supplier(
    api: &dyn Transport,
    cfg: &Config,
    job: &Job,
    stop: &AtomicBool,
    http: &(dyn RawPost + Sync),
) -> Outcome {
    let cancel = AtomicBool::new(false);
    let (tx, rx) = mpsc::channel::<anyhow::Result<(Value, Vec<String>)>>();
    thread::scope(|scope| {
        scope.spawn(|| {
            // owns the sender, so any exit of this thread disconnects the channel
            let tx = tx;
            let res = if cancel.load(Ordering::SeqCst) {
                Err(anyhow::anyhow!("cancelled"))
            } else {
                // a panic must not escape: the scope would re-panic and the worker would die
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    supplier::run(cfg, http, telegram::unix_now(), &job.payload)
                }))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("fetch panicked")))
            };
            let _ = tx.send(res);
        });
        let mut lease = job.lease_seconds;
        let mut next_beat = Instant::now() + heartbeat_interval(lease);
        let mut beat_failures = 0u32;
        loop {
            if stop.load(Ordering::SeqCst) {
                cancel.store(true, Ordering::SeqCst);
                println!("job {} aborted: shutting down", job.id);
                return Outcome::Aborted;
            }
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(Ok((result, log))) => {
                    return Outcome::Finished {
                        ok: true,
                        result,
                        error: None,
                        log,
                    };
                }
                Ok(Err(e)) => {
                    let msg = truncate(&format!("{e:#}"), ERROR_CHARS);
                    return Outcome::Finished {
                        ok: false,
                        result: json!({}),
                        error: Some(msg.clone()),
                        log: vec![msg],
                    };
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Outcome::Finished {
                        ok: false,
                        result: json!({}),
                        error: Some("executor failed".into()),
                        log: vec![],
                    };
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            if Instant::now() >= next_beat {
                let reply = api.post(
                    &format!("/api/worker/jobs/{}/heartbeat", job.id),
                    &json!({"claim_token": job.claim_token, "log_tail": []}),
                );
                match decide(&reply, lease) {
                    Beat::Continue(l) => {
                        lease = l;
                        beat_failures = 0;
                        next_beat = Instant::now() + heartbeat_interval(lease);
                        println!("heartbeat ok job {}", job.id);
                    }
                    Beat::Stop(reason) => {
                        println!("job {} stopped by server ({reason})", job.id);
                        cancel.store(true, Ordering::SeqCst);
                        return Outcome::Aborted;
                    }
                    Beat::Lost => {
                        println!("job {} lease lost (409), stopping fetch", job.id);
                        cancel.store(true, Ordering::SeqCst);
                        return Outcome::Aborted;
                    }
                    Beat::Retry => {
                        println!("heartbeat failed job {}, will retry", job.id);
                        beat_failures += 1;
                        next_beat =
                            Instant::now() + backoff(beat_failures.min(2), Duration::from_secs(5));
                    }
                }
            }
        }
    })
}

/// Built-in `supplier.price_sync`: same shape as `run_supplier` (work in a scoped thread, heartbeat
/// here), but the batch runs for minutes, so the heartbeat carries the progress lines in `log_tail`.
fn run_price_sync(
    api: &dyn Transport,
    cfg: &Config,
    job: &Job,
    stop: &AtomicBool,
    http: &(dyn RawPost + Sync),
) -> Outcome {
    let cancel = AtomicBool::new(false);
    let log = Mutex::new(LogBuf::new());
    let (tx, rx) = mpsc::channel::<anyhow::Result<Option<Value>>>();
    thread::scope(|scope| {
        scope.spawn(|| {
            // owns the sender, so any exit of this thread disconnects the channel
            let tx = tx;
            let push = |l: String| {
                if let Ok(mut b) = log.lock() {
                    b.push(&l);
                }
            };
            let sleep = |d: Duration| sleep_cancellable(d, &cancel);
            let cancelled = || cancel.load(Ordering::SeqCst);
            let env = supplier::SyncEnv {
                now: &telegram::unix_now,
                sleep: &sleep,
                cancelled: &cancelled,
                log: &push,
            };
            // a panic must not escape: the scope would re-panic and the worker would die
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                supplier::run_price_sync(cfg, http, &job.payload, &env)
            }))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("fetch panicked")));
            let _ = tx.send(res);
        });
        let tail = || log.lock().map(|b| b.tail()).unwrap_or_default();
        let mut lease = job.lease_seconds;
        let mut next_beat = Instant::now() + heartbeat_interval(lease);
        let mut beat_failures = 0u32;
        loop {
            if stop.load(Ordering::SeqCst) {
                cancel.store(true, Ordering::SeqCst);
                println!("job {} aborted: shutting down", job.id);
                return Outcome::Aborted;
            }
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(Ok(Some(result))) => {
                    return Outcome::Finished {
                        ok: true,
                        result,
                        error: None,
                        log: tail(),
                    };
                }
                Ok(Ok(None)) => return Outcome::Aborted,
                Ok(Err(e)) => {
                    let msg = truncate(&format!("{e:#}"), ERROR_CHARS);
                    let mut log = tail();
                    log.push(msg.clone());
                    return Outcome::Finished {
                        ok: false,
                        result: json!({}),
                        error: Some(msg),
                        log,
                    };
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Outcome::Finished {
                        ok: false,
                        result: json!({}),
                        error: Some("executor failed".into()),
                        log: tail(),
                    };
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            if Instant::now() >= next_beat {
                let reply = api.post(
                    &format!("/api/worker/jobs/{}/heartbeat", job.id),
                    &json!({"claim_token": job.claim_token, "log_tail": tail()}),
                );
                match decide(&reply, lease) {
                    Beat::Continue(l) => {
                        lease = l;
                        beat_failures = 0;
                        next_beat = Instant::now() + heartbeat_interval(lease);
                        println!("heartbeat ok job {}", job.id);
                    }
                    Beat::Stop(reason) => {
                        println!("job {} stopped by server ({reason})", job.id);
                        cancel.store(true, Ordering::SeqCst);
                        return Outcome::Aborted;
                    }
                    Beat::Lost => {
                        println!("job {} lease lost (409), stopping price sync", job.id);
                        cancel.store(true, Ordering::SeqCst);
                        return Outcome::Aborted;
                    }
                    Beat::Retry => {
                        println!("heartbeat failed job {}, will retry", job.id);
                        beat_failures += 1;
                        next_beat =
                            Instant::now() + backoff(beat_failures.min(2), Duration::from_secs(5));
                    }
                }
            }
        }
    })
}

pub fn process(api: &dyn Transport, cfg: &Config, job: &Job, stop: &AtomicBool) {
    let tg = TelegramCurl {
        base_url: cfg.telegram_api_base.clone(),
        token: cfg.telegram_token.clone().unwrap_or_default(),
    };
    let secrets = cfg
        .suppliers
        .values()
        .flat_map(|s| [s.secret.clone(), s.app_id.clone()])
        .collect();
    process_full(
        api,
        cfg,
        job,
        stop,
        &tg,
        &telegram::default_sent_file(),
        &RawCurl { secrets },
    );
}

/// `process` with the Telegram transport and sent-counter file injected (tests).
#[cfg(test)]
pub fn process_with(
    api: &dyn Transport,
    cfg: &Config,
    job: &Job,
    stop: &AtomicBool,
    tg: &(dyn Transport + Sync),
    sent_file: &std::path::Path,
) {
    let secrets = cfg
        .suppliers
        .values()
        .flat_map(|s| [s.secret.clone(), s.app_id.clone()])
        .collect();
    process_full(api, cfg, job, stop, tg, sent_file, &RawCurl { secrets });
}

/// `process_with` plus the supplier HTTP transport injected (tests).
pub fn process_full(
    api: &dyn Transport,
    cfg: &Config,
    job: &Job,
    stop: &AtomicBool,
    tg: &(dyn Transport + Sync),
    sent_file: &std::path::Path,
    sup: &(dyn RawPost + Sync),
) {
    println!("claimed job {} type={}", job.id, job.kind);
    let outcome = if cfg.executors.contains_key(&job.kind) {
        run_child(api, cfg, job, stop)
    } else if is_builtin_echo(&job.kind) {
        run_echo(job, stop)
    } else if job.kind == "telegram.dispatch" {
        run_telegram(api, cfg, job, stop, tg, sent_file)
    } else if job.kind == crate::config::SUPPLIER_IMPORT {
        run_supplier(api, cfg, job, stop, sup)
    } else if job.kind == crate::config::SUPPLIER_PRICE_SYNC {
        run_price_sync(api, cfg, job, stop, sup)
    } else {
        Outcome::Finished {
            ok: false,
            result: json!({}),
            error: Some(format!("no executor for type {}", job.kind)),
            log: vec![],
        }
    };
    let Outcome::Finished {
        ok,
        result,
        error,
        log,
    } = outcome
    else {
        return;
    };
    let body = json!({
        "claim_token": job.claim_token,
        "status": if ok { "ok" } else { "failed" },
        "result": result,
        "error": error,
        "log_tail": log,
    });
    complete(api, job, &body, stop);
}

/// Retries only network errors and 5xx; 409 means the lease is gone and any other 4xx is
/// permanent, so both are dropped. With `stop` set, a single attempt is made.
fn complete(api: &dyn Transport, job: &Job, body: &Value, stop: &AtomicBool) {
    let status = body["status"].as_str().unwrap_or("?");
    for attempt in 0..5u32 {
        match api.post(&format!("/api/worker/jobs/{}/complete", job.id), body) {
            Ok(r) if r.status == 200 => return println!("completed {status} job {}", job.id),
            Ok(r) if r.status == 409 => return println!("complete ignored job {} (409)", job.id),
            Ok(r) if (400..500).contains(&r.status) && r.status != 429 => {
                return println!(
                    "complete rejected job {}: http {} (not retrying)",
                    job.id, r.status
                );
            }
            Ok(r) => println!("complete failed job {}: http {}", job.id, r.status),
            Err(e) => println!("complete failed job {}: {e:#}", job.id),
        }
        let wait = backoff(attempt, Duration::from_secs(2));
        let until = Instant::now() + wait;
        while Instant::now() < until && !stop.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(200));
        }
        if stop.load(Ordering::SeqCst) {
            return;
        }
    }
    println!("giving up completing job {} (lease will return it)", job.id);
}
