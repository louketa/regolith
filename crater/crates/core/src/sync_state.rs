//! Estado do sync automático entre máquinas (`hub-sync auto`, em `scripts/hub-sync`). O script grava, a cada
//! rodada, `$XDG_STATE_HOME/regolith/sync.status` (padrão `~/.local/state/regolith`) em linhas `chave=valor`:
//! `estado` (`rodando`, `ok`, `falhou`), `inicio` e `fim` (epoch em segundos) e `resumo`. Aqui só se lê.

use std::path::{Path, PathBuf};

/// Uma rodada que diz `rodando` há mais que isso provavelmente morreu no meio.
const STUCK_SECS: u64 = 15 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Running,
    Ok,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncState {
    pub phase: Phase,
    pub started: u64,
    pub finished: u64,
    pub summary: String,
}

/// Tom de cor que a tela usa para a linha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Busy,
    Bad,
}

pub fn path(home: &Path) -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home.join(".local/state"), PathBuf::from);
    base.join("regolith/sync.status")
}

pub fn load(home: &Path) -> Option<SyncState> {
    parse(&std::fs::read_to_string(path(home)).ok()?)
}

pub fn parse(text: &str) -> Option<SyncState> {
    let mut phase = None;
    let (mut started, mut finished, mut summary) = (0, 0, String::new());
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "estado" => {
                phase = match value.trim() {
                    "rodando" => Some(Phase::Running),
                    "ok" => Some(Phase::Ok),
                    "falhou" => Some(Phase::Failed),
                    _ => None,
                }
            }
            "inicio" => started = value.trim().parse().unwrap_or(0),
            "fim" => finished = value.trim().parse().unwrap_or(0),
            "resumo" => summary = value.trim().to_string(),
            _ => {}
        }
    }
    Some(SyncState {
        phase: phase?,
        started,
        finished,
        summary,
    })
}

/// "agora", "5 min", "2 h", "3 d".
fn ago(secs: u64) -> String {
    match secs {
        0..60 => "agora".into(),
        60..3600 => format!("há {} min", secs / 60),
        3600..86400 => format!("há {} h", secs / 3600),
        _ => format!("há {} d", secs / 86400),
    }
}

impl SyncState {
    /// Texto curto de uma linha e o tom, para `now` (epoch em segundos).
    pub fn describe(&self, now: u64) -> (Tone, String) {
        let since = |t: u64| ago(now.saturating_sub(t));
        match self.phase {
            Phase::Running if now.saturating_sub(self.started) > STUCK_SECS => (
                Tone::Bad,
                format!("travado? rodando {}", since(self.started)),
            ),
            Phase::Running => (Tone::Busy, "sincronizando…".into()),
            Phase::Ok if self.summary.is_empty() => {
                (Tone::Ok, format!("em dia · {}", since(self.finished)))
            }
            Phase::Ok => (
                Tone::Ok,
                format!("{} · {}", self.summary, since(self.finished)),
            ),
            Phase::Failed => (
                Tone::Bad,
                format!("falhou: {} · {}", self.summary, since(self.finished)),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(text: &str) -> SyncState {
        parse(text).expect("estado válido")
    }

    #[test]
    fn reads_what_the_script_writes() {
        let s = state("estado=ok\ninicio=100\nfim=130\nresumo=enviou · recebeu privado\n");
        assert_eq!(s.phase, Phase::Ok);
        assert_eq!((s.started, s.finished), (100, 130));
        assert_eq!(s.summary, "enviou · recebeu privado");
    }

    #[test]
    fn unknown_or_missing_state_is_nothing() {
        assert!(parse("inicio=1\n").is_none());
        assert!(parse("estado=talvez\n").is_none());
        assert!(parse("").is_none());
    }

    #[test]
    fn describes_each_phase() {
        let ok = state("estado=ok\ninicio=0\nfim=1000\nresumo=\n");
        assert_eq!(
            ok.describe(1000 + 180),
            (Tone::Ok, "em dia · há 3 min".into())
        );
        let sent = state("estado=ok\nfim=1000\nresumo=enviou\n");
        assert_eq!(sent.describe(1010), (Tone::Ok, "enviou · agora".into()));
        let bad = state("estado=falhou\nfim=0\nresumo=envio\n");
        assert_eq!(
            bad.describe(7200),
            (Tone::Bad, "falhou: envio · há 2 h".into())
        );
        let busy = state("estado=rodando\ninicio=1000\n");
        assert_eq!(busy.describe(1030).0, Tone::Busy);
        assert_eq!(
            busy.describe(1000 + 20 * 60),
            (Tone::Bad, "travado? rodando há 20 min".into())
        );
    }
}
