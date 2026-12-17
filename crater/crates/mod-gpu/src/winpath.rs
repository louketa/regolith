//! Caminhos do lado Windows vistos do WSL e utilitários para chamar binários do Windows.

use std::path::PathBuf;
use std::process::{Command, Stdio};

pub const PROGRAM_DATA: &str = "/mnt/c/ProgramData";
pub const QWEN_START_SCRIPT: &str = r"G:\ia\start-qwen.ps1";
pub const QWEN_PORT: u16 = 8080;

/// Everything in this crate talks to the Windows side; outside WSL it must stay inert.
pub fn is_wsl() -> bool {
    theme_engine::env::is_wsl()
}

pub fn modo_dir() -> PathBuf {
    PathBuf::from(PROGRAM_DATA).join("modo")
}

pub fn state_file() -> PathBuf {
    modo_dir().join("state.json")
}

pub fn request_dir() -> PathBuf {
    modo_dir().join("req")
}

/// Switch do modo desempenho profundo: o arquivo existe = ligado. Quem lê é o sentinela do Windows
/// (`orbit/windows/shell/start-shell.ps1`); fica em ProgramData\modo, que o WSL já escreve para os pedidos.
pub fn deepmode_flag() -> PathBuf {
    modo_dir().join("deepmode.on")
}

pub fn deepmode_enabled() -> bool {
    deepmode_flag().exists()
}

/// Liga/desliga o switch. Só cria o arquivo se a pasta do daemon existir (nunca a inventa).
pub fn set_deepmode(on: bool) -> std::io::Result<()> {
    set_deepmode_at(&deepmode_flag(), on)
}

fn set_deepmode_at(flag: &std::path::Path, on: bool) -> std::io::Result<()> {
    if on {
        if !flag.parent().is_some_and(|d| d.is_dir()) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "pasta do modo inexistente - daemon nunca rodou",
            ));
        }
        std::fs::write(flag, b"on\n")
    } else {
        match std::fs::remove_file(flag) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Zebar (a sidebar do Windows) instalado e visível do WSL.
pub const ZEBAR_EXE: &str = "/mnt/c/Program Files/glzr.io/Zebar/zebar.exe";
// caminhos absolutos: o PATH do WSL nem sempre inclui o do Windows (shell não interativo, serviço)
const SYS32_TASKLIST: &str = "/mnt/c/Windows/System32/tasklist.exe";
const SYS32_TASKKILL: &str = "/mnt/c/Windows/System32/taskkill.exe";
const SYS32_CMD: &str = "/mnt/c/Windows/System32/cmd.exe";
const ZEBAR_EXE_WIN: &str = r"C:\Program Files\glzr.io\Zebar\zebar.exe";

/// Interruptor do Zebar: o arquivo existe = ligado. Sem o arquivo o Zebar fica desligado (padrão) e a barra de tarefas
/// nativa do Windows fica ativa. O sentinela do Windows (`start-shell.ps1`) lê o mesmo arquivo para subir o Zebar no
/// login e religá-lo depois de um jogo.
pub fn zebar_flag() -> PathBuf {
    modo_dir().join("zebar.on")
}

pub fn zebar_installed() -> bool {
    is_wsl() && std::path::Path::new(ZEBAR_EXE).exists()
}

/// O usuário quer o Zebar ligado (ele pode estar fechado por um jogo e ainda assim "ligado"). Padrão: desligado.
pub fn zebar_enabled() -> bool {
    zebar_flag().exists()
}

/// O processo está de pé agora (chama o `tasklist.exe`: não use a cada quadro).
pub fn zebar_running() -> bool {
    run_windows(SYS32_TASKLIST, &["/FI", "IMAGENAME eq zebar.exe", "/NH"])
        .is_some_and(|out| out.to_lowercase().contains("zebar.exe"))
}

/// Liga ou desliga o Zebar na hora e lembra a escolha. Desligar mata o Zebar e o `taskd` (a barra de tarefas dele): o
/// sentinela devolve a barra nativa em ~3 s. Ligar abre o Zebar; o `taskd` o sentinela sobe sozinho.
pub fn set_zebar(on: bool) -> std::io::Result<()> {
    if !zebar_installed() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Zebar não instalado (só existe no Windows via WSL)",
        ));
    }
    set_flag_at(&zebar_flag(), on)?;
    if on {
        if !zebar_running() {
            // `start` desprende o processo: ele sobrevive ao regolith e não herda o terminal
            run_windows(SYS32_CMD, &["/C", "start", "", ZEBAR_EXE_WIN]);
        }
    } else {
        run_windows(SYS32_TASKKILL, &["/F", "/IM", "zebar.exe"]);
        run_windows(SYS32_TASKKILL, &["/F", "/IM", "taskd.exe"]);
    }
    Ok(())
}

/// Cria (`present`) ou apaga o arquivo-interruptor. Nunca cria a pasta: se ela não existe o daemon nunca rodou.
fn set_flag_at(flag: &std::path::Path, present: bool) -> std::io::Result<()> {
    if present {
        if !flag.parent().is_some_and(|d| d.is_dir()) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "pasta do modo inexistente - daemon nunca rodou",
            ));
        }
        std::fs::write(flag, b"on\n")
    } else {
        match std::fs::remove_file(flag) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

pub fn gpu_log() -> PathBuf {
    PathBuf::from(PROGRAM_DATA).join("nvlock.log")
}

pub fn qwen_log() -> PathBuf {
    PathBuf::from(PROGRAM_DATA).join("qwen.log")
}

pub fn qwen_conf() -> PathBuf {
    PathBuf::from(PROGRAM_DATA).join("qwen.conf")
}

/// `opencode.jsonc` do perfil Windows (o único diretório de usuário que tem `.config/opencode`).
pub fn opencode_config() -> Option<PathBuf> {
    let users = std::fs::read_dir("/mnt/c/Users").ok()?;
    users
        .filter_map(|e| e.ok())
        .map(|e| e.path().join(".config/opencode/opencode.jsonc"))
        .find(|p| p.exists())
}

pub fn nvidia_smi_bin() -> &'static str {
    if std::path::Path::new("/usr/lib/wsl/lib/nvidia-smi").exists() {
        "/usr/lib/wsl/lib/nvidia-smi"
    } else if !is_wsl() {
        // Arch nativo: o driver da própria máquina
        "nvidia-smi"
    } else {
        "nvidia-smi.exe"
    }
}

/// Executa um binário do Windows e devolve stdout (decodificado de forma tolerante).
pub fn run_windows(program: &str, args: &[&str]) -> Option<String> {
    if !is_wsl() {
        return None;
    }
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Últimas `n` linhas de um arquivo de texto (vazio se não existir).
pub fn tail_lines(path: &std::path::Path, n: usize) -> Vec<String> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}');
    let lines: Vec<String> = text.lines().map(|l| l.trim_end().to_string()).collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].to_vec()
}

pub fn epoch_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deepmode_flag_toggles_and_never_creates_the_folder() {
        let d = std::env::temp_dir().join(format!("modgpu-deep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let flag = d.join("deepmode.on");
        assert!(set_deepmode_at(&flag, true).is_err());
        assert!(!d.exists());
        std::fs::create_dir_all(&d).unwrap();
        set_deepmode_at(&flag, true).unwrap();
        assert!(flag.exists());
        set_deepmode_at(&flag, false).unwrap();
        set_deepmode_at(&flag, false).unwrap(); // já desligado não é erro
        assert!(!flag.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn zebar_flag_toggles_and_never_creates_the_folder() {
        let d = std::env::temp_dir().join(format!("regolith-zebar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let flag = d.join("zebar.on");
        assert!(set_flag_at(&flag, true).is_err());
        assert!(!d.exists());
        std::fs::create_dir_all(&d).unwrap();
        set_flag_at(&flag, true).unwrap();
        assert!(flag.exists());
        set_flag_at(&flag, false).unwrap();
        set_flag_at(&flag, false).unwrap();
        assert!(!flag.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
