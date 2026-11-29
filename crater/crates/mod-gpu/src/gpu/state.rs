//! Modelo do `state.json` publicado pelo daemon elevado (nvlock-daemon.ps1).

use crate::nvidia::GpuSample;
use serde::{Deserialize, Serialize};

pub const MEM_ECONOMY: i32 = 810;
pub const MEM_PERFORMANCE: i32 = 9501;
/// Teto de núcleo de fábrica (e valor seguro de fallback do daemon).
pub const GPUMAX_STOCK: i32 = 2100;
/// Piso do teto: o daemon recusa menos que isso (espelha `$GPUMAX_FLOOR` em nvlock-daemon.ps1).
pub const GPUMAX_FLOOR: i32 = 1500;
/// Preset de undervolt por teto de clock (tecla `u`).
pub const GPUMAX_UNDERVOLT: i32 = 1800;
/// Passo das teclas `-`/`+` (dois degraus de 15 MHz).
pub const GPUMAX_STEP: i32 = 30;
/// Passou disso sem heartbeat, o daemon é considerado fora do ar.
pub const HEARTBEAT_TIMEOUT_SECS: i64 = 15;

#[derive(Debug, Clone, Deserialize)]
pub struct Health {
    #[serde(default)]
    pub seven_days: i32,
    #[serde(default)]
    pub since_text: String,
    pub last: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LastResult {
    pub id: String,
    pub ok: bool,
    pub msg: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DaemonState {
    pub mode: String,
    pub heartbeat: i64,
    #[serde(default)]
    pub mem_target: i32,
    #[serde(default)]
    pub auto: bool,
    /// Teto do núcleo em MHz; `None` = daemon antigo, sem o pedido `set_gpumax`.
    #[serde(default)]
    pub gpu_max: Option<i32>,
    pub protected: Option<bool>,
    #[serde(default)]
    pub resume: bool,
    pub health: Option<Health>,
    pub tdr_alert: Option<String>,
    pub last_result: Option<LastResult>,
}

impl DaemonState {
    pub fn age_secs(&self, now: i64) -> i64 {
        now - self.heartbeat
    }
}

pub fn parse_state(json: &str) -> Option<DaemonState> {
    serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()
}

/// Único conjunto de pedidos que o TUI sabe enviar (o daemon ainda revalida tudo).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Request {
    ApplyMode {
        mem: i32,
    },
    SetAuto {
        on: bool,
    },
    /// O daemon chama a ação de `set_gpumax` (sem o `_` extra que o serde geraria).
    #[serde(rename = "set_gpumax")]
    SetGpuMax {
        mhz: i32,
    },
    ToggleResume,
    DisableProtection {
        confirm: String,
    },
}

#[derive(Debug, Clone)]
pub struct GpuSnapshot {
    pub sample: Option<GpuSample>,
    pub daemon: Option<DaemonState>,
    pub log_tail: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DaemonStatus {
    /// Daemon ativo e com heartbeat recente: ações liberadas.
    Online,
    /// Daemon em modo observador/dry-run: publica estado mas ignora pedidos.
    ObserveOnly,
    Offline,
}

pub fn daemon_status(state: Option<&DaemonState>, now: i64) -> DaemonStatus {
    match state {
        None => DaemonStatus::Offline,
        Some(s) if s.age_secs(now) > HEARTBEAT_TIMEOUT_SECS => DaemonStatus::Offline,
        Some(s) if s.mode != "active" => DaemonStatus::ObserveOnly,
        Some(_) => DaemonStatus::Online,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{"version":1,"mode":"active","pid":1,"heartbeat":1000,"gpu":{"core":810},"mem_target":810,"auto":true,"protected":true,"resume":false,"health":{"total":11,"seven_days":4,"since_text":"5d 20h","last":"2026-10-09T01:24:25"},"tdr_alert":null,"last_result":{"id":"x","ok":true,"msg":"ok","at":"t"}}"#;

    #[test]
    fn parses_daemon_state() {
        let s = parse_state(JSON).unwrap();
        assert_eq!(s.mem_target, 810);
        assert!(s.auto);
        assert_eq!(s.health.unwrap().seven_days, 4);
    }

    #[test]
    fn heartbeat_decides_status() {
        let s = parse_state(JSON).unwrap();
        assert_eq!(daemon_status(Some(&s), 1005), DaemonStatus::Online);
        assert_eq!(daemon_status(Some(&s), 1100), DaemonStatus::Offline);
        assert_eq!(daemon_status(None, 1005), DaemonStatus::Offline);
        let mut o = s.clone();
        o.mode = "observe".into();
        assert_eq!(daemon_status(Some(&o), 1005), DaemonStatus::ObserveOnly);
    }

    #[test]
    fn gpu_max_is_optional_so_an_old_daemon_still_parses() {
        let s = parse_state(JSON).unwrap();
        assert_eq!(s.gpu_max, None);
        let s =
            parse_state(&JSON.replace("\"auto\":true", "\"auto\":true,\"gpu_max\":1800")).unwrap();
        assert_eq!(s.gpu_max, Some(1800));
    }

    #[test]
    fn set_gpu_max_serializes_for_daemon() {
        let j = serde_json::to_value(Request::SetGpuMax { mhz: 1800 }).unwrap();
        assert_eq!(j, serde_json::json!({"action": "set_gpumax", "mhz": 1800}));
    }

    #[test]
    fn request_serializes_for_daemon() {
        let j = serde_json::to_value(Request::ApplyMode { mem: 810 }).unwrap();
        assert_eq!(j["action"], "apply_mode");
        assert_eq!(j["mem"], 810);
        let j = serde_json::to_value(Request::DisableProtection {
            confirm: "DESLIGAR".into(),
        })
        .unwrap();
        assert_eq!(j["action"], "disable_protection");
    }
}
