//! Registry of local systems: start, stop, status by ports and logs.
//! Commands come from the TOML registry only, never from user input at runtime.

use anyhow::Context;
use serde::Deserialize;
use std::fs::{File, OpenOptions, create_dir_all};
use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Stopped,
    /// The `check` could not reach the system (exit 255, what ssh returns when it cannot connect).
    Unreachable,
    Partial,
    Starting,
    Running,
}

#[derive(Clone, Debug)]
pub struct Status {
    pub project: String,
    /// Grupo em que aparece (ver `Service::group_name`).
    pub group_name: String,
    pub id: String,
    pub name: String,
    pub description: String,
    pub url: String,
    pub state: State,
    pub managed: bool,
    /// Observation only (`read_only` in the registry): the UI greys it out.
    pub read_only: bool,
    pub error: Option<String>,
    /// What the hub is waiting on right now ("iniciando…", "parando…", "verificando…"), for a spinner.
    pub activity: Option<&'static str>,
}

#[derive(Deserialize, Default, Debug, PartialEq)]
#[serde(default)]
struct Config {
    /// Grupo (produto) nas telas; sem ele, a pasta do projeto sem o `-prod`.
    grupo: Option<String>,
    /// Modo (nome em `grupos.toml`); sem ele, valem os padrões do arquivo.
    modo: Option<String>,
    name: Option<String>,
    description: String,
    url: String,
    ports: Vec<u16>,
    /// Shell command whose exit 0 means "running" and 255 "unreachable" (for systems that live off this machine,
    /// e.g. over ssh); any other exit means stopped.
    check: Option<String>,
    /// Hostname of the only machine that runs this system; anywhere else it shows as unreachable and start/stop do nothing.
    only_on: Option<String>,
    /// Observation only: start/stop do nothing (e.g. a production site the hub just watches).
    read_only: bool,
    /// Name of an `[alias_dsn]` entry in the pgcli config: the database of this system (credentials stay there).
    db: Option<String>,
    cwd: Option<String>,
    pre: Vec<String>,
    start: String,
    stop: Vec<String>,
}

/// How long a `check` result is trusted before it is run again in the background.
const CHECK_EVERY: Duration = Duration::from_secs(5);
/// Exit code of a `check` that could not reach the system.
const UNREACHABLE_EXIT: i32 = 255;

#[derive(Default)]
struct Check {
    up: bool,
    unreachable: bool,
    at: Option<Instant>,
    running: bool,
}

#[derive(Default)]
struct Inner {
    child: Option<Child>,
    busy: bool,
    stopping: bool,
    error: Option<String>,
}

pub struct Service {
    project: String,
    id: String,
    cfg: Config,
    cwd: PathBuf,
    log_file: PathBuf,
    inner: Mutex<Inner>,
    check: Arc<Mutex<Check>>,
}

/// `status` of every system at once, one thread each: with WSL's mirrored network a closed port
/// does not refuse, it waits the whole 300 ms timeout, and in a row those added up to seconds.
pub fn statuses(list: &[Arc<Service>]) -> Vec<Status> {
    thread::scope(|scope| {
        let probes: Vec<_> = list.iter().map(|s| scope.spawn(|| s.status())).collect();
        probes
            .into_iter()
            .zip(list)
            .map(|(probe, s)| {
                probe.join().unwrap_or_else(|_| Status {
                    activity: None,
                    ..s.pending_status()
                })
            })
            .collect()
    })
}

/// After the registry files change: unchanged systems keep their instance (and the process this one
/// manages); a changed one that is running keeps the old definition until it stops.
pub fn merge(old: &[Arc<Service>], new: Vec<Arc<Service>>) -> Vec<Arc<Service>> {
    new.into_iter()
        .map(|n| {
            old.iter()
                .find(|o| o.project == n.project && o.id == n.id)
                .filter(|o| {
                    (o.cfg == n.cfg && o.cwd == n.cwd) || Service::child_alive(&mut o.lock())
                })
                .map_or(n, Arc::clone)
        })
        .collect()
}

pub fn default_group(project: &str) -> &str {
    project.strip_suffix("-prod").unwrap_or(project)
}

/// Junta os sistemas do mesmo grupo, na ordem de `order` (os que faltam vão para o fim, em ordem alfabética).
pub fn sort_by_group(list: &mut [Arc<Service>], order: &[String]) {
    let at = |g: &str| order.iter().position(|o| o == g).unwrap_or(order.len());
    list.sort_by(|a, b| {
        (at(a.group_name()), a.group_name()).cmp(&(at(b.group_name()), b.group_name()))
    });
}

pub fn port_open(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok()
}

/// `pid start-time boot-id` of a live process (`None` once it exited): a reused pid does not match.
fn process_identity(pid: libc::pid_t) -> Option<String> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // fields after the command name, which may itself contain spaces: state first, start time 20th
    let mut fields = stat.rsplit_once(") ")?.1.split_whitespace();
    if fields.next()? == "Z" {
        return None;
    }
    let started = fields.nth(18)?;
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    Some(format!("{pid} {started} {}", boot.trim()))
}

fn hostname() -> String {
    let name = std::fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .or_else(|| std::env::var("HOSTNAME").ok());
    name.unwrap_or_default().trim().to_string()
}

fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => Path::new(&home).join(rest),
        _ => PathBuf::from(path),
    }
}

impl Service {
    fn new(project: &str, id: &str, cfg: Config, root: &Path, log_dir: &Path) -> Self {
        let cwd = root.join(expand_home(cfg.cwd.as_deref().unwrap_or(".")));
        // project-scoped log name, so two projects can both have a service called "web"
        let log_name = if project.is_empty() {
            format!("{id}.log")
        } else {
            format!("{project}-{id}.log")
        };
        Self {
            project: project.to_string(),
            id: id.to_string(),
            cwd,
            log_file: log_dir.join(log_name),
            cfg,
            inner: Mutex::new(Inner::default()),
            check: Arc::default(),
        }
    }

    /// `only_on` names another machine than this one.
    fn elsewhere(&self) -> bool {
        self.cfg
            .only_on
            .as_deref()
            .is_some_and(|host| host != hostname())
    }

    pub fn read_only(&self) -> bool {
        self.cfg.read_only
    }

    pub fn log_file(&self) -> &Path {
        &self.log_file
    }

    /// Where the process group of `start` is recorded, so another hub (or side pane) can see and stop it.
    fn pid_file(&self) -> PathBuf {
        self.log_file.with_extension("pid")
    }

    /// The recorded process group, only while it is still the very same process (same boot, same start time).
    fn recorded_pgid(&self) -> Option<libc::pid_t> {
        let text = std::fs::read_to_string(self.pid_file()).ok()?;
        let pid: libc::pid_t = text.split_whitespace().next()?.parse().ok()?;
        (pid > 1 && process_identity(pid)? == text.trim()).then_some(pid)
    }

    /// There is something `stop` can act on: its own commands or a process some hub started.
    pub fn can_stop(&self) -> bool {
        !self.cfg.stop.is_empty()
            || Self::child_alive(&mut self.lock())
            || self.recorded_pgid().is_some()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn project(&self) -> &str {
        &self.project
    }

    /// O grupo do sistema (ex.: `acme`, que junta as pastas `acme` e `acme-prod`).
    pub fn group_name(&self) -> &str {
        self.cfg
            .grupo
            .as_deref()
            .filter(|g| !g.is_empty())
            .unwrap_or_else(|| default_group(&self.project))
    }

    pub fn mode(&self) -> Option<&str> {
        self.cfg.modo.as_deref()
    }

    /// Directory the system's commands run in.
    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    pub fn url(&self) -> &str {
        &self.cfg.url
    }

    /// pgcli alias of this system's database, if it has one.
    pub fn db(&self) -> Option<&str> {
        self.cfg.db.as_deref()
    }

    fn child_alive(inner: &mut Inner) -> bool {
        inner
            .child
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }

    fn all_ports_open(&self) -> bool {
        !self.cfg.ports.is_empty() && self.cfg.ports.iter().all(|p| port_open(*p))
    }

    /// Last `check` result; a stale one is refreshed in a thread, so this never blocks the UI.
    fn check_up(&self) -> bool {
        let Some(cmd) = self.cfg.check.clone() else {
            return false;
        };
        let mut c = self.check.lock().unwrap_or_else(|e| e.into_inner());
        if !c.running && c.at.is_none_or(|t| t.elapsed() >= CHECK_EVERY) {
            c.running = true;
            let (cache, cwd) = (self.check.clone(), self.cwd.clone());
            thread::spawn(move || {
                let code = Command::new("bash")
                    .args(["-c", &cmd])
                    .current_dir(cwd)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map_or(None, |s| s.code());
                let mut c = cache.lock().unwrap_or_else(|e| e.into_inner());
                (c.up, c.unreachable, c.at, c.running) = (
                    code == Some(0),
                    code == Some(UNREACHABLE_EXIT),
                    Some(Instant::now()),
                    false,
                );
            });
        }
        c.up
    }

    /// The last `check` could not reach the system (stale until the next result).
    fn check_unreachable(&self) -> bool {
        self.cfg.check.is_some()
            && self
                .check
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .unreachable
    }

    /// Makes the next `status` re-run `check` (after start/stop changed the world).
    /// True until the first/next `check` result after a `recheck`.
    fn check_pending(&self) -> bool {
        self.cfg.check.is_some()
            && self
                .check
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .at
                .is_none()
    }

    fn recheck(&self) {
        self.check.lock().unwrap_or_else(|e| e.into_inner()).at = None;
    }

    pub fn status(&self) -> Status {
        if self.elsewhere() {
            return self.snapshot(State::Unreachable, false, None, None);
        }
        let opened: Vec<bool> = self.cfg.ports.iter().map(|p| port_open(*p)).collect();
        let mut inner = self.lock();
        let alive = Self::child_alive(&mut inner);
        let running = alive || self.recorded_pgid().is_some();
        // a system without ports counts as running while the process the hub started is alive
        let all = if self.cfg.check.is_some() {
            self.check_up()
        } else if opened.is_empty() {
            running
        } else {
            opened.iter().all(|o| *o)
        };
        let state = if inner.busy || (running && !all) {
            State::Starting
        } else if all {
            State::Running
        } else if self.check_unreachable() {
            State::Unreachable
        } else if opened.iter().any(|o| *o) {
            State::Partial
        } else {
            State::Stopped
        };
        let activity = if inner.stopping {
            Some("parando…")
        } else if inner.busy {
            Some("iniciando…")
        } else if self.check_pending() {
            Some("verificando…")
        } else {
            None
        };
        self.snapshot(state, alive, inner.error.clone(), activity)
    }

    /// Stand-in until the first `status` returns: probing ports can take 300 ms each, which the
    /// first frame must not wait for. Systems of another machine need no probing, so they are exact.
    pub fn pending_status(&self) -> Status {
        if self.elsewhere() {
            return self.status();
        }
        self.snapshot(State::Stopped, false, None, Some("verificando…"))
    }

    fn snapshot(
        &self,
        state: State,
        managed: bool,
        error: Option<String>,
        activity: Option<&'static str>,
    ) -> Status {
        Status {
            project: self.project.clone(),
            group_name: self.group_name().to_string(),
            id: self.id.clone(),
            name: self.cfg.name.clone().unwrap_or_else(|| self.id.clone()),
            description: self.cfg.description.clone(),
            url: self.cfg.url.clone(),
            state,
            managed,
            read_only: self.cfg.read_only,
            error,
            activity,
        }
    }

    fn sh(&self, cmd: &str, log: &File) -> anyhow::Result<bool> {
        let status = Command::new("bash")
            .args(["-c", cmd])
            .current_dir(&self.cwd)
            .stdout(log.try_clone()?)
            .stderr(log.try_clone()?)
            .status()?;
        Ok(status.success())
    }

    /// Runs `pre`, then spawns `start` in the background; returns at once.
    pub fn start(self: &Arc<Self>) {
        if self.elsewhere() || self.cfg.read_only {
            return;
        }
        let already_up = self.all_ports_open() || self.recorded_pgid().is_some();
        {
            let mut inner = self.lock();
            if inner.busy || already_up || Self::child_alive(&mut inner) {
                return;
            }
            inner.busy = true;
            inner.error = None;
        }
        let this = Arc::clone(self);
        thread::spawn(move || {
            let result = this.try_start();
            this.recheck();
            let mut inner = this.lock();
            if let Err(e) = result {
                inner.error = Some(e);
            }
            inner.busy = false;
        });
    }

    fn try_start(&self) -> Result<(), String> {
        let io = |e: std::io::Error| e.to_string();
        if let Some(dir) = self.log_file.parent() {
            create_dir_all(dir).map_err(io)?;
        }
        let mut log = File::create(&self.log_file).map_err(io)?;
        for cmd in &self.cfg.pre {
            writeln!(log, "$ {cmd}").map_err(io)?;
            if !self.sh(cmd, &log).map_err(|e| e.to_string())? {
                return Err(format!("falhou: {cmd}"));
            }
        }
        if !self.cfg.start.is_empty() {
            writeln!(log, "$ {}", self.cfg.start).map_err(io)?;
            let child = Command::new("bash")
                .args(["-c", &self.cfg.start])
                .current_dir(&self.cwd)
                .stdin(Stdio::null())
                .stdout(log.try_clone().map_err(io)?)
                .stderr(log.try_clone().map_err(io)?)
                .process_group(0)
                .spawn()
                .map_err(io)?;
            if let Some(identity) = process_identity(child.id() as libc::pid_t) {
                std::fs::write(self.pid_file(), identity).map_err(io)?;
            }
            self.lock().child = Some(child);
        }
        Ok(())
    }

    /// Terminates the process this hub started (whole process group); containers are untouched.
    pub fn kill_managed(&self) {
        let Some(mut child) = self.lock().child.take() else {
            return;
        };
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        let pgid = child.id() as libc::pid_t;
        // SAFETY: killpg only signals the process group this hub created with process_group(0).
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

    /// Terminates a process group another hub started and left recorded.
    fn kill_recorded(&self) {
        if let Some(pgid) = self.recorded_pgid() {
            // SAFETY: killpg only signals the group whose leader was verified to be the one recorded.
            unsafe { libc::killpg(pgid, libc::SIGTERM) };
            let deadline = Instant::now() + Duration::from_secs(5);
            while self.recorded_pgid().is_some() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(50));
            }
            if self.recorded_pgid().is_some() {
                unsafe { libc::killpg(pgid, libc::SIGKILL) };
            }
        }
        let _ = std::fs::remove_file(self.pid_file());
    }

    /// Marks the system as stopping at once, then runs [`Service::stop`] in a thread.
    pub fn stop_in_background(self: &Arc<Self>) {
        if self.cfg.read_only {
            return;
        }
        self.lock().stopping = true;
        let this = Arc::clone(self);
        thread::spawn(move || this.stop());
    }

    /// Para e sobe de novo, sem travar quem chamou. Não mexe no que só se observa ou roda em outra máquina.
    pub fn restart_in_background(self: &Arc<Self>) {
        if self.cfg.read_only || self.elsewhere() {
            return;
        }
        self.lock().stopping = true;
        let this = Arc::clone(self);
        thread::spawn(move || {
            this.stop();
            this.start();
        });
    }

    pub fn stop(&self) {
        if self.elsewhere() || self.cfg.read_only {
            return;
        }
        self.lock().stopping = true;
        self.kill_managed();
        self.kill_recorded();
        if let Some(dir) = self.log_file.parent() {
            let _ = create_dir_all(dir);
        }
        if let Ok(mut log) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_file)
        {
            for cmd in &self.cfg.stop {
                let _ = writeln!(log, "$ {cmd}");
                let _ = self.sh(cmd, &log);
            }
        }
        self.recheck();
        let mut inner = self.lock();
        inner.error = None;
        inner.stopping = false;
    }

    pub fn log_tail(&self, lines: usize) -> String {
        let text = std::fs::read(&self.log_file).map(|b| String::from_utf8_lossy(&b).into_owned());
        let text = text.unwrap_or_default();
        let all: Vec<&str> = text.lines().collect();
        all[all.len().saturating_sub(lines)..].join("\n")
    }
}

/// Parses the registry; table order in the file is the display order.
pub fn load(config: &Path, root: &Path, log_dir: &Path) -> anyhow::Result<Vec<Arc<Service>>> {
    load_project("", config, root, log_dir)
}

/// Same as [`load`], tagging every service with `project` (empty = no project).
pub fn load_project(
    project: &str,
    config: &Path,
    root: &Path,
    log_dir: &Path,
) -> anyhow::Result<Vec<Arc<Service>>> {
    let text =
        std::fs::read_to_string(config).with_context(|| format!("lendo {}", config.display()))?;
    let table: toml::Table = text
        .parse()
        .with_context(|| format!("TOML inválido em {}", config.display()))?;
    table
        .into_iter()
        .map(|(id, value)| {
            let cfg: Config = value
                .try_into()
                .with_context(|| format!("sistema '{id}'"))?;
            Ok(Arc::new(Service::new(project, &id, cfg, root, log_dir)))
        })
        .collect()
}

#[cfg(test)]
mod tests;
