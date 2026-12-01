//! Avisos (toasts) dos agentes do Claude Code. Quem manda os toasts é o hook `~/.claude/scripts/cc-toast.py`
//! (orbit); este módulo só lê o que ele grava e edita a config que ele lê:
//! - `toasts.toml` (`paths::conf_file`): liga/desliga cada tipo de aviso e os tempos;
//! - `$XDG_RUNTIME_DIR/claude-toast/<sessão>.json`: o turno em andamento de cada sessão (progresso ao vivo);
//! - `$XDG_STATE_HOME/regolith/toasts.jsonl`: o histórico dos avisos enviados (o toast fechado volta daqui).

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Histórico mostrado nas telas (o script corta o arquivo em 500 linhas).
pub const HISTORY_MAX: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Desligado = o hook não manda aviso nenhum (o histórico também para).
    pub ativo: bool,
    /// Toast com a barra de progresso enquanto o agente trabalha.
    pub progresso: bool,
    /// Toast quando o agente termina o turno.
    pub fim: bool,
    /// O toast de fim fica na tela até ser fechado (sem tempo de expirar).
    pub fim_fixo: bool,
    /// Toast quando o agente pede permissão ou espera uma resposta.
    pub atencao: bool,
    /// Turnos mais curtos que isso (segundos) não geram aviso.
    pub turno_minimo: u32,
    /// Sem mudança no progresso, o toast de trabalho só é redesenhado a cada N segundos.
    pub intervalo: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            ativo: true,
            progresso: true,
            fim: true,
            fim_fixo: true,
            atencao: true,
            turno_minimo: 15,
            intervalo: 30,
        }
    }
}

/// Uma linha editável da config, na ordem das telas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    /// `Some((mínimo, máximo, passo))` para número; `None` para liga/desliga.
    pub range: Option<(u32, u32, u32)>,
}

pub const FIELDS: [Field; 7] = [
    Field {
        key: "ativo",
        label: "Avisos ligados",
        range: None,
    },
    Field {
        key: "progresso",
        label: "Barra de progresso enquanto trabalha",
        range: None,
    },
    Field {
        key: "fim",
        label: "Aviso quando termina",
        range: None,
    },
    Field {
        key: "fim_fixo",
        label: "Aviso de fim fica até fechar",
        range: None,
    },
    Field {
        key: "atencao",
        label: "Aviso quando pede atenção",
        range: None,
    },
    Field {
        key: "turno_minimo",
        label: "Ignorar turnos menores que (s)",
        range: Some((0, 600, 5)),
    },
    Field {
        key: "intervalo",
        label: "Atualizar o toast a cada (s)",
        range: Some((5, 300, 5)),
    },
];

impl Config {
    pub fn path(home: &Path) -> PathBuf {
        paths::conf_file(home, "toasts.toml")
    }

    /// Sem arquivo (ou quebrado) = padrão; o erro de parse volta junto para a tela avisar.
    pub fn load(home: &Path) -> (Self, Option<String>) {
        match std::fs::read_to_string(Self::path(home)) {
            Err(_) => (Self::default(), None),
            Ok(s) => match toml::from_str(&s) {
                Ok(c) => (c, None),
                Err(e) => (Self::default(), Some(format!("toasts.toml inválido: {e}"))),
            },
        }
    }

    pub fn save(&self, home: &Path) -> Result<()> {
        let path = Self::path(home);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        let text = toml::to_string(self).context("serializar toasts.toml")?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).context("gravar toasts.toml")?;
        std::fs::rename(&tmp, &path).context("gravar toasts.toml")
    }

    pub fn flag(&self, key: &str) -> Option<bool> {
        Some(match key {
            "ativo" => self.ativo,
            "progresso" => self.progresso,
            "fim" => self.fim,
            "fim_fixo" => self.fim_fixo,
            "atencao" => self.atencao,
            _ => return None,
        })
    }

    pub fn number(&self, key: &str) -> Option<u32> {
        Some(match key {
            "turno_minimo" => self.turno_minimo,
            "intervalo" => self.intervalo,
            _ => return None,
        })
    }

    /// Texto do valor para as telas.
    pub fn show(&self, key: &str) -> String {
        match (self.flag(key), self.number(key)) {
            (Some(b), _) => if b { "ligado" } else { "desligado" }.into(),
            (_, Some(n)) => format!("{n}"),
            _ => String::new(),
        }
    }

    pub fn set_flag(&mut self, key: &str, v: bool) {
        match key {
            "ativo" => self.ativo = v,
            "progresso" => self.progresso = v,
            "fim" => self.fim = v,
            "fim_fixo" => self.fim_fixo = v,
            "atencao" => self.atencao = v,
            _ => {}
        }
    }

    /// Número limitado à faixa do campo.
    pub fn set_number(&mut self, key: &str, v: i64) {
        let Some(f) = FIELDS.iter().find(|f| f.key == key) else {
            return;
        };
        let Some((lo, hi, _)) = f.range else { return };
        let v = v.clamp(lo as i64, hi as i64) as u32;
        match key {
            "turno_minimo" => self.turno_minimo = v,
            "intervalo" => self.intervalo = v,
            _ => {}
        }
    }

    /// Alterna (liga/desliga) ou anda um passo (`dir` = +1/-1) no campo.
    pub fn step(&mut self, key: &str, dir: i64) {
        if let Some(b) = self.flag(key) {
            self.set_flag(key, !b);
        } else if let (Some(n), Some(f)) = (self.number(key), FIELDS.iter().find(|f| f.key == key))
        {
            let step = f.range.map_or(1, |r| r.2) as i64;
            self.set_number(key, n as i64 + dir * step);
        }
    }
}

/// O turno em andamento (ou o último) de uma sessão.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Live {
    #[serde(skip_deserializing)]
    pub session: String,
    pub project: String,
    pub cwd: String,
    pub running: bool,
    pub start: f64,
    /// Fim do último turno (0 enquanto roda).
    pub end: f64,
    pub current: String,
    pub activity: String,
    /// id da tarefa -> status (`pending`, `in_progress`, `completed`, `deleted`).
    pub tasks: std::collections::BTreeMap<String, String>,
    /// Esperando o usuário (permissão ou pergunta).
    pub waiting: bool,
}

impl Live {
    /// (concluídas, total) das tarefas que não foram apagadas.
    pub fn progress(&self) -> (usize, usize) {
        let total = self.tasks.values().filter(|s| *s != "deleted").count();
        let done = self.tasks.values().filter(|s| *s == "completed").count();
        (done, total)
    }

    /// Porcentagem só quando há lista de tarefas (sem ela não existe % honesto).
    pub fn percent(&self) -> Option<u8> {
        let (done, total) = self.progress();
        (total > 0).then(|| (done * 100 / total) as u8)
    }

    pub fn elapsed(&self, now: f64) -> f64 {
        let end = if self.running {
            now
        } else {
            self.end.max(self.start)
        };
        (end - self.start).max(0.0)
    }

    pub fn state(&self) -> &'static str {
        match (self.running, self.waiting) {
            (true, true) => "esperando",
            (true, false) => "trabalhando",
            _ => "terminou",
        }
    }
}

/// Um aviso enviado (uma linha do histórico).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sent {
    pub ts: f64,
    /// `fim`, `atencao` ou `erro`.
    pub kind: String,
    pub session: String,
    pub project: String,
    pub title: String,
    pub body: String,
}

pub fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("claude-toast")
}

pub fn history_path(home: &Path) -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home.join(".local/state"), PathBuf::from)
        .join("regolith/toasts.jsonl")
}

/// As sessões com estado em `dir`, trabalhando primeiro, depois as mais recentes.
pub fn live(dir: &Path) -> Vec<Live> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<Live> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension()? != "json" {
                return None;
            }
            let mut l: Live = serde_json::from_str(&std::fs::read_to_string(&p).ok()?).ok()?;
            l.session = p.file_stem()?.to_string_lossy().into_owned();
            if l.project.is_empty() {
                l.project = Path::new(&l.cwd)
                    .file_name()
                    .map_or_else(|| "claude".into(), |n| n.to_string_lossy().into_owned());
            }
            (l.start > 0.0).then_some(l)
        })
        .collect();
    out.sort_by(|a, b| {
        b.running.cmp(&a.running).then(
            b.start
                .partial_cmp(&a.start)
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
    out
}

/// Os últimos avisos, o mais novo primeiro.
pub fn history(path: &Path) -> Vec<Sent> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_history(&text)
}

pub fn parse_history(text: &str) -> Vec<Sent> {
    let mut out: Vec<Sent> = text
        .lines()
        .rev()
        .filter_map(|l| serde_json::from_str(l).ok())
        .take(HISTORY_MAX)
        .collect();
    out.shrink_to_fit();
    out
}

pub fn clear_history(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).context("apagar o histórico"),
        _ => Ok(()),
    }
}

/// Ícone (e cor) de cada tipo de aviso: o SVG que o hook grava em `~/.local/share/regolith/toast-icons`.
pub fn icon_kind(kind: &str) -> &'static str {
    match kind {
        "atencao" => "atencao",
        "erro" => "erro",
        _ => "ok",
    }
}

/// Atenção e erro são urgentes (o noctalia põe a borda vermelha).
pub fn urgent(kind: &str) -> bool {
    matches!(kind, "atencao" | "erro")
}

/// Mostra o aviso de novo como toast (fica na tela até fechar), com o mesmo ícone e urgência do original.
/// Texto vai como argumento do `notify-send`, sem shell no meio.
pub fn reshow(home: &Path, s: &Sent) -> Result<()> {
    let icon = paths::data_dir(home).join(format!("toast-icons/{}-v1.svg", icon_kind(&s.kind)));
    let mut cmd = Command::new("notify-send");
    // "Claude" e não "Claude Code": o noctalia casa a palavra "Code" com o VS Code
    cmd.args([
        "-a",
        "Claude",
        "-t",
        "0",
        "-u",
        if urgent(&s.kind) {
            "critical"
        } else {
            "normal"
        },
    ]);
    if icon.exists() {
        cmd.arg("-i").arg(&icon);
    }
    let status = cmd
        .arg("--")
        .arg(&s.title)
        .arg(&s.body)
        .status()
        .context("notify-send não encontrado")?;
    anyhow::ensure!(status.success(), "notify-send falhou");
    Ok(())
}

/// Tempo curto para as telas: `45s`, `3m12s`, `1h05m`.
pub fn fmt_dur(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m{:02}s", s / 60, s % 60),
        _ => format!("{}h{:02}m", s / 3600, (s % 3600) / 60),
    }
}

/// `dd/mm HH:MM` no fuso local (via `localtime_r`, sem crate de data).
pub fn clock(ts: f64) -> String {
    let t = ts as libc::time_t;
    // SAFETY: localtime_r only writes into the zeroed `tm` we own.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return String::new();
    }
    format!(
        "{:02}/{:02} {:02}:{:02}",
        tm.tm_mday,
        tm.tm_mon + 1,
        tm.tm_hour,
        tm.tm_min
    )
}

pub fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

#[cfg(test)]
mod tests;
