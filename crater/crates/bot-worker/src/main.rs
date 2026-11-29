//! hub-bot-worker: pulls jobs from the backend queue and runs local executors.

mod job;

use bot_worker::{config, http, telegram};
#[cfg(test)]
mod tests;

use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

fn install_signals() {
    // SAFETY: the handler only stores to an atomic, which is async-signal-safe.
    unsafe {
        libc::signal(libc::SIGINT, on_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, on_signal as *const () as libc::sighandler_t);
    }
}

fn sleep_unless_stopped(d: Duration) {
    let until = Instant::now() + d;
    while Instant::now() < until && !STOP.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn main() -> ExitCode {
    paths::migrate(
        &std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_default(),
    );
    if let Some(w) = config::permissions_warning(&config::config_path()) {
        eprintln!("hub-bot-worker: aviso: {w}");
    }
    let cfg = match config::load(&config::config_path()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("hub-bot-worker: {e:#}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = cfg.require_worker_token() {
        eprintln!("hub-bot-worker: {e:#}");
        return ExitCode::FAILURE;
    }
    install_signals();
    let types = config::job_types(&cfg);
    let api = http::Curl {
        base_url: cfg.base_url.clone(),
        token: cfg.worker_token.clone(),
    };
    println!(
        "worker {} polling {} every {}s types={}",
        cfg.worker_id,
        cfg.base_url,
        cfg.poll_seconds,
        types.join(",")
    );
    let poll = Duration::from_secs(cfg.poll_seconds);
    let mut failures = 0u32;
    while !STOP.load(Ordering::SeqCst) {
        match job::claim(&api, &cfg, &types) {
            Ok(Some(j)) => {
                failures = 0;
                job::process(&api, &cfg, &j, &STOP);
            }
            Ok(None) => {
                failures = 0;
                sleep_unless_stopped(poll);
            }
            Err(e) => {
                let wait = job::backoff(failures, poll);
                failures += 1;
                println!("{e:#}; retrying in {}s", wait.as_secs());
                sleep_unless_stopped(wait);
            }
        }
    }
    println!("worker stopped");
    ExitCode::SUCCESS
}
