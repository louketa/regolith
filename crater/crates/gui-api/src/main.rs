//! `regolith-api`: backend da GUI do regolith (app do Windows, wry/WebView2).
//!
//! Roda no WSL e fala JSON por linha: um pedido por linha no stdin
//! (`{"id":1,"cmd":"themes","args":{}}`) e, no stdout, uma resposta por pedido
//! (`{"id":1,"ok":true,"data":...}`) mais eventos empurrados
//! (`{"event":"gpu","data":...}`) para os tópicos assinados com `subscribe`.
//! Tudo vem dos mesmos crates do TUI (services, mod-gpu, theme): aqui só há tradução para JSON.
//! Quando o stdin fecha (a GUI saiu), o que a API subiu é derrubado, igual ao `hub`.

mod conf;
mod tabs;

use anyhow::{Context, anyhow, bail};
use mod_gpu::gpu::client;
use mod_gpu::gpu::state::{DaemonStatus, Request, daemon_status};
use mod_gpu::pstates::model::{self as pstate, Tracker};
use mod_gpu::winpath;
use regolith_core::brain::Brain;
use serde_json::{Value, json};
use services::{Service, State, Status};
use std::collections::HashSet;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::thread;
use std::time::Duration;
use theme_engine::{Ctx, palette, state};

/// Gerador do JSON de um tópico empurrado.
type Feed = fn(&Api) -> Value;

struct Api {
    /// Relido quando o editor de configuração salva.
    services: RwLock<Vec<Arc<Service>>>,
    out: Mutex<std::io::Stdout>,
    topics: Mutex<HashSet<String>>,
    /// Variáveis da Calc (`x = 5`, `ans`), só em memória como no TUI.
    calc: Mutex<regolith_core::calc_src::Vars>,
    /// Última leitura de CPU (o painel Recursos calcula % entre duas leituras).
    cpu_prev: Mutex<Option<regolith_core::home_src::CpuSample>>,
    /// Ambiente ativo dos Bots (índice em `Envs`).
    bots_env: AtomicUsize,
    /// Sessão do Mega Brain (microfone); criada no primeiro uso.
    brain: Mutex<Option<Brain>>,
}

/// A GUI do Windows sobe a API por `wsl.exe -e sh -c`, sem shell de login: o PATH vem sem `~/.local/bin` (gh, claude...) e
/// sem `~/.cargo/bin`. Põe essas pastas na frente, para a API achar as mesmas ferramentas que o TUI acha.
fn fix_path(home: &std::path::Path) {
    let mut dirs: Vec<PathBuf> = [".local/bin", ".cargo/bin", "go/bin"]
        .iter()
        .map(|d| home.join(d))
        .filter(|d| d.is_dir())
        .collect();
    dirs.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let mut seen = HashSet::new();
    dirs.retain(|d| seen.insert(d.clone()));
    if let Ok(path) = std::env::join_paths(dirs) {
        // SAFETY: chamado no início do `main`, antes de qualquer thread existir.
        unsafe { std::env::set_var("PATH", path) };
    }
}

fn main() -> anyhow::Result<()> {
    let home = PathBuf::from(std::env::var_os("HOME").context("HOME não definido")?);
    fix_path(&home);
    paths::migrate(&home);
    let api = Arc::new(Api {
        services: RwLock::new(load_services(&home)),
        out: Mutex::new(std::io::stdout()),
        topics: Mutex::new(HashSet::new()),
        calc: Mutex::new(Default::default()),
        cpu_prev: Mutex::new(None),
        bots_env: AtomicUsize::new(0),
        brain: Mutex::new(None),
    });

    let ears = Arc::clone(&api);
    thread::spawn(move || ears.brain_loop());
    let poller = Arc::clone(&api);
    thread::spawn(move || poller.poll_loop());

    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let api = Arc::clone(&api);
        // um thread por pedido: `theme set` leva segundos e não pode travar o resto
        thread::spawn(move || api.handle(&line));
    }
    for svc in api.systems() {
        svc.kill_managed();
    }
    // a janela fechou: o microfone não fica ligado sozinho
    if let Some(b) = api.brain.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        b.stop();
    }
    Ok(())
}

/// Mesmo carregamento do `hub` sem argumentos: todos os projetos de `configuracoes/projects`.
fn load_services(home: &std::path::Path) -> Vec<Arc<Service>> {
    let log_dir = paths::cache_dir(home);
    let projects = std::env::var_os("HUB_TUI_PROJECTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| paths::conf_file(home, "projects"));
    let mut names: Vec<String> = std::fs::read_dir(&projects)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    let mut all = Vec::new();
    for name in names {
        let config = projects.join(&name).join("services.toml");
        if config.exists() {
            match services::load_project(&name, &config, home, &log_dir) {
                Ok(list) => all.extend(list),
                Err(e) => eprintln!("projeto {name}: {e:#}"),
            }
        }
    }
    services::sort_by_group(&mut all, &regolith_core::products::registered(home));
    all
}

impl Api {
    fn systems(&self) -> Vec<Arc<Service>> {
        self.services
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn reload_services(&self) {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let fresh = load_services(&home);
        let mut list = self.services.write().unwrap_or_else(|e| e.into_inner());
        *list = services::merge(&list, fresh);
    }

    /// Aplica uma ação no Mega Brain e devolve como ele ficou.
    fn with_brain(&self, act: impl FnOnce(&mut Brain)) -> Value {
        let mut slot = self.brain.lock().unwrap_or_else(|e| e.into_inner());
        let brain = slot.get_or_insert_with(|| {
            Brain::new(PathBuf::from(std::env::var_os("HOME").unwrap_or_default()))
        });
        act(brain);
        json!(brain.snapshot())
    }

    /// Enquanto o ouvido está ligado, cada novidade vira um evento `brain`.
    fn brain_loop(&self) {
        loop {
            thread::sleep(Duration::from_millis(150));
            let changed = {
                let mut slot = self.brain.lock().unwrap_or_else(|e| e.into_inner());
                slot.as_mut()
                    .and_then(|b| b.tick().then(|| json!(b.snapshot())))
            };
            if let Some(data) = changed {
                self.send(&json!({"event": "brain", "data": data}));
            }
        }
    }

    fn send(&self, value: &Value) {
        let mut out = self.out.lock().unwrap_or_else(|e| e.into_inner());
        let _ = writeln!(out, "{value}");
        let _ = out.flush();
    }

    fn handle(&self, line: &str) {
        let (id, result) = match serde_json::from_str::<Value>(line) {
            Ok(req) => {
                let id = req.get("id").cloned().unwrap_or(Value::Null);
                let cmd = req.get("cmd").and_then(Value::as_str).unwrap_or("");
                let args = req.get("args").cloned().unwrap_or(Value::Null);
                (id, self.dispatch(cmd, &args))
            }
            Err(e) => (Value::Null, Err(anyhow!("pedido inválido: {e}"))),
        };
        self.send(&match result {
            Ok(data) => json!({"id": id, "ok": true, "data": data}),
            Err(e) => json!({"id": id, "ok": false, "error": format!("{e:#}")}),
        });
    }

    fn dispatch(&self, cmd: &str, args: &Value) -> anyhow::Result<Value> {
        let text = |k: &str| {
            args.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        match cmd {
            "ping" => Ok(json!("pong")),
            "hello" => Ok(hello()),
            "subscribe" => {
                let list = args.get("topics").and_then(Value::as_array);
                let mut topics = self.topics.lock().unwrap_or_else(|e| e.into_inner());
                *topics = list
                    .into_iter()
                    .flatten()
                    .filter_map(|t| t.as_str().map(String::from))
                    .collect();
                Ok(Value::Null)
            }
            "themes" => themes(),
            "theme_set" => theme_set(&text("name")),
            "systems" => Ok(systems_json(&self.systems())),
            "system_start" => {
                self.service(&text("project"), &text("id"))?.start();
                Ok(Value::Null)
            }
            "system_stop" => {
                self.service(&text("project"), &text("id"))?
                    .stop_in_background();
                Ok(Value::Null)
            }
            "system_restart" => {
                self.service(&text("project"), &text("id"))?
                    .restart_in_background();
                Ok(Value::Null)
            }
            "system_log" => Ok(json!(
                self.service(&text("project"), &text("id"))?.log_tail(200)
            )),
            "gpu" => Ok(gpu_json()),
            "pstates" => Ok(pstates_json()),
            "gpu_mode" => gpu_request(Request::ApplyMode {
                mem: int(args, "mem")?,
            }),
            "gpu_auto" => gpu_request(Request::SetAuto {
                on: args.get("on").and_then(Value::as_bool).unwrap_or(false),
            }),
            "gpu_max" => gpu_request(Request::SetGpuMax {
                mhz: int(args, "mhz")?,
            }),
            "gpu_resume" => gpu_request(Request::ToggleResume),
            "gpu_deep" => {
                let on = args.get("on").and_then(Value::as_bool).unwrap_or(false);
                winpath::set_deepmode(on).context("modo jogo")?;
                Ok(json!(winpath::deepmode_enabled()))
            }
            "sysinfo" => Ok(sysinfo()),
            other => conf::dispatch(self, other, args)
                .or_else(|| tabs::dispatch(self, other, args))
                .unwrap_or_else(|| bail!("comando desconhecido: {other}")),
        }
    }

    fn service(&self, project: &str, id: &str) -> anyhow::Result<Arc<Service>> {
        self.systems()
            .into_iter()
            .find(|s| s.project() == project && s.id() == id)
            .with_context(|| format!("sistema {project}/{id} não existe"))
    }

    /// Empurra eventos só dos tópicos assinados e só quando mudam (a GUI não precisa de ruído).
    fn poll_loop(&self) {
        let mut last: [String; 4] = Default::default();
        loop {
            let topics = self
                .topics
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            let feeds: [(&str, Feed); 4] = [
                ("systems", |a| systems_json(&a.systems())),
                ("gpu", |_| gpu_json()),
                ("pstates", |_| pstates_json()),
                ("sysinfo", |_| sysinfo()),
            ];
            for (i, (name, make)) in feeds.iter().enumerate() {
                if !topics.contains(*name) {
                    last[i].clear();
                    continue;
                }
                let data = make(self);
                let s = data.to_string();
                if s != last[i] {
                    last[i] = s;
                    self.send(&json!({"event": name, "data": data}));
                }
            }
            thread::sleep(Duration::from_millis(1000));
        }
    }
}

fn int(args: &Value, key: &str) -> anyhow::Result<i32> {
    args.get(key)
        .and_then(Value::as_i64)
        .and_then(|n| i32::try_from(n).ok())
        .with_context(|| format!("falta o número '{key}'"))
}

fn hello() -> Value {
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "wsl": winpath::is_wsl(),
        "host": std::fs::read_to_string("/etc/hostname").unwrap_or_default().trim(),
        "user": std::env::var("USER").unwrap_or_default(),
    })
}

// ---------- temas ----------

/// Todas as paletas com as cores, para a GUI montar o seletor e trocar o tema sem ir ao disco de novo.
fn themes() -> anyhow::Result<Value> {
    let ctx = Ctx::from_env()?;
    let list: Vec<Value> = palette::palettes(&ctx)
        .iter()
        .filter_map(|name| {
            let p = palette::load(&ctx, name).ok()?;
            Some(json!({
                "name": name,
                "label": palette::label(&p),
                "kind": p.get("kind").and_then(|k| k.as_str()).unwrap_or("dark"),
                "colors": p.get("colors"),
                "diff": p.get("diff"),
                "mascot": p.get("mascot"),
                "features": p.get("features"),
            }))
        })
        .collect();
    Ok(json!({"current": state::current(&ctx), "list": list}))
}

/// Aplica pelo próprio `theme set` (gera tudo: WezTerm, tmux, nvim...), igual ao TUI.
fn theme_set(name: &str) -> anyhow::Result<Value> {
    if name.is_empty() || name.starts_with('-') || name.contains(['/', ' ']) {
        bail!("nome de tema inválido");
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let local = format!("{home}/.local/bin/theme");
    let bin = if std::path::Path::new(&local).exists() {
        local
    } else {
        "theme".into()
    };
    let out = Command::new(bin).args(["set", name]).output()?;
    if !out.status.success() {
        bail!(
            "{}",
            String::from_utf8_lossy(&out.stderr)
                .lines()
                .next_back()
                .unwrap_or("theme set falhou")
        );
    }
    Ok(json!(name))
}

// ---------- sistemas ----------

fn state_name(s: State) -> &'static str {
    match s {
        State::Stopped => "stopped",
        State::Unreachable => "unreachable",
        State::Partial => "partial",
        State::Starting => "starting",
        State::Running => "running",
    }
}

fn status_json(s: &Status) -> Value {
    json!({
        "project": s.project, "grupo": s.group_name, "id": s.id, "name": s.name, "description": s.description,
        "url": s.url, "state": state_name(s.state), "managed": s.managed,
        "read_only": s.read_only, "error": s.error, "activity": s.activity,
    })
}

/// Systems hidden in the settings are left out of every screen (and not probed).
fn systems_json(list: &[Arc<Service>]) -> Value {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let cfg = regolith_core::settings::Settings::load(&regolith_core::settings::path(&home));
    let shown: Vec<Arc<Service>> = list
        .iter()
        .filter(|s| !cfg.hides(s.project(), s.id()))
        .cloned()
        .collect();
    let groups = regolith_core::groups::Groups::load(&home);
    Value::Array(
        services::statuses(&shown)
            .iter()
            .zip(&shown)
            .map(|(s, service)| {
                let mut v = status_json(s);
                v["group"] = json!(groups.of_mode(&s.project, &s.id, service.mode()));
                v
            })
            .collect(),
    )
}

// ---------- GPU ----------

/// Tempo em cada P-state: vive enquanto a API vive e só avança quando alguém lê a GPU (tópicos `gpu`/`pstates`).
fn tracker() -> &'static Mutex<Tracker> {
    static T: OnceLock<Mutex<Tracker>> = OnceLock::new();
    T.get_or_init(Default::default)
}

fn track(sample: Option<&mod_gpu::nvidia::GpuSample>, now: i64) {
    if let Some(s) = sample {
        tracker()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .observe(now, s);
    }
}

/// Seção P-states: o mesmo relatório que o TUI desenha (`mod_gpu::pstates::model`).
fn pstates_json() -> Value {
    let snap = client::snapshot();
    let now = winpath::epoch_now();
    track(snap.sample.as_ref(), now);
    let detail = pstate::read_detail();
    let report = pstate::build_report(
        &tracker().lock().unwrap_or_else(|e| e.into_inner()),
        snap.sample.as_ref(),
        detail.as_ref(),
        snap.daemon.as_ref(),
        now,
    );
    let mut v = serde_json::to_value(report).unwrap_or(Value::Null);
    v["wsl"] = json!(winpath::is_wsl());
    v["now"] = json!(now);
    v
}

fn gpu_json() -> Value {
    let snap = client::snapshot();
    let now = winpath::epoch_now();
    track(snap.sample.as_ref(), now);
    let status = match daemon_status(snap.daemon.as_ref(), now) {
        DaemonStatus::Online => "online",
        DaemonStatus::ObserveOnly => "observe",
        DaemonStatus::Offline => "offline",
    };
    let sample = snap.sample.map(|g| {
        json!({
            "pstate": g.pstate, "core": g.core_mhz, "mem": g.mem_mhz, "watts": g.watts,
            "temp": g.temp_c, "util": g.util_pct, "vram_used": g.vram_used_mb, "vram_free": g.vram_free_mb,
        })
    });
    let daemon = snap.daemon.map(|d| {
        json!({
            "mode": d.mode, "mem_target": d.mem_target, "auto": d.auto, "gpu_max": d.gpu_max,
            "protected": d.protected, "resume": d.resume, "tdr_alert": d.tdr_alert,
            "health": d.health.map(|h| json!({"seven_days": h.seven_days, "since": h.since_text, "last": h.last})),
            "last_result": d.last_result.map(|r| json!({"id": r.id, "ok": r.ok, "msg": r.msg})),
        })
    });
    json!({
        "wsl": winpath::is_wsl(), "status": status, "sample": sample, "daemon": daemon,
        "log": snap.log_tail, "deep": winpath::deepmode_enabled(),
    })
}

fn gpu_request(req: Request) -> anyhow::Result<Value> {
    Ok(json!(client::send_request(&req)?))
}

// ---------- máquina ----------

fn sysinfo() -> Value {
    let mem = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let kb = |key: &str| {
        mem.lines()
            .find_map(|l| {
                l.strip_prefix(key)?
                    .trim()
                    .strip_suffix("kB")?
                    .trim()
                    .parse::<u64>()
                    .ok()
            })
            .unwrap_or(0)
    };
    let load = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let load: Vec<f64> = load
        .split_whitespace()
        .take(3)
        .filter_map(|v| v.parse().ok())
        .collect();
    let up = std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|u| u.split_whitespace().next()?.parse::<f64>().ok())
        .unwrap_or(0.0);
    json!({
        "mem_total_mb": kb("MemTotal:") / 1024,
        "mem_available_mb": kb("MemAvailable:") / 1024,
        "load": load,
        "uptime_s": up as u64,
        "cores": thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api() -> Api {
        Api {
            services: RwLock::new(Vec::new()),
            out: Mutex::new(std::io::stdout()),
            topics: Mutex::new(HashSet::new()),
            calc: Mutex::new(Default::default()),
            cpu_prev: Mutex::new(None),
            bots_env: AtomicUsize::new(0),
            brain: Mutex::new(None),
        }
    }

    #[test]
    fn ping_and_unknown_command() {
        let a = api();
        assert_eq!(a.dispatch("ping", &Value::Null).unwrap(), json!("pong"));
        assert!(a.dispatch("nada", &Value::Null).is_err());
    }

    #[test]
    fn subscribe_replaces_topics() {
        let a = api();
        a.dispatch("subscribe", &json!({"topics": ["gpu", "systems"]}))
            .unwrap();
        a.dispatch("subscribe", &json!({"topics": ["gpu"]}))
            .unwrap();
        let t = a.topics.lock().unwrap();
        assert!(t.contains("gpu") && !t.contains("systems"));
    }

    #[test]
    fn unknown_system_is_an_error() {
        assert!(api().service("x", "y").is_err());
    }

    #[test]
    fn theme_name_is_validated() {
        assert!(theme_set("").is_err());
        assert!(theme_set("--evil").is_err());
        assert!(theme_set("a/b").is_err());
    }

    #[test]
    fn gpu_numbers_are_required() {
        assert!(int(&json!({}), "mem").is_err());
        assert_eq!(int(&json!({"mem": 810}), "mem").unwrap(), 810);
    }

    #[test]
    fn sysinfo_has_memory() {
        assert!(sysinfo()["mem_total_mb"].as_u64().unwrap() > 0);
    }
}
