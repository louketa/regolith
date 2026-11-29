//! Leitura (somente leitura!) da GPU via nvidia-smi do WSL. Este módulo nunca escreve clocks.

use crate::winpath;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GpuSample {
    pub pstate: String,
    pub core_mhz: i32,
    pub mem_mhz: i32,
    pub watts: f64,
    pub temp_c: i32,
    pub util_pct: i32,
    pub vram_used_mb: i32,
    pub vram_free_mb: i32,
}

const QUERY: &str = "pstate,clocks.gr,clocks.mem,power.draw,temperature.gpu,utilization.gpu,memory.used,memory.free";

pub fn parse_sample(line: &str) -> Option<GpuSample> {
    let parts: Vec<&str> = line.split(',').map(|p| p.trim()).collect();
    if parts.len() < 8 {
        return None;
    }
    Some(GpuSample {
        pstate: parts[0].to_string(),
        core_mhz: parts[1].parse().ok()?,
        mem_mhz: parts[2].parse().ok()?,
        watts: parts[3].parse().ok()?,
        temp_c: parts[4].parse().ok()?,
        util_pct: parts[5].parse().ok()?,
        vram_used_mb: parts[6].parse().ok()?,
        vram_free_mb: parts[7].parse().ok()?,
    })
}

pub fn read_sample() -> Option<GpuSample> {
    if !winpath::is_wsl() {
        return None;
    }
    let out = Command::new(winpath::nvidia_smi_bin())
        .args([
            &format!("--query-gpu={QUERY}"),
            "--format=csv,noheader,nounits",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    parse_sample(text.lines().next()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nvidia_smi_csv() {
        let s = parse_sample("P5, 810, 810, 34.27, 33, 5, 2057, 7997").unwrap();
        assert_eq!(s.pstate, "P5");
        assert_eq!(s.mem_mhz, 810);
        assert_eq!(s.vram_free_mb, 7997);
        assert!((s.watts - 34.27).abs() < 1e-9);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_sample("Failed to initialize NVML").is_none());
        assert!(parse_sample("P5, x, 810, 1, 1, 1, 1, 1").is_none());
    }
}
