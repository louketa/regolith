//! Cliente do daemon: lê `state.json` e deposita pedidos em `req/`. Nunca escreve em nvlock.conf.

use super::state::{GpuSnapshot, Request, parse_state};
use crate::{nvidia, winpath};
use anyhow::{Context, Result};
use serde_json::json;
use std::fs;
use std::path::Path;

pub fn snapshot() -> GpuSnapshot {
    if !winpath::is_wsl() {
        return GpuSnapshot {
            sample: None,
            daemon: None,
            log_tail: Vec::new(),
        };
    }
    GpuSnapshot {
        sample: nvidia::read_sample(),
        daemon: fs::read_to_string(winpath::state_file())
            .ok()
            .and_then(|t| parse_state(&t)),
        log_tail: winpath::tail_lines(&winpath::gpu_log(), 40),
    }
}

/// Grava o pedido de forma atômica (`.tmp` -> `.json`) e devolve o id para acompanhar o resultado.
pub fn send_request(req: &Request) -> Result<String> {
    send_request_in(winpath::is_wsl(), &winpath::request_dir(), req)
}

/// `wsl` and `dir` are injected so tests can prove nothing is written outside WSL.
fn send_request_in(wsl: bool, dir: &Path, req: &Request) -> Result<String> {
    // outside WSL there is no daemon: fail before touching the filesystem
    if !wsl {
        anyhow::bail!("o daemon nvlock só existe no WSL - nada foi enviado");
    }
    let id = format!("tui-{}-{}", winpath::epoch_now(), std::process::id());
    let mut body = serde_json::to_value(req)?;
    body["id"] = json!(id);
    if !dir.is_dir() {
        anyhow::bail!("diretório de pedidos inexistente - daemon nunca rodou");
    }
    let tmp = dir.join(format!("{id}.tmp"));
    let dst = dir.join(format!("{id}.json"));
    fs::write(&tmp, serde_json::to_string(&body)?).context("gravando pedido")?;
    fs::rename(&tmp, &dst).context("publicando pedido")?;
    Ok(id)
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

    fn requests(dir: &Path) -> Vec<std::path::PathBuf> {
        fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect()
    }

    #[test]
    fn outside_wsl_no_request_or_tmp_file_is_written() {
        let dir = scratch("req-native");
        for req in [
            Request::ApplyMode { mem: 810 },
            Request::SetAuto { on: true },
            Request::ToggleResume,
            Request::DisableProtection {
                confirm: "DESLIGAR".into(),
            },
        ] {
            assert!(send_request_in(false, &dir, &req).is_err());
        }
        assert!(requests(&dir).is_empty());
        // a missing directory is not created either
        let missing = dir.join("nope");
        assert!(send_request_in(false, &missing, &Request::ToggleResume).is_err());
        assert!(!missing.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn inside_wsl_the_request_is_published_atomically_with_its_id() {
        let dir = scratch("req-wsl");
        let id = send_request_in(true, &dir, &Request::ApplyMode { mem: 810 }).unwrap();
        let files = requests(&dir);
        assert_eq!(
            files,
            [dir.join(format!("{id}.json"))],
            "only the final .json remains"
        );
        let body: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&files[0]).unwrap()).unwrap();
        assert_eq!(
            body,
            serde_json::json!({"action": "apply_mode", "mem": 810, "id": id})
        );

        let id = send_request_in(
            true,
            &dir,
            &Request::DisableProtection {
                confirm: "DESLIGAR".into(),
            },
        )
        .unwrap();
        let body: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.join(format!("{id}.json"))).unwrap())
                .unwrap();
        assert_eq!(body["action"], "disable_protection");
        assert_eq!(body["confirm"], "DESLIGAR");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn inside_wsl_a_missing_request_dir_is_an_error() {
        let dir = scratch("req-missing").join("nope");
        assert!(send_request_in(true, &dir, &Request::ToggleResume).is_err());
        assert!(!dir.exists());
    }
}
