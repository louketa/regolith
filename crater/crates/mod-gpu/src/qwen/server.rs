//! Estado e controle do llama-server (Windows). WSL está em NAT, então tudo vai via binários do Windows.

use crate::{nvidia, winpath};
use serde::Deserialize;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    pub id: &'static str,
    pub name: &'static str,
    pub ctx: u32,
    /// Trecho do nome do arquivo do modelo, para reconhecer o perfil no ar.
    pub model_hint: &'static str,
    pub desc: &'static str,
    pub note: &'static str,
}

/// Único perfil que sobrou (os de Q4_K_XL foram removidos junto com o modelo).
pub const DEFAULT_PROFILE: &str = "jailbreak";

pub const PROFILES: [Profile; 1] = [Profile {
    id: "jailbreak",
    name: "JAILBREAK",
    ctx: 65536,
    model_hint: "abliterated",
    desc: "64k / ncmoe 42 / abliterated",
    note: "sem filtro de recusa - tool calling verificado",
}];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    Down,
    Loading,
    Up,
}

#[derive(Debug, Clone)]
pub struct ServerState {
    pub phase: Phase,
    pub active_profile: Option<&'static str>,
    pub ctx: u32,
    pub ram_gb: f64,
}

#[derive(Debug, Clone)]
pub struct QwenSnapshot {
    pub server: ServerState,
    pub gpu: Option<nvidia::GpuSample>,
    /// O projeto com a chamada da `/local-agent` mais recente (`agent::pick_watched`) — `None` se
    /// nenhum projeto já rodou a skill.
    pub watched: Option<Watched>,
    pub saved_profile: String,
    pub log_tail: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Watched {
    pub scope: super::agent::Scope,
    pub active_agent: Option<String>,
    /// Últimas linhas de `.claude/local-agent.log` (ainda cru — `qwen::activity::parse_lines` lê isso).
    pub activity: Vec<String>,
    /// mtime do log — pro `qwen::activity::current_call` decidir se a última chamada ainda está
    /// "fresca", sem precisar parsear o timestamp ISO de cada linha.
    pub log_mtime: SystemTime,
    /// Sessão mais recente do projeto no `opencode.db` (texto, etapas e arquivos tocados).
    pub live: Option<super::live::Live>,
}

#[derive(Deserialize)]
struct Props {
    model_path: Option<String>,
    default_generation_settings: Option<GenSettings>,
}
#[derive(Deserialize)]
struct GenSettings {
    n_ctx: Option<u32>,
}

/// Memória (working set) do llama-server em GB, lida do `tasklist` (None = processo não existe).
pub fn parse_tasklist_gb(csv: &str) -> Option<f64> {
    let line = csv
        .lines()
        .find(|l| l.to_lowercase().contains("llama-server"))?;
    // "llama-server.exe","1234","Console","1","12,345,678 K"
    let mem = line.trim().rsplit("\",\"").next()?;
    let digits: String = mem.chars().filter(|c| c.is_ascii_digit()).collect();
    let kb: f64 = digits.parse().ok()?;
    Some((kb / 1024.0 / 1024.0 * 10.0).round() / 10.0)
}

pub fn match_profile(ctx: u32, model: &str) -> Option<&'static str> {
    PROFILES
        .iter()
        .find(|p| p.ctx == ctx && model.contains(p.model_hint))
        .map(|p| p.id)
}

pub fn read_server() -> ServerState {
    let ram = winpath::run_windows(
        "tasklist.exe",
        &["/FI", "IMAGENAME eq llama-server.exe", "/FO", "CSV", "/NH"],
    )
    .and_then(|o| parse_tasklist_gb(&o));
    let Some(ram_gb) = ram else {
        return ServerState {
            phase: Phase::Down,
            active_profile: None,
            ctx: 0,
            ram_gb: 0.0,
        };
    };
    let base = format!("http://127.0.0.1:{}", winpath::QWEN_PORT);
    let health = winpath::run_windows("curl.exe", &["-s", "-m", "2", &format!("{base}/health")])
        .unwrap_or_default();
    if !health.contains("\"ok\"") {
        return ServerState {
            phase: Phase::Loading,
            active_profile: None,
            ctx: 0,
            ram_gb,
        };
    }
    let props = winpath::run_windows("curl.exe", &["-s", "-m", "2", &format!("{base}/props")])
        .and_then(|t| serde_json::from_str::<Props>(&t).ok());
    let (ctx, model) = props
        .map(|p| {
            (
                p.default_generation_settings
                    .and_then(|g| g.n_ctx)
                    .unwrap_or(0),
                p.model_path.unwrap_or_default().replace('\\', "/"),
            )
        })
        .unwrap_or((0, String::new()));
    ServerState {
        phase: Phase::Up,
        active_profile: match_profile(ctx, &model),
        ctx,
        ram_gb,
    }
}

pub fn read_saved_profile() -> String {
    if !winpath::is_wsl() {
        return DEFAULT_PROFILE.into();
    }
    fs::read_to_string(winpath::qwen_conf())
        .ok()
        .and_then(|t| {
            t.lines()
                .filter_map(|l| l.trim().strip_prefix("perfil="))
                .last()
                .map(|v| v.trim().to_string())
        })
        .filter(|id| PROFILES.iter().any(|p| p.id == id))
        .unwrap_or_else(|| DEFAULT_PROFILE.into())
}

/// `wsl` and `path` are injected for tests; outside WSL nothing is read or written.
fn save_profile_in(wsl: bool, path: &Path, id: &str) {
    if !wsl {
        return;
    }
    let mut lines: Vec<String> = fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim_start().starts_with("perfil="))
        .map(str::to_string)
        .collect();
    lines.push(format!("perfil={id}"));
    let _ = fs::write(path, lines.join("\r\n") + "\r\n");
}

pub fn snapshot() -> QwenSnapshot {
    if !winpath::is_wsl() {
        let server = ServerState {
            phase: Phase::Down,
            active_profile: None,
            ctx: 0,
            ram_gb: 0.0,
        };
        return QwenSnapshot {
            server,
            gpu: None,
            watched: None,
            saved_profile: read_saved_profile(),
            log_tail: Vec::new(),
        };
    }
    QwenSnapshot {
        server: read_server(),
        gpu: nvidia::read_sample(),
        watched: watch(),
        saved_profile: read_saved_profile(),
        log_tail: winpath::tail_lines(&winpath::qwen_log(), 40),
    }
}

/// Descobre os projetos e escolhe o observado (`agent::pick_watched`) de novo a cada poll — sem
/// cache, pra trocar sozinho assim que outro projeto ganhar uma chamada mais recente.
fn watch() -> Option<Watched> {
    let scopes = super::agent::discover_scopes();
    let scope = super::agent::pick_watched(&scopes)?;
    let log_path = super::agent::activity_log_path(&scope)?;
    let log_mtime = fs::metadata(&log_path).and_then(|m| m.modified()).ok()?;
    Some(Watched {
        active_agent: super::agent::read_agent_for(&scope),
        activity: winpath::tail_lines(&log_path, 20),
        log_mtime,
        live: super::live::read_live(&scope.label.to_lowercase()),
        scope,
    })
}

pub fn stop_server() {
    stop_server_with(winpath::is_wsl(), &mut |prog, args| {
        let _ = winpath::run_windows(prog, args);
    });
}

/// `run` launches a Windows program; injected so tests can prove nothing runs outside WSL.
fn stop_server_with(wsl: bool, run: &mut dyn FnMut(&str, &[&str])) {
    if !wsl {
        return;
    }
    run("taskkill.exe", &["/F", "/IM", "llama-server.exe"]);
    std::thread::sleep(std::time::Duration::from_millis(800));
}

/// Mesmo fluxo da GUI: para o servidor, dispara `start-qwen.ps1` oculto e grava o perfil escolhido.
pub fn start_server(profile_id: &str) {
    start_server_with(
        winpath::is_wsl(),
        &winpath::qwen_conf(),
        profile_id,
        &mut |prog, args| {
            if prog == "powershell.exe" {
                let _ = Command::new(prog)
                    .args(args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
            } else {
                let _ = winpath::run_windows(prog, args);
            }
        },
    );
}

fn start_server_with(wsl: bool, conf: &Path, profile_id: &str, run: &mut dyn FnMut(&str, &[&str])) {
    if !wsl {
        return;
    }
    stop_server_with(wsl, run);
    run(
        "powershell.exe",
        &[
            "-ExecutionPolicy",
            "Bypass",
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-File",
            winpath::QWEN_START_SCRIPT,
            "-Perfil",
            profile_id,
        ],
    );
    save_profile_in(wsl, conf, profile_id);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("modgpu-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn saving_the_profile_outside_wsl_writes_nothing() {
        let dir = scratch("conf-native");
        let conf = dir.join("qwen.conf");
        save_profile_in(false, &conf, "jailbreak");
        assert!(!conf.exists());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        save_profile_in(true, &conf, "jailbreak");
        assert_eq!(fs::read_to_string(&conf).unwrap(), "perfil=jailbreak\r\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn start_and_stop_launch_nothing_outside_wsl() {
        let dir = scratch("launch");
        let conf = dir.join("qwen.conf");
        let marker = dir.join("launched");
        let mut run = |prog: &str, _: &[&str]| fs::write(&marker, prog).unwrap();

        stop_server_with(false, &mut run);
        start_server_with(false, &conf, "jailbreak", &mut run);
        assert!(
            !marker.exists() && !conf.exists(),
            "nothing ran or was written"
        );

        // same calls inside WSL do run, so the check above is not vacuous
        start_server_with(true, &conf, "jailbreak", &mut run);
        assert_eq!(fs::read_to_string(&marker).unwrap(), "powershell.exe");
        assert!(conf.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tasklist_memory_to_gb() {
        let csv = "\"llama-server.exe\",\"1234\",\"Console\",\"1\",\"12,582,912 K\"\r\n";
        assert_eq!(parse_tasklist_gb(csv), Some(12.0));
        assert_eq!(parse_tasklist_gb("INFORMACAO: nenhuma tarefa..."), None);
    }

    #[test]
    fn profile_matching_uses_ctx_and_model() {
        assert_eq!(
            match_profile(65536, "G:/ia/models/Qwen3-UD-Q4_K_XL.gguf"),
            None
        );
        assert_eq!(
            match_profile(65536, "G:/ia/models/Huihui-abliterated.gguf"),
            Some("jailbreak")
        );
        assert_eq!(match_profile(1234, "x"), None);
    }
}
